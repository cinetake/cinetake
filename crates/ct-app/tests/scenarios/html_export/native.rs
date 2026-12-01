//! Actual Export-button dispatch and localized package controls on generated data.
use super::*;
use ct_engine::captions::CaptionExport;
use std::{fs::File, io::Read, path::Path};

fn setup(language: Language, directory: &Path, name: &str) -> Harness<'static, Option<EditorApp>> {
    let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
    settle(&mut h);
    let project = super::generated_project();
    app(&mut h).doc = ct_app::document::Document::new(project, None);
    app(&mut h).state.timeline.range = Some((Time::from_millis(100), Time::from_millis(500)));
    let mut dialog = ct_app::ui::export_dialog::ExportDialog::new(app(&mut h));
    dialog.path = directory.join(format!("{name}.mp4"));
    dialog.options.hardware = false;
    app(&mut h).state.export_dialog = Some(dialog);
    settle(&mut h);
    h
}

fn pick(h: &mut Harness<'static, Option<EditorApp>>, field: &str, choice: &str) {
    h.get_by_role_and_label(Role::ComboBox, field)
        .scroll_to_me();
    settle(h);
    h.get_by_role_and_label(Role::ComboBox, field).click();
    settle(h);
    h.get_by_role_and_label(Role::Button, choice).scroll_to_me();
    settle(h);
    h.get_by_role_and_label(Role::Button, choice).click();
    settle(h);
}

fn html(h: &mut Harness<'static, Option<EditorApp>>) {
    pick(
        h,
        &ct_i18n::tr("export-delivery"),
        &ct_i18n::tr("export-delivery-html"),
    );
}

fn export_disabled(h: &Harness<'static, Option<EditorApp>>) -> bool {
    h.get_all_by_role_and_label(Role::Button, &ct_i18n::tr("export-start"))
        .last()
        .unwrap()
        .accesskit_node()
        .is_disabled()
}

pub(super) fn invalid_profile() {
    let directory = tempfile::tempdir().unwrap();
    let mut h = setup(Language::English, directory.path(), "invalid-profile");
    let options = &mut app(&mut h).state.export_dialog.as_mut().unwrap().options;
    options.format = ct_app::export_presets::Format::MkvH264;
    options.captions = CaptionExport::Ass;
    settle(&mut h);
    assert!(
        !export_disabled(&h),
        "MKV ASS captions remain valid for ordinary files"
    );
    let before = snapshot(&mut h);
    html(&mut h);
    assert_eq!(
        app(&mut h)
            .state
            .export_dialog
            .as_ref()
            .unwrap()
            .options
            .captions,
        CaptionExport::Ass,
        "delivery selection must not silently replace explicit subtitles"
    );
    assert!(export_disabled(&h));
    app(&mut h)
        .state
        .export_dialog
        .as_mut()
        .unwrap()
        .options
        .format = ct_app::export_presets::Format::Mp4H264;
    settle(&mut h);
    assert!(
        export_disabled(&h),
        "HTML still rejects ASS with an otherwise valid profile"
    );
    pick(
        &mut h,
        &ct_i18n::tr("export-captions-mode"),
        &ct_i18n::tr(CaptionExport::BurnIn.label()),
    );
    assert_eq!(
        app(&mut h)
            .state
            .export_dialog
            .as_ref()
            .unwrap()
            .options
            .captions,
        CaptionExport::BurnIn
    );
    assert!(!export_disabled(&h));
    assert_eq!(snapshot(&mut h), before);
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    settle(&mut h);
    assert!(app(&mut h).state.export_dialog.is_none());
    assert!(app(&mut h).state.export_run.is_none());
    assert_eq!(snapshot(&mut h), before);
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    drop(h);
    directory.close().unwrap();
}

pub(super) fn packages() {
    let directory = tempfile::tempdir().unwrap();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let mut h = setup(
            language,
            directory.path(),
            &format!("generated-html-{suffix}"),
        );
        let before = snapshot(&mut h);
        html(&mut h);
        assert!(!export_disabled(&h));
        let toc = ct_i18n::tr("export-html-toc");
        h.get_by_role_and_label(Role::CheckBox, &toc).scroll_to_me();
        settle(&mut h);
        assert_eq!(
            h.get_by_role_and_label(Role::CheckBox, &toc)
                .accesskit_node()
                .toggled(),
            Some(Toggled::True)
        );
        screenshot(&mut h, &format!("phase13-html-export-{suffix}"));
        let output = app(&mut h)
            .state
            .export_dialog
            .as_ref()
            .unwrap()
            .path
            .clone();
        assert_eq!(
            output.extension().and_then(|part| part.to_str()),
            Some("zip")
        );
        h.get_all_by_role_and_label(Role::Button, &ct_i18n::tr("export-start"))
            .last()
            .unwrap()
            .click();
        // The progress dialog can keep repainting until the worker finishes.
        run_until(&mut h, |a| {
            a.state
                .export_run
                .as_ref()
                .is_some_and(|run| run.is_finished())
        });
        assert!(
            output.is_file(),
            "actual Export-button dispatch must publish a complete ZIP"
        );
        assert!(app(&mut h).state.export_dialog.is_none());
        assert_eq!(snapshot(&mut h), before);
        let mut archive = zip::ZipArchive::new(File::open(&output).unwrap()).unwrap();
        let mut names = archive
            .file_names()
            .map(|name| name.unwrap().into_owned())
            .collect::<Vec<_>>();
        names.sort();
        assert_eq!(
            names,
            ["index.html", "player.css", "player.js", "video.mp4"]
        );
        let mut document = String::new();
        archive
            .by_name("index.html")
            .unwrap()
            .read_to_string(&mut document)
            .unwrap();
        assert!(document.contains(&format!("<html lang=\"{}\"", language.code())));
        assert!(document.contains("&lt;chapter&gt; &amp; Б"));
        assert!(
            document.contains("data-start=\"0.1\""),
            "root range begins 100 ms before the source marker"
        );
        assert!(
            document
                .contains(&ct_i18n::Translator::new(language).format("html-player-contents", None))
        );
        assert!(archive.by_name("video.mp4").unwrap().size() > 0);
        drop(archive);
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr("dialog-ok"))
            .click();
        settle(&mut h);
        assert!(app(&mut h).state.export_run.is_none());
        drop(h);
    }
    assert_eq!(
        std::fs::read_dir(directory.path()).unwrap().count(),
        3,
        "only the three completed ZIPs remain"
    );
    directory.close().unwrap();
}

#[path = "native/captions.rs"]
mod captions;

pub(super) fn captions() {
    captions::flow();
}
