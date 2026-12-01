use std::{fs::File, io::Read, path::Path, process::Command};

pub(super) fn verify(
    folder: &Path,
    language: &str,
    captions: &str,
    contents: &str,
    fallback: &str,
) {
    let destination = folder.join("Browser.zip");
    assert!(std::fs::metadata(&destination).unwrap().len() < 4 * 1024 * 1024);
    let mut archive = zip::ZipArchive::new(File::open(destination).unwrap()).unwrap();
    let mut names: Vec<_> = archive
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["index.html", "player.css", "player.js", "video.mp4"]
    );
    let mut html = String::new();
    let mut document = archive.by_name("index.html").unwrap();
    assert!(document.size() < 1024 * 1024);
    document.read_to_string(&mut html).unwrap();
    drop(document);
    assert!(html.contains(&format!("<html lang=\"{language}\"")));
    assert!(html.contains("<title>Browser</title>"));
    assert!(html.contains("data-start=\"0.2\" data-end=\"0.4\""));
    assert!(html.contains("data-start=\"0.4\" data-end=\"0.6\""));
    assert_eq!(html.matches("data-start=").count(), 2);
    assert!(html.contains("&lt;chapter&gt; &amp; Б"));
    assert!(html.contains(fallback));
    assert!(html.contains(&format!("<h2 id=\"contents\">{contents}</h2>")));
    assert!(html.contains(
        "data-caption-start=\"0.15\" data-caption-end=\"0.45\">Queue &lt;literal&gt; &amp; Б</span>"
    ));
    assert_eq!(html.matches("data-caption-start=").count(), 1);
    assert!(html.contains(&format!("aria-pressed=\"true\">{captions}</button>")));
    assert!(!html.contains("Queue <literal>"));
    let inner = folder.join("inner.mp4");
    let mut entry = archive.by_name("video.mp4").unwrap();
    assert!(entry.size() > 0 && entry.size() < 4 * 1024 * 1024);
    let mut file = File::create_new(&inner).unwrap();
    assert_eq!(std::io::copy(&mut entry, &mut file).unwrap(), entry.size());
    drop(file);
    drop(entry);
    drop(archive);
    verify_no_subtitles(&inner);

    let mut ordinary = ct_media::VideoDecoder::open(&folder.join("Ordinary.mp4"), None).unwrap();
    let mut packaged = ct_media::VideoDecoder::open(&inner, None).unwrap();
    let mut count = 0;
    while let Some(expected) = ordinary.next_frame().unwrap() {
        let actual = packaged
            .next_frame()
            .unwrap()
            .expect("matching inner video frame");
        assert_eq!([actual.width, actual.height], [64, 64]);
        assert_eq!(actual.pts, expected.pts);
        assert!(
            actual.rgba == expected.rgba,
            "Soft captions must not burn into any frame pixel"
        );
        for (sample, literal) in actual.pixel(32, 32).iter().zip([22_u8, 85, 141, 255]) {
            assert!(
                sample.abs_diff(literal) <= 8,
                "literal generated source pixels must survive export"
            );
        }
        count += 1;
    }
    assert!(packaged.next_frame().unwrap().is_none());
    assert_eq!(
        count, 6,
        "the queue exports the whole 600-ms project at10fps"
    );
}

fn verify_no_subtitles(path: &Path) {
    let output = Command::new(crate::ffmpeg_tools::tool("ffprobe"))
        .args(["-v", "error", "-show_streams", "-of", "json"])
        .arg(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let streams = metadata["streams"].as_array().unwrap();
    assert_eq!(
        streams
            .iter()
            .filter(|stream| stream["codec_type"] == "video")
            .count(),
        1
    );
    assert!(
        streams
            .iter()
            .all(|stream| stream["codec_type"] != "audio" && stream["codec_type"] != "subtitle")
    );
    assert_eq!(
        streams
            .iter()
            .find(|stream| stream["codec_type"] == "video")
            .unwrap()["codec_name"],
        "h264"
    );
}
