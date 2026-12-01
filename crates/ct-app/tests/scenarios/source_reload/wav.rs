use std::path::Path;

pub fn write(path: &Path, left: f32) {
    const RATE: u32 = 48_000;
    let data_len = RATE * 8;
    let mut bytes = Vec::with_capacity(44 + data_len as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&3_u16.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 8).to_le_bytes());
    bytes.extend_from_slice(&8_u16.to_le_bytes());
    bytes.extend_from_slice(&32_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for index in 0..RATE {
        let sample = if index % 48 < 24 { left } else { -left };
        bytes.extend_from_slice(&sample.to_le_bytes());
        bytes.extend_from_slice(&(sample * 0.5).to_le_bytes());
    }
    std::fs::write(path, bytes).unwrap();
}

pub fn assert_negative(path: &Path) {
    let mut decoder = ct_media::AudioDecoder::open(path, None, 48_000, 2).unwrap();
    let frame = decoder.next_chunk().unwrap().unwrap();
    assert_eq!(&frame.samples[..2], &[-0.03125, -0.015625]);
}

pub fn replace_preserving_stamp(path: &Path, left: f32) {
    let metadata = path.metadata().unwrap();
    let original = (metadata.len(), metadata.modified().unwrap());
    write(path, left);
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_times(std::fs::FileTimes::new().set_modified(original.1))
        .unwrap();
    let current = path.metadata().unwrap();
    assert_eq!(
        (current.len(), current.modified().unwrap()),
        original,
        "source bytes change while the exact cache stamp remains unchanged"
    );
}
