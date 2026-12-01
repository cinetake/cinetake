use ct_media::{
    Chapter, MediaWriter, RateControl, SubtitleCodec, SubtitleCue, SubtitleTrack, VideoSettings,
    ffmpeg,
};
use ct_model::{FrameRate, Time};

#[test]
fn subtitle_packets_and_chapters_survive_mp4_and_matroska() {
    ct_media::init();
    for (extension, codec, id) in [
        ("mp4", SubtitleCodec::MovText, ffmpeg::codec::Id::MOV_TEXT),
        ("mkv", SubtitleCodec::Srt, ffmpeg::codec::Id::SUBRIP),
        ("mkv", SubtitleCodec::Ass, ffmpeg::codec::Id::ASS),
    ] {
        let path = std::env::temp_dir().join(format!(
            "ct-subtitles-{}-{codec:?}.{extension}",
            std::process::id()
        ));
        let settings = VideoSettings {
            encoder: "libx264".into(),
            width: 16,
            height: 16,
            frame_rate: FrameRate::FPS_30,
            rate: RateControl::Quality(23),
            keyframe_interval: None,
            preset: Some("ultrafast".into()),
        };
        let text = "Hello, Grüße\nПривет";
        let track = SubtitleTrack {
            codec,
            header: None,
            cues: vec![SubtitleCue {
                start: Time::from_millis(100),
                end: Time::from_millis(500),
                text: text.into(),
            }],
        };
        let mut writer = MediaWriter::create_with_subtitles(
            &path,
            Some(&settings),
            None,
            &[Chapter {
                start: Time::ZERO,
                end: Time::from_millis(600),
                title: "Chapter".into(),
            }],
            Some(&track),
        )
        .unwrap();
        for _ in 0..18 {
            writer.write_video(&[255; 16 * 16 * 4], 16, 16).unwrap();
        }
        writer.finish().unwrap();
        let mut input = ffmpeg::format::input(&path).unwrap();
        assert_eq!(input.nb_chapters(), 1);
        let stream = input
            .streams()
            .find(|s| s.parameters().medium() == ffmpeg::media::Type::Subtitle)
            .unwrap();
        assert_eq!(stream.parameters().id(), id);
        let index = stream.index();
        let (packet_stream, packet) = input
            .packets()
            .find(|(s, p)| s.index() == index && p.size() > 2)
            .unwrap();
        let seconds = packet.pts().unwrap() as f64 * f64::from(packet_stream.time_base());
        assert!((seconds - 0.1).abs() < 0.002, "{seconds}");
        let decoded = String::from_utf8_lossy(packet.data().unwrap());
        assert!(
            decoded.contains("Grüße") && decoded.contains("Привет"),
            "{decoded}"
        );
        drop(input);
        std::fs::remove_file(path).unwrap();
    }
}
