//! Job-private, strictly admitted click feedback. Ordinary tolerant loading and
//! synthesis remain separate; these events never enter a group loudness prepass.
use super::*;
use crate::mixer::{CheckedMixError as Error, interrupt::RenderControl};
use crate::silence_analysis::composition::SourceFile;
use ct_model::{MediaId, time::TICKS_PER_SECOND};
use std::{collections::BTreeSet, io::Read, path::Path};

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_EVENTS: usize = 65_536;
const MAX_OCCURRENCES: usize = 65_536;
const MAX_SEGMENTS: usize = 512;
const MAX_FILES: usize = 128;
const MAX_DEPTH: usize = 16;
const MAX_SAMPLE: f32 = 16.0;

fn unsupported(message: &'static str) -> Error {
    Error::Unsupported(message)
}

fn time(ticks: i128) -> Result<Time, Error> {
    i64::try_from(ticks)
        .map(Time)
        .map_err(|_| unsupported("click clock is not representable"))
}

fn source_time(clock: &Clock, t: Time) -> Result<Time, Error> {
    let delta = i128::from(t.ticks()) - i128::from(clock.start.ticks());
    time(
        i128::from(clock.source_in.ticks())
            + (delta * i128::from(clock.speed.ppm())).div_euclid(1_000_000),
    )
}

fn timeline_time(clock: &Clock, t: Time) -> Result<Time, Error> {
    let ppm = i128::from(clock.speed.ppm());
    if ppm == 0 {
        return Err(unsupported("click clock has a still speed"));
    }
    let numerator = (i128::from(t.ticks()) - i128::from(clock.source_in.ticks())) * 1_000_000;
    let ceil = -(-numerator).div_euclid(ppm);
    time(i128::from(clock.start.ticks()) + ceil)
}

fn root_time(mut t: Time, clocks: &[Clock]) -> Result<Time, Error> {
    for clock in clocks.iter().rev() {
        t = timeline_time(clock, t)?;
    }
    Ok(t)
}

fn segment_time(segment: &Segment, mut t: Time) -> Result<Time, Error> {
    for clock in &segment.clocks {
        t = source_time(clock, t)?;
    }
    Ok(t)
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn speed_product(clocks: &[Clock]) -> Result<(), Error> {
    let (mut numerator, mut denominator) = (1_u128, 1_u128);
    for clock in clocks {
        let (mut n, mut d) = (u128::from(clock.speed.ppm()), 1_000_000_u128);
        if n == 0 {
            return Err(unsupported("click clock has a still speed"));
        }
        let common = gcd(n, d);
        n /= common;
        d /= common;
        let common = gcd(n, denominator);
        n /= common;
        denominator /= common;
        let common = gcd(d, numerator);
        d /= common;
        numerator /= common;
        numerator = numerator
            .checked_mul(n)
            .ok_or_else(|| unsupported("click speed product exceeds its numeric domain"))?;
        denominator = denominator
            .checked_mul(d)
            .ok_or_else(|| unsupported("click speed product exceeds its numeric domain"))?;
    }
    Ok(())
}

/// Exact saved video binding only; a configured camera/absent cursor log refuses.
/// No path discovery, native video decode or audio binding is needed for synthesis.
pub(crate) fn binding<'a>(
    project: &'a Project,
    clip: &Clip,
) -> Result<Option<(MediaId, &'a Path)>, Error> {
    if clip
        .cursor
        .click_sound
        .is_some_and(|sound| !sound.volume.is_finite() || !(0.0..=2.0).contains(&sound.volume))
    {
        return Err(unsupported("click feedback gain is outside 0..2"));
    }
    let ClipSource::Media {
        media,
        video_stream: Some(index),
        ..
    } = clip.source
    else {
        return Ok(None);
    };
    if clip.cursor.click_sound.is_none() || clip.is_still() {
        return Ok(None);
    }
    let mut items = project.media.iter().filter(|item| item.id == media);
    let item = items.next().ok_or(Error::MissingMedia(media))?;
    if items.next().is_some()
        || item.info.is_still_image
        || item
            .info
            .video
            .iter()
            .filter(|stream| stream.index == index)
            .count()
            != 1
        || item.info.audio.iter().any(|stream| stream.index == index)
        || item
            .info
            .video
            .iter()
            .find(|stream| stream.index == index)
            .is_none_or(|stream| stream.width == 0 || stream.height == 0)
    {
        return Err(unsupported(
            "click feedback has no unique saved global video binding",
        ));
    }
    let path = item
        .cursor_for_video(index)
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or_else(|| {
            unsupported("click feedback has no cursor log for its saved video binding")
        })?;
    Ok(Some((media, path)))
}

fn inventory(
    project: &Project,
    timeline: &Timeline,
    depth: usize,
    count: &mut usize,
    media: &mut BTreeSet<MediaId>,
    paths: &mut BTreeSet<PathBuf>,
) -> Result<(), Error> {
    if depth > MAX_DEPTH {
        return Err(unsupported("click feedback nesting limit"));
    }
    for track in timeline.tracks.iter().filter(|track| !track.muted) {
        for clip in track.clips.iter().filter(|clip| !clip.is_still()) {
            *count += 1;
            if *count > MAX_SEGMENTS {
                return Err(unsupported("click feedback clip/segment limit"));
            }
            if let ClipSource::Group(group) = &clip.source {
                inventory(project, &group.timeline, depth + 1, count, media, paths)?;
            }
            let clicks = binding(project, clip)?;
            if let ClipSource::Media {
                media: id,
                audio_stream,
                ..
            } = clip.source
                && (audio_stream.is_some() || clicks.is_some())
            {
                let item = project.media(id).ok_or(Error::MissingMedia(id))?;
                media.insert(id);
                paths.insert(item.path.clone());
            }
            if let Some((_, path)) = clicks {
                paths.insert(path.to_owned());
            }
            if media.len() > MAX_FILES || paths.len() > MAX_FILES {
                return Err(unsupported("click feedback source inventory limit"));
            }
        }
    }
    Ok(())
}

fn configured(timeline: &Timeline) -> bool {
    timeline
        .tracks
        .iter()
        .filter(|track| !track.muted)
        .any(|track| {
            track.clips.iter().filter(|clip| !clip.is_still()).any(|clip| {
            clip.cursor.click_sound.is_some()
                || matches!(&clip.source, ClipSource::Group(group) if configured(&group.timeline))
        })
        })
}

pub(crate) fn validate(project: &Project) -> Result<(), Error> {
    // This opt-in inventory must not change existing no-click admission or its
    // measurement error priority. Composition's own limits remain independent.
    if !configured(&project.timeline) {
        return Ok(());
    }
    inventory(
        project,
        &project.timeline,
        0,
        &mut 0,
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
    )?;
    let mut segments = Vec::new();
    collect(
        project,
        &project.timeline,
        &[],
        &[],
        (Time(i64::MIN), Time(i64::MAX)),
        &mut segments,
        &RenderControl::never(),
    )
}

fn collect(
    project: &Project,
    timeline: &Timeline,
    parents: &[Clock],
    route: &[TrackId],
    outer: (Time, Time),
    out: &mut Vec<Segment>,
    control: &RenderControl<'_>,
) -> Result<(), Error> {
    if parents.len() > MAX_DEPTH {
        return Err(unsupported("click feedback nesting limit"));
    }
    for track in timeline.tracks.iter().filter(|track| !track.muted) {
        let mut route = route.to_vec();
        route.push(track.id);
        for clip in track.clips.iter().filter(|clip| !clip.is_still()) {
            if control.poll() {
                return Err(Error::Interrupted);
            }
            let end = time(i128::from(clip.start.ticks()) + i128::from(clip.duration.ticks()))?;
            let span = (
                root_time(clip.start, parents)?.max(outer.0),
                root_time(end, parents)?.min(outer.1),
            );
            if span.0 >= span.1 {
                continue;
            }
            let mut clocks = parents.to_vec();
            clocks.push(Clock {
                start: clip.start,
                duration: clip.duration,
                source_in: clip.source_in,
                speed: clip.speed,
                audio: clip.audio.clone(),
                volume: track.volume,
            });
            speed_product(&clocks)?;
            match &clip.source {
                ClipSource::Group(group) => collect(
                    project,
                    &group.timeline,
                    &clocks,
                    &route,
                    span,
                    out,
                    control,
                )?,
                ClipSource::Media {
                    video_stream: Some(stream),
                    ..
                } => {
                    if let Some((_, path)) = binding(project, clip)? {
                        let segment = Segment {
                            path: path.to_owned(),
                            stream: *stream,
                            route: route.clone(),
                            clocks,
                            span,
                            volume: clip
                                .cursor
                                .click_sound
                                .expect("admitted click configuration")
                                .volume,
                            next: None,
                        };
                        segment_time(&segment, span.0)?;
                        segment_time(&segment, span.1)?;
                        if out.len() >= MAX_SEGMENTS {
                            return Err(unsupported("click feedback segment limit"));
                        }
                        out.push(segment);
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn read_log(
    path: &Path,
    bytes: &mut usize,
    events: &mut usize,
    control: &RenderControl<'_>,
) -> Result<(Vec<Click>, SourceFile), Error> {
    let before = SourceFile::capture(path).map_err(|error| Error::Source(error.to_string()))?;
    let mut file = std::fs::File::open(path).map_err(|error| Error::Source(error.to_string()))?;
    let mut data = Vec::new();
    let mut chunk = [0; 8192];
    loop {
        if control.poll() {
            return Err(Error::Interrupted);
        }
        let room = (MAX_BYTES - *bytes).saturating_add(1).min(chunk.len());
        let count = file
            .read(&mut chunk[..room])
            .map_err(|error| Error::Source(error.to_string()))?;
        if count == 0 {
            break;
        }
        *bytes = bytes
            .checked_add(count)
            .ok_or_else(|| unsupported("click feedback byte limit"))?;
        if *bytes > MAX_BYTES {
            return Err(unsupported("click feedback byte limit"));
        }
        data.try_reserve(count)
            .map_err(|_| Error::Source("click log allocation failed".into()))?;
        data.extend_from_slice(&chunk[..count]);
    }
    let text =
        std::str::from_utf8(&data).map_err(|_| Error::Source("cursor log is not UTF-8".into()))?;
    let mut clicks = Vec::new();
    for line in text.split_terminator('\n') {
        if control.poll() {
            return Err(Error::Interrupted);
        }
        if let Some(click) =
            ct_model::cursor::parse_checked_click_record(line).map_err(Error::Source)?
        {
            *events += 1;
            if *events > MAX_EVENTS {
                return Err(unsupported("click feedback retained-event limit"));
            }
            clicks.push(click);
        }
    }
    if !before.current() {
        return Err(Error::Source(
            "cursor log changed during preparation".into(),
        ));
    }
    clicks.sort_by_key(|click| click.t);
    Ok((clicks, before))
}

impl ClickAudio {
    pub(crate) fn prepare_checked(
        &mut self,
        project: &Project,
        control: &RenderControl<'_>,
    ) -> Result<Vec<SourceFile>, Error> {
        // This cache belongs to one immutable CheckedMixer job only. Even if the
        // same path has appeared in a tolerant mixer, none of its data is reused.
        self.prepared = false;
        self.logs.clear();
        self.segments.clear();
        self.events.clear();
        if control.poll() {
            return Err(Error::Interrupted);
        }
        if !configured(&project.timeline) {
            self.prepared = true;
            return Ok(Vec::new());
        }
        collect(
            project,
            &project.timeline,
            &[],
            &[],
            (Time(i64::MIN), Time(i64::MAX)),
            &mut self.segments,
            control,
        )?;
        // Also observe configured logs outside a parent's selected window. They
        // are conservative inputs of the approved composition, not discovered files.
        fn paths(
            project: &Project,
            timeline: &Timeline,
            out: &mut BTreeSet<PathBuf>,
        ) -> Result<(), Error> {
            for track in timeline.tracks.iter().filter(|track| !track.muted) {
                for clip in track.clips.iter().filter(|clip| !clip.is_still()) {
                    if let Some((_, path)) = binding(project, clip)? {
                        out.insert(path.to_owned());
                    }
                    if let ClipSource::Group(group) = &clip.source {
                        paths(project, &group.timeline, out)?;
                    }
                }
            }
            Ok(())
        }
        let mut logs = BTreeSet::new();
        paths(project, &project.timeline, &mut logs)?;
        let (mut bytes, mut events) = (0, 0);
        let mut sources = Vec::new();
        for path in logs {
            let (clicks, source) = read_log(&path, &mut bytes, &mut events, control)?;
            self.logs.insert(path, Arc::new(clicks));
            sources.push(source);
        }
        let mut starts = HashMap::<_, Vec<usize>>::new();
        for (index, segment) in self.segments.iter().enumerate() {
            starts
                .entry((
                    segment.path.clone(),
                    segment.stream,
                    segment.span.0,
                    segment_time(segment, segment.span.0)?,
                ))
                .or_default()
                .push(index);
        }
        for index in 0..self.segments.len() {
            if control.poll() {
                return Err(Error::Interrupted);
            }
            let segment = &self.segments[index];
            let key = (
                segment.path.clone(),
                segment.stream,
                segment.span.1,
                segment_time(segment, segment.span.1)?,
            );
            let next = starts.get(&key).and_then(|candidates| {
                let same: Vec<_> = candidates
                    .iter()
                    .copied()
                    .filter(|candidate| self.segments[*candidate].route == segment.route)
                    .collect();
                if same.len() == 1 {
                    same.first().copied()
                } else if candidates.len() == 1 {
                    candidates.first().copied()
                } else {
                    None
                }
            });
            self.segments[index].next = next;
        }
        for (index, segment) in self.segments.iter().enumerate() {
            let clicks = self
                .logs
                .get(&segment.path)
                .expect("all explicit logs prepared");
            let from = segment_time(segment, segment.span.0)?;
            let to = segment_time(segment, segment.span.1)?;
            let first = clicks.partition_point(|click| click.t < from);
            for click in clicks[first..].iter().take_while(|click| click.t < to) {
                if control.poll() {
                    return Err(Error::Interrupted);
                }
                let at = root_time(click.t, &segment.clocks)?;
                if segment.span.0 <= at && at < segment.span.1 {
                    if self.events.len() >= MAX_OCCURRENCES {
                        return Err(unsupported("click feedback output-occurrence limit"));
                    }
                    sample_at(at, 48_000)?
                        .checked_add(LENGTH.to_samples(48_000))
                        .ok_or_else(|| unsupported("click onset exceeds sample clock"))?;
                    self.events.push(Event {
                        at,
                        button: click.button,
                        segment: index,
                    });
                }
            }
        }
        self.events.sort_by_key(|event| event.at);
        self.prepared = true;
        Ok(sources)
    }

    pub(crate) fn mix_checked(
        &self,
        start: i64,
        rate: u32,
        out: &mut [f32],
        control: &RenderControl<'_>,
    ) -> Result<(), Error> {
        if rate != 48_000 || !out.len().is_multiple_of(2) {
            return Err(unsupported(
                "checked click synthesis requires stereo 48 kHz",
            ));
        }
        if !self.prepared {
            return Err(unsupported("click feedback was not prepared"));
        }
        let end = start
            .checked_add(i64::try_from(out.len() / 2).map_err(|_| Error::PositionOverflow)?)
            .ok_or(Error::PositionOverflow)?;
        let length = LENGTH.to_samples(rate);
        let first = self.events.partition_point(|event| {
            // Every event was sample-clock preflighted at the fixed checked rate.
            crate::mixer::nearest_sample(event.at, rate) + length <= start
        });
        for event in &self.events[first..] {
            if control.poll() {
                return Err(Error::Interrupted);
            }
            let onset = sample_at(event.at, rate)?;
            if onset >= end {
                break;
            }
            let mut segment = event.segment;
            let through = onset
                .checked_add(length)
                .ok_or(Error::PositionOverflow)?
                .min(end);
            for n in onset.max(start)..through {
                if control.poll() {
                    return Err(Error::Interrupted);
                }
                let time = time(i128::from(n) * i128::from(TICKS_PER_SECOND) / i128::from(rate))?;
                while time >= self.segments[segment].span.1 {
                    let Some(next) = self.segments[segment].next else {
                        break;
                    };
                    segment = next;
                }
                let part = &self.segments[segment];
                if time >= part.span.1 {
                    break;
                }
                let age = (n - onset) as f64 / rate as f64;
                let mut gain = gain(part, time)?;
                if part.next.is_none() {
                    gain *= ((part.span.1 - time).as_seconds() / 0.001).clamp(0.0, 1.0) as f32;
                }
                let value = waveform(age, event.button) * gain;
                checked_sample(value)?;
                let offset = (n - start) as usize * 2;
                for sample in &mut out[offset..offset + 2] {
                    let mixed = *sample + value;
                    checked_sample(mixed)?;
                    *sample = mixed;
                }
            }
        }
        Ok(())
    }
}

fn sample_at(t: Time, rate: u32) -> Result<i64, Error> {
    // Match nearest_sample exactly, including its half-sample tick rounding.
    let half = (i128::from(TICKS_PER_SECOND) + i128::from(rate)) / (2 * i128::from(rate));
    let shifted = time(i128::from(t.ticks()) + half)?;
    i64::try_from(
        (i128::from(shifted.ticks()) * i128::from(rate)).div_euclid(i128::from(TICKS_PER_SECOND)),
    )
    .map_err(|_| Error::PositionOverflow)
}

fn checked_sample(sample: f32) -> Result<(), Error> {
    if !sample.is_finite() {
        Err(Error::NonFinite("generated click feedback"))
    } else if sample.abs() > MAX_SAMPLE {
        Err(Error::NumericRange("generated click feedback"))
    } else {
        Ok(())
    }
}

fn gain(segment: &Segment, mut t: Time) -> Result<f32, Error> {
    let mut gain = segment.volume;
    for clock in &segment.clocks {
        let local = time(i128::from(t.ticks()) - i128::from(clock.start.ticks()))?
            .clamp(Time::ZERO, clock.duration);
        gain *= clock.volume.max(0.0) * dsp::clip_gain(&clock.audio, clock.duration, local);
        if !gain.is_finite() {
            return Err(Error::NonFinite("generated click gain"));
        }
        t = source_time(clock, t)?;
    }
    Ok(gain)
}

#[cfg(test)]
mod tests;
