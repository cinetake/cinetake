//! Independent packet-loss fixture and decoded-audio observations for the oracle.

use std::path::Path;

use ct_media::ffmpeg::{self, codec, encoder, format};
use ct_model::{Time, media::stream_title};

/// Copy every stream and packet without rebasing, except microphone packets whose
/// original PTS lies in the middle second. The source file remains untouched.
pub fn remove_middle_microphone_packets(source: &Path, destination: &Path) -> usize {
    assert_ne!(source, destination);
    assert!(
        !destination.exists(),
        "the destination is privately owned and new"
    );
    ct_media::init();
    let mut input = format::input(source).unwrap();
    let microphone = input
        .streams()
        .find(|stream| stream.metadata().get("title") == Some(stream_title::MICROPHONE))
        .expect("fixture has a named microphone")
        .index();
    let mut output = format::output_as(destination, "matroska").unwrap();
    for stream in input.streams() {
        let mut target = output.add_stream(encoder::find(codec::Id::None)).unwrap();
        assert_eq!(target.index(), stream.index());
        target.set_parameters(stream.parameters());
        target.set_metadata(stream.metadata().to_owned());
        target.set_time_base(stream.time_base());
        target.set_rate(stream.rate());
        target.set_avg_frame_rate(stream.avg_frame_rate());
        // SAFETY: these parameters belong to the newly allocated output stream;
        // the destination muxer chooses its own codec tag.
        unsafe {
            (*target.parameters().as_mut_ptr()).codec_tag = 0;
        }
    }
    output.set_metadata(input.metadata().to_owned());
    output.write_header().unwrap();
    let mut removed = 0;
    let mut packets = 0;
    loop {
        let mut packet = ffmpeg::Packet::empty();
        match packet.read(&mut input) {
            Ok(()) => {}
            Err(ffmpeg::Error::Eof) => break,
            Err(error) => panic!("read generated packet: {error}"),
        }
        packets += 1;
        assert!(packets < 1_000, "bounded two-second generated fixture");
        let index = packet.stream();
        let base = input.stream(index).unwrap().time_base();
        let pts = packet.pts().expect("generated packets have timestamps");
        let time = Time::from_rational(pts, base.numerator().into(), base.denominator().into());
        if index == microphone && (Time::from_millis(500)..Time::from_millis(1_500)).contains(&time)
        {
            removed += 1;
            continue;
        }
        packet.rescale_ts(base, output.stream(index).unwrap().time_base());
        packet.set_position(-1);
        packet.write_interleaved(&mut output).unwrap();
    }
    output.write_trailer().unwrap();
    assert!(
        removed > 0,
        "the negative fixture actually discarded packets"
    );
    removed
}

#[derive(Debug)]
pub struct DecodedAudio {
    pub frames: usize,
    pub first: Time,
    pub end: Time,
    pub maximum_gap: Time,
    pub peak: f32,
}

pub fn decode_audio(path: &Path, title: &str) -> DecodedAudio {
    let info = ct_media::probe(path).unwrap();
    let stream = info
        .audio
        .iter()
        .find(|stream| stream.title.as_deref() == Some(title))
        .expect("fixture has the requested audio role");
    let mut decoder = ct_media::AudioDecoder::open(path, Some(stream.index), 48_000, 2).unwrap();
    let mut report = DecodedAudio {
        frames: 0,
        first: Time::ZERO,
        end: Time::ZERO,
        maximum_gap: Time::ZERO,
        peak: 0.0,
    };
    let mut chunks = 0;
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        chunks += 1;
        assert!(chunks <= 256, "bounded two-second audio decode");
        let frames = chunk.frames(2);
        assert!(frames > 0);
        if report.frames == 0 {
            report.first = chunk.pts;
        } else {
            report.maximum_gap = report.maximum_gap.max(chunk.pts - report.end);
        }
        report.frames += frames;
        assert!(report.frames <= 100_000, "bounded audio sample count");
        report.end = chunk.pts + Time::from_samples(frames as i64, 48_000);
        for sample in chunk.samples {
            assert!(sample.is_finite());
            report.peak = report.peak.max(sample.abs());
        }
    }
    assert!(report.frames > 0, "real audio samples were decoded");
    report
}
