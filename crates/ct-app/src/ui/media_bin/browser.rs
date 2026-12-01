use super::*;
use crate::media_browser::{Filter, MediaUsage, Sort};
use crate::ui::widgets::ComboBoxExt as _;
use crate::ui::widgets::accessible_name;

pub fn controls(ui: &mut Ui, app: &mut EditorApp, usage: &MediaUsage) {
    let response = ui.add(
        egui::TextEdit::singleline(&mut app.state.media_browser.query)
            .hint_text(tr("media-search"))
            .desired_width(f32::INFINITY),
    );
    accessible_name(&response, &tr("media-search"));
    ui.horizontal_wrapped(|ui| {
        let response = egui::ComboBox::from_id_salt("media_filter")
            .selected_text(tr(app.state.media_browser.filter.label()))
            .width(105.0)
            .show_choices(ui, |ui| {
                for filter in Filter::ALL {
                    if ui
                        .selectable_label(
                            app.state.media_browser.filter == filter,
                            tr(filter.label()),
                        )
                        .clicked()
                    {
                        commands::Command::Filter(filter).execute(app, ui.ctx());
                    }
                }
            })
            .response;
        accessible_name(&response, &tr("media-filter"));
        let response = egui::ComboBox::from_id_salt("media_sort")
            .selected_text(tr(app.state.media_browser.sort.label()))
            .width(115.0)
            .show_choices(ui, |ui| {
                for sort in Sort::ALL {
                    if ui
                        .selectable_label(app.state.media_browser.sort == sort, tr(sort.label()))
                        .clicked()
                    {
                        commands::Command::Sort(sort).execute(app, ui.ctx());
                    }
                }
            })
            .response;
        accessible_name(&response, &tr("media-sort"));
    });
    ui.horizontal_wrapped(|ui| {
        let mut reverse = app.state.media_browser.reverse;
        if ui.checkbox(&mut reverse, tr("media-reverse")).changed() {
            commands::Command::ReverseSort.execute(app, ui.ctx());
        }
        if ui
            .add_enabled(
                usage.has_unused(),
                egui::Button::new(tr("media-remove-unused")),
            )
            .on_hover_text(tr("media-remove-unused-hint"))
            .clicked()
        {
            crate::media_browser::remove_unused(app);
        }
    });
}

pub fn entries<'a>(app: &'a EditorApp, usage: &MediaUsage) -> Vec<&'a MediaEntry> {
    let state = &app.state.media_browser;
    let mut entries: Vec<_> = app
        .media
        .entries()
        .iter()
        .filter(|entry| {
            let in_project = usage.owned.contains(&entry.id);
            (in_project || entry.status == EntryStatus::Analyzing || entry.info.is_none())
                && state.matches(
                    &entry.name,
                    &entry.path,
                    entry.kind(),
                    in_project.then(|| usage.used.contains(&entry.id)),
                )
        })
        .collect();
    entries.sort_by(|a, b| {
        let describe =
            |entry: &MediaEntry| (entry.info.as_ref().map(|info| info.duration), entry.kind());
        let (ad, ak) = describe(a);
        let (bd, bk) = describe(b);
        state.compare((&a.name, ad, ak), (&b.name, bd, bk))
    });
    if state.sort == Sort::Imported && state.reverse {
        entries.reverse();
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::{Clip, ClipSource, MediaId, MediaItem, Project, Time};

    #[test]
    fn removing_a_missing_project_source_hides_its_failed_row_until_undo() {
        let fixture = crate::media_replace::reload_tests::fixture::Fixture::new();
        fixture.write(0.125);
        let mut project = fixture.project();
        let source = &mut project.media[0];
        source.path = fixture.path.parent().unwrap().to_owned();
        let id = source.id;
        project.timeline = Default::default();
        let ctx = egui::Context::default();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        app.load_document(crate::document::Document::new(project, None));
        assert!(matches!(
            app.media.get(id).unwrap().status,
            EntryStatus::Failed(_)
        ));
        let rows = |app: &EditorApp| entries(app, &MediaUsage::new(app.root_project())).len();
        assert_eq!(rows(&app), 1);
        app.remove_media(id);
        assert_eq!(rows(&app), 0);
        assert!(app.doc.editor.undo());
        app.media.sync(app.doc.root_project());
        assert_eq!(rows(&app), 1);
    }

    #[test]
    fn used_filter_and_cleanup_scale_with_bin_and_timeline_size() {
        fn cost(count: u64) -> std::time::Duration {
            let mut project = Project::default();
            let duration = Time::from_millis(1000);
            let info = ct_model::MediaInfo {
                duration,
                container: "fixture".into(),
                video: vec![],
                audio: vec![],
                file_size: 0,
                is_still_image: false,
            };
            for number in 1..=count {
                let id = MediaId(number);
                project.media.push(MediaItem {
                    id,
                    name: number.to_string(),
                    path: "missing.fixture".into(),
                    cursor: None,
                    info: info.clone(),
                    provenance: None,
                });
                if number % 2 == 0 {
                    let mut clip = Clip::new(
                        duration * (number as i64),
                        duration,
                        ClipSource::Media {
                            media: id,
                            video_stream: None,
                            audio_stream: Some(0),
                        },
                        Time::ZERO,
                        None,
                    );
                    clip.id = ct_model::ClipId(number);
                    project.timeline.tracks[0].clips.push(clip);
                }
            }
            let ctx = egui::Context::default();
            let mut app =
                EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
            app.load_document(crate::document::Document::new(project, None));
            app.state.media_browser.filter = Filter::Used;
            (0..7)
                .map(|_| {
                    let mut cleanup = app.root_project().clone();
                    let start = std::time::Instant::now();
                    let usage = MediaUsage::new(app.root_project());
                    assert!(usage.has_unused());
                    assert_eq!(entries(&app, &usage).len(), count as usize / 2);
                    assert_eq!(
                        crate::media_browser::remove_unused_from(&mut cleanup),
                        count as usize / 2
                    );
                    start.elapsed()
                })
                .min()
                .unwrap()
        }
        let small = cost(500);
        let large = cost(2000);
        assert!(
            large < small * 10,
            "500 items {small:?}, 2000 items {large:?}"
        );
    }
}
