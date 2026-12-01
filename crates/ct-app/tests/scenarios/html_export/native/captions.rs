//! Actual caption picker, static-output notice and background HTML publication.
use super::*;
use ct_model::captions::CaptionFade;

pub(super) fn flow() {
    let directory = tempfile::tempdir().unwrap();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let mut h = setup(
            language,
            directory.path(),
            &format!("soft-captions-{suffix}"),
        );
        let mut project = app(&mut h).root_project().clone();
        let id = project.timeline.captions.add(
            Time::from_millis(150),
            Time::from_millis(450),
            "<literal> & Б".into(),
        );
        let cue = project.timeline.captions.cue_mut(id).unwrap();
        cue.style.background = Some([32, 96, 160, 128]);
        cue.style.text.size = 18.0;
        cue.fade = Some(CaptionFade::preset(Time::from_millis(300)));
        app(&mut h).doc = ct_app::document::Document::new(project, None);
        let options = &mut app(&mut h).state.export_dialog.as_mut().unwrap().options;
        assert_eq!(
            options.captions,
            CaptionExport::BurnIn,
            "default remains burned in"
        );
        options.customize();
        options.custom.audio = None;
        settle(&mut h);
        let before = snapshot(&mut h);
        pick(
            &mut h,
            &ct_i18n::tr("export-captions-mode"),
            &ct_i18n::tr(CaptionExport::Soft.label()),
        );
        html(&mut h);
        assert_eq!(
            app(&mut h)
                .state
                .export_dialog
                .as_ref()
                .unwrap()
                .options
                .captions,
            CaptionExport::Soft,
            "delivery retains the explicitly selected native subtitle mode"
        );
        // This is the first new behavior assertion and fails on the old backend.
        assert!(
            !export_disabled(&h),
            "explicit HTML Soft captions must enable Export"
        );
        assert!(
            h.query_by_label(&ct_i18n::tr("cap-animation-static-output"))
                .is_some()
        );
        pick(
            &mut h,
            &ct_i18n::tr("export-captions-mode"),
            &ct_i18n::tr(CaptionExport::Off.label()),
        );
        assert!(!export_disabled(&h), "HTML Off remains valid");
        assert!(
            h.query_by_label(&ct_i18n::tr("export-html-caption-hint"))
                .is_none()
        );
        assert!(
            h.query_by_label(&ct_i18n::tr("cap-animation-static-output"))
                .is_none()
        );
        pick(
            &mut h,
            &ct_i18n::tr("export-captions-mode"),
            &ct_i18n::tr("export-html-captions-soft"),
        );
        let hint = ct_i18n::tr("export-html-caption-hint");
        h.get_by_label(&hint).scroll_to_me();
        settle(&mut h);
        assert!(h.query_by_label(&hint).is_some());
        assert!(
            h.query_by_label(&ct_i18n::tr("cap-animation-static-output"))
                .is_some()
        );
        assert_eq!(snapshot(&mut h), before);
        screenshot(&mut h, &format!("phase13-html-soft-captions-{suffix}"));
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
        // An active export can repaint continuously until the worker finishes.
        run_until(&mut h, |a| {
            a.state
                .export_run
                .as_ref()
                .is_some_and(|run| run.is_finished())
        });
        assert!(
            output.is_file(),
            "actual Export-button dispatch publishes the package"
        );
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
        assert!(document.contains("id=\"caption-cues\""));
        assert!(document.contains("data-caption-start=\"0.05\""));
        assert!(document.contains("data-caption-end=\"0.35\""));
        assert!(document.contains("&lt;literal&gt; &amp; Б"));
        assert!(document.contains("id=\"captions-toggle\""));
        let captured = ct_i18n::Translator::new(language);
        assert!(document.contains(&captured.format("html-player-captions", None)));
        assert!(archive.by_name("video.mp4").unwrap().size() > 0);
        drop(archive);
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr("dialog-ok"))
            .click();
        settle(&mut h);
        assert!(app(&mut h).state.export_run.is_none());
        drop(h);
    }
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 3);
    directory.close().unwrap();
}
