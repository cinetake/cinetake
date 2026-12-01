use super::*;

#[test]
#[ignore = "Generates owned Soft-caption EN/DE/RU packages for explicit local-browser acceptance"]
fn generate_html_caption_browser_fixtures() {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let directory = tempfile::Builder::new()
        .prefix("html-captions-generated-")
        .tempdir_in(target)
        .unwrap();
    caption_project()
        .save(&directory.path().join("generated.ctproj"))
        .unwrap();
    for (language, code, fallback, caption_label, unsupported) in [
        (
            Language::English,
            "en",
            "Chapter 3",
            "Captions",
            "This browser cannot show switchable captions.",
        ),
        (
            Language::German,
            "de",
            "Kapitel 3",
            "Untertitel",
            "Dieser Browser kann keine zuschaltbaren Untertitel anzeigen.",
        ),
        (
            Language::Russian,
            "ru",
            "Глава 3",
            "Субтитры",
            "Этот браузер не может показывать переключаемые субтитры.",
        ),
    ] {
        let child = directory.path().join(code);
        let contents = package(&child, language);
        fixture::assert_document(
            std::str::from_utf8(&contents["index.html"]).unwrap(),
            &expected_range(),
        );
        let cues: Vec<_> = expected_range()
            .into_iter()
            .map(|(start, end, text)| serde_json::json!({"start":start,"end":end,"text":text}))
            .collect();
        let manifest = serde_json::json!({
            "fixture":"generated-html-acceptance-v1", "title":TITLE,"language":code,"duration":3,
            "starts":[0.5,1.5,2.5],"ends":[1.5,2.5,3],"labels":[FIRST,SECOND,fallback],
            "captions":{"fixture":"generated-html-captions-v1","label":caption_label,"unsupported":unsupported,"cues":cues}
        });
        std::fs::write(
            child.join(".generated-acceptance.json"),
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();
    }
    println!(
        "HTML_CAPTION_BROWSER_FIXTURES={}",
        directory.keep().display()
    );
}
