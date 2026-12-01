//! Test-source guards independent of Cinetake's decoder and time conversion.

use super::*;

fn packets(bytes: &[u8]) -> Vec<&[u8]> {
    let mut result = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let b = &bytes[at..];
        assert!(b.len() >= 7 && b[0] == 255 && b[1] & 0xf0 == 0xf0);
        let size =
            (usize::from(b[3] & 3) << 11) | (usize::from(b[4]) << 3) | usize::from(b[5] >> 5);
        assert!(size >= 7 && size <= b.len());
        assert_eq!(((b[2] & 1) << 2) | (b[3] >> 6), 2);
        assert_eq!(b[6] & 3, 0, "one 1024-sample block per packet");
        result.push(&b[..size]);
        at += size;
    }
    result
}

pub(super) fn adts(bytes: &[u8], rate: u32, frames: usize) {
    let packets = packets(bytes);
    assert_eq!(packets.len(), frames);
    for packet in packets {
        assert_eq!((packet[2] >> 2) & 15, if rate == RATE { 3 } else { 4 });
    }
}

pub(super) fn muxed(path: &Path, bytes: &[u8], second_rate: u32, prefix: usize) {
    crate::init();
    let expected = packets(bytes);
    let mut input = ffmpeg::format::input(path).unwrap();
    assert_eq!(input.nb_streams(), 1);
    let stream = input.stream(0).unwrap();
    assert_eq!(stream.time_base(), ffmpeg::Rational(1, RATE as i32));
    assert_eq!(stream.start_time(), 0);
    let mut decoder = ffmpeg::codec::context::Context::from_parameters(stream.parameters())
        .unwrap()
        .decoder()
        .audio()
        .unwrap();
    assert_eq!(decoder.rate(), RATE);
    let mut ticks = 0_i64;
    let mut decoded_count = 0;
    for (index, expected) in expected.iter().enumerate() {
        let rate = if index < prefix { RATE } else { second_rate };
        let pts = (ticks * i64::from(RATE) + 28_224_000 / 2) / 28_224_000;
        let mut packet = ffmpeg::Packet::empty();
        packet.read(&mut input).unwrap();
        assert_eq!(
            packet.data().unwrap(),
            *expected,
            "mux retains in-band rate headers"
        );
        assert_eq!(
            packet.pts(),
            Some(pts),
            "absolute sample-derived PTS, packet {index}"
        );
        assert_eq!(packet.dts(), Some(pts));
        decoder.send_packet(&packet).unwrap();
        let mut frame = frame::Audio::empty();
        decoder.receive_frame(&mut frame).unwrap();
        assert_eq!(
            (frame.rate(), frame.samples(), frame.channels()),
            (rate, 1024, 2)
        );
        assert_eq!(frame.pts(), Some(pts));
        decoded_count += 1;
        ticks += 1024 * 28_224_000 / i64::from(rate);
    }
    assert_eq!(decoded_count, prefix + 101);
    let mut packet = ffmpeg::Packet::empty();
    assert!(matches!(packet.read(&mut input), Err(ffmpeg::Error::Eof)));
    decoder.send_eof().unwrap();
    assert!(matches!(
        decoder.receive_frame(&mut frame::Audio::empty()),
        Err(ffmpeg::Error::Eof)
    ));
}
