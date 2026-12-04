//! Independently enumerated discrete UI operations, not a mirror of command ALL lists.
//! Numeric/text/color values remain in their named editors; transient dialogs own
//! their own Apply/Cancel controls. The recording bar has a separate local palette.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use ct_app::{EditorApp, palette_commands, settings::Settings, ui};
use ct_i18n::Language;
use ct_model::{Annotation, Clip, ClipSource, Group, Time, Timeline};

static LANGUAGE: Mutex<()> = Mutex::new(());

fn family(expected: &mut BTreeSet<String>, prefix: &str, suffixes: &str) {
    for suffix in suffixes.split_whitespace() {
        assert!(
            expected.insert(format!("{prefix}{suffix}")),
            "duplicate audit ID: {prefix}{suffix}"
        );
    }
}

fn expected_editor_ids() -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    #[cfg(windows)]
    family(
        &mut ids,
        "action.",
        "project-import-title action-check-for-updates",
    );
    // File/Edit/View/Clip/Export/Help menus, toolbar transport and shortcuts.
    family(
        &mut ids,
        "action.",
        "
        action-new-project action-open-project action-save-project action-save-project-as
        project-theme-title project-format-title training-title package-pack package-unpack
        action-import-media sequence-title svg-import-title lottie-import-title tutorial-title media-remove-unused action-export batch-title
        scene-package-title shotlist-title take-session-title
        action-export-frame action-record recorder-region-action recording-recovery-action
        action-undo action-redo action-cut action-copy action-paste action-duplicate
        action-delete action-ripple-delete action-split group-selection group-open
        group-ungroup clip-link clip-unlink action-select-all action-preferences
        action-toggle-tools action-toggle-properties action-toggle-theme action-fullscreen-preview
        action-timeline-zoom-in action-timeline-zoom-out action-timeline-zoom-fit
        action-play-pause action-goto-start action-goto-end action-prev-frame action-next-frame
        action-add-marker marker-add-clip marker-manage action-add-track track-settings-title
        action-freeze-frame action-hold-first-frame action-hold-last-frame
        action-speed-up action-slow-down action-normal-speed action-about action-quit
        action-prev-edit-point action-next-edit-point action-prev-marker action-next-marker
        action-goto-time action-mark-in action-mark-out action-loop-playback timeline-snapping
        action-nudge-left action-nudge-right action-background-model",
    );
    family(
        &mut ids,
        "tool.tool-",
        "media library annotations transitions behaviors animations cursor narration audio-fx visual-fx captions",
    );
    family(
        &mut ids,
        "language.",
        "system en de ru es fr pt-BR it pl uk tr nl zh-CN ja ko ar he fa hi",
    );
    family(&mut ids, "selection.", "clear");
    family(&mut ids, "layout.timed.", "open");
    family(&mut ids, "automation.", "open");
    family(&mut ids, "audio_levels.", "retry refresh layout_refresh");
    family(
        &mut ids,
        "audio.",
        "align align.analyze align.cancel align.original align.aligned align.stop align.apply",
    );
    // Source review and the explicit undoable Apply action in Audio Effects.
    family(
        &mut ids,
        "silence.",
        "analyze cancel retry previous next apply mark unmark clear-marked apply-marked",
    );
    family(
        &mut ids,
        "silence.composition.",
        "analyze cancel previous next apply close mark unmark clear-marked apply-marked",
    );
    family(&mut ids, "group.", "main parent close_current");

    // Canvas toolbar/overflow, media tile menus, browser filters/sorting.
    family(
        &mut ids,
        "canvas.",
        "select pan crop zoom.fit zoom.25 zoom.50 zoom.75 zoom.100 zoom.150 zoom.200 safe-areas snap-guides crop.reset",
    );
    family(
        &mut ids,
        "media.",
        "preview.close preview insert remove replace relink filter.all filter.video filter.audio filter.images filter.used filter.unused sort.imported sort.name sort.duration sort.kind sort.reverse",
    );
    // Selected-video proxy panel and media menu; runtime-only editing copies.
    family(
        &mut ids,
        "media.proxy.",
        "generate generate-360 generate-1080 cancel use original remove",
    );
    // Global explicit picker and queue cancellation, independent of tile selection.
    family(&mut ids, "media.proxy.", "batch batch-cancel");
    // Snapping is the action above; the toolbar toggle runs the same operation.
    family(&mut ids, "timeline.", "audio_point.remove close_gap");
    family(
        &mut ids,
        "track.",
        "lock hidden muted magnetic insert_above insert_below remove ducking ducking_settings",
    );
    family(
        &mut ids,
        "speed.",
        "clip.quarter clip.half clip.normal clip.one_half clip.double clip.four clip.eight clip.custom range.double range.four range.eight range.half still.one still.two still.three still.five silence",
    );

    // Base-property key buttons, crop and composition camera controls.
    family(&mut ids, "properties.", "reset");
    for property in ["position", "scale", "rotation", "opacity", "volume"] {
        family(
            &mut ids,
            &format!("properties.{property}.key."),
            "add remove",
        );
    }
    family(&mut ids, "crop.", "Previous Toggle Next");
    family(
        &mut ids,
        "camera.",
        "Open Enable Remove Reset AddKey RemoveKey PreviousKey NextKey TrackFollow TrackFixed CaptionsFollow CaptionsFixed",
    );
    family(
        &mut ids,
        "watermark.",
        "add choose remove show hide anchor-top-left anchor-top-right anchor-bottom-left anchor-bottom-right anchor-center",
    );

    // Visual drawer tiles, property lifecycle buttons and explicitly named presets.
    for operation in ["add", "reset", "remove"] {
        family(
            &mut ids,
            &format!("visual.{operation}.visual-fx-"),
            "chroma-key background-removal color lut mask freeze corners border shadow glow device-frame motion-blur",
        );
    }
    family(&mut ids, "visual.look.", "0 1 2 3 4 5");
    family(&mut ids, "visual.motion-blur.camera.", "include exclude");
    family(&mut ids, "visual.motion-blur.content.", "include exclude");
    family(&mut ids, "visual.background-removal.", "cancel retry");
    family(
        &mut ids,
        "visual.",
        "lut.choose freeze.edit freeze.done freeze.sample",
    );
    family(
        &mut ids,
        "visual.preset.",
        "chroma.green chroma.blue mask.rectangle mask.ellipse mask.normal mask.inverted freeze.rectangle freeze.ellipse device.laptop device.monitor device.phone device.tablet device.browser device.light device.dark",
    );
    family(
        &mut ids,
        "audio.preset.audio-",
        "noise-removal equalizer leveling normalize compressor limiter fade-in fade-out ducking",
    );
    family(
        &mut ids,
        "audio.remove.audio-",
        "noise-removal equalizer leveling normalize compressor limiter",
    );
    family(&mut ids, "audio.pitch.", "reset keep allow");
    family(&mut ids, "audio.channels.", "stereo left right mono");

    // Both-edge drawer presets and explicit entrance/exit property operations.
    family(
        &mut ids,
        "transition.both.",
        "Fade FadeThroughBlack FadeThroughWhite Slide(Left) Push(Left) Wipe(Right) Zoom Iris Blur Cube(Left) PageFlip(Left)",
    );
    for edge in ["start", "end"] {
        family(&mut ids, &format!("transition.{edge}."), "remove");
        family(
            &mut ids,
            &format!("transition.{edge}.transition-"),
            "fade fade-black fade-white slide push wipe zoom iris blur cube page-flip",
        );
    }
    for phase in ["entry", "during", "exit"] {
        for kind in ["fade", "pop", "slide", "typewriter", "pulse", "shake"] {
            family(
                &mut ids,
                "behavior.add.",
                &format!("behavior-{kind}.behavior-{phase}"),
            );
        }
    }
    family(
        &mut ids,
        "motion.",
        "remove_path add_corner_keys remove_corner_keys remove_corners",
    );

    // Nine cursor tiles, independent visibility/removal and non-resetting feedback.
    family(
        &mut ids,
        "cursor.",
        "preset.highlight preset.spotlight preset.magnify preset.clicks preset.target preset.sound preset.smooth preset.larger hide show highlight.remove spotlight.remove magnify.remove clicks.remove",
    );
    family(
        &mut ids,
        "cursor.feedback.",
        "Rings Target SoundOn SoundOff",
    );
    family(
        &mut ids,
        "caption.",
        "delete fade.enable fade.clear fade.durations typewriter.enable typewriter.clear typewriter.duration slide_in.enable slide_in.clear motion.pop motion.grow motion.bounce motion.rise motion.clear",
    );
    family(
        &mut ids,
        "caption.",
        "generate generate.cancel generate.apply",
    );
    family(
        &mut ids,
        "transcript.",
        "save-reviewed open verify-source cancel-verification seek-segment seek-word review-cut correct-text discard-correction range-start range-end preview-range audition-range stop-audition clear-preview remove-saved confirm-removal cancel-removal previous-segment next-segment prepare-captions",
    );
    family(&mut ids, "marker.", "edit remove close copy_chapters");
    family(
        &mut ids,
        "annotation.open.",
        "annotations-callouts annotations-shapes annotations-arrows annotations-effects sketch-category keystroke-category annotations-favorites annotations-visualizers",
    );
    family(
        &mut ids,
        "annotation.",
        "add_text toggle_sketch save_favorite",
    );
    family(&mut ids, "annotation.spectrum_bands.", "8 16 32");
    family(&mut ids, "annotation.waveform_window.", "250 500 1000");
    family(&mut ids, "annotation.spectrum_style.", "bars radial line");
    family(&mut ids, "annotation.spectrum_inner_radius.", "0 25 50 75");
    family(&mut ids, "annotation.", "spectrum_line_fill");
    // Visible preset tile counts are intentional constants, independent of presets().
    for (category, count) in [
        ("annotations-callouts", 6),
        ("annotations-shapes", 8),
        ("annotations-arrows", 6),
        ("annotations-effects", 4),
        ("sketch-category", 3),
        ("annotations-visualizers", 5),
    ] {
        for index in 0..count {
            family(
                &mut ids,
                &format!("annotation.preset.{category}."),
                &index.to_string(),
            );
        }
    }
    family(
        &mut ids,
        "background.",
        "Gradient Radial Flow Waves Stripes Bokeh",
    );
    family(
        &mut ids,
        "context.",
        "
        Library(SaveComposition) Library(SaveEffects) Library(SaveTemplate) Library(Insert)
        Library(ApplyEffects) Library(NewFromTemplate) Library(Rename) Library(Remove)
        Library(Refresh) Library(Cancel) Zoom(Open) Zoom(Fit) Zoom(Remove) Zoom(Suggest)
        AddCaption ImportCaptions ExportSrt ExportVtt GenerateKeystrokes DetachAudio
        Shortcuts ProjectProperties DrawPath EditPath EditCorners FinishMotion
        CursorOriginal CursorArrow CursorRing CursorCrosshair CursorCustom CursorPath
        CursorDeletePoint CursorStartSegment CursorStraighten CursorReset CursorDone
        TrackMatte MediaMatte MatteAlpha MatteAlphaInverted MatteLuma MatteLumaInverted ClearMatte",
    );
    family(&mut ids, "narration.", "start stop refresh mute");
    ids
}

#[test]
fn discrete_editor_inventory_has_exactly_one_registration_for_each_reviewed_operation() {
    let _lock = LANGUAGE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let commands = palette_commands::all();
    let actual: BTreeSet<_> = commands.iter().map(|command| command.stable_id()).collect();
    assert_eq!(actual.len(), commands.len(), "duplicate stable command ID");
    let expected = expected_editor_ids();
    let missing: Vec<_> = expected.difference(&actual).collect();
    let unaudited: Vec<_> = actual.difference(&expected).collect();
    assert!(
        missing.is_empty() && unaudited.is_empty(),
        "missing UI operations: {missing:?}; registrations needing independent review: {unaudited:?}"
    );
}

fn normalized(label: &str) -> String {
    label
        .chars()
        .filter(|c| !matches!(c, '\u{2068}' | '\u{2069}'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn duplicate_labels(labels: impl IntoIterator<Item = (String, String)>) -> Vec<String> {
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, label) in labels {
        groups.entry(normalized(&label)).or_default().push(id);
    }
    groups
        .into_iter()
        .filter(|(_, ids)| ids.len() > 1)
        .map(|(label, ids)| format!("{label}: {ids:?}"))
        .collect()
}

#[test]
fn core_language_labels_are_distinct_searchable_and_keep_their_ids() {
    let _lock = LANGUAGE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let original = ct_i18n::language();
    let mut problems = Vec::new();
    let expected_ids = expected_editor_ids();
    // Literal localized sentinels ensure this is not merely English fallback.
    let sentinels = [
        (
            Language::English,
            [
                "Pan",
                "Lock track",
                "Reset properties",
                "Delete caption",
                "Open parent timeline",
                "Recording Scene Package",
                #[cfg(windows)]
                "Import Scene Package as project…",
                "Shotlist guide…",
                "Guided take session",
            ],
        ),
        (
            Language::German,
            [
                "Verschieben",
                "Spur sperren",
                "Eigenschaften zurücksetzen",
                "Untertitel löschen",
                "Übergeordnete Zeitleiste öffnen",
                "Scene Package für Aufnahmen",
                #[cfg(windows)]
                "Scene Package als Projekt importieren…",
                "Aufnahmeliste…",
                "Geführte Take-Sitzung",
            ],
        ),
        (
            Language::Russian,
            [
                "Перемещение",
                "Заблокировать дорожку",
                "Сбросить свойства",
                "Удалить субтитр",
                "Открыть родительскую временную шкалу",
                "Scene Package с записью",
                #[cfg(windows)]
                "Импортировать Scene Package как проект…",
                "Список съёмки…",
                "Сеанс дублей по плану",
            ],
        ),
    ];
    for (language, names) in sentinels {
        ct_i18n::set_language(language);
        let commands = palette_commands::all();
        let labels: BTreeMap<_, _> = commands
            .iter()
            .map(|command| (command.stable_id(), command.label()))
            .collect();
        if labels.keys().cloned().collect::<BTreeSet<_>>() != expected_ids {
            problems.push(format!("{language:?}: changed command IDs"));
        }
        for (id, name) in [
            "canvas.pan",
            "track.lock",
            "properties.reset",
            "caption.delete",
            "group.parent",
            "action.scene-package-title",
            #[cfg(windows)]
            "action.project-import-title",
            "action.shotlist-title",
            "action.take-session-title",
        ]
        .into_iter()
        .zip(names)
        {
            if labels.get(id).map(|label| normalized(label)) != Some(normalized(name)) {
                problems.push(format!(
                    "{language:?}: {id} expected {name:?}, got {:?}",
                    labels.get(id)
                ));
            }
        }
        for (id, label) in &labels {
            if label.trim().is_empty()
                || label.contains("{$")
                || label.contains("{ $")
                || label.contains('\u{fffd}')
            {
                problems.push(format!(
                    "{language:?}: unresolved/empty label {id}: {label:?}"
                ));
            }
            if !palette_commands::matches(label)
                .iter()
                .any(|found| found.stable_id() == *id)
            {
                problems.push(format!(
                    "{language:?}: exact label cannot find {id}: {label:?}"
                ));
            }
        }
        problems.extend(
            duplicate_labels(labels)
                .into_iter()
                .map(|problem| format!("{language:?}: {problem}")),
        );
    }
    ct_i18n::set_language(original);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn contextual_app() -> EditorApp {
    let mut app = EditorApp::new(
        &egui::Context::default(),
        Settings {
            language: Some(Language::English),
            favorite_annotations: vec![
                Annotation::text("Same favorite"),
                Annotation::text("Same favorite"),
            ],
            recent_projects: vec!["one/Project.ctproj".into(), "two/Project.ctproj".into()],
            ..Settings::default()
        },
        None,
        None,
    );
    let duration = Time::from_seconds(3.0);
    let group_ids = app
        .edit("Inventory fixture", |project| {
            let mut ids = Vec::new();
            for start in [Time::ZERO, duration] {
                let mut clip = Clip::new(
                    start,
                    duration,
                    ClipSource::Group(Box::new(Group::new(Timeline::default()))),
                    Time::ZERO,
                    Some(duration),
                );
                clip.name = Some("Same group".into());
                if start == Time::ZERO {
                    use ct_model::behavior::{Behavior, BehaviorKind, BehaviorPhase};
                    let behavior =
                        Behavior::new(BehaviorKind::Fade, BehaviorPhase::Entry, duration);
                    clip.transform.behaviors = vec![behavior.clone(), behavior];
                    clip.transform.motion_path = Some(ct_model::motion::MotionPath::new(
                        vec![[0.0, 0.0], [10.0, 20.0], [30.0, 40.0]],
                        duration,
                    ));
                }
                ids.push(project.timeline.insert_clip(0, clip)?);
            }
            Ok(ids)
        })
        .expect("valid group fixture");
    for &id in &group_ids {
        ui::groups::open(&mut app, id);
        ui::groups::navigate(&mut app, Vec::new());
    }
    app.state.selection = vec![group_ids[0]];
    app
}

#[test]
fn contextual_targets_with_equal_user_names_remain_distinguishable_in_each_language() {
    let _lock = LANGUAGE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let original = ct_i18n::language();
    let app = contextual_app();
    let mut problems = Vec::new();
    for language in [Language::English, Language::German, Language::Russian] {
        ct_i18n::set_language(language);
        let entries = palette_commands::all_for(&app);
        let mut counts = [0; 5];
        let mut contextual = Vec::new();
        let mut command_ids = BTreeSet::new();
        for (index, entry) in entries.into_iter().enumerate() {
            if let palette_commands::Entry::Command(command) = &entry {
                assert!(
                    command_ids.insert(command.stable_id()),
                    "duplicate contextual command ID"
                );
            }
            let family = match &entry {
                palette_commands::Entry::Recent(_) => {
                    counts[0] += 1;
                    "recent"
                }
                palette_commands::Entry::Favorite(_) => {
                    counts[1] += 1;
                    "favorite"
                }
                palette_commands::Entry::GroupTab(_) => {
                    counts[2] += 1;
                    "group"
                }
                palette_commands::Entry::Command(palette_commands::Command::BehaviorControl(_)) => {
                    counts[3] += 1;
                    "behavior"
                }
                palette_commands::Entry::Command(palette_commands::Command::MotionPoint(_)) => {
                    counts[4] += 1;
                    "motion"
                }
                _ => continue,
            };
            contextual.push((format!("{family}.{index}"), entry.label()));
        }
        assert_eq!(
            counts,
            [2, 4, 4, 2, 3],
            "every contextual item needs its named operation"
        );
        problems.extend(
            duplicate_labels(contextual)
                .into_iter()
                .map(|problem| format!("{language:?}: {problem}")),
        );
    }
    ct_i18n::set_language(original);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
