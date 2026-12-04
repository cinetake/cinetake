use super::*;
use ct_i18n::tr;
use egui::{Button, ScrollArea, TextEdit, Ui};

pub fn show_window(app: &mut EditorApp, ctx: &Context) {
    document_leave::show(app, ctx);
    if !app.transcription_review.transcripts.open {
        return;
    }
    let mut opened = true;
    egui::Window::new(tr("transcript-title"))
        .id(egui::Id::new("stored-source-transcripts"))
        .open(&mut opened)
        .default_width(560.0)
        .vscroll(true)
        .show(ctx, |ui| {
            crate::ui::direction::content(ui, |ui| contents(ui, app))
        });
    if !opened {
        close(app);
    }
    reviewed_cut::show_window(app, ctx);
    caption_append::show_window(app, ctx);
    draft_switch::show(app, ctx);
}
fn foreign(ui: &mut Ui, app: &mut EditorApp, text: &str) {
    let response = ui.label(text);
    if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(text) {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
}
pub(super) fn contents(ui: &mut Ui, app: &mut EditorApp) {
    if draft_switch::is_pending(app) || transition_pending(app) {
        ui.disable();
    }
    let ctx = ui.ctx().clone();
    ui.label(tr("transcript-readonly"));
    let search = ui.add(
        TextEdit::singleline(&mut app.transcription_review.transcripts.search)
            .hint_text(tr("transcript-search"))
            .char_limit(1024),
    );
    crate::ui::widgets::accessible_name(&search, &tr("transcript-search"));
    let records: Vec<_> = app
        .root_project()
        .transcripts
        .records()
        .iter()
        .map(|record| {
            (
                record.id,
                record.media,
                record.stream.index,
                app.root_project()
                    .media(record.media)
                    .map(|m| m.name.clone()),
            )
        })
        .collect();
    if records.is_empty() {
        ui.label(tr("transcript-empty"));
    }
    for (id, media, stream, name) in records {
        let label = ct_i18n::tr!(
            "transcript-source",
            media = name.unwrap_or_else(|| media.0.to_string()),
            stream = stream.to_string()
        );
        let response = ui.selectable_label(
            app.transcription_review.transcripts.record == Some(id),
            &label,
        );
        if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(&label) {
            app.fonts
                .ensure_cjk(ui.ctx(), app.settings.effective_language());
        }
        if response.clicked() {
            draft_switch::request_record(app, id);
        }
    }
    let Some(record) = app
        .transcription_review
        .transcripts
        .record
        .and_then(|id| app.root_project().transcripts.get(&id))
        .cloned()
    else {
        return;
    };
    if removal_controls(ui, app) {
        return;
    }
    if let Ok(coverage) = record.analysis.timing.coverage() {
        ui.label(ct_i18n::tr!(
            "transcript-coverage",
            start = coverage.start.clock(),
            end = coverage.end.clock()
        ));
    }
    ui.label(tr("transcript-gaps"));
    ui.label(tr(match record.analysis.timing.precision {
        ct_model::transcript::TranscriptTimingPrecision::Exact => "transcript-clock-exact",
        ct_model::transcript::TranscriptTimingPrecision::QuantizedConsistent => {
            "transcript-clock-quantized"
        }
    }));
    ui.collapsing(tr("transcript-provenance"), |ui| {
        let p = &record.analysis.provenance;
        for value in [
            &p.language,
            &p.engine_revision,
            &p.helper_build,
            &p.model_sha256,
            &p.vad_sha256,
            &p.decoder_policy,
            &p.recognition_policy,
            &record.analysis.fingerprint.sha256,
        ] {
            foreign(ui, app, value);
        }
        ui.label(record.analysis.fingerprint.bytes.to_string());
        ui.label(record.id.as_hex());
    });
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(can_verify(app), Button::new(tr("transcript-verify")))
            .clicked()
        {
            verify(app, &ctx);
        }
        if ui
            .add_enabled(
                app.transcription_review.transcripts.job.is_some(),
                Button::new(tr("transcript-cancel-verify")),
            )
            .clicked()
        {
            cancel_verification(app);
        }
    });
    ui.label(tr(app
        .transcription_review
        .transcripts
        .status
        .unwrap_or("transcript-unverified")));
    ui.horizontal_wrapped(|ui| {
        use crate::transcription_review::commands::Command;
        for command in [Command::PreviousSegment, Command::NextSegment] {
            if ui
                .add_enabled(command.enabled(app), Button::new(command.label()))
                .clicked()
            {
                command.execute(app, &ctx);
            }
        }
    });
    let visible =
        segment_navigation::filtered(&record, &app.transcription_review.transcripts.search);
    let height = ui.spacing().interact_size.y;
    let reveal = segment_navigation::take_reveal(app, &visible);
    let mut scroll = ScrollArea::vertical()
        .id_salt("transcript-segments")
        .max_height(180.0);
    if let Some(index) = reveal {
        scroll =
            scroll.vertical_scroll_offset(index as f32 * (height + ui.spacing().item_spacing.y));
    }
    let area = scroll.show_rows(ui, height, visible.len(), |ui, indices| {
        for row in indices {
            let index = visible[row];
            let id = record.segment_ids[index];
            let segment = &record.analysis.segments[index];
            let range = record.source_range(&id).ok();
            let label = format!(
                "{} · {}",
                range.map(|r| r.start.clock()).unwrap_or_default(),
                segment.reviewed_text.lines().next().unwrap_or_default()
            );
            let response = ui.add_sized(
                [ui.available_width(), height],
                Button::selectable(
                    app.transcription_review.transcripts.segment == Some(id),
                    &label,
                )
                .truncate(),
            );
            if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(&label) {
                app.fonts
                    .ensure_cjk(ui.ctx(), app.settings.effective_language());
            }
            if response.clicked() {
                draft_switch::request_segment(app, id);
            }
        }
    });
    if reveal.is_some() {
        ui.scroll_to_rect(area.inner_rect, Some(egui::Align::Center));
    }
    range_controls(ui, app, &record);
    if ui
        .add_enabled(
            caption_append::can_prepare(app),
            Button::new(tr("transcript-caption-prepare")),
        )
        .clicked()
    {
        caption_append::prepare(app, &ctx);
    }
    if !caption_append::is_open(app)
        && let Some(key) = caption_append::error(app)
    {
        ui.label(tr(key));
    }
    if !record.word_ids.is_empty() {
        word_marks::controls(ui, app);
    }
    if ui
        .add_enabled(
            reviewed_cut::can_open(app),
            Button::new(tr("transcript-cut-title")),
        )
        .clicked()
    {
        reviewed_cut::open(app);
    }
    if let Some(id) = app.transcription_review.transcripts.segment
        && let Some(segment) = record.segment(&id)
    {
        word_controls(ui, app, &record, id);
        ui.collapsing(tr("transcript-original"), |ui| {
            foreign(ui, app, &segment.original_text)
        });
        ui.label(tr("transcript-reviewed"));
        let editable =
            current(app).is_some() && !draft_switch::is_pending(app) && !transition_pending(app);
        let response = ui.add(
            TextEdit::multiline(&mut app.transcription_review.transcripts.text)
                .desired_width(f32::INFINITY)
                .desired_rows(5)
                .interactive(editable),
        );
        crate::ui::widgets::accessible_name(&response, &tr("transcript-reviewed"));
        if ui.is_rect_visible(response.rect)
            && app
                .fonts
                .needs_cjk_for_text(&app.transcription_review.transcripts.text)
        {
            app.fonts
                .ensure_cjk(ui.ctx(), app.settings.effective_language());
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(can_seek(app), Button::new(tr("transcript-seek")))
                .clicked()
            {
                seek(app);
            }
            if ui
                .add_enabled(can_correct(app), Button::new(tr("transcript-correct")))
                .clicked()
            {
                correct(app);
            }
            let discard = super::super::commands::Command::DiscardCorrection;
            if ui
                .add_enabled(discard.enabled(app), Button::new(discard.label()))
                .clicked()
            {
                discard.execute(app, &ctx);
            }
        });
    }
}

fn word_controls(
    ui: &mut Ui,
    app: &mut EditorApp,
    record: &SourceTranscript,
    segment: TranscriptSegmentId,
) {
    let language = &record.analysis.provenance.language;
    let words: Vec<_> = record
        .word_ids
        .iter()
        .copied()
        .filter(|id| {
            record
                .word(id)
                .is_some_and(|word| record.segment_ids.get(word.segment_index) == Some(&segment))
        })
        .filter_map(|id| {
            let text = record.word_text(&id)?;
            Some((id, text, filler_candidates::is_candidate(language, text)))
        })
        .collect();
    if words.is_empty() {
        return;
    }
    ui.heading(tr("transcript-word-positions"));
    ui.label(tr("transcript-word-warning"));
    if words.iter().any(|&(_, _, candidate)| candidate) {
        ui.label(tr("transcript-filler-help"));
    }
    let selected_words = word_marks::selection(app)
        .map(|s| s.words)
        .unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        for (id, text, candidate) in words {
            ui.push_id(id.as_hex(), |ui| {
                let label = if candidate {
                    ct_i18n::tr!("transcript-filler-word", word = text)
                } else {
                    text.to_owned()
                };
                let response = ui.add_enabled(
                    word_navigation::can_seek(app, id),
                    Button::selectable(
                        app.transcription_review.transcripts.word == Some(id)
                            || selected_words.contains(&id),
                        &label,
                    )
                    .wrap(),
                );
                if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(&label) {
                    app.fonts
                        .ensure_cjk(ui.ctx(), app.settings.effective_language());
                }
                let clicked = response.clicked();
                // Release-event modifiers survive a quick Shift key-up later in
                // this frame; keyboard/accessibility activation uses current keys.
                let extend = ui.input(|input| {
                    input
                        .events
                        .iter()
                        .rev()
                        .find_map(|event| match event {
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed: false,
                                modifiers,
                            } if response.rect.contains(*pos) => Some(modifiers.shift),
                            _ => None,
                        })
                        .unwrap_or(input.modifiers.shift)
                });
                response.on_hover_text(tr("transcript-word-seek-help"));
                if clicked {
                    word_marks::click_word(app, id, extend);
                }
            });
        }
    });
}

/// The palette and these widgets dispatch the same authority-checked actions.
fn range_controls(
    ui: &mut Ui,
    app: &mut EditorApp,
    record: &ct_model::transcript::SourceTranscript,
) {
    use crate::transcription_review::commands::Command;
    let ctx = ui.ctx().clone();
    ui.separator();
    ui.label(tr("transcript-span-help"));
    ui.horizontal_wrapped(|ui| {
        for command in [Command::RangeStart, Command::RangeEnd] {
            if ui
                .add_enabled(command.enabled(app), Button::new(command.label()))
                .clicked()
            {
                command.execute(app, &ctx);
            }
        }
    });
    let (first, last) = span_review::markers(app);
    let start = first
        .and_then(|id| record.source_range(&id).ok())
        .map(|r| r.start.clock());
    let end = last
        .and_then(|id| record.source_range(&id).ok())
        .map(|r| r.end.clock());
    ui.label(ct_i18n::tr!(
        "transcript-span-marked-start",
        time = start.unwrap_or_else(|| "—".into())
    ));
    ui.label(ct_i18n::tr!(
        "transcript-span-marked-end",
        time = end.unwrap_or_else(|| "—".into())
    ));
    if let Some(proposal) = span_review::summary(app) {
        ui.label(ct_i18n::tr!(
            "transcript-span-source",
            start = proposal.source.start.clock(),
            end = proposal.source.end.clock()
        ));
        ui.label(ct_i18n::tr!(
            "transcript-span-timeline",
            start = proposal.timeline.start.clock(),
            end = proposal.timeline.end.clock()
        ));
        if proposal.spans_gaps {
            ui.label(tr("transcript-span-gaps"));
        }
        if proposal.clipped_to_trim {
            ui.label(tr("transcript-span-clipped"));
        }
    } else if first.is_some() || last.is_some() {
        ui.label(tr("transcript-span-incomplete"));
    }
    ui.label(tr("transcript-span-audition-help"));
    let phase_key = match span_review::status(app) {
        span_review::Phase::Idle => None,
        span_review::Phase::Rendering => Some("transcript-span-rendering"),
        span_review::Phase::Playing => Some("transcript-span-playing"),
        span_review::Phase::Cancelling => Some("transcript-span-cancelling"),
        span_review::Phase::Stopped => Some("transcript-span-stopped"),
        span_review::Phase::Finished => Some("transcript-span-finished"),
        span_review::Phase::Stale => Some("transcript-span-stale"),
        span_review::Phase::Failed => Some("transcript-span-failed"),
    };
    if let Some(key) = phase_key {
        ui.label(tr(key));
    }
    ui.horizontal_wrapped(|ui| {
        for command in [
            Command::PreviewRange,
            Command::AuditionRange,
            Command::StopAudition,
            Command::ClearPreview,
        ] {
            if ui
                .add_enabled(command.enabled(app), Button::new(command.label()))
                .clicked()
            {
                command.execute(app, &ctx);
            }
        }
    });
}

#[cfg(test)]
mod tests;

/// Confirmation displays the controller's captured record, never a list index.
/// A source file, media entry or model is not needed to clean up saved metadata.
fn removal_controls(ui: &mut Ui, app: &mut EditorApp) -> bool {
    use crate::transcription_review::commands::Command;
    let ctx = ui.ctx().clone();
    if removal::pending(app).is_none()
        && ui
            .add_enabled(
                Command::RemoveSaved.enabled(app),
                Button::new(Command::RemoveSaved.label()),
            )
            .clicked()
    {
        Command::RemoveSaved.execute(app, &ctx);
    }
    let Some(record) = removal::pending(app).cloned() else {
        return false;
    };
    ui.group(|ui| {
        ui.strong(tr("transcript-remove-title"));
        let media = app
            .root_project()
            .media(record.media)
            .map(|media| media.name.clone())
            .unwrap_or_else(|| record.media.0.to_string());
        foreign(
            ui,
            app,
            &ct_i18n::tr!(
                "transcript-remove-source",
                media = media,
                stream = record.stream.index.to_string()
            ),
        );
        ui.label(ct_i18n::tr!(
            "transcript-remove-record",
            id = record.id.as_hex(),
            revision = record.edit_revision.to_string()
        ));
        if let Ok(coverage) = record.analysis.timing.coverage() {
            ui.label(ct_i18n::tr!(
                "transcript-coverage",
                start = coverage.start.clock(),
                end = coverage.end.clock()
            ));
        }
        ui.label(tr("transcript-remove-note"));
        ui.horizontal_wrapped(|ui| {
            for command in [Command::ConfirmRemove, Command::CancelRemove] {
                if ui
                    .add_enabled(command.enabled(app), Button::new(command.label()))
                    .clicked()
                {
                    command.execute(app, &ctx);
                }
            }
        });
    });
    true
}

#[cfg(test)]
#[path = "panel/removal_tests.rs"]
mod removal_tests;
