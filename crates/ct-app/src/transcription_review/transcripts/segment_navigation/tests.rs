//! Metadata-only orphan records prove browsing never needs source verification.
use super::*;
use crate::transcription_review::commands::Command;
use ct_model::{MediaId, Project, transcript::TranscriptSegmentData};

mod gui;

struct Fixture {
    record: SourceTranscript,
}
impl Fixture {
    fn new() -> Self {
        let prototype = word_selection::tests::record();
        let mut analysis = prototype.analysis;
        analysis.word_points = None;
        analysis.timing.source_frames = 24 * 16_000;
        analysis.timing.retained_end = 24 * 16_000;
        analysis.timing.requested_end = Time::from_millis(24_000);
        analysis.segments = (0..24)
            .map(|index| TranscriptSegmentData {
                start_sample: index * 16_000,
                end_sample: (index + 1) * 16_000,
                original_text: if index % 4 == 0 {
                    format!("Needle original {index}")
                } else {
                    format!("Raw segment {index}")
                },
                reviewed_text: if index % 4 == 2 {
                    format!("Needle reviewed {index}")
                } else {
                    format!("Reviewed segment {index}")
                },
            })
            .collect();
        Self {
            record: SourceTranscript::new(
                prototype.id,
                MediaId(1),
                prototype.stream,
                analysis,
                (2..26)
                    .map(|value| TranscriptSegmentId::from_bytes([value; 16]).unwrap())
                    .collect(),
            )
            .unwrap(),
        }
    }
    fn app(&self, ctx: &Context, locked: bool) -> EditorApp {
        let mut project = Project::default();
        project
            .transcripts
            .upsert(self.record.clone(), false)
            .unwrap();
        for track in &mut project.timeline.tracks {
            track.locked = locked;
        }
        let mut app =
            EditorApp::new_without_playback(ctx, crate::app::tests::settings(), None, None);
        app.doc = crate::document::Document::new(project, None);
        app.media.reset_for(app.doc.root_project());
        app.state.playhead = Time::from_millis(123);
        app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(200)));
        open(&mut app);
        select_record(&mut app, self.record.id);
        app
    }
    fn label(&self, index: usize) -> String {
        format!(
            "{} · {}",
            Time::from_millis(index as i64 * 1000).clock(),
            self.record.analysis.segments[index].reviewed_text
        )
    }
}
#[derive(Debug, PartialEq)]
struct Snapshot {
    project: Project,
    revision: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    dirty: bool,
    selection: Vec<ClipId>,
    playhead: Time,
    range: Option<(Time, Time)>,
}
fn unchanged(app: &EditorApp) -> Snapshot {
    Snapshot {
        project: app.root_project().clone(),
        revision: app.doc.editor.revision(),
        undo: app.doc.editor.undo_id(),
        redo: app.doc.editor.redo_id(),
        dirty: app.doc.is_dirty(),
        selection: app.state.selection.clone(),
        playhead: app.state.playhead,
        range: app.state.timeline.range,
    }
}

#[test]
fn filtered_membership_boundaries_and_one_shot_reveal_are_model_free_even_locked() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx, true);
    let before = unchanged(&app);
    assert!(app.root_project().media.is_empty());
    assert!(!can_verify(&app));
    assert!(app.transcription_review.transcripts.verified.is_none());
    app.transcription_review.transcripts.search = "nEeDlE".into();
    assert_eq!(
        filtered(&fixture.record, "nEeDlE"),
        (0..24).step_by(2).collect::<Vec<_>>()
    );
    assert_eq!(target(&app, false), None);
    assert_eq!(target(&app, true), Some(fixture.record.segment_ids[2]));
    assert!(!step(&mut app, false));
    assert!(step(&mut app, true));
    assert_eq!(
        app.transcription_review.transcripts.segment,
        Some(fixture.record.segment_ids[2])
    );
    assert_eq!(app.transcription_review.transcripts.search, "nEeDlE");
    let visible = filtered(&fixture.record, "nEeDlE");
    assert_eq!(take_reveal(&mut app, &visible), Some(1));
    assert_eq!(take_reveal(&mut app, &visible), None);
    select_segment(&mut app, fixture.record.segment_ids[1]);
    assert_eq!(target(&app, false), None);
    assert_eq!(
        target(&app, true),
        None,
        "never silently choose a first filtered member"
    );
    app.transcription_review.transcripts.segment = None;
    assert_eq!(target(&app, true), None);
    select_segment(&mut app, fixture.record.segment_ids[23]);
    app.transcription_review.transcripts.search.clear();
    assert_eq!(target(&app, true), None);
    assert_eq!(target(&app, false), Some(fixture.record.segment_ids[22]));
    app.transcription_review.transcripts.search = "not present".into();
    assert_eq!(target(&app, false), None);
    assert_eq!(unchanged(&app), before);
}

#[test]
fn pending_search_close_removal_and_reused_owner_cannot_reveal_or_switch_stale_rows() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx, false);
    select_segment(&mut app, fixture.record.segment_ids[19]);
    app.transcription_review.transcripts.text = "Unapplied segment draft".into();
    let before = unchanged(&app);
    assert!(step(&mut app, true));
    assert!(draft_switch::is_pending(&app));
    assert_eq!(target(&app, true), None);
    assert_eq!(target(&app, false), None);
    assert_eq!(
        app.transcription_review.transcripts.segment,
        Some(fixture.record.segment_ids[19])
    );
    app.transcription_review.transcripts.search = "Needle".into();
    draft_switch::update(&mut app);
    assert!(!draft_switch::is_pending(&app));
    assert_eq!(
        app.transcription_review.transcripts.text,
        "Unapplied segment draft"
    );
    assert!(
        app.transcription_review
            .transcripts
            .segment_navigation
            .reveal
            .is_none()
    );
    app.transcription_review.transcripts.search.clear();
    assert!(step(&mut app, true));
    close(&mut app);
    assert!(!draft_switch::is_pending(&app));
    assert_eq!(
        app.transcription_review.transcripts.text,
        "Unapplied segment draft"
    );
    open(&mut app);
    app.transcription_review.transcripts.text =
        fixture.record.analysis.segments[19].reviewed_text.clone();
    assert!(step(&mut app, true));
    assert!(
        app.transcription_review
            .transcripts
            .segment_navigation
            .reveal
            .is_some()
    );
    app.doc.editor = app.doc.editor.clone();
    assert_eq!(target(&app, true), None);
    assert!(!step(&mut app, false));
    assert_eq!(take_reveal(&mut app, &(0..24).collect::<Vec<_>>()), None);
    assert_eq!(unchanged(&app), before);

    let mut app = fixture.app(&ctx, false);
    assert!(removal::propose(&mut app));
    assert_eq!(target(&app, true), None);
    removal::cancel(&mut app);
    assert!(Command::NextSegment.enabled(&app));
    assert!(app.transcription_review.transcripts.job.is_none());
}
