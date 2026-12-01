use ct_media::VideoFrame;
use ct_model::Time;

pub const WIDTH: u32 = 640;
pub const HEIGHT: u32 = 360;
pub const FRAMES: u32 = 60;

pub fn time(index: u32) -> Time {
    Time::from_rational(index.into(), 1_001, 30_000)
}

pub fn is_later_seek_keyframe(pts: Time) -> bool {
    // The first picture can have a positive rounded origin. Require a distinct
    // presentation slot before the seek target, allowing Matroska rounding.
    pts >= time(1) - Time::from_millis(1) && pts <= time(36) + Time::from_millis(1)
}

#[test]
fn seek_keyframe_oracle_distinguishes_rounded_origin_from_a_later_gop() {
    assert!(!is_later_seek_keyframe(Time::ZERO));
    assert!(is_later_seek_keyframe(time(30)));
    assert!(is_later_seek_keyframe(time(1) - Time::from_millis(1)));
    assert!(is_later_seek_keyframe(time(36) + Time::from_millis(1)));
    assert!(!is_later_seek_keyframe(time(37) - Time::from_millis(1)));
    assert!(!is_later_seek_keyframe(time(38)));
    assert!(
        !is_later_seek_keyframe(Time::from_millis(1)),
        "the allowed positive origin rounding is still the first picture"
    );
}

/// Check the complete presentation-time multiset before decoder normalization or
/// best-effort timestamp repair. B-picture packet storage need not be PTS-ordered.
pub fn check_raw_timestamps(timestamps: &[Time]) -> Result<(), String> {
    if timestamps.len() != FRAMES as usize {
        return Err(format!(
            "encoded {} packets, expected {FRAMES}",
            timestamps.len()
        ));
    }
    let mut sorted = timestamps.to_vec();
    sorted.sort_unstable();
    for (index, actual) in sorted.into_iter().enumerate() {
        let expected = time(index as u32);
        if actual.ticks().abs_diff(expected.ticks()) > Time::from_millis(1).ticks() as u64 {
            return Err(format!(
                "raw packet PTS {:.6} s at sorted frame {index}, expected {:.6} s",
                actual.as_seconds(),
                expected.as_seconds()
            ));
        }
    }
    Ok(())
}

/// Six separated luminance tiles identify every picture. Large chroma regions
/// establish orientation without relying on lossy 4:2:0 edge pixels or fonts.
pub fn picture(index: u32) -> VideoFrame {
    let mut frame = VideoFrame {
        pts: time(index),
        width: WIDTH,
        height: HEIGHT,
        rgba: [16, 16, 16, 255].repeat((WIDTH * HEIGHT) as usize),
    };
    for bit in 0..6 {
        let gray = if index & (1 << bit) == 0 { 32 } else { 220 };
        rectangle(
            &mut frame,
            [64 + bit * 80, 64, 64, 64],
            [gray, gray, gray, 255],
        );
    }
    rectangle(&mut frame, [64, 224, 224, 112], [230, 20, 20, 255]);
    rectangle(&mut frame, [352, 224, 224, 112], [20, 20, 230, 255]);
    frame
}

fn rectangle(frame: &mut VideoFrame, [x, y, width, height]: [u32; 4], color: [u8; 4]) {
    for row in y..y + height {
        for column in x..x + width {
            let offset = ((row * frame.width + column) * 4) as usize;
            frame.rgba[offset..offset + 4].copy_from_slice(&color);
        }
    }
}

fn patch(frame: &VideoFrame, x: u32, y: u32) -> Result<[u32; 3], String> {
    let mut totals = [0; 3];
    for row in y..y + 8 {
        for column in x..x + 8 {
            let pixel = frame.pixel(column, row);
            if pixel[3] != 255 {
                return Err("opaque H264 picture has non-opaque pixels".into());
            }
            for channel in 0..3 {
                totals[channel] += u32::from(pixel[channel]);
            }
        }
    }
    Ok(totals.map(|value| value / 64))
}

pub fn check_picture(frame: &VideoFrame, expected: u32) -> Result<(), String> {
    if frame.width != WIDTH
        || frame.height != HEIGHT
        || frame.rgba.len() != (WIDTH * HEIGHT * 4) as usize
    {
        return Err("decoded geometry differs".into());
    }
    if (frame.pts - time(expected)).abs() > Time::from_millis(1) {
        return Err(format!("PTS differs for frame {expected}: {:?}", frame.pts));
    }
    let mut decoded_index = 0;
    for bit in 0..6 {
        let value = patch(frame, 92 + bit * 80, 92)?;
        if value.iter().all(|channel| *channel >= 180) {
            decoded_index |= 1 << bit;
        } else if !value.iter().all(|channel| *channel <= 72) {
            return Err(format!("ambiguous index tile {bit}: {value:?}"));
        }
    }
    if decoded_index != expected {
        return Err(format!(
            "picture index {decoded_index}, expected {expected}"
        ));
    }
    let red = patch(frame, 172, 276)?;
    let blue = patch(frame, 460, 276)?;
    if red[0] < 180 || red[1] > 70 || red[2] > 70 || blue[2] < 180 || blue[0] > 70 || blue[1] > 70 {
        return Err(format!(
            "picture orientation/colors differ: {red:?}, {blue:?}"
        ));
    }
    Ok(())
}

#[derive(Default)]
pub struct Sequence {
    next: u32,
    previous_pts: Option<Time>,
}

impl Sequence {
    pub fn push(&mut self, frame: &VideoFrame) -> Result<(), String> {
        if self.next >= FRAMES {
            return Err("too many decoded pictures".into());
        }
        if self
            .previous_pts
            .is_some_and(|previous| frame.pts <= previous)
        {
            return Err("decoded PTS did not increase".into());
        }
        check_picture(frame, self.next)?;
        self.previous_pts = Some(frame.pts);
        self.next += 1;
        Ok(())
    }

    pub fn finish(&self) -> Result<(), String> {
        if self.next != FRAMES {
            return Err(format!("decoded {} pictures, expected {FRAMES}", self.next));
        }
        Ok(())
    }
}

#[test]
fn generated_picture_sequence_passes_the_oracle() {
    let mut sequence = Sequence::default();
    for index in 0..FRAMES {
        sequence.push(&picture(index)).unwrap();
    }
    sequence.finish().unwrap();
}

#[test]
fn oracle_rejects_swapped_and_repeated_picture_indices() {
    let mut swapped = picture(1);
    swapped.pts = time(0);
    assert!(
        Sequence::default()
            .push(&swapped)
            .unwrap_err()
            .contains("picture index")
    );
    let mut sequence = Sequence::default();
    sequence.push(&picture(0)).unwrap();
    let mut repeated = picture(0);
    repeated.pts = time(1);
    assert!(
        sequence
            .push(&repeated)
            .unwrap_err()
            .contains("picture index")
    );
}

#[test]
fn oracle_rejects_wrong_or_repeated_timestamps() {
    let mut late = picture(0);
    late.pts = time(1);
    assert!(
        Sequence::default()
            .push(&late)
            .unwrap_err()
            .contains("PTS differs")
    );
    let mut sequence = Sequence::default();
    sequence.push(&picture(0)).unwrap();
    let mut repeated = picture(1);
    repeated.pts = time(0);
    assert!(
        sequence
            .push(&repeated)
            .unwrap_err()
            .contains("PTS did not increase")
    );
}

#[test]
fn oracle_rejects_wrong_orientation_and_truncation() {
    let mut swapped = picture(0);
    rectangle(&mut swapped, [64, 224, 224, 112], [20, 20, 230, 255]);
    rectangle(&mut swapped, [352, 224, 224, 112], [230, 20, 20, 255]);
    assert!(
        Sequence::default()
            .push(&swapped)
            .unwrap_err()
            .contains("orientation")
    );
    let mut short = Sequence::default();
    short.push(&picture(0)).unwrap();
    assert!(short.finish().unwrap_err().contains("expected 60"));
}

#[test]
fn raw_packet_oracle_accepts_rational_timestamps_in_encoding_order() {
    // Packet storage can follow decode order with B pictures; only presentation
    // timestamps identify the sequence's unique output instants.
    let mut timestamps: Vec<_> = (0..FRAMES).map(time).collect();
    timestamps.swap(17, 18);
    check_raw_timestamps(&timestamps).unwrap();
    // Independently rounded millisecond timestamps remain valid at both edges
    // of the stated container tolerance.
    timestamps[4] += Time::from_millis(1);
    timestamps[5] -= Time::from_millis(1);
    check_raw_timestamps(&timestamps).unwrap();
}

#[test]
fn raw_packet_oracle_rejects_a_later_duplicate_with_healthy_origin_and_count() {
    let mut timestamps: Vec<_> = (0..FRAMES).map(time).collect();
    timestamps[30] = timestamps[29];
    assert!(
        check_raw_timestamps(&timestamps).is_err(),
        "a duplicate presentation timestamp must not pass because packet count and origin are healthy"
    );
}

#[test]
fn raw_packet_oracle_rejects_a_later_shift_with_healthy_origin_and_count() {
    let mut timestamps: Vec<_> = (0..FRAMES).map(time).collect();
    timestamps[30] += Time::from_millis(5);
    assert!(
        check_raw_timestamps(&timestamps).is_err(),
        "a later malformed presentation timestamp must not be hidden by decoder timestamp repair"
    );
}
