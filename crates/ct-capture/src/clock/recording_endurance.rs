//! Generated sources only: ten minutes of recorded time, processed without sleeps.
//! A child test module of clock.rs avoids exposing a public clock test API.

use super::{RecordingClock, State};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::session::VideoSample;
use ct_media::{AudioDecoder, VideoDecoder};
use ct_model::Time;

#[path = "recording_endurance/fixtures.rs"]
mod fixtures;
#[path = "recording_endurance/raw_packets.rs"]
mod raw_packets;
use fixtures::*;

struct Artifact {
    path: PathBuf,
    cleaned: bool,
}
impl Artifact {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("ct-endurance-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        Self {
            path: root.join("Generated 10 minutes 世界.mkv"),
            cleaned: false,
        }
    }

    fn cleanup(mut self) {
        // On the successful path, a leaked decoder/file handle must fail the test.
        let root = self.path.parent().unwrap();
        std::fs::remove_file(&self.path).expect("close and remove the generated recording");
        std::fs::remove_dir(root).expect("remove this test's empty private directory");
        assert!(!self.path.try_exists().unwrap());
        assert!(!root.try_exists().unwrap());
        self.cleaned = true;
    }
}
impl Drop for Artifact {
    fn drop(&mut self) {
        if !self.cleaned {
            // Panic fallback only. Both paths are private; never remove recursively.
            let _ = std::fs::remove_file(&self.path);
            let _ = std::fs::remove_dir(self.path.parent().unwrap());
        }
    }
}

#[test]
#[ignore = "generated 10-minute media endurance; run this exact test in release"]
fn ten_virtual_minutes_preserve_stream_clocks_gaps_and_bounded_source_buffers() {
    let artifact = Artifact::new();
    let origin = Instant::now();
    let clock = RecordingClock {
        state: Arc::new(Mutex::new(State {
            start: origin,
            pauses: PAUSES
                .iter()
                .map(|&(a, b)| origin + Duration::from_secs(a)..origin + Duration::from_secs(b))
                .collect(),
            paused_at: None,
            stopped_at: Some(origin + Duration::from_secs(WALL_SECONDS)),
        })),
    };
    assert_eq!(clock.stop(), Time::from_seconds(REC_SECONDS as f64));
    assert_eq!(clock.at(origin + Duration::from_secs(WALL_SECONDS)), None);
    clock.resume();
    clock.pause();
    assert_eq!(clock.stop(), Time::from_seconds(REC_SECONDS as f64));
    for (start, end) in PAUSES {
        assert_eq!(clock.at(origin + Duration::from_secs(start)), None);
        assert_eq!(
            clock.at(origin + Duration::from_secs(end) - Duration::from_nanos(1)),
            None
        );
        assert!(clock.at(origin + Duration::from_secs(end)).is_some());
    }

    let mut mux = writer(&artifact.path);
    let mut video = [slots(0).peekable(), slots(1).peekable()];
    let mut audio = [AudioFeed::new(0), AudioFeed::new(1)];
    let mut retained: [Option<Weak<Vec<u8>>>; 2] = [None, None];
    let mut sent_video = [0_u64; 2];
    let mut final_id = [0_u64; 2];
    let mut checkpoint_at = 60 * NS;
    let mut checkpoint_count = 0;
    let mut previous_bytes = 0;
    let mut previous_packets = [0; 4];

    // Four source heads, no accumulated event list. Arrival order differs from
    // source time, but each source retains its own ordered capture timestamps.
    loop {
        let next = [
            video[0].peek().map_or(u64::MAX, |&n| delivery_ns(0, n)),
            video[1].peek().map_or(u64::MAX, |&n| delivery_ns(1, n)),
            audio[0].delivery_ns(),
            audio[1].delivery_ns(),
        ];
        let (source, &arrival) = next.iter().enumerate().min_by_key(|(_, at)| *at).unwrap();
        if arrival == u64::MAX {
            break;
        }
        if source < 2 {
            let n = video[source].next().unwrap();
            let rec_ns = sample_ns(source, n);
            let wall_ns = wall_for_recording_ns(rec_ns);
            let at = clock.at(origin + Duration::from_nanos(wall_ns)).unwrap();
            let independent = Time::from_rational(rec_ns as i64, 1, NS as i64);
            assert!(
                (at - independent).abs().ticks() <= 1,
                "clock at {rec_ns} ns"
            );
            let [width, height] = SIZE[source];
            let pixels = Arc::new(picture(n, rec_ns, width, height));
            let weak = Arc::downgrade(&pixels);
            assert!(
                mux.video(
                    source,
                    VideoSample {
                        at,
                        pixels,
                        width,
                        height
                    }
                )
                .unwrap()
            );
            if let Some(old) = retained[source].replace(weak) {
                assert_eq!(
                    old.strong_count(),
                    0,
                    "previous source picture must be released"
                );
            }
            assert_eq!(retained[source].as_ref().unwrap().strong_count(), 1);
            sent_video[source] += 1;
            final_id[source] = n;
        } else {
            let i = source - 2;
            audio[i].deliver(&mut mux, &clock, origin);
        }
        while arrival >= checkpoint_at && checkpoint_at <= WALL_SECONDS * NS {
            let progress = mux.checkpoint().unwrap();
            assert_eq!(progress.streams.len(), 4);
            assert!(progress.media_bytes > previous_bytes);
            assert!(
                progress.media_bytes < 512 * 1024 * 1024,
                "generated file exceeded its explicit bound"
            );
            for (i, stream) in progress.streams.iter().enumerate() {
                assert_eq!(stream.index, i);
                assert!(stream.packets >= previous_packets[i]);
                assert!(
                    stream.end.is_some(),
                    "every generated source has flushed packets"
                );
                previous_packets[i] = stream.packets;
            }
            previous_bytes = progress.media_bytes;
            checkpoint_count += 1;
            checkpoint_at += 60 * NS;
        }
    }
    assert_eq!(checkpoint_count, 10);
    assert_eq!(mux.frames(), sent_video[0]);
    assert_eq!(
        sent_video,
        [slots(0).count() as u64, slots(1).count() as u64]
    );
    for (role, feed) in audio.iter().enumerate() {
        assert_eq!(
            feed.crossed_pauses, 0b11_1111,
            "role {role} must cross all six pause/resume edges"
        );
        assert!(
            feed.crossed_stop,
            "role {role} must cross the exclusive stop"
        );
    }
    mux.finish(clock.stop()).unwrap();
    assert!(
        retained
            .iter()
            .all(|w| w.as_ref().unwrap().strong_count() == 0)
    );

    let info = ct_media::probe(&artifact.path).unwrap();
    assert_eq!((info.video.len(), info.audio.len()), (2, 2));
    raw_packets::verify(&artifact.path);
    for (i, &last_id) in final_id.iter().enumerate() {
        verify_video(&artifact.path, info.video[i].index, i, last_id);
        verify_audio(&artifact.path, info.audio[i].index, i);
    }
    assert!(std::fs::metadata(&artifact.path).unwrap().len() < 512 * 1024 * 1024);
    artifact.cleanup();
}

fn verify_video(path: &std::path::Path, stream: usize, role: usize, last_id: u64) {
    let mut decoder = VideoDecoder::open(path, Some(stream)).unwrap();
    let last_slot = slots_count(role) - 1;
    let expected = slots(role)
        .map(|n| (n, n))
        .chain((last_id < last_slot).then_some((last_slot, last_id)));
    for (slot, payload_id) in expected {
        let image = decoder
            .next_frame()
            .unwrap()
            .expect("expected video packet");
        assert_eq!([image.width, image.height], SIZE[role]);
        let pts = Time::from_rational(slot as i64, 1001, VIDEO_NUM[role] as i64);
        // The recording Matroska muxer uses a millisecond timestamp time base.
        assert!(
            (image.pts - pts).abs() <= Time::from_millis(1),
            "role {role} slot {slot}: {:?}",
            image.pts
        );
        let mut decoded_id = 0;
        for bit in 0..16 {
            let luma = image.pixel(bit * 2 + 1, image.height - 2)[0];
            assert!(
                !(32..=223).contains(&luma),
                "binary sentinel became ambiguous"
            );
            decoded_id |= u64::from(luma > 128) << bit;
        }
        assert_eq!(decoded_id, payload_id, "role {role}, slot {slot}");
        assert_eq!(
            image.pixel(1, 1)[0] > 128,
            sample_ns(role, payload_id) % (60 * NS) < NS / 10,
            "minute flash at role {role}, slot {slot}"
        );
    }
    assert!(
        decoder.next_frame().unwrap().is_none(),
        "unexpected extra picture"
    );
}

fn verify_audio(path: &std::path::Path, stream: usize, role: usize) {
    let rate = AUDIO_RATE[role];
    let mut decoder = AudioDecoder::open(path, Some(stream), rate, 2).unwrap();
    let mut position = 0_u64;
    let mut max_chunk = 0;
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        assert!(chunk.samples.len().is_multiple_of(2));
        let expected_pts = Time::from_samples(position as i64, rate);
        // Raw packet verification separately checks the unnormalized container
        // origin. This decoder checks relative cadence at Matroska's 1 ms precision.
        assert!(
            (chunk.pts - expected_pts).abs() <= Time::from_millis(1),
            "role {role}, chunk beginning at sample {position}: {:?} != {expected_pts:?}",
            chunk.pts
        );
        max_chunk = max_chunk.max(chunk.samples.len() / 2);
        assert!(max_chunk <= 1024, "PCM writer packets must remain bounded");
        for stereo in chunk.samples.as_chunks::<2>().0 {
            let expected = expected_audio(role, position);
            assert_eq!(stereo, &expected, "role {role}, sample {position}");
            position += 1;
        }
    }
    assert!(max_chunk > 0);
    assert_eq!(
        position,
        REC_SECONDS * u64::from(rate),
        "exclusive stop owns exact sample count"
    );
}
