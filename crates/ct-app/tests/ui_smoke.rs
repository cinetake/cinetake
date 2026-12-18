//! UI smoke tests: drive the editor shell headlessly and render screenshots.
//!
//! Screenshots are written to `target/ui-screens/` for manual review. All scenarios
//! are serialized because the active UI language is process-global.

use ct_app::EditorApp;
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
#[path = "../../../tools/test_support/p4_stream_mux.rs"]
mod p4_stream_mux;
use ct_app::actions::Action;
use ct_app::settings::{Settings, ThemeChoice};
use ct_i18n::Language;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

static UI_SCENARIOS: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[path = "scenarios/audio_stream_choice.rs"]
mod audio_stream_choice;

#[path = "scenarios/audio_stream_choice_extras.rs"]
mod audio_stream_choice_extras;

#[test]
fn audio_stream_choice_generate_keyboard_localized_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    audio_stream_choice_extras::generate_keyboard();
    ct_i18n::set_language(Language::English);
}

#[test]
fn audio_stream_choice_narrow_titles_localized_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    audio_stream_choice_extras::narrow_titles();
    ct_i18n::set_language(Language::English);
}

#[test]
fn audio_stream_choice_stale_popup_and_hide_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    audio_stream_choice_extras::stale_popup();
    ct_i18n::set_language(Language::English);
}

#[test]
fn audio_stream_choice_locked_and_long_source_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    audio_stream_choice_extras::locked_and_long();
    ct_i18n::set_language(Language::English);
}

#[test]
fn audio_stream_choice_existing_properties_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    audio_stream_choice::flow(false);
    ct_i18n::set_language(Language::English);
}

#[test]
fn audio_stream_choice_properties_pointer_history_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    audio_stream_choice::flow(true);
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/caption_generation_video_native.rs"]
mod caption_generation_video_native;

#[test]
#[ignore = "requires owned models, declared public input and adjacent verified helper"]
fn caption_generate_video_global_two_native_localized_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_generation_video_native::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/caption_generation_native.rs"]
mod caption_generation_native;

#[test]
#[ignore = "requires explicitly supplied owned models, public fixture and adjacent verified helper"]
fn caption_generate_native_review_apply_localized_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_generation_native::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/caption_generation.rs"]
mod caption_generation;

#[test]
fn caption_generate_missing_control_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_generation::flow(true);
    ct_i18n::set_language(Language::English);
}

#[test]
fn caption_generate_existing_controls_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_generation::flow(false);
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/terminal_navigation.rs"]
mod terminal_navigation;

#[test]
fn terminal_navigation_exact_max_keyboard_and_button_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    terminal_navigation::flow(
        ct_model::Time::MAX,
        ct_model::Time::MAX,
        ct_model::Time::MAX,
        "max-en",
    );
    ct_i18n::set_language(Language::English);
}

#[test]
fn terminal_navigation_ordinary_keyboard_and_button_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let end = ct_model::Time::from_millis(2000);
    terminal_navigation::flow(
        end,
        ct_model::Time(end.ticks() + 23_520_000),
        ct_model::Time(end.ticks() + 47_040_000),
        "ordinary-en",
    );
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/spectrum_bands.rs"]
mod spectrum_bands;

#[test]
fn spectrum_bands_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    spectrum_bands::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/spectrum_styles.rs"]
mod spectrum_styles;

#[test]
fn spectrum_styles_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    spectrum_styles::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/motion_blur.rs"]
mod motion_blur;

#[test]
fn transform_motion_blur_controls_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    motion_blur::controls_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn transform_motion_blur_pointer_and_lock_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    motion_blur::pointer_and_lock_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn transform_motion_blur_palette_and_scope_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    motion_blur::palette_and_scope_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn transform_motion_blur_drawer_control_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    motion_blur::drawer_control_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn transform_motion_blur_held_selection_owner_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    motion_blur::owners::selection_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn transform_motion_blur_held_document_owner_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    motion_blur::owners::document_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn transform_motion_blur_held_focused_reused_id_owner_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    motion_blur::owners::focused_reused_id_flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/workspace_shell.rs"]
mod workspace_shell;

#[path = "scenarios/right_to_left.rs"]
mod right_to_left;

#[test]
fn right_to_left_arabic_shell_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    right_to_left::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn workspace_shell_responsive_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    workspace_shell::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn composition_camera_motion_blur_option_history_owner_lock_and_refusal_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    motion_blur::camera::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn content_motion_blur_option_history_lock_and_save_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    motion_blur::content::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "../../../tools/test_support/preview_limit.rs"]
mod preview_limit_generated;
#[path = "scenarios/preview_upload_limits.rs"]
mod preview_upload_limits;

#[test]
fn preview_upload_limit_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    preview_upload_limits::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/caption_fade_palette.rs"]
mod caption_fade_palette;

#[path = "scenarios/caption_fade_durations.rs"]
mod caption_fade_durations;

#[test]
fn caption_fade_durations_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_fade_durations::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/preview_proxy.rs"]
mod preview_proxy;

#[path = "scenarios/preview_proxy_alpha.rs"]
mod preview_proxy_alpha;
#[path = "../../../tools/test_support/proxy_alpha.rs"]
mod proxy_alpha_generated;

#[test]
fn alpha_preview_proxy_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    preview_proxy_alpha::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn preview_proxy_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    preview_proxy::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/media_preview_resize.rs"]
mod media_preview_resize;

#[test]
fn media_preview_resize_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    media_preview_resize::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/recording_drawings.rs"]
mod recording_drawings;

#[path = "scenarios/freehand_pen.rs"]
mod freehand_pen;

#[test]
fn editable_freehand_pen_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    freehand_pen::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn editable_recording_drawings_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    recording_drawings::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/caption_animation.rs"]
mod caption_animation;

#[test]
fn caption_animation_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_animation::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/caption_fade_timing.rs"]
mod caption_fade_timing;

#[test]
fn caption_fade_timing_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_fade_timing::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/source_reload.rs"]
mod source_reload;

#[test]
fn source_reload_acceptance_scenario() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    source_reload::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/audio_source_selector.rs"]
mod audio_source_selector;

#[test]
fn audio_source_selector_bars_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    audio_source_selector::flow(audio_source_selector::Kind::Bars);
    ct_i18n::set_language(Language::English);
}

#[test]
fn audio_source_selector_waveform_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    audio_source_selector::flow(audio_source_selector::Kind::Waveform);
    ct_i18n::set_language(Language::English);
}

#[test]
fn audio_source_selector_spectrum_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    audio_source_selector::flow(audio_source_selector::Kind::Spectrum);
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/audio_spectrum.rs"]
mod audio_spectrum;

#[test]
fn audio_spectrum_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    audio_spectrum::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/audio_waveform.rs"]
mod audio_waveform;

#[test]
fn audio_waveform_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    audio_waveform::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/silence_navigation.rs"]
mod silence_navigation;

#[test]
fn silence_navigation_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    silence_navigation::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/range_handles.rs"]
mod range_handles;

#[test]
fn timeline_range_handles_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    range_handles::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn timeline_range_handles_geometry_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    range_handles::geometry_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn timeline_range_handles_quiet_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    range_handles::quiet_flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/silence_batch.rs"]
mod silence_batch;

#[test]
fn silence_batch_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    silence_batch::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/silence_cuts.rs"]
mod silence_cuts;

#[test]
fn silence_cuts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    silence_cuts::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/silence_review.rs"]
mod silence_review;

#[test]
fn silence_review_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    silence_review::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/audio_levels.rs"]
mod audio_levels;

#[test]
fn audio_level_bars_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    audio_levels::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/media_drawer.rs"]
mod media_drawer;

#[test]
fn media_drawer_empty_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    media_drawer::empty_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn media_drawer_populated_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    media_drawer::populated_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn media_drawer_missing_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    media_drawer::missing_flow();
    ct_i18n::set_language(Language::English);
}

#[cfg(windows)]
#[path = "scenarios/recording_finishing.rs"]
mod recording_finishing;

#[cfg(windows)]
#[path = "scenarios/recording_starting.rs"]
mod recording_starting;

#[cfg(windows)]
#[path = "scenarios/recording_hook_errors.rs"]
mod recording_hook_errors;

#[cfg(windows)]
#[test]
fn recording_source_gallery_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    recording_finishing::source_gallery_flow();
}

#[cfg(windows)]
#[test]
fn recording_finishing_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    recording_finishing::flow();
    recording_finishing::window_picker_flow();
    recording_finishing::missing_window_flow();
    recording_starting::flow();
    recording_hook_errors::flow();
}

#[path = "scenarios/autosave_recovery.rs"]
mod autosave_recovery;

#[test]
fn autosave_recovery_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    autosave_recovery::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/narration_portable.rs"]
mod narration_portable;

#[test]
fn portable_narration_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    narration_portable::missing_device_flow();
    narration_portable::synthetic_take_flow();
    narration_portable::partial_source_fault_flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/locales.rs"]
mod locales;

#[test]
fn block3d_locale_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    locales::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/palette_canvas_media.rs"]
mod palette_canvas_media;
#[path = "scenarios/palette_context_targets.rs"]
mod palette_context_targets;
#[path = "scenarios/palette_effect_lifecycle.rs"]
mod palette_effect_lifecycle;
#[path = "scenarios/palette_recording.rs"]
mod palette_recording;
#[path = "scenarios/palette_timeline_speed.rs"]
mod palette_timeline_speed;
#[path = "scenarios/palette_transition_edges.rs"]
mod palette_transition_edges;

#[test]
fn block3c_palette_transition_edge_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    palette_transition_edges::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn block3c_palette_context_target_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    palette_context_targets::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn block3c_palette_recording_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    palette_recording::recorder_flow();
    palette_recording::narration_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn block3c_palette_effect_lifecycle_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    palette_effect_lifecycle::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn block3c_palette_timeline_speed_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    palette_timeline_speed::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn block3c_palette_canvas_media_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    palette_canvas_media::canvas_flow();
    palette_canvas_media::media_flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/composition_camera.rs"]
mod composition_camera;

#[test]
fn block3b_camera_entry_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    composition_camera::activation_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn block3b_camera_palette_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    composition_camera::palette_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn block3b_camera_editing_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    composition_camera::controls_flow();
    composition_camera::gestures_flow();
    composition_camera::source_points_flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/advanced_export.rs"]
mod advanced_export;
#[path = "scenarios/batch_export.rs"]
mod batch_export;
#[path = "scenarios/canvas_tools.rs"]
mod canvas_tools;
#[path = "scenarios/click_feedback.rs"]
mod click_feedback;
#[path = "scenarios/clip_links.rs"]
mod clip_links;
#[path = "scenarios/crop_keyframes.rs"]
mod crop_keyframes;
#[path = "scenarios/cursor_edit.rs"]
mod cursor_edit;
#[path = "scenarios/duplication.rs"]
mod duplication;
#[path = "scenarios/filmstrips.rs"]
mod filmstrips;
#[path = "scenarios/fullscreen_preview.rs"]
mod fullscreen_preview;
#[path = "scenarios/groups.rs"]
mod groups;
#[path = "scenarios/image_sequence.rs"]
mod image_sequence;
#[path = "scenarios/library.rs"]
mod library;
#[path = "scenarios/marker_list.rs"]
mod marker_list;

#[test]
fn marker_list_virtualization_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::virtualization();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_list_flag_reveal_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::late_flag_reveal();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_list_stable_identity_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::stable_row_identity();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_hidden_fonts_later_line_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::hidden_fonts_later_line();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_hidden_fonts_collapsed_properties_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::hidden_fonts_collapsed_properties();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_hidden_fonts_overscan_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::hidden_fonts_overscan();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_hidden_fonts_editor_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::hidden_fonts_editor();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_content_fonts_disabled_editor_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::content_fonts_disabled_editor();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_content_fonts_window_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::content_fonts_window();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_content_fonts_properties_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::content_fonts_properties();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_content_fonts_editor_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::content_fonts_editor();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_content_fonts_tooltips_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::content_fonts_tooltips();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/envelope_contrast.rs"]
mod envelope_contrast;
#[path = "scenarios/markers.rs"]
mod markers;
#[path = "scenarios/media_browser.rs"]
mod media_browser;
#[path = "scenarios/media_replace.rs"]
mod media_replace;
#[path = "scenarios/motion.rs"]
mod motion;
#[path = "scenarios/palette_commands.rs"]
mod palette_commands;
#[path = "scenarios/palette_context.rs"]
mod palette_context;
#[path = "scenarios/preferences.rs"]
mod preferences;
#[path = "scenarios/project_format.rs"]
mod project_format;
#[path = "scenarios/project_package.rs"]
mod project_package;
#[path = "scenarios/project_theme.rs"]
mod project_theme;
#[path = "scenarios/quick_layout.rs"]
mod quick_layout;
#[path = "scenarios/recording_markers.rs"]
mod recording_markers;
#[path = "scenarios/recording_recovery.rs"]
mod recording_recovery;
#[cfg(windows)]
#[path = "scenarios/recording_region.rs"]
mod recording_region;
#[path = "scenarios/recording_tracks.rs"]
mod recording_tracks;
#[path = "scenarios/shortcuts.rs"]
mod shortcuts;
#[path = "scenarios/templates.rs"]
mod templates;
#[path = "scenarios/track_name_fonts.rs"]
mod track_name_fonts;
#[path = "scenarios/track_settings.rs"]
mod track_settings;

#[test]
fn track_name_fonts_header_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    track_name_fonts::header();
    ct_i18n::set_language(Language::English);
}

#[test]
fn track_name_fonts_editor_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    track_name_fonts::editor();
    ct_i18n::set_language(Language::English);
}
#[path = "scenarios/transitions_extended.rs"]
mod transitions_extended;

#[path = "scenarios/captions.rs"]
mod captions;

#[path = "ui_smoke/callouts.rs"]
mod callouts;
#[path = "scenarios/mattes.rs"]
mod mattes;

fn harness(language: Language, theme: ThemeChoice) -> Harness<'static, Option<EditorApp>> {
    harness_with_playback(language, theme, true)
}

fn harness_with_playback(
    language: Language,
    theme: ThemeChoice,
    playback: bool,
) -> Harness<'static, Option<EditorApp>> {
    let settings = Settings {
        language: Some(language),
        theme,
        ..Settings::default()
    };
    // One wgpu device shared by the test renderer and the app's compositor, like eframe.
    let render_state = egui_kittest::wgpu::create_render_state(
        egui_kittest::wgpu::default_wgpu_setup(),
        Default::default(),
    );
    let gpu = render_state.clone();
    let frame_gpu = gpu.clone();
    Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .with_step_dt(FRAME.as_secs_f32())
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            render_state,
        ))
        .build_ui_state(
            move |ui, app: &mut Option<EditorApp>| {
                let app = app.get_or_insert_with(|| {
                    if playback {
                        EditorApp::new(ui.ctx(), settings.clone(), None, Some(gpu.clone()))
                    } else {
                        EditorApp::new_without_playback(
                            ui.ctx(),
                            settings.clone(),
                            None,
                            Some(gpu.clone()),
                        )
                    }
                });
                app.show(ui);
                // Synthetic input steps have no swapchain to bound frames in
                // flight. Finish this composition frame before submitting the
                // next; otherwise software adapters accumulate hundreds of frames
                // before a screenshot. Keep kittest's existing ten-second limit.
                let submitted = frame_gpu.queue.submit(std::iter::empty());
                frame_gpu
                    .device
                    .poll(eframe::egui_wgpu::wgpu::PollType::Wait {
                        submission_index: Some(submitted),
                        timeout: Some(std::time::Duration::from_secs(10)),
                    })
                    .expect("the current UI composition frame must complete");
            },
            None,
        )
}

/// The frame time the harness tells egui (kittest's default), which egui takes off
/// every repaint delay.
const FRAME: std::time::Duration = std::time::Duration::from_millis(250);

/// [`Harness::run`] (frames until the UI asks for no more, at most a few) that waits for
/// what asks for frames in its own time: work on other threads that asks for one each
/// time it delivers (decoded frames, media being read, an export), which a busy machine
/// spreads over more frames than `run` allows, and a notice running out (in the last
/// frame's time of its life egui turns its repaint into one at once, so it asks for
/// frames until it is gone). While the app waits for such things, this tries again; a
/// UI that keeps asking for frames once it waits for nothing fails as with `run`.
trait RunIdle {
    fn run_idle(&mut self);
}

impl RunIdle for Harness<'static, Option<EditorApp>> {
    #[track_caller]
    fn run_idle(&mut self) {
        let start = std::time::Instant::now();
        loop {
            let Err(err) = self.try_run() else {
                return;
            };
            let waiting = self.state().as_ref().is_some_and(waits);
            if !waiting || start.elapsed().as_secs() >= 20 {
                // egui reports the causes of the frame before the last one; one more
                // frame shows what asked for the last one.
                self.step();
                // A final background publication may have requested the previous
                // frame just as its consumer stopped waiting. Reuse this existing
                // diagnostic step only if it actually reached kittest's idle
                // condition; persistent repainting still fails at the same limit.
                let settled = self
                    .output()
                    .viewport_output
                    .get(&egui::ViewportId::ROOT)
                    .is_some_and(|output| output.repaint_delay != std::time::Duration::ZERO)
                    && !self.ctx.has_pending_images()
                    && !self.state().as_ref().is_some_and(waits);
                if !waiting && settled && start.elapsed().as_secs() < 20 {
                    return;
                }
                let last = self.ctx.repaint_causes();
                panic!("{err}\nThe last frame was asked for by: {last:#?}");
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}

/// Whether the app waits for something that asks for frames in its own time (see
/// [`RunIdle`]).
fn waits(a: &EditorApp) -> bool {
    if a.silence_review.phase() == ct_app::silence_review::Phase::Pending {
        return true;
    }
    a.state.notice.is_some()
        || a.composition_levels.is_waiting()
        || !a.player.frames_ready()
        || a.player.is_settling()
        || a.media.is_busy()
        || a.media.is_settling()
        || a.filmstrips.is_busy()
        || a.state.library.is_saving()
        || a.state.media_replace.is_busy()
        || a.state.image_sequence.is_busy()
        || a.state.project_package.is_busy()
        || a.state.preferences.is_busy()
        || a.state.preferences.is_settling()
        || a.state.recorder_region.is_settling()
        || a.recording_recovery
            .as_ref()
            .is_some_and(|state| state.is_busy() || state.is_settling())
        || a.state
            .batch_export
            .as_ref()
            .is_some_and(|state| state.is_running())
        || a.preview.is_some()
        || a.state
            .export_run
            .as_ref()
            .is_some_and(|run| !run.is_finished())
}

fn app<'a>(h: &'a mut Harness<'static, Option<EditorApp>>) -> &'a mut EditorApp {
    h.state_mut()
        .as_mut()
        .expect("app is created on the first frame")
}

fn screenshot(h: &mut Harness<'static, Option<EditorApp>>, name: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-screens");
    std::fs::create_dir_all(&dir).unwrap();
    // Adapter creation already succeeded; a failed render is a failed check.
    h.render()
        .unwrap_or_else(|error| panic!("screenshot {name}: {error}"))
        .save(dir.join(format!("{name}.png")))
        .unwrap();
}

#[test]
fn mixed_dpi_canvas_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    canvas_tools::dpi_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn cursor_zoom_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    cursor_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
#[cfg(windows)]
fn block3_recording_region_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    recording_region::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn block1_motion_feedback_scenarios() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    crop_keyframes::flow();
    transitions_extended::flow();
    click_feedback::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn block2_preferences_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    preferences::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn block2_recovery_scenarios() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    recording_recovery::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn phase10d_review_scenarios() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    filmstrips::flow();
    fullscreen_preview::flow();
    recording_markers::flow();
    recording_tracks::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn phase10d_editing_scenarios() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    canvas_tools::flow();
    track_settings::flow();
    markers::flow();
    image_sequence::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn phase10d_scenarios() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    project_format::flow();
    clip_links::flow();
    duplication::flow();
    media_browser::flow();
    advanced_export::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn matte_workflow_scenarios() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    mattes::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn editor_shell_scenarios() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    // English, dark: main window.
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    h.get_by_label("File");
    h.get_by_label("Track 1");
    // Icon-only controls are named for screen readers and UI Automation.
    assert!(h.get_all_by_label_contains("Undo").count() >= 1);
    h.get_by_label("Snapping");
    h.get_by_label("Timeline zoom");
    h.get_by_label("Select");
    h.get_by_label("Zoom");
    assert!(h.get_all_by_label("Mute track").count() >= 1);
    screenshot(&mut h, "01-main-dark-en");

    // Command palette via Ctrl+K, filtered by a query.
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    assert!(
        app(&mut h).state.palette.is_some(),
        "Ctrl+K opens the palette"
    );
    app(&mut h).state.palette.as_mut().unwrap().query = Action::ToggleTheme.label();
    h.run_idle();
    screenshot(&mut h, "02-palette-en");
    h.key_press(Key::Enter);
    h.run_idle();
    assert!(
        app(&mut h).state.palette.is_none(),
        "Enter runs the action and closes"
    );
    assert!(
        !h.ctx.global_style().visuals.dark_mode,
        "the palette ran 'Toggle Light/Dark Theme'"
    );
    screenshot(&mut h, "03-main-light-en");

    // Single-key shortcut: Right arrow steps one frame.
    let before = app(&mut h).state.playhead;
    h.key_press(Key::ArrowRight);
    h.run_idle();
    assert!(app(&mut h).state.playhead > before);

    // German UI with the tool drawer switched to another tool.
    let mut h = harness(Language::German, ThemeChoice::Dark);
    h.run_idle();
    h.get_by_label("Datei");
    app(&mut h).state.active_tool = ct_app::ui::tools::Tool::Annotations;
    h.run_idle();
    screenshot(&mut h, "04-main-dark-de");

    // Russian UI with preferences open.
    let mut h = harness(Language::Russian, ThemeChoice::Dark);
    h.run_idle();
    h.get_by_label("Файл");
    app(&mut h).state.run(Action::Preferences);
    h.run_idle();
    h.run_idle();
    screenshot(&mut h, "05-preferences-ru");

    // Japanese UI (CJK fonts) with the About dialog.
    let mut h = harness(Language::Japanese, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).state.run(Action::About);
    h.run_idle();
    h.run_idle();
    screenshot(&mut h, "06-about-ja");

    // The About dialog points to the companion product with a named link.
    for (language, name) in [
        (Language::English, "06-about-companion-en"),
        (Language::German, "06-about-companion-de"),
        (Language::Russian, "06-about-companion-ru"),
    ] {
        let mut h = harness(language, ThemeChoice::Dark);
        h.run_idle();
        app(&mut h).state.run(Action::About);
        h.run_idle();
        h.run_idle();
        // egui 0.36 exposes hyperlinks with the label role; the node is still named
        // and clickable.
        let link = h.get_by_label(ct_app::ui::about::companion_link_text());
        assert!(h.ctx.viewport_rect().contains_rect(link.rect()));
        assert!(
            link.accesskit_node()
                .data()
                .supports_action(egui::accesskit::Action::Click)
        );
        h.get_by_label_contains(ct_brand::COMPANION_NAME);
        screenshot(&mut h, name);
    }

    // Chinese and Korean main windows (CJK baseline alignment).
    for (language, name) in [
        (Language::ChineseSimplified, "07-main-zh"),
        (Language::Korean, "08-main-ko"),
    ] {
        let mut h = harness(language, ThemeChoice::Dark);
        h.run_idle();
        h.run_idle();
        screenshot(&mut h, name);
    }

    media_bin_and_preview();
    timeline_editing();
    canvas_and_playback();
    annotations_flow();
    transitions_flow();
    visual_fx_flow();
    scene_flow();
    audio_flow();
    speed_flow();
    freeze_region_flow();
    captions::flow();
    callouts::run();
    motion::flow();
    groups::flow();
    library::flow();
    #[cfg(windows)]
    recorder_flow();
    #[cfg(windows)]
    capture_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn paste_after_relink_decodes_screen_and_microphone_after_reopen() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    media_replace::clipboard_relink();
    ct_i18n::set_language(Language::English);
}

#[test]
fn project_and_media_drop_keeps_the_batch_with_its_destination() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    media_replace::mixed_drop();
    ct_i18n::set_language(Language::English);
}

#[test]
fn project_reuse_scenarios() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    media_replace::flow();
    project_theme::flow();
    templates::flow();
    project_package::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn workflow_completion_scenarios() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    quick_layout::flow();
    shortcuts::flow();
    cursor_edit::flow();
    palette_commands::flow();
    palette_context::flow();
    batch_export::flow();
    ct_i18n::set_language(Language::English);
}

fn generate_fixture(name: &str, args: &[&str]) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("app-fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join(name);
    if !out.exists() {
        let ffmpeg = ffmpeg_tools::tool("ffmpeg");
        let status = std::process::Command::new(ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(args)
            .arg(&out)
            .status()
            .unwrap();
        assert!(status.success(), "generating {name}");
    }
    out
}

/// Existing editing scenarios explicitly keep the original recording layout.
fn keep_recording_layout(h: &mut Harness<'static, Option<EditorApp>>) {
    assert!(app(h).state.quick_layout.is_some());
    h.run_steps(2);
    h.get_by_label("Keep recording layout").click();
    h.run_idle();
    assert!(app(h).state.quick_layout.is_none());
}

/// Runs frames until `done` holds (background workers need real time).
fn run_until(
    h: &mut Harness<'static, Option<EditorApp>>,
    mut done: impl FnMut(&EditorApp) -> bool,
) {
    let start = std::time::Instant::now();
    loop {
        h.step();
        if done(app(h)) {
            // One more frame so the UI reflects the state (spinners may keep repainting).
            h.step();
            return;
        }
        assert!(start.elapsed().as_secs() < 20, "timed out");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn media_bin_and_preview() {
    let clip = generate_fixture(
        "demo.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1280x720:r=30:d=6",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=330:sample_rate=48000:duration=6",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ],
    );
    let music = generate_fixture(
        "music.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=220:sample_rate=44100:duration=4,volume=4",
        ],
    );
    let image = generate_fixture(
        "logo.png",
        &[
            "-f",
            "lavfi",
            "-i",
            "mandelbrot=s=640x360",
            "-frames:v",
            "1",
        ],
    );
    let broken = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("app-fixtures/notes.txt");
    std::fs::write(&broken, "not media").unwrap();

    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![clip, music, image, broken]);
    run_until(&mut h, |a| {
        !a.media.is_busy()
            && a.media.entries().iter().all(|e| {
                e.status != ct_app::media_library::EntryStatus::Ready
                    || e.kind() == Some(ct_model::MediaKind::Audio) && e.waveform.is_some()
                    || e.thumbnail.is_some()
            })
    });
    let entries = app(&mut h).media.entries();
    assert_eq!(entries.len(), 4);
    assert!(matches!(
        entries[3].status,
        ct_app::media_library::EntryStatus::Failed(_)
    ));
    let clip_id = entries[0].id;
    app(&mut h).state.selected_media = Some(clip_id);
    h.run_idle();
    screenshot(&mut h, "09-media-bin");

    let ctx = h.ctx.clone();
    app(&mut h).open_preview(&ctx, clip_id);
    run_until(&mut h, |a| {
        a.preview.as_ref().is_some_and(|p| p.texture().is_some())
    });
    app(&mut h)
        .preview
        .as_mut()
        .unwrap()
        .player_mut()
        .seek(ct_model::Time::from_seconds(2.5));
    run_until(&mut h, |a| {
        a.preview.as_ref().unwrap().player().position() == ct_model::Time::from_seconds(2.5)
    });
    std::thread::sleep(std::time::Duration::from_millis(200));
    h.run_idle();
    screenshot(&mut h, "10-preview-video");

    let music_id = app(&mut h).media.entries()[1].id;
    app(&mut h).open_preview(&ctx, music_id);
    h.run_idle();
    screenshot(&mut h, "11-preview-audio");
}

fn timeline_editing() {
    use ct_model::Time;
    let secs = Time::from_seconds;
    let clip = generate_fixture(
        "demo.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1280x720:r=30:d=6",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=330:sample_rate=48000:duration=6",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ],
    );
    let image = generate_fixture(
        "logo.png",
        &[
            "-f",
            "lavfi",
            "-i",
            "mandelbrot=s=640x360",
            "-frames:v",
            "1",
        ],
    );

    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![clip, image]);
    run_until(&mut h, |a| {
        a.project().media.len() == 2 && a.media.entries().iter().all(|e| e.thumbnail.is_some())
    });
    let id_of = |a: &EditorApp, name: &str| {
        a.project()
            .media
            .iter()
            .find(|m| m.name == name)
            .unwrap()
            .id
    };
    let video = id_of(app(&mut h), "demo.mp4");
    let still = id_of(app(&mut h), "logo.png");

    let a = app(&mut h);
    let first = a.add_media_to_timeline(video, 0, Time::ZERO).unwrap();
    a.add_media_to_timeline(still, 1, secs(2.0)).unwrap();
    // Dropping onto an occupied spot creates a new track.
    a.add_media_to_timeline(still, 1, secs(3.0)).unwrap();
    assert_eq!(a.project().timeline.tracks.len(), 3);
    h.run_idle();

    // Split everything under the playhead, then undo/redo.
    let a = app(&mut h);
    a.state.selection.clear();
    a.state.playhead = secs(4.0);
    a.state.run(Action::Split);
    h.run_idle();
    let counts = |a: &EditorApp| {
        a.project()
            .timeline
            .tracks
            .iter()
            .map(|t| t.clips.len())
            .collect::<Vec<_>>()
    };
    assert_eq!(counts(app(&mut h)), vec![2, 2, 2]);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(counts(app(&mut h)), vec![1, 1, 1]);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(counts(app(&mut h)), vec![2, 2, 2]);

    // Ripple delete the first half of the video: the rest moves to 0.
    let a = app(&mut h);
    a.state.selection = vec![first];
    a.state.run(Action::RippleDelete);
    h.run_idle();
    let track0: Vec<(Time, Time)> = app(&mut h).project().timeline.tracks[0]
        .clips
        .iter()
        .map(|c| (c.start, c.end()))
        .collect();
    assert_eq!(track0, vec![(Time::ZERO, secs(2.0))]);

    // Drag the remaining video clip 1 s to the right with the mouse.
    app(&mut h).state.timeline.snapping = false;
    h.run_idle();
    let (clip_id, pps, from) = {
        let a = app(&mut h);
        let clip = &a.project().timeline.tracks[0].clips[0];
        let pps = a.state.timeline.pixels_per_second;
        (clip.id, pps, a.state.timeline.screen_pos(secs(1.0), 0, 3))
    };
    let to = from + egui::vec2(pps, 0.0);
    // While the button is held the timeline repaints continuously: use step().
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    for step in 1..=5 {
        h.hover_at(from + (to - from) * (step as f32 / 5.0));
        h.step();
    }
    h.drop_at(to);
    h.step();
    h.run_idle();
    let moved = app(&mut h).project().timeline.clip(clip_id).unwrap().start;
    assert!(
        (moved.as_seconds() - 1.0).abs() < 0.05,
        "clip moved to {moved:?}"
    );
    screenshot(&mut h, "12-timeline");
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline.clip(clip_id).unwrap().start,
        Time::ZERO,
        "the drag is one undo step"
    );

    // Save and reopen.
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("app-fixtures/test.ctproj");
    let a = app(&mut h);
    assert!(a.doc.is_dirty());
    assert!(a.save_to(&path));
    assert!(!a.doc.is_dirty());
    let saved = a.project().clone();
    a.perform(ct_app::app::Pending::NewProject);
    assert!(
        a.project()
            .timeline
            .tracks
            .iter()
            .all(|t| t.clips.is_empty())
    );
    a.perform(ct_app::app::Pending::Open(Some(path)));
    assert_eq!(a.project(), &saved);
    assert!(!a.doc.is_dirty());
    // The reopened project's thumbnails are regenerated in the background.
    run_until(&mut h, |a| {
        a.media.entries().iter().all(|e| e.thumbnail.is_some())
    });
}

fn canvas_and_playback() {
    use ct_model::Time;
    let clip = generate_fixture(
        "demo.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1280x720:r=30:d=6",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=330:sample_rate=48000:duration=6",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ],
    );
    let image = generate_fixture(
        "logo.png",
        &[
            "-f",
            "lavfi",
            "-i",
            "mandelbrot=s=640x360",
            "-frames:v",
            "1",
        ],
    );
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![clip, image]);
    run_until(&mut h, |a| a.project().media.len() == 2);
    let id_of = |a: &EditorApp, name: &str| {
        a.project()
            .media
            .iter()
            .find(|m| m.name == name)
            .unwrap()
            .id
    };
    let video = id_of(app(&mut h), "demo.mp4");
    let still = id_of(app(&mut h), "logo.png");
    let a = app(&mut h);
    a.add_media_to_timeline(video, 0, Time::ZERO).unwrap();
    let logo = a.add_media_to_timeline(still, 1, Time::ZERO).unwrap();
    // Picture-in-picture: the logo at 40 % in the top-right corner.
    a.edit("Place logo", |p| {
        let r = p.timeline.find(logo).ok_or(ct_model::EditError::NotFound)?;
        let c = &mut p.timeline.tracks[r.track].clips[r.index];
        c.transform.scale.value = 0.4;
        c.transform.position.value = [560.0, -280.0];
        c.transform.rotation.value = -8.0;
        Ok(())
    });
    a.state.selection = vec![logo];
    a.state.playhead = Time::from_seconds(2.5);
    run_until(&mut h, |a| a.player.frames_ready());
    std::thread::sleep(std::time::Duration::from_millis(100));
    h.step();
    h.step();
    screenshot(&mut h, "13-canvas");

    // Drag the logo on the canvas: 50 screen points to the left.
    let start = {
        let a = app(&mut h);
        let clip = a.project().timeline.clip(logo).unwrap();
        let pl = ct_engine::composition::placement(a.project(), clip, 1, a.state.playhead).unwrap();
        let [x, y] = pl.full_transform.apply(0.5, 0.5);
        (x, y)
    };
    // Canvas -> screen: find the canvas rect from a known layout (centre of the stage).
    let to_screen = |h: &mut Harness<'static, Option<EditorApp>>, p: (f32, f32)| {
        let a = app(h);
        let canvas = a.canvas_size();
        let rect = a.state.canvas.last_view;
        let s = rect.width() / canvas[0] as f32;
        egui::pos2(rect.left() + p.0 * s, rect.top() + p.1 * s)
    };
    let from = to_screen(&mut h, start);
    let to = from - egui::vec2(50.0, 0.0);
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    for i in 1..=5 {
        h.hover_at(from + (to - from) * (i as f32 / 5.0));
        h.step();
    }
    h.drop_at(to);
    h.step();
    h.step();
    let moved = app(&mut h)
        .project()
        .timeline
        .clip(logo)
        .unwrap()
        .transform
        .position
        .value;
    let scale = {
        let a = app(&mut h);
        a.state.canvas.last_view.width() / a.canvas_size()[0] as f32
    };
    assert!(
        (moved[0] - (560.0 - 50.0 / scale)).abs() < 2.0,
        "moved to {moved:?}"
    );
    app(&mut h).state.run(Action::Undo);
    h.step();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .clip(logo)
            .unwrap()
            .transform
            .position
            .value,
        [560.0, -280.0]
    );

    // Timeline playback advances the playhead (in its own time on a busy machine).
    app(&mut h).state.run(Action::PlayPause);
    let started = std::time::Instant::now();
    while app(&mut h).state.playhead <= Time::from_seconds(2.6) {
        assert!(
            started.elapsed().as_secs() < 20,
            "playhead {:?}",
            app(&mut h).state.playhead
        );
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    app(&mut h).state.run(Action::PlayPause);
    h.step();

    // Export dialog: export a short selection to MP4.
    let a = app(&mut h);
    a.state.timeline.range = Some((Time::from_seconds(1.0), Time::from_seconds(2.0)));
    a.state.run(Action::Export);
    // Action runs at the end of a frame; a new modal measures itself for one frame.
    for _ in 0..3 {
        h.step();
    }
    screenshot(&mut h, "14-export-dialog");
    let out = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("app-fixtures/export.mp4");
    let _ = std::fs::remove_file(&out);
    {
        let a = app(&mut h);
        let dialog = a.state.export_dialog.as_mut().expect("dialog is open");
        dialog.path = out.clone();
    }
    // Enter confirms the dialog.
    h.key_press(Key::Enter);
    h.step();
    assert!(
        app(&mut h).state.export_run.is_some(),
        "Enter starts the export"
    );
    run_until(&mut h, |a| {
        a.state.export_run.as_ref().is_some_and(|r| r.is_finished())
    });
    screenshot(&mut h, "15-export-done");
    let info = ct_media::probe(&out).unwrap();
    assert!(
        (info.duration.as_seconds() - 1.0).abs() < 0.1,
        "{:?}",
        info.duration
    );
    assert_eq!(info.video[0].width, 1920);
}

/// Recorder dialog, countdown bar (cancelled before capturing) and the import of a
/// finished recording (simulated with a file that has the recorder's stream layout).
#[cfg(windows)]
fn recorder_flow() {
    use ct_model::media::stream_title;
    use ct_model::{Clip, ClipSource, Time};

    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).state.run(Action::Record);
    for _ in 0..3 {
        h.step();
    }
    assert!(
        app(&mut h).state.recorder_dialog.is_some(),
        "Record opens the dialog"
    );
    screenshot(&mut h, "16-recorder-dialog");
    {
        // The webcam can be switched on only when there is a camera.
        use egui_kittest::kittest::NodeT;
        let dialog = app(&mut h).state.recorder_dialog.as_ref().unwrap();
        let has_cameras = dialog.has_cameras();
        let toggle = h.get_by_label_contains("Webcam");
        assert_eq!(toggle.accesskit_node().is_disabled(), !has_cameras);
        if !has_cameras {
            h.get_by_label("No camera found");
        }
    }

    h.get_by_label_contains("Start recording").click();
    h.step();
    h.step();
    assert!(app(&mut h).recording.is_some(), "the countdown is running");
    assert!(app(&mut h).state.recorder_dialog.is_none());
    screenshot(&mut h, "17-recording-countdown");
    h.get_by_label("Cancel").click();
    h.step();
    h.step();
    assert!(app(&mut h).recording.is_none(), "Cancel ends the countdown");

    // A loud voice and quiet system audio, so that their waveforms differ.
    let recording = generate_fixture(
        "Recording streams.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1280x720:r=30:d=3",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=3,volume=4",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=880:sample_rate=48000:duration=3",
            "-map",
            "0:v",
            "-map",
            "1:a",
            "-map",
            "2:a",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-metadata:s:v:0",
            &format!("title={}", stream_title::SCREEN),
            "-metadata:s:a:0",
            &format!("title={}", stream_title::MICROPHONE),
            "-metadata:s:a:1",
            &format!("title={}", stream_title::SYSTEM_AUDIO),
            "-shortest",
        ],
    );
    let cursor = recording.with_extension(ct_brand::CURSOR_EXT);
    std::fs::write(&cursor, "").unwrap();

    // The lowest track is magnetic and ends at 2 s, the track above ends at 5 s: the
    // screen is packed to 2 s and the microphone must start there too.
    let color = |seconds: f64| {
        Clip::new(
            Time::ZERO,
            Time::from_seconds(seconds),
            ClipSource::Color([90, 90, 90, 255]),
            Time::ZERO,
            None,
        )
    };
    app(&mut h).edit("Clips", |p| {
        p.timeline.insert_clip(0, color(2.0))?;
        p.timeline.insert_clip(1, color(5.0))?;
        p.timeline.set_magnetic(0, true)
    });
    app(&mut h).import_recording(recording.clone(), cursor.clone());
    // The recording is placed once its media is read, including its markers.
    run_until(&mut h, |a| {
        a.project()
            .timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .any(|clip| clip.source.media_id().is_some())
    });
    keep_recording_layout(&mut h);
    let a = app(&mut h);
    let item = &a.project().media[0];
    assert_eq!(item.cursor.as_deref(), Some(cursor.as_path()));
    let timeline = &a.project().timeline;
    let [screen, voice, system_clip] = a.state.selection[..] else {
        panic!(
            "screen, voice and system audio clips selected: {:?}",
            a.state.selection
        );
    };
    let placed = |id| (timeline.find(id).unwrap().track, timeline.clip(id).unwrap());
    let streams = |clip: &Clip| match clip.source {
        ClipSource::Media {
            video_stream,
            audio_stream,
            ..
        } => (video_stream, audio_stream),
        _ => panic!("media clip expected"),
    };
    let system = item.info.audio[1].index;
    let microphone = item.info.audio[0].index;
    let (screen_track, screen) = placed(screen);
    let (voice_track, voice) = placed(voice);
    let (system_track, system_clip) = placed(system_clip);
    assert_eq!(screen_track, 0);
    assert_eq!(
        streams(screen),
        (Some(item.info.video[0].index), None),
        "the screen picture alone"
    );
    assert_eq!(
        streams(voice),
        (None, Some(microphone)),
        "microphone on its own clip"
    );
    assert_eq!(
        streams(system_clip),
        (None, Some(system)),
        "system audio on its own clip"
    );
    assert_eq!(
        screen.start,
        Time::from_seconds(2.0),
        "packed by the magnet"
    );
    for (clip, what) in [(voice, "microphone"), (system_clip, "system audio")] {
        assert_eq!(
            (clip.start, clip.source_in, clip.link),
            (screen.start, screen.source_in, screen.link),
            "{what} in sync with the screen"
        );
    }
    assert_eq!(voice_track, 1, "on a new track right above the screen");
    assert_eq!(system_track, 2, "on a new track right above the microphone");
    assert!(!timeline.tracks[voice_track].magnetic);
    assert!(!timeline.tracks[system_track].magnetic);
    assert_eq!(a.state.playhead, screen.start);
    let id = item.id;

    // Each clip shows the waveform of the stream it plays.
    run_until(&mut h, |a| {
        !a.media.is_busy()
            && a.media
                .get(id)
                .is_some_and(|e| e.stream_waveforms.len() == 2)
    });
    let entry = app(&mut h).media.get(id).unwrap();
    let loudest = |stream| {
        let waveform = entry.stream_waveform(stream).unwrap();
        waveform.peaks.iter().copied().max().unwrap()
    };
    assert!(
        loudest(system) < loudest(microphone),
        "system audio {} vs. microphone {}",
        loudest(system),
        loudest(microphone)
    );
    assert!(std::sync::Arc::ptr_eq(
        entry.waveform.as_ref().unwrap(),
        entry.stream_waveform(microphone).unwrap()
    ));
    screenshot(&mut h, "18-recording-imported");
}

/// A generated recording with a webcam file becomes a picture-in-picture.
#[cfg(windows)]
fn capture_flow() {
    use ct_model::Time;
    use ct_model::media::stream_title;

    let screen = generate_fixture(
        "Capture.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1280x720:r=30:d=3",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-metadata:s:v:0",
            &format!("title={}", stream_title::SCREEN),
        ],
    );
    let webcam = generate_fixture(
        "Capture.webcam.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "smptebars=s=640x480:r=30:d=3",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-metadata:s:v:0",
            &format!("title={}", stream_title::WEBCAM),
        ],
    );
    let cursor = screen.with_extension(ct_brand::CURSOR_EXT);
    std::fs::write(&cursor, "").unwrap();

    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_recording_with_webcam(screen, cursor, Some(webcam.clone()));
    run_until(&mut h, |a| a.state.selection.len() == 2);
    keep_recording_layout(&mut h);
    let a = app(&mut h);
    let timeline = &a.project().timeline;
    let [screen_clip, camera_clip] = a.state.selection[..] else {
        panic!("screen and webcam clips: {:?}", a.state.selection);
    };
    let camera = timeline.clip(camera_clip).unwrap();
    assert_eq!(timeline.find(screen_clip).unwrap().track, 0);
    assert_eq!(timeline.find(camera_clip).unwrap().track, 1);
    assert_eq!(camera.start, timeline.clip(screen_clip).unwrap().start);
    assert_eq!(
        a.project()
            .media(camera.source.media_id().unwrap())
            .unwrap()
            .path,
        webcam
    );
    // A quarter of the 1920×1080 canvas wide, 48 px from the bottom right corner.
    let at = Time::from_seconds(1.0);
    let placement = ct_engine::composition::placement(a.project(), camera, 1, at).unwrap();
    let [left, top] = placement.full_transform.apply(0.0, 0.0);
    let [right, bottom] = placement.full_transform.apply(1.0, 1.0);
    let close = |a: f32, b: f32| (a - b).abs() < 0.5;
    assert!(
        close(right - left, 480.0) && close(bottom - top, 360.0),
        "{left} {top} {right} {bottom}"
    );
    assert!(close(right, 1872.0) && close(bottom, 1032.0));
    a.state.playhead = at;
    run_until(&mut h, |a| a.player.frames_ready());
    for _ in 0..4 {
        h.step();
    }
    screenshot(&mut h, "41-webcam-picture-in-picture");
}

/// Annotations drawer, adding presets, editing text in the properties and the result
/// on the canvas.
fn annotations_flow() {
    use ct_app::ui::annotations::{Category, presets};
    use ct_model::{ClipSource, Time};

    let image = generate_fixture(
        "logo.png",
        &[
            "-f",
            "lavfi",
            "-i",
            "mandelbrot=s=640x360",
            "-frames:v",
            "1",
        ],
    );
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).state.active_tool = ct_app::ui::tools::Tool::Annotations;
    for _ in 0..3 {
        h.step();
    }
    screenshot(&mut h, "19-annotations-drawer");

    // Background picture, then a title, an outlined ellipse, an arrow and a blur.
    app(&mut h).import_files(vec![image]);
    run_until(&mut h, |a| !a.project().media.is_empty());
    let media = app(&mut h).project().media[0].id;
    app(&mut h).add_media_to_timeline(media, 0, Time::ZERO);
    let a = app(&mut h);
    let title = a
        .add_annotation(presets(Category::Callouts)[0].clone(), None, Time::ZERO)
        .unwrap();
    let ellipse = a
        .add_annotation(presets(Category::Shapes)[1].clone(), None, Time::ZERO)
        .unwrap();
    let arrow = a
        .add_annotation(presets(Category::Arrows)[0].clone(), None, Time::ZERO)
        .unwrap();
    let blur = a
        .add_annotation(presets(Category::Effects)[0].clone(), None, Time::ZERO)
        .unwrap();
    let tracks = &a.project().timeline.tracks;
    assert_eq!(
        tracks.len(),
        5,
        "each annotation goes onto its own track above"
    );
    let place = |a: &mut EditorApp, id, position: [f32; 2], rotation: f32| {
        a.edit("Place", |p| {
            let r = p.timeline.find(id).ok_or(ct_model::EditError::NotFound)?;
            let c = &mut p.timeline.tracks[r.track].clips[r.index];
            c.transform.position.value = position;
            c.transform.rotation.value = rotation;
            Ok(())
        });
    };
    place(a, title, [0.0, -380.0], 0.0);
    place(a, ellipse, [420.0, 140.0], 0.0);
    place(a, arrow, [60.0, 200.0], -20.0);
    place(a, blur, [-500.0, 200.0], 0.0);
    a.state.playhead = Time::from_seconds(1.0);
    a.state.selection = vec![title];

    // Type into the text field of the selected title.
    for _ in 0..3 {
        h.step();
    }
    let field = h.get_by_role(egui::accesskit::Role::MultilineTextInput);
    field.focus();
    h.step();
    h.get_by_role(egui::accesskit::Role::MultilineTextInput)
        .type_text(" 2");
    h.step();
    h.step();
    let a = app(&mut h);
    let ClipSource::Annotation(t) = &a.project().timeline.clip(title).unwrap().source else {
        panic!("annotation clip");
    };
    assert!(
        t.text.as_ref().unwrap().text.ends_with(" 2"),
        "typed into the title: {:?}",
        t.text
    );
    run_until(&mut h, |a| a.player.frames_ready());
    for _ in 0..3 {
        h.step();
    }
    screenshot(&mut h, "20-annotations-canvas");
    assert!(app(&mut h).project().timeline.validate().is_ok());
    typing_and_history(&mut h, title, blur);
}

/// Shortcuts and undo steps while the text of annotation `title` is being edited
/// (its text field has focus and the typing is still an open live edit).
fn typing_and_history(
    h: &mut Harness<'static, Option<EditorApp>>,
    title: ct_model::ClipId,
    blur: ct_model::ClipId,
) {
    use ct_app::ui::annotations::{Category, presets};
    use ct_model::{ClipSource, Time};
    use egui::accesskit::Role;

    let text_of = |a: &EditorApp| match &a.project().timeline.clip(title).unwrap().source {
        ClipSource::Annotation(t) => t.text.as_ref().unwrap().text.clone(),
        _ => panic!("annotation clip"),
    };
    let position_of = |a: &EditorApp, id| {
        a.project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .position
            .value
    };
    let run = |h: &mut Harness<'static, Option<EditorApp>>, action| {
        app(h).state.run(action);
        h.step();
    };

    // Editing chords act on the text, not on the timeline: no ripple delete of the
    // clip being edited, no selecting all clips, no undo of the step before the
    // typing. AltGr (Ctrl+Alt) types characters, e.g. AltGr+2 = "²" on German layouts.
    h.get_by_role(Role::MultilineTextInput).focus();
    h.step();
    for (modifiers, key) in [
        (Modifiers::COMMAND, Key::Delete),
        (Modifiers::COMMAND, Key::A),
        (Modifiers::COMMAND, Key::Z),
        (Modifiers::COMMAND | Modifiers::ALT, Key::Num2),
    ] {
        h.key_press_modifiers(modifiers, key);
        h.step();
    }
    let a = app(h);
    assert!(
        a.project().timeline.clip(title).is_some(),
        "Ctrl+Delete kept the clip"
    );
    assert_eq!(a.state.selection, vec![title], "Ctrl+A kept the selection");
    assert_eq!(
        position_of(a, blur),
        [-500.0, 200.0],
        "Ctrl+Z kept the last step"
    );
    assert!(a.settings.show_properties, "AltGr+2 is no shortcut");

    // A tracked edit while typing: the typing stays its own undo step before it.
    h.get_by_role(Role::MultilineTextInput).focus();
    h.step();
    h.get_by_role(Role::MultilineTextInput).type_text("!");
    h.step();
    let typed = text_of(app(h));
    let extra = app(h)
        .add_annotation(presets(Category::Shapes)[0].clone(), None, Time::ZERO)
        .unwrap();
    h.step();
    run(h, Action::Undo);
    let a = app(h);
    assert!(
        a.project().timeline.clip(extra).is_none(),
        "the new shape is undone"
    );
    assert_eq!(text_of(a), typed, "the typing is a separate step");
    run(h, Action::Undo);
    assert_ne!(text_of(app(h)), typed, "then the typing is undone");
    run(h, Action::Redo);
    assert_eq!(text_of(app(h)), typed, "and can be redone");
    assert_eq!(position_of(app(h), blur), [-500.0, 200.0]);

    // Dragging the annotation on the canvas right after typing is a step of its own.
    app(h).state.selection = vec![title];
    h.step();
    h.get_by_role(Role::MultilineTextInput).focus();
    h.step();
    h.get_by_role(Role::MultilineTextInput).type_text("?");
    h.step();
    let typed_more = text_of(app(h));
    let placed = position_of(app(h), title);
    let from = {
        let a = app(h);
        let clip = a.project().timeline.clip(title).unwrap();
        let track = a.project().timeline.find(title).unwrap().track;
        let pl =
            ct_engine::composition::placement(a.project(), clip, track, a.state.playhead).unwrap();
        let [x, y] = pl.full_transform.apply(0.5, 0.5);
        let view = a.state.canvas.last_view;
        let s = view.width() / a.canvas_size()[0] as f32;
        egui::pos2(view.left() + x * s, view.top() + y * s)
    };
    let to = from + egui::vec2(40.0, 0.0);
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    for i in 1..=4 {
        h.hover_at(from + (to - from) * (i as f32 / 4.0));
        h.step();
    }
    h.drop_at(to);
    h.step();
    h.step();
    assert_ne!(
        position_of(app(h), title),
        placed,
        "the drag moved the title"
    );
    run(h, Action::Undo);
    let a = app(h);
    assert_eq!(position_of(a, title), placed, "the move is undone");
    assert_eq!(text_of(a), typed_more, "the typing before it is kept");
    run(h, Action::Undo);
    assert_eq!(text_of(app(h)), typed, "then the typing is undone");

    // Undo from the menu or toolbar while still typing undoes just the typing, and
    // the typing can be redone.
    h.get_by_role(Role::MultilineTextInput).focus();
    h.step();
    h.get_by_role(Role::MultilineTextInput).type_text("#");
    h.step();
    let typed_last = text_of(app(h));
    run(h, Action::Undo);
    assert_eq!(text_of(app(h)), typed, "only the typing is undone");
    run(h, Action::Redo);
    assert_eq!(text_of(app(h)), typed_last, "and redone");
}

/// Transitions drawer, a push between two clips and single-edge transitions.
fn transitions_flow() {
    use ct_model::transition::{Direction, TransitionKind};
    use ct_model::{Clip, ClipSource, Time};

    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).state.active_tool = ct_app::ui::tools::Tool::Transitions;
    let a = app(&mut h);
    let color = |start: f64, rgba| {
        Clip::new(
            Time::from_seconds(start),
            Time::from_seconds(4.0),
            ClipSource::Color(rgba),
            Time::ZERO,
            None,
        )
    };
    let (red, blue) = a
        .edit("Clips", |p| {
            let red = p.timeline.insert_clip(0, color(0.0, [220, 40, 40, 255]))?;
            let blue = p.timeline.insert_clip(0, color(4.0, [40, 80, 220, 255]))?;
            Ok((red, blue))
        })
        .unwrap();
    a.state.selection = vec![red, blue];
    a.add_transition_to_selection(TransitionKind::Push(Direction::Left));
    let track = &a.project().timeline.tracks[0];
    assert!(
        track.transition_between(0).is_some(),
        "one transition at the cut"
    );
    assert!(track.clips[0].transitions.start.is_some() && track.clips[1].transitions.end.is_some());
    a.state.selection = vec![red];
    a.state.playhead = Time::from_seconds(4.0);
    a.state.timeline.request_fit();
    for _ in 0..4 {
        h.step();
    }
    screenshot(&mut h, "21-transitions");

    // At the cut each clip is pushed half way: red on the left, blue on the right.
    let a = app(&mut h);
    let gpu = a.canvas_renderer.as_ref().map(|r| r.gpu_context());
    let rgba = ct_engine::export::render_frame(
        a.project(),
        Time::from_seconds(4.0),
        [192, 108],
        gpu.as_ref(),
    )
    .unwrap();
    let px = |x: usize| [rgba[(54 * 192 + x) * 4], rgba[(54 * 192 + x) * 4 + 2]];
    assert_eq!(px(48), [220, 40], "red half");
    assert_eq!(px(144), [40, 220], "blue half");
    let _ = blue;
}

/// Writes a cursor file for a 1280×720 recording: an arrow moving on a circle and a
/// left click at 1 s.
fn synthetic_cursor(path: &std::path::Path) {
    use ct_model::Time;
    use ct_model::cursor::{CursorImage, CursorRecord, CursorWriter, MouseButton};
    let (w, h) = (20u32, 28u32);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            // Arrow: x <= y * 0.7, with a dark outline.
            let inside = (x as f32) <= y as f32 * 0.7 && y < h - 2;
            let edge = inside && ((x as f32) > y as f32 * 0.7 - 2.0 || x < 2 || y > h - 5);
            let i = ((y * w + x) * 4) as usize;
            if inside {
                let v = if edge { 0 } else { 255 };
                rgba[i..i + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
    }
    let file = std::fs::File::create(path).unwrap();
    let mut writer = CursorWriter::new(file, 1280, 720).unwrap();
    writer
        .image(
            1,
            &CursorImage {
                width: w,
                height: h,
                hotspot: [0, 0],
                rgba,
            },
        )
        .unwrap();
    for i in 0..=180 {
        let a = i as f32 / 180.0 * std::f32::consts::TAU;
        writer
            .write(&CursorRecord::Move {
                t: Time::from_millis(i * 16),
                x: 640.0 + 260.0 * a.cos(),
                y: 360.0 + 180.0 * a.sin(),
                image: 1,
                visible: true,
            })
            .unwrap();
    }
    writer
        .write(&CursorRecord::Click {
            t: Time::from_millis(1000),
            x: 400.0,
            y: 300.0,
            button: MouseButton::Left,
            down: true,
        })
        .unwrap();
    writer.flush().unwrap();
}

/// A recording with cursor data: the cursor is drawn by the editor, with effects.
fn cursor_flow() {
    use ct_model::Time;
    // Like the recorder's output, whose cursor log a manual import finds.
    let video = generate_fixture(
        "screen.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1280x720:r=30:d=3",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-metadata:s:v:0",
            &format!("title={}", ct_model::media::stream_title::SCREEN),
        ],
    );
    let cursor = video.with_extension(ct_brand::CURSOR_EXT);
    synthetic_cursor(&cursor);

    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_recording(video.clone(), cursor.clone());
    run_until(&mut h, |a| a.project().timeline.end() > Time::ZERO);
    keep_recording_layout(&mut h);
    let a = app(&mut h);
    assert_eq!(
        a.project().media[0].cursor.as_deref(),
        Some(cursor.as_path())
    );
    let id = a.state.selection[0];
    a.state.active_tool = ct_app::ui::tools::Tool::Cursor;
    a.edit("Cursor effects", |p| {
        let r = p.timeline.find(id).ok_or(ct_model::EditError::NotFound)?;
        let fx = &mut p.timeline.tracks[r.track].clips[r.index].cursor;
        fx.scale = 2.0;
        fx.highlight = Some(Default::default());
        fx.clicks = Some(Default::default());
        fx.magnify = Some(Default::default());
        Ok(())
    });
    a.state.playhead = Time::from_millis(1100);
    run_until(&mut h, |a| a.player.frames_ready());
    for _ in 0..4 {
        h.step();
    }
    screenshot(&mut h, "22-cursor-effects");

    // The exported frame has the cursor: bright arrow pixels near the recorded spot.
    let a = app(&mut h);
    let gpu = a.canvas_renderer.as_ref().map(|r| r.gpu_context());
    let t = Time::from_millis(1100);
    let rgba = ct_engine::export::render_frame(a.project(), t, [1280, 720], gpu.as_ref()).unwrap();
    let track = ct_model::cursor::CursorTrack::load(&cursor).unwrap();
    let s = track.at(t).unwrap();
    let canvas = a.project().settings.canvas;
    // The 1280×720 recording is centred on the 1920×1080 canvas at native size, and the
    // frame is rendered at 2/3 of the canvas size.
    let k = 1280.0 / canvas[0] as f32;
    let cx = ((s.x + (canvas[0] as f32 - 1280.0) / 2.0) * k) as usize;
    let cy = ((s.y + (canvas[1] as f32 - 720.0) / 2.0) * k) as usize;
    let lit = (0..12).filter(|d| {
        let i = ((cy + 8 + d) * 1280 + cx + 3) * 4;
        rgba[i] > 200 && rgba[i + 1] > 200 && rgba[i + 2] > 200
    });
    assert!(lit.count() > 4, "cursor arrow drawn near ({cx}, {cy})");

    // Zoom & pan: shrink the frame by dragging its corner, then move it.
    let a = app(&mut h);
    a.state.active_tool = ct_app::ui::tools::Tool::Animations;
    a.state.playhead = Time::from_millis(500);
    for _ in 0..3 {
        h.step();
    }
    let frame = app(&mut h).state.zoom.last_frame.expect("zoom frame shown");
    let initial_frame = frame;
    let drag = |h: &mut Harness<'static, Option<EditorApp>>, from: egui::Pos2, to: egui::Pos2| {
        h.hover_at(from);
        h.step();
        h.drag_at(from);
        h.step();
        for step in 1..=4 {
            h.hover_at(from + (to - from) * (step as f32 / 4.0));
            h.step();
        }
        h.drop_at(to);
        h.step();
        h.step();
    };
    drag(&mut h, frame.max, frame.center() + frame.size() / 4.0);
    let frame = app(&mut h).state.zoom.last_frame.unwrap();
    let resized_frame = frame;
    drag(
        &mut h,
        frame.center(),
        frame.center() - egui::vec2(20.0, 10.0),
    );
    let a = app(&mut h);
    let clip = a.project().timeline.clip(id).unwrap().clone();
    let scale = &clip.transform.scale;
    assert_eq!(
        scale.keyframes.len(),
        2,
        "one zoom animation: {:?}",
        scale.keyframes
    );
    assert!(
        (scale.keyframes[1].value - 2.0).abs() < 0.1,
        "zoomed in about 2×: keys={:?}, initial={initial_frame:?}, resized={resized_frame:?}, final={:?}",
        scale.keyframes,
        a.state.zoom.last_frame,
    );
    assert!(
        clip.transform.position.keyframes[1].value[0] > 0.0,
        "panned to the left part"
    );
    assert_eq!(
        a.state.playhead,
        clip.start + scale.keyframes[1].time,
        "the canvas shows the end of the zoom"
    );
    screenshot(&mut h, "23-zoom-and-pan");
    h.get_by_label_contains("Create zooms from clicks")
        .scroll_to_me();
    h.run_idle();
    screenshot(&mut h, "23-zoom-click-controls");
    h.get_by_label_contains("Create zooms from clicks").click();
    h.step();
    h.step();
    let clip = app(&mut h).project().timeline.clip(id).unwrap().clone();
    assert_eq!(
        clip.transform.scale.keyframes.len(),
        4,
        "zoom in, hold, zoom out"
    );
    assert!(clip.transform.scale.at(Time::from_millis(1000)) > 1.5);

    // Imported by hand into another project, the recording finds its cursor log.
    let a = app(&mut h);
    a.perform(ct_app::app::Pending::NewProject);
    a.import_files(vec![video]);
    run_until(&mut h, |a| !a.project().media.is_empty());
    let a = app(&mut h);
    assert_eq!(
        a.project().media[0].cursor.as_deref(),
        Some(cursor.as_path())
    );

    // A project whose cursor log was not copied along says so when it is opened.
    let mut project = a.project().clone();
    project.media[0].cursor = Some(cursor.with_file_name("not copied.ctcursor"));
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("app-fixtures/cursor.ctproj");
    project.save(&path).unwrap();
    a.perform(ct_app::app::Pending::NewProject);
    a.perform(ct_app::app::Pending::Open(Some(path)));
    let notice = a.state.notice.as_ref().expect("a notice");
    assert!(notice.is_error);
    assert_eq!(notice.text, ct_i18n::tr!("cursor-data-missing", count = 1));
}

/// Visual effects: the drawer adds effects and looks to the selected clips (by click
/// and by dragging onto the timeline), the properties show and edit them, and the
/// exported frame has them.
fn visual_fx_flow() {
    use ct_app::ui::tools::Tool;
    use ct_model::effects::{COLOR_PRESETS, ChromaKey, DeviceFrame, LutFilter, Mask};
    use ct_model::{Annotation, Clip, ClipSource, Time};

    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let a = app(&mut h);
    a.state.active_tool = Tool::VisualFx;
    // A red matte at 60 % on a white canvas, so that the shadow shows.
    let (matte, text) = a
        .edit("Clips", |p| {
            p.settings.background = [255, 255, 255, 255];
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(4.0),
                ClipSource::Color([220, 40, 40, 255]),
                Time::ZERO,
                None,
            );
            clip.transform.scale.value = 0.6;
            let matte = p.timeline.insert_clip(0, clip)?;
            let text = Clip::new(
                Time::ZERO,
                Time::from_seconds(4.0),
                ClipSource::Annotation(Box::new(Annotation::text("Title"))),
                Time::ZERO,
                None,
            );
            Ok((matte, p.timeline.insert_clip(1, text)?))
        })
        .unwrap();
    a.state.selection = vec![text];
    a.state.playhead = Time::from_seconds(1.0);
    a.state.timeline.request_fit();
    h.run_idle();

    // Annotations have their own styles.
    h.get_by_label("Drop shadow").scroll_to_me();
    h.run_idle();
    h.get_by_label("Drop shadow").click();
    h.run_idle();
    let a = app(&mut h);
    assert!(a.project().timeline.clip(text).unwrap().effects.is_empty());
    assert_eq!(
        a.state.notice.as_ref().map(|n| n.text.clone()),
        Some(ct_i18n::tr("visual-fx-select-clips"))
    );
    // Its last frame's time of the 4 s it is shown: it asks for frames until it is
    // gone, which `run_idle` waits for (`run` can give up first).
    let notice = a.state.notice.as_mut().unwrap();
    notice.since = std::time::Instant::now() - (std::time::Duration::from_secs(4) - FRAME / 2);
    h.run_idle();
    assert!(app(&mut h).state.notice.is_none(), "the notice ran out");

    // One click, one effect with its defaults, one undo step.
    app(&mut h).state.selection = vec![matte];
    h.run_idle();
    h.get_by_label("Drop shadow").click();
    h.run_idle();
    h.get_by_label("Rounded corners").click();
    h.run_idle();
    // The looks are below the effects in the drawer.
    h.get_by_label("Warm").scroll_to_me();
    h.run_idle();
    h.get_by_label("Warm").click();
    h.run_idle();
    let a = app(&mut h);
    let fx = a.project().timeline.clip(matte).unwrap().effects.clone();
    assert_eq!(fx.shadow, Some(Default::default()));
    assert_eq!(fx.corners, Some(Default::default()));
    assert_eq!(fx.color, Some(COLOR_PRESETS[1].1));
    a.state.run(Action::Undo);
    h.run_idle();
    let a = app(&mut h);
    let fx = &a.project().timeline.clip(matte).unwrap().effects;
    assert!(
        fx.color.is_none() && fx.corners.is_some(),
        "undoes the look only"
    );
    a.state.run(Action::Redo);
    h.run_idle();
    for _ in 0..3 {
        h.step();
    }
    screenshot(&mut h, "24-visual-fx");

    // Dragged from the drawer onto the matte in the timeline.
    h.get_by_label("Glow").scroll_to_me();
    h.run_idle();
    let from = h.get_by_label("Glow").rect().center();
    let track = h.get_by_label("Track 1").rect();
    let to = egui::pos2(720.0, track.center().y);
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    for step in 1..=6 {
        h.hover_at(from + (to - from) * (step as f32 / 6.0));
        h.step();
    }
    h.drop_at(to);
    h.step();
    h.step();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(matte)
            .unwrap()
            .effects
            .glow
            .is_some(),
        "dropped onto the clip"
    );

    // Every kind of group in the properties; a missing LUT says so.
    let a = app(&mut h);
    a.edit("More effects", |p| {
        let r = p
            .timeline
            .find(matte)
            .ok_or(ct_model::EditError::NotFound)?;
        let fx = &mut p.timeline.tracks[r.track].clips[r.index].effects;
        fx.chroma_key = Some(ChromaKey::default());
        fx.mask = Some(Mask::default());
        fx.border = Some(Default::default());
        fx.device_frame = Some(DeviceFrame::default());
        fx.lut = Some(LutFilter {
            path: std::env::temp_dir().join("ct-no-such-look.cube"),
            strength: 0.8,
        });
        Ok(())
    });
    for _ in 0..3 {
        h.step();
    }
    h.get_by_label_contains("The LUT file is missing.");
    screenshot(&mut h, "25-visual-fx-properties");
    // Every visible remove control names its exact effect for accessibility.
    use ct_app::ui::visual_fx::{FxKind, commands::Command as FxCommand};
    for kind in [
        FxKind::ChromaKey,
        FxKind::Color,
        FxKind::Lut,
        FxKind::Mask,
        FxKind::Corners,
        FxKind::Border,
        FxKind::Shadow,
        FxKind::Glow,
        FxKind::DeviceFrame,
    ] {
        h.get_by_label(&FxCommand::Remove(kind).label());
    }
    assert!(
        h.query_by_label(&FxCommand::Remove(FxKind::FreezeRegion).label())
            .is_none(),
        "the fixture has no freeze-region effect"
    );
    // The LUT group (third) and those after it.
    h.get_by_label(&FxCommand::Remove(FxKind::Lut).label())
        .scroll_to_me();
    h.run_idle();
    screenshot(&mut h, "26-visual-fx-groups");
    h.get_by_label(&FxCommand::Remove(FxKind::DeviceFrame).label())
        .scroll_to_me();
    h.run_idle();
    screenshot(&mut h, "27-visual-fx-groups-end");
    h.get_by_label(&FxCommand::Remove(FxKind::ChromaKey).label())
        .scroll_to_me();
    h.run_idle();
    h.get_by_label(&FxCommand::Remove(FxKind::ChromaKey).label())
        .click();
    h.run_idle();
    let a = app(&mut h);
    let fx = a.project().timeline.clip(matte).unwrap().effects.clone();
    assert!(fx.chroma_key.is_none() && fx.mask.is_some());

    // Export renders the look, the rounded corners and the shadow (no LUT: its file
    // is missing).
    a.edit("Fewer effects", |p| {
        let r = p
            .timeline
            .find(matte)
            .ok_or(ct_model::EditError::NotFound)?;
        let fx = &mut p.timeline.tracks[r.track].clips[r.index].effects;
        fx.mask = None;
        fx.border = None;
        fx.glow = None;
        Ok(())
    });
    let gpu = a.canvas_renderer.as_ref().map(|r| r.gpu_context());
    let size = [960u32, 540];
    let rgba =
        ct_engine::export::render_frame(a.project(), Time::from_seconds(1.0), size, gpu.as_ref())
            .unwrap();
    let px = |x: usize, y: usize| {
        let i = (y * size[0] as usize + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    // The matte covers x 192..768, y 108..432 of the frame.
    let warm = ct_app::ui::visual_fx::look_style(&COLOR_PRESETS[1].1)
        .apply([220.0, 40.0, 40.0].map(|v| v / 255.0))
        .map(|v| (v * 255.0).round() as i32);
    // (Away from the title in the middle.)
    let inside = px(300, 200);
    for c in 0..3 {
        assert!(
            (inside[c] as i32 - warm[c]).abs() <= 2,
            "{inside:?} vs {warm:?}"
        );
    }
    assert!(px(480, 437)[1] < 235, "shadow below: {:?}", px(480, 437));
    assert_eq!(px(480, 500), [255, 255, 255], "no shadow far away");
    // The rounded corners round the laptop's screen too: its bezel fills the corner
    // instead of the canvas showing through.
    let corner = px(193, 109);
    assert!(corner.iter().all(|&v| v < 40), "rounded corner: {corner:?}");
    assert!(
        px(200, 120)[1] < 100,
        "the matte inside it: {:?}",
        px(200, 120)
    );

    // Russian labels are the longest: the drawer and the groups still fit.
    let mut h = harness(Language::Russian, ThemeChoice::Light);
    h.run_idle();
    let a = app(&mut h);
    a.state.active_tool = Tool::VisualFx;
    let id = a
        .edit("Clip", |p| {
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(4.0),
                ClipSource::Color([40, 120, 220, 255]),
                Time::ZERO,
                None,
            );
            clip.transform.scale.value = 0.6;
            clip.effects.color = Some(COLOR_PRESETS[0].1);
            clip.effects.mask = Some(Mask::default());
            clip.effects.glow = Some(Default::default());
            p.timeline.insert_clip(0, clip)
        })
        .unwrap();
    a.state.selection = vec![id];
    for _ in 0..3 {
        h.step();
    }
    h.get_by_label(&FxCommand::Remove(FxKind::Color).label())
        .scroll_to_me();
    h.run_idle();
    screenshot(&mut h, "28-visual-fx-ru");
}

/// Backgrounds from the gallery, their properties, a device frame around a video and
/// the project watermark.
fn scene_flow() {
    use ct_model::effects::{DeviceFrame, DeviceKind};
    use ct_model::project::Watermark;
    use ct_model::{BackgroundKind, ClipSource, Time};

    let video = generate_fixture(
        "demo.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1280x720:r=30:d=6",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=330:sample_rate=48000:duration=6",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ],
    );
    let logo = generate_fixture(
        "watermark.png",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=0xF0C040:s=240x80",
            "-frames:v",
            "1",
        ],
    );
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    for _ in 0..3 {
        h.step();
    }
    h.get_by_label_contains("Add watermark");
    screenshot(&mut h, "30-backgrounds-gallery");

    // A click on a tile adds that background at the playhead, on the bottom track.
    app(&mut h).state.playhead = Time::from_seconds(1.0);
    h.get_by_label("Flow").click();
    h.step();
    h.step();
    let a = app(&mut h);
    let [flow] = a.state.selection[..] else {
        panic!("the new clip is selected");
    };
    let clip = a.project().timeline.clip(flow).unwrap().clone();
    assert!(matches!(&clip.source, ClipSource::Background(bg) if bg.kind == BackgroundKind::Flow));
    assert_eq!(
        (clip.start, clip.duration),
        (Time::from_seconds(1.0), Time::from_seconds(5.0))
    );
    assert_eq!(a.project().timeline.find(flow).unwrap().track, 0);
    a.state.run(Action::Undo);
    h.step();
    assert!(
        app(&mut h).project().timeline.clip(flow).is_none(),
        "one undo step"
    );
    app(&mut h).state.run(Action::Redo);
    h.step();

    // A recording above it, shown on a laptop.
    app(&mut h).import_files(vec![video]);
    run_until(&mut h, |a| !a.project().media.is_empty());
    let a = app(&mut h);
    let media = a.project().media[0].id;
    let screen = a.add_media_to_timeline(media, 0, Time::ZERO).unwrap();
    assert_eq!(
        a.project().timeline.find(screen).unwrap().track,
        1,
        "above the background"
    );
    a.edit("Device frame", |p| {
        let r = p
            .timeline
            .find(screen)
            .ok_or(ct_model::EditError::NotFound)?;
        let c = &mut p.timeline.tracks[r.track].clips[r.index];
        c.transform.scale.value = 0.75;
        c.effects.device_frame = Some(DeviceFrame {
            kind: DeviceKind::Laptop,
            light: false,
        });
        Ok(())
    });
    // The bottom track is taken now: the next background gets a new one below.
    a.state.playhead = Time::from_seconds(2.0);
    h.get_by_label("Bokeh").click();
    h.step();
    let a = app(&mut h);
    let bokeh = a.state.selection[0];
    assert_eq!(a.project().timeline.find(bokeh).unwrap().track, 0);
    assert_eq!(a.project().timeline.find(flow).unwrap().track, 1);
    a.state.run(Action::Undo);
    h.step();

    // Background properties come first for background clips.
    let a = app(&mut h);
    a.state.selection = vec![flow];
    a.state.playhead = Time::from_seconds(2.5);
    run_until(&mut h, |a| a.player.frames_ready());
    for _ in 0..3 {
        h.step();
    }
    h.get_by_label("Pattern");
    h.get_by_label("Speed");
    screenshot(&mut h, "31-background-properties");

    // A click on the laptop's deck (below its 960 × 540 screen, which ends at y 810)
    // selects the recording shown in it, not the background behind.
    let deck = {
        let a = app(&mut h);
        let rect = a.state.canvas.last_view;
        let s = rect.width() / a.canvas_size()[0] as f32;
        egui::pos2(rect.left() + 960.0 * s, rect.top() + 850.0 * s)
    };
    h.hover_at(deck);
    h.step();
    h.drag_at(deck);
    h.step();
    h.drop_at(deck);
    h.step();
    assert_eq!(app(&mut h).state.selection, vec![screen]);
    screenshot(&mut h, "31b-device-selected");

    // The watermark from the project settings (nothing selected).
    let a = app(&mut h);
    a.state.selection.clear();
    a.edit("Watermark", |p| {
        p.settings.watermark = Some(Watermark {
            path: logo.clone(),
            ..Watermark::default()
        });
        Ok(())
    });
    for _ in 0..3 {
        h.step();
    }
    h.get_by_label_contains("Remove watermark");
    screenshot(&mut h, "32-watermark");
    // The rendered frame has it in the bottom right corner, the rest unchanged.
    let a = app(&mut h);
    let gpu = a.canvas_renderer.as_ref().map(|r| r.gpu_context());
    let t = Time::from_seconds(2.5);
    let with = ct_engine::export::render_frame(a.project(), t, [480, 270], gpu.as_ref()).unwrap();
    let mut without = a.project().clone();
    without.settings.watermark = None;
    let plain = ct_engine::export::render_frame(&without, t, [480, 270], gpu.as_ref()).unwrap();
    let px = |rgba: &[u8], x: usize, y: usize| {
        let i = (y * 480 + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    // 12 % of 1920 = 230 px wide (80 px tall), 32 px from the corner; a quarter here.
    let (mark, plain_mark) = (px(&with, 443, 252), px(&plain, 443, 252));
    let amber = [240.0, 192.0, 64.0];
    for c in 0..3 {
        let expected = 0.7 * amber[c] + 0.3 * plain_mark[c] as f32;
        assert!(
            (mark[c] as f32 - expected).abs() < 6.0,
            "watermark pixel {mark:?}, expected {expected} in channel {c}"
        );
    }
    assert_eq!(px(&with, 100, 100), px(&plain, 100, 100));

    // A picture that went missing is reported where the watermark is set up.
    app(&mut h).edit("Watermark", |p| {
        if let Some(w) = &mut p.settings.watermark {
            w.path = logo.with_file_name("gone.png");
        }
        Ok(())
    });
    h.step();
    h.step();
    h.get_by_label_contains("cannot be found");
    // So is one that is there but is no picture (a broken download, say).
    let broken = logo.with_file_name("broken.png");
    std::fs::write(&broken, b"not a picture").unwrap();
    app(&mut h).edit("Watermark", |p| {
        if let Some(w) = &mut p.settings.watermark {
            w.path = broken.clone();
        }
        Ok(())
    });
    h.step();
    h.step();
    h.get_by_label_contains("cannot be read");

    // Longer labels: German background properties, Russian project settings.
    use ct_app::ui::backgrounds::{add_background, preset};
    let mut h = harness(Language::German, ThemeChoice::Light);
    h.run_idle();
    add_background(app(&mut h), preset(BackgroundKind::Waves), Time::ZERO).unwrap();
    for _ in 0..3 {
        h.step();
    }
    h.get_by_label("Winkel");
    screenshot(&mut h, "33-background-de");
    let mut h = harness(Language::Russian, ThemeChoice::Dark);
    h.run_idle();
    add_background(app(&mut h), preset(BackgroundKind::Bokeh), Time::ZERO).unwrap();
    let a = app(&mut h);
    a.state.selection.clear();
    a.edit("Watermark", |p| {
        p.settings.watermark = Some(Watermark {
            path: logo.clone(),
            anchor: ct_model::project::Anchor::TopLeft,
            ..Watermark::default()
        });
        Ok(())
    });
    for _ in 0..3 {
        h.step();
    }
    h.get_by_label("Водяной знак");
    screenshot(&mut h, "34-watermark-ru");
}

/// Double-clicks at `pos`. Steps normally advance the input time by 1/4 s, longer than
/// the double-click delay: these frames run on an explicit clock 20 ms apart. The
/// steps before let earlier clicks expire (they would make it a triple click).
fn double_click_at(h: &mut Harness<'static, Option<EditorApp>>, pos: egui::Pos2) {
    h.hover_at(pos);
    for _ in 0..3 {
        h.step();
    }
    let start = h.ctx.input(|i| i.time);
    let mut frame = 0;
    for _ in 0..2 {
        for pressed in [true, false] {
            frame += 1;
            h.input_mut().time = Some(start + frame as f64 * 0.02);
            h.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            h.step();
        }
    }
    h.input_mut().time = None;
    h.step();
}

/// Drags with the primary button from `from` to `to` in a few steps.
fn drag_between(h: &mut Harness<'static, Option<EditorApp>>, from: egui::Pos2, to: egui::Pos2) {
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    for step in 1..=4 {
        h.hover_at(from + (to - from) * (step as f32 / 4.0));
        h.step();
    }
    h.drop_at(to);
    h.step();
    h.step();
}

/// Audio effects from the drawer, the audio properties, the volume envelope and fade
/// handles on the timeline, and track volume and ducking in the track headers.
fn audio_flow() {
    use ct_app::ui::audio_fx::{AudioPreset, apply_to_selection};
    use ct_model::Time;
    let secs = Time::from_seconds;
    let video = generate_fixture(
        "demo.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1280x720:r=30:d=6",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=330:sample_rate=48000:duration=6",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ],
    );
    let music = generate_fixture(
        "music.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=220:sample_rate=44100:duration=4,volume=4",
        ],
    );

    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![video, music]);
    run_until(&mut h, |a| {
        a.project().media.len() == 2 && a.media.entries().iter().all(|e| e.waveform.is_some())
    });
    let a = app(&mut h);
    let id_of = |a: &EditorApp, name: &str| {
        a.project()
            .media
            .iter()
            .find(|m| m.name == name)
            .unwrap()
            .id
    };
    let (music_media, video_media) = (id_of(a, "music.wav"), id_of(a, "demo.mp4"));
    let music = a.add_media_to_timeline(music_media, 0, Time::ZERO).unwrap();
    let video = a.add_media_to_timeline(video_media, 1, secs(0.5)).unwrap();
    a.state.active_tool = ct_app::ui::tools::Tool::AudioFx;
    a.state.selection = vec![music];
    a.state.timeline.request_fit();
    h.run_idle();
    let clip = |h: &mut Harness<'static, Option<EditorApp>>| {
        app(h).project().timeline.clip(music).unwrap().clone()
    };

    // Drawer tiles apply to the selection, one undo step each.
    h.get_by_label("Noise removal").click();
    h.run_idle();
    assert!(clip(&mut h).audio.effects.noise_removal.is_some());
    h.get_by_label("Compressor").click();
    h.run_idle();
    assert!(clip(&mut h).audio.effects.compressor.is_some());
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    let fx = clip(&mut h).audio.effects;
    assert!(fx.compressor.is_none() && fx.noise_removal.is_some());
    // The undo ran after that frame was drawn: draw the properties without it.
    h.step();
    h.get_by_label("Compressor").click();
    h.run_idle();
    h.get_by_label("Leveling").click();
    // The properties show the measured loudness once the background measurement is done.
    let leveled = clip(&mut h);
    let key = ct_engine::audio_analysis::AnalysisKey::of(app(&mut h).project(), &leveled).unwrap();
    run_until(&mut h, |a| a.player.audio_analysis().get(&key).is_some());
    h.run_idle();
    h.get_by_label("Lower under speech").click();
    h.run_idle();
    assert!(app(&mut h).project().timeline.tracks[0].ducking.is_some());
    apply_to_selection(app(&mut h), AudioPreset::FadeOut);
    assert_eq!(clip(&mut h).audio.fade_out, secs(1.0));
    // Without a clip with audio selected the drawer asks for one.
    let a = app(&mut h);
    a.state.selection.clear();
    a.state.notice = None;
    apply_to_selection(a, AudioPreset::Limiter);
    assert!(a.state.notice.is_some(), "asks to select clips first");

    // Envelope: double-click the line to add a point, then drag it down.
    let a = app(&mut h);
    a.state.selection = vec![music];
    a.state.notice = None;
    // Before the video clip: no frames are decoded while the timeline is edited.
    a.state.playhead = secs(0.2);
    h.run_idle();
    let count = app(&mut h).project().timeline.tracks.len();
    let at = |h: &mut Harness<'static, Option<EditorApp>>, t: f64| {
        app(h).state.timeline.screen_pos(secs(t), 0, count)
    };
    // The lane is 46 points high inside the clip's insets. Its height is a decibel
    // scale from -36 dB to +12 dB: unity sits a quarter above the middle, the middle
    // is -12 dB.
    let line = at(&mut h, 2.0) - egui::vec2(0.0, 11.5);
    double_click_at(&mut h, line);
    let volume = clip(&mut h).audio.volume;
    assert_eq!(volume.keyframes.len(), 1, "a point was added");
    assert!((volume.keyframes[0].time.as_seconds() - 2.0).abs() < 0.05);
    assert_eq!(
        app(&mut h).state.timeline.envelope.selected,
        Some((music, 0))
    );
    drag_between(&mut h, line, line + egui::vec2(0.0, 11.5));
    let key = clip(&mut h).audio.volume.keyframes[0];
    assert!(
        (key.value - 0.25).abs() < 0.03,
        "point dragged to {}",
        key.value
    );
    assert!((key.time.as_seconds() - 2.0).abs() < 0.05);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        clip(&mut h).audio.volume.keyframes[0].value,
        1.0,
        "the drag is one undo step"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    // A second point on the line, which is now flat at -12 dB (the middle).
    let second = at(&mut h, 3.0);
    double_click_at(&mut h, second);
    assert_eq!(clip(&mut h).audio.volume.keyframes.len(), 2);

    // Fade in by dragging the handle at the clip's top left corner.
    let start = at(&mut h, 0.0);
    let pps = app(&mut h).state.timeline.pixels_per_second;
    let handle = start + egui::vec2(4.5, -18.5);
    drag_between(&mut h, handle, handle + egui::vec2(pps, 0.0));
    let fade_in = clip(&mut h).audio.fade_in.as_seconds();
    assert!((fade_in - 1.0).abs() < 0.05, "fade in {fade_in}");

    // Track volume in the header (the music track is lowest): dragging it is one undo
    // step, the lowest value mutes, and a value can be typed in dB.
    let volume_control = |h: &mut Harness<'static, Option<EditorApp>>| {
        h.get_all_by_label("Track volume")
            .max_by(|a, b| a.rect().center().y.total_cmp(&b.rect().center().y))
            .unwrap()
            .rect()
            .center()
    };
    let track_volume =
        |h: &mut Harness<'static, Option<EditorApp>>| app(h).project().timeline.tracks[0].volume;
    let control = volume_control(&mut h);
    drag_between(&mut h, control, control - egui::vec2(30.0, 0.0));
    let dragged = ct_model::audio::gain_to_db(track_volume(&mut h));
    assert!((dragged + 6.0).abs() < 1.0, "dragged to {dragged} dB");
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(track_volume(&mut h), 1.0, "the drag is one undo step");
    drag_between(&mut h, control, control - egui::vec2(600.0, 0.0));
    assert_eq!(track_volume(&mut h), 0.0, "-60 dB mutes");
    let shown = h
        .get_all_by_label("Track volume")
        .filter_map(|n| n.value())
        .collect::<Vec<_>>();
    assert!(shown.contains(&"-∞ dB".to_owned()), "shows {shown:?}");
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: control,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    h.run_idle();
    h.get_all_by_label("Track volume")
        .next()
        .unwrap()
        .type_text("-6,0 dB");
    h.step();
    h.key_press(Key::Enter);
    h.run_idle();
    let typed = track_volume(&mut h);
    assert!((typed - 0.501).abs() < 1e-3, "typed {typed}");
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(track_volume(&mut h), 1.0, "the typing is one undo step");
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    let a = app(&mut h);
    a.state.selection = vec![music];
    a.state.timeline.envelope.selected = Some((music, 1));
    h.run_idle();
    screenshot(&mut h, "35-audio-envelope");

    // Delete removes the selected point, not the clip.
    h.key_press(Key::Delete);
    h.run_idle();
    assert_eq!(clip(&mut h).audio.volume.keyframes.len(), 1);
    assert!(app(&mut h).project().timeline.clip(music).is_some());

    // The clip's own menu acts on the clip, even with one of its points selected.
    let point = at(&mut h, 2.0);
    h.hover_at(point);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    h.run_idle();
    assert_eq!(
        app(&mut h).state.timeline.envelope.selected,
        Some((music, 0))
    );
    let body = at(&mut h, 1.0) + egui::vec2(0.0, 15.0);
    h.hover_at(body);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: body,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    h.run_idle();
    h.get_by_label(&format!(
        "{}  {}",
        Action::Delete.icon(),
        Action::Delete.label()
    ))
    .click();
    h.run_idle();
    assert!(
        app(&mut h).project().timeline.clip(music).is_none(),
        "Delete from the clip's menu removes the clip"
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(clip(&mut h).audio.volume.keyframes.len(), 1);

    // Ducking settings from the toggle's context menu (the music track is lowest).
    let lowest = h
        .get_all_by_label_contains("Lower this track")
        .max_by(|a, b| a.rect().center().y.total_cmp(&b.rect().center().y))
        .unwrap()
        .rect();
    h.event(egui::Event::PointerMoved(lowest.center()));
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: lowest.center(),
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    h.run_idle();
    h.get_by_label("Reduction");
    screenshot(&mut h, "36-ducking-settings");
    // A click on the empty lanes closes the menu (and moves the playhead).
    let empty = egui::pos2(line.x, line.y + 100.0);
    h.hover_at(empty);
    h.step();
    h.drag_at(empty);
    h.step();
    h.drop_at(empty);
    h.step();
    assert!(!egui::Popup::is_any_open(&h.ctx), "menu closed");

    // The properties list the clip's effects with their settings.
    let a = app(&mut h);
    a.state.selection = vec![music];
    a.state.playhead = secs(0.2);
    h.run_idle();
    h.get_by_label("Makeup gain").scroll_to_me();
    h.run_idle();
    screenshot(&mut h, "37-audio-properties");

    // Reset properties puts a clip back in place at full volume; its effects, fades
    // and transitions stay.
    let a = app(&mut h);
    a.edit("Prepare", |p| {
        let r = p.timeline.find(video).unwrap();
        let c = &mut p.timeline.tracks[r.track].clips[r.index];
        c.transform.position.value = [200.0, -100.0];
        c.transform.scale.value = 0.5;
        c.transform.crop = ct_model::Animatable::constant([0.1, 0.0, 0.0, 0.0]);
        c.audio.volume.set_at(secs(1.0), 0.5, true);
        c.audio.fade_in = secs(0.5);
        c.audio.effects.compressor = Some(Default::default());
        c.effects.shadow = Some(Default::default());
        Ok(())
    });
    a.state.selection = vec![video];
    h.run_idle();
    let before = app(&mut h).project().timeline.clip(video).unwrap().clone();
    h.get_by_label_contains("Reset properties").scroll_to_me();
    h.run_idle();
    h.get_by_label_contains("Reset properties").click();
    h.run_idle();
    let after = app(&mut h).project().timeline.clip(video).unwrap().clone();
    assert_eq!(after.transform, ct_model::Transform::default());
    assert_eq!(after.audio.volume, ct_model::Animatable::constant(1.0));
    assert_eq!(after.audio.fade_in, before.audio.fade_in);
    assert_eq!(after.audio.effects, before.audio.effects);
    assert_eq!(after.effects, before.effects);
    assert_eq!(after.transitions, before.transitions);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project().timeline.clip(video), Some(&before));

    // Translations wrap inside the drawer tiles.
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::German));
    h.run_idle();
    screenshot(&mut h, "38-audio-effects-de");
    app(&mut h).set_language(&ctx, Some(Language::Russian));
    h.run_idle();
    screenshot(&mut h, "39-audio-effects-ru");
    app(&mut h).set_language(&ctx, Some(Language::English));
}

type SpeedHarness = Harness<'static, Option<EditorApp>>;

/// Drags with the primary button from `from` to `to` while `modifiers` are held.
fn drag_between_with(h: &mut SpeedHarness, from: egui::Pos2, to: egui::Pos2, modifiers: Modifiers) {
    h.event(egui::Event::ModifiersChanged(modifiers));
    h.hover_at(from);
    h.step();
    h.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers,
    });
    h.step();
    for step in 1..=4 {
        h.hover_at(from + (to - from) * (step as f32 / 4.0));
        h.step();
    }
    h.event(egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers,
    });
    h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    h.step();
    h.step();
}

/// Clip speed, freeze frames, held frames and pitch: the Speed section and its chips,
/// the clip's Speed menu, Freeze Frame, Ctrl+drag and plain drags past the media,
/// still lengths, the pitch controls and Speed of Range.
fn speed_flow() {
    use ct_model::{ClipId, Speed, Time};
    use egui::accesskit::Role;

    /// Runs a few frames with pauses, so the canvas shows the decoded frame.
    fn shown_frames(h: &mut SpeedHarness) {
        for _ in 0..6 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    /// Clicks with `button` at `pos`: the press and the release in frames of their own.
    fn click_with(h: &mut SpeedHarness, pos: egui::Pos2, button: egui::PointerButton) {
        h.hover_at(pos);
        h.step();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            });
            h.step();
        }
        h.run_idle();
    }

    /// Opens the context menu of whatever is at `pos`.
    fn right_click_at(h: &mut SpeedHarness, pos: egui::Pos2) {
        click_with(h, pos, egui::PointerButton::Secondary);
    }

    /// Clicks into the number field labelled `label`.
    fn click_field(h: &mut SpeedHarness, label: &str) {
        let field = h
            .get_by_role_and_label(Role::SpinButton, label)
            .rect()
            .center();
        click_with(h, field, egui::PointerButton::Primary);
    }

    let secs = Time::from_seconds;
    let video = generate_fixture(
        "demo.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1280x720:r=30:d=6",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=330:sample_rate=48000:duration=6",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ],
    );
    let music = generate_fixture(
        "music.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=220:sample_rate=44100:duration=4,volume=4",
        ],
    );

    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![video, music]);
    run_until(&mut h, |a| {
        a.project().media.len() == 2
            && a.media.entries().iter().all(|e| {
                e.waveform.is_some()
                    && (e.kind() != Some(ct_model::MediaKind::Video) || e.thumbnail.is_some())
            })
    });
    let a = app(&mut h);
    let id_of = |a: &EditorApp, name: &str| {
        a.project()
            .media
            .iter()
            .find(|m| m.name == name)
            .unwrap()
            .id
    };
    let (video_media, music_media) = (id_of(a, "demo.mp4"), id_of(a, "music.wav"));
    // The video and a tone back to back.
    let clip = a.add_media_to_timeline(video_media, 0, Time::ZERO).unwrap();
    let length = a.project().timeline.clip(clip).unwrap().duration;
    let tone = a.add_media_to_timeline(music_media, 0, length).unwrap();
    a.state.timeline.snapping = false;
    a.state.selection = vec![clip];
    // After the clips: no frames are decoded while the timeline is edited.
    a.state.playhead = secs(30.0);
    a.state.timeline.request_fit();
    h.run_idle();
    let get =
        |h: &mut SpeedHarness, id: ClipId| app(h).project().timeline.clip(id).unwrap().clone();
    let undo = |h: &mut SpeedHarness| {
        app(h).state.run(Action::Undo);
        h.run_idle();
    };
    let count = app(&mut h).project().timeline.tracks.len();
    let at = |h: &mut SpeedHarness, t: Time, track: usize| {
        app(h).state.timeline.screen_pos(t, track, count)
    };

    // The 2× chip halves the clip; the tone after it moves along. One undo step.
    h.get_by_label("2×").click();
    h.run_idle();
    let fast = get(&mut h, clip);
    assert_eq!(fast.speed, Speed::from_factor(2.0));
    assert!((fast.duration.as_seconds() - length.as_seconds() / 2.0).abs() < 0.04);
    assert_eq!(
        get(&mut h, tone).start,
        fast.end(),
        "the next clip moves along"
    );
    h.get_by_label("Speed 2× · click to change");
    undo(&mut h);
    assert_eq!(get(&mut h, clip).duration, length);
    assert_eq!(get(&mut h, tone).start, length);

    // The clip's menu: Speed ▸ 4×.
    let body = at(&mut h, secs(1.0), 0) + egui::vec2(0.0, 12.0);
    right_click_at(&mut h, body);
    // Submenu buttons end in an arrow.
    h.get_by_label_contains(&format!("{}  Speed", Action::NormalSpeed.icon()))
        .click();
    h.run_idle();
    h.get_by_role_and_label(Role::RadioButton, "4×").click();
    h.run_idle();
    assert_eq!(get(&mut h, clip).speed, Speed::from_factor(4.0));
    undo(&mut h);
    assert_eq!(get(&mut h, clip).speed, Speed::NORMAL);

    // Shift+F freezes the frame at the playhead for 2 s; later clips wait. One step.
    app(&mut h).state.playhead = secs(1.0);
    h.run_idle();
    h.key_press_modifiers(Modifiers::SHIFT, Key::F);
    h.run_idle();
    let a = app(&mut h);
    let [still] = a.state.selection[..] else {
        panic!("the still is selected: {:?}", a.state.selection);
    };
    let frozen = a.project().timeline.clip(still).unwrap().clone();
    assert!(frozen.is_still() && !frozen.source.has_audio());
    assert_eq!((frozen.start, frozen.duration), (secs(1.0), secs(2.0)));
    assert_eq!(frozen.source_in, secs(1.0), "the frame at the playhead");
    assert_eq!(get(&mut h, tone).start, length + secs(2.0));
    undo(&mut h);
    assert_eq!(app(&mut h).project().timeline.tracks[0].clips.len(), 2);
    assert_eq!(get(&mut h, tone).start, length);

    // Ctrl+drag of the end edge to 4 s plays the media in 4 s; the tone moves along.
    app(&mut h).state.selection = vec![clip];
    app(&mut h).state.playhead = secs(30.0);
    h.run_idle();
    let end = at(&mut h, length, 0) - egui::vec2(3.0, 0.0);
    let to = at(&mut h, secs(4.0), 0);
    drag_between_with(&mut h, end, to, Modifiers::COMMAND);
    let retimed = get(&mut h, clip);
    assert_ne!(retimed.speed, Speed::NORMAL);
    assert!(
        (retimed.end().as_seconds() - 4.0).abs() < 0.05,
        "the edge lands at the drop point: {:?}",
        retimed.end()
    );
    assert_eq!(retimed.source_in, Time::ZERO);
    assert_eq!(get(&mut h, tone).start, retimed.end());
    assert_eq!(app(&mut h).state.preview_time, None, "the preview ends");
    undo(&mut h);
    let restored = get(&mut h, clip);
    assert_eq!((restored.speed, restored.duration), (Speed::NORMAL, length));

    // A speed and a length with more digits than the fields show: going through the
    // fields without typing changes nothing (no undo step either).
    let frame = ct_model::FrameRate::FPS_30.frame_duration();
    app(&mut h).edit("Retime", |p| {
        p.timeline
            .retime_edge(&[clip], ct_model::Edge::End, secs(4.0) + frame)
    });
    h.run_idle();
    let odd = get(&mut h, clip);
    for label in ["Speed", "Fit to"] {
        click_field(&mut h, label);
        h.key_press(Key::Enter);
        h.run_idle();
        let now = get(&mut h, clip);
        assert_eq!(
            (now.speed, now.duration),
            (odd.speed, odd.duration),
            "{label}"
        );
    }
    undo(&mut h);
    assert_eq!(
        get(&mut h, clip).duration,
        length,
        "only the retime was a step"
    );

    // A plain drag past the end of the media: within the detent the edge sticks there,
    // further on the last frame is held. The tone first moves out of the way.
    app(&mut h).edit("Move", |p| p.timeline.move_clips(&[tone], secs(3.0), 0));
    h.run_idle();
    let pps = app(&mut h).state.timeline.pixels_per_second;
    drag_between(&mut h, end, end + egui::vec2(12.0, 0.0));
    assert_eq!(get(&mut h, clip).end(), length, "stuck at the media's end");
    assert_eq!(app(&mut h).project().timeline.tracks[0].clips.len(), 2);
    let drop = end + egui::vec2(16.0 + pps, 0.0);
    drag_between(&mut h, end, drop);
    let a = app(&mut h);
    let held = a.project().timeline.tracks[0].clips[1].clone();
    assert!(held.is_still(), "a held frame");
    assert_eq!(held.start, length);
    let last = a.project().timeline.clip(clip).unwrap();
    assert_eq!(last.end(), length);
    assert_eq!(
        held.source_in,
        last.edge_frame(ct_model::Edge::End, ct_model::FrameRate::FPS_30),
        "the last frame"
    );
    let dropped = a.state.timeline.screen_pos(held.end(), 0, count).x;
    assert!((dropped - drop.x).abs() < 3.0, "ends at the drop point");
    // The playhead on the held frame, then out of the way again.
    a.state.playhead = held.start + secs(0.5);
    shown_frames(&mut h);
    screenshot(&mut h, "50-speed-hold-en");
    app(&mut h).state.playhead = secs(30.0);
    h.run_idle();

    // Dragging the still's end edge keeps the frame longer; later clips move along.
    let tone_start = get(&mut h, tone).start;
    let still_end = at(&mut h, held.end(), 0) - egui::vec2(3.0, 0.0);
    drag_between(&mut h, still_end, still_end + egui::vec2(pps, 0.0));
    let longer = get(&mut h, held.id);
    let grown = longer.duration - held.duration;
    assert!((grown.as_seconds() - 1.0).abs() < 0.05, "grew by {grown:?}");
    assert_eq!(get(&mut h, tone).start, tone_start + grown);
    undo(&mut h);
    assert_eq!(get(&mut h, held.id).duration, held.duration);

    // Pitch and Keep pitch, found by their labels (keep pitch matters at 2×).
    app(&mut h).state.selection = vec![clip];
    h.run_idle();
    h.get_by_label("2×").click();
    h.run_idle();
    h.get_by_role_and_label(Role::Slider, "Pitch")
        .scroll_to_me();
    h.run_idle();
    h.get_by_label("Keep pitch").click();
    h.run_idle();
    assert!(!get(&mut h, clip).audio.keep_pitch);
    let pitch = h
        .get_by_role_and_label(Role::Slider, "Pitch")
        .rect()
        .center();
    drag_between(&mut h, pitch, pitch + egui::vec2(30.0, 0.0));
    let shifted = get(&mut h, clip).audio.pitch;
    assert!(shifted > 0.0, "pitch {shifted}");
    undo(&mut h);
    assert_eq!(
        get(&mut h, clip).audio.pitch,
        0.0,
        "the drag is one undo step"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    // A double-click on the rail resets the pitch; its first click, which moved the
    // handle, and the reset are one undo step.
    double_click_at(&mut h, pitch - egui::vec2(40.0, 0.0));
    h.run_idle();
    assert_eq!(get(&mut h, clip).audio.pitch, 0.0, "reset");
    undo(&mut h);
    assert_eq!(get(&mut h, clip).audio.pitch, shifted);

    // Ctrl+Shift+Up plays the selection one step faster.
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowUp);
    h.run_idle();
    assert_eq!(get(&mut h, clip).speed, Speed::from_factor(3.0));
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowDown);
    h.run_idle();
    assert_eq!(get(&mut h, clip).speed, Speed::from_factor(2.0));

    // The speed badge's menu: Custom… puts the focus into the speed field, where a
    // speed can be typed (one undo step).
    h.get_by_label("Speed 2× · click to change").click();
    h.run_idle();
    h.get_by_label("Custom…").click();
    h.run_idle();
    assert_eq!(app(&mut h).state.selection, [clip]);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Text("300%".into()));
    h.step();
    h.key_press(Key::Enter);
    h.run_idle();
    assert_eq!(get(&mut h, clip).speed, Speed::from_factor(3.0));
    undo(&mut h);
    assert_eq!(get(&mut h, clip).speed, Speed::from_factor(2.0));

    // X typed, then Shift+Tab back into Fit to and a length typed: both stay, each an
    // undo step of its own.
    h.get_all_by(|n| n.role() == Role::SpinButton && n.value().as_deref() == Some("0 px"))
        .next()
        .unwrap()
        .scroll_to_me();
    h.run_idle();
    let x = h
        .get_all_by(|n| n.role() == Role::SpinButton && n.value().as_deref() == Some("0 px"))
        .next()
        .unwrap()
        .rect()
        .center();
    click_with(&mut h, x, egui::PointerButton::Primary);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Text("50".into()));
    h.step();
    h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    h.step();
    h.step();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Text("2".into()));
    h.step();
    h.key_press(Key::Enter);
    h.run_idle();
    let typed = get(&mut h, clip);
    assert_eq!(typed.transform.position.value[0], 50.0, "the typed X stays");
    assert_eq!(typed.duration, secs(2.0), "the typed length");
    undo(&mut h);
    let x_only = get(&mut h, clip);
    assert_eq!(x_only.transform.position.value[0], 50.0);
    assert_eq!(x_only.speed, Speed::from_factor(2.0));
    undo(&mut h);
    assert_eq!(get(&mut h, clip).transform.position.value[0], 0.0);

    // Speech is hard to follow at 8×: the section offers to silence the clip.
    h.get_by_label("8×").scroll_to_me();
    h.run_idle();
    h.get_by_label("8×").click();
    h.run_idle();
    h.get_by_label_contains("Silence audio").scroll_to_me();
    h.run_idle();
    h.get_by_label_contains("Silence audio").click();
    h.run_idle();
    assert_eq!(
        get(&mut h, clip).audio.volume,
        ct_model::Animatable::constant(0.0)
    );
    assert!(h.query_by_label_contains("Silence audio").is_none());
    undo(&mut h);
    undo(&mut h);
    assert_eq!(get(&mut h, clip).speed, Speed::from_factor(2.0));

    // Speed of Range from the lanes' menu shrinks the range.
    let a = app(&mut h);
    a.state.timeline.range = Some((secs(0.5), secs(1.5)));
    h.run_idle();
    let lane = at(&mut h, secs(1.0), 1);
    right_click_at(&mut h, lane);
    h.get_by_label_contains(&format!("{}  Speed of Range", Action::NormalSpeed.icon()))
        .click();
    h.run_idle();
    h.get_by_label("2× faster").click();
    h.run_idle();
    assert_eq!(
        app(&mut h).state.timeline.range,
        Some((secs(0.5), secs(1.0)))
    );
    let sped = &app(&mut h).project().timeline.tracks[0].clips[1];
    assert_eq!(
        (sped.start, sped.speed),
        (secs(0.5), Speed::from_factor(4.0))
    );
    // Undo puts the range back as it was, Redo as it became.
    undo(&mut h);
    assert_eq!(
        app(&mut h).state.timeline.range,
        Some((secs(0.5), secs(1.5)))
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(
        app(&mut h).state.timeline.range,
        Some((secs(0.5), secs(1.0)))
    );
    undo(&mut h);

    // The Speed section with the badges of the clips, in the core languages.
    let a = app(&mut h);
    a.state.timeline.range = None;
    a.state.selection = vec![clip];
    a.state.playhead = secs(0.2);
    h.run_idle();
    h.get_by_role_and_label(Role::Slider, "Speed")
        .scroll_to_me();
    shown_frames(&mut h);
    screenshot(&mut h, "51-speed-en");
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::German));
    h.run_idle();
    h.get_by_label("Tonhöhe beibehalten");
    h.get_by_role_and_label(Role::Slider, "Geschwindigkeit")
        .scroll_to_me();
    shown_frames(&mut h);
    screenshot(&mut h, "52-speed-de");
    app(&mut h).set_language(&ctx, Some(Language::Russian));
    h.run_idle();
    h.get_by_role_and_label(Role::Slider, "Скорость")
        .scroll_to_me();
    shown_frames(&mut h);
    screenshot(&mut h, "53-speed-ru");
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();

    // Hold First Frame: the clip's first frame before it, as long as the still dragged
    // last, with time inserted on all tracks.
    let before = get(&mut h, clip);
    app(&mut h).state.run(Action::HoldFirstFrame);
    h.run_idle();
    let a = app(&mut h);
    let [first] = a.state.selection[..] else {
        panic!("the held frame is selected: {:?}", a.state.selection);
    };
    let first = a.project().timeline.clip(first).unwrap().clone();
    assert!(first.is_still());
    let length = a.state.speed.freeze_length;
    assert_eq!(length, held.duration + grown);
    assert_eq!((first.start, first.duration), (Time::ZERO, length));
    assert_eq!(first.source_in, before.source_in);
    assert_eq!(get(&mut h, clip).start, before.start + length);
    shown_frames(&mut h);
    screenshot(&mut h, "54-hold");
}

/// The freeze region: added from the drawer with the media frame under the playhead,
/// edited on the canvas (a corner handle, then the inside: one undo step each) and in
/// its properties group; Esc ends the canvas editing.
fn freeze_region_flow() {
    use ct_app::ui::picture_region::{Grab, handle_point, screen_map};
    use ct_app::ui::tools::Tool;
    use ct_model::effects::FreezeRegion;
    use ct_model::{Clip, ClipSource, Speed, Time};
    let secs = Time::from_seconds;
    let video = generate_fixture(
        "demo.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1280x720:r=30:d=6",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=330:sample_rate=48000:duration=6",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ],
    );
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![video]);
    run_until(&mut h, |a| a.project().media.len() == 1);
    // The playhead stays on the video, whose frames arrive one by one after each edit:
    // `run` gives up after a few repaints on a busy machine, so this steps in real time
    // until they are there and the UI is idle (scrolling done). It draws at least two
    // frames, so that actions run at the end of the first one are shown.
    let settle = |h: &mut Harness<'static, Option<EditorApp>>| {
        let start = std::time::Instant::now();
        h.step();
        loop {
            h.step();
            let idle = h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay
                != std::time::Duration::ZERO;
            if idle && app(h).player.frames_ready() {
                return;
            }
            assert!(start.elapsed().as_secs() < 20, "timed out");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    let a = app(&mut h);
    let media = a.project().media[0].id;
    let clip = a.add_media_to_timeline(media, 0, secs(0.5)).unwrap();
    // At 2× the playhead at 1.5 s shows the media at 2 s.
    a.edit("Speed", |p| {
        p.timeline.set_speed(&[clip], Speed::from_factor(2.0), None)
    });
    let matte = a
        .edit("Matte", |p| {
            let matte = Clip::new(
                secs(4.0),
                secs(2.0),
                ClipSource::Color([40, 120, 220, 255]),
                Time::ZERO,
                None,
            );
            p.timeline.insert_clip(0, matte)
        })
        .unwrap();
    a.state.active_tool = Tool::VisualFx;
    a.state.selection = vec![matte];
    a.state.playhead = secs(1.5);
    a.state.timeline.request_fit();
    settle(&mut h);
    let region = |h: &mut Harness<'static, Option<EditorApp>>| {
        app(h).project().timeline.clip(clip).unwrap().effects.freeze
    };
    let editing = |h: &mut Harness<'static, Option<EditorApp>>| app(h).state.canvas.region_edit;

    // Only video clips can have one.
    h.get_by_label("Freeze region").click();
    settle(&mut h);
    let a = app(&mut h);
    assert!(a.project().timeline.clip(matte).unwrap().effects.is_empty());
    assert_eq!(
        a.state.notice.as_ref().map(|n| n.text.clone()),
        Some(ct_i18n::tr("fx-freeze-video-only"))
    );
    // Out of the way of the screenshots.
    a.state.notice = None;

    // On the video it freezes the media frame under the playhead and is edited on the
    // canvas right away; adding it is one undo step.
    a.state.selection = vec![clip];
    settle(&mut h);
    h.get_by_label("Freeze region").click();
    settle(&mut h);
    let added = region(&mut h).expect("the region is added");
    assert_eq!(added.frame, secs(2.0));
    assert_eq!(added.rect, FreezeRegion::default().rect);
    assert_eq!(editing(&mut h), Some(clip));
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert!(region(&mut h).is_none());
    assert_eq!(editing(&mut h), None, "editing ends with the region");
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(region(&mut h), Some(added));
    h.get_by_label("Edit on canvas").scroll_to_me();
    settle(&mut h);
    h.get_by_label("Edit on canvas").click();
    settle(&mut h);
    assert_eq!(editing(&mut h), Some(clip));

    // Picture fractions → screen points, as the canvas draws the clip.
    let map = |h: &mut Harness<'static, Option<EditorApp>>| {
        let a = app(h);
        let c = a.project().timeline.clip(clip).unwrap();
        let pl = ct_engine::composition::placement(a.project(), c, 0, a.state.playhead).unwrap();
        let view = a.state.canvas.last_view;
        screen_map(
            pl.full_transform,
            view.min,
            view.width() / a.canvas_size()[0] as f32,
        )
    };
    // The preview's pixels inside the region `rect` (the clip is not turned), a few
    // points in from the outline and handles drawn over it; `None` without a GPU.
    let pixels = |h: &mut Harness<'static, Option<EditorApp>>, rect: [f32; 4]| {
        let m = map(h);
        let [x0, y0] = m.apply(rect[0], rect[1]);
        let [x1, y1] = m.apply(rect[0] + rect[2], rect[1] + rect[3]);
        let inset = 6.0;
        let xs = (x0 + inset).ceil() as u32..(x1 - inset).floor() as u32;
        let ys = (y0 + inset).ceil() as u32..(y1 - inset).floor() as u32;
        assert!(
            xs.len() >= 8 && ys.len() >= 8,
            "{rect:?} is too small to check: {xs:?} × {ys:?}"
        );
        let image = h.render().ok()?;
        Some(
            ys.flat_map(|y| xs.clone().map(move |x| (x, y)))
                .map(|(x, y)| image.get_pixel(x, y).0)
                .collect::<Vec<[u8; 4]>>(),
        )
    };
    // What the region would show at `playhead` if it did not freeze: its frame set to
    // the media time there for a moment.
    let unfrozen = |h: &mut Harness<'static, Option<EditorApp>>, playhead: Time| {
        let a = app(h);
        a.state.playhead = playhead;
        let c = a.project().timeline.clip(clip).unwrap();
        let (shown, rect) = (c.source_time(playhead), c.effects.freeze.unwrap().rect);
        a.edit_clip_live("Probe", clip, |c| {
            if let Some(r) = &mut c.effects.freeze {
                r.frame = shown;
            }
        });
        a.finish_live_edit();
        settle(h);
        let live = pixels(h, rect);
        app(h).state.run(Action::Undo);
        settle(h);
        live
    };
    // While the playhead shows `playhead`, the region shows its frozen frame, which
    // the picture showed at `frozen_at`: compared with both pictures.
    let assert_frozen = |h: &mut Harness<'static, Option<EditorApp>>,
                         frozen_at: Time,
                         playhead: Time,
                         name: &str| {
        let rect = region(h).unwrap().rect;
        app(h).state.playhead = frozen_at;
        settle(h);
        let frozen = pixels(h, rect);
        let live = unfrozen(h, playhead);
        assert_eq!(app(h).state.playhead, playhead);
        screenshot(h, name);
        let (Some(frozen), Some(live), Some(shown)) = (frozen, live, pixels(h, rect)) else {
            return;
        };
        // The share of pixels that differ clearly. In the test picture, the noisy
        // squares change about 6 % of the default region's pixels from frame to frame
        // and the moving bar 10 to 35 % of a region it crosses.
        let difference = |a: &[[u8; 4]], b: &[[u8; 4]]| {
            let clear = a
                .iter()
                .zip(b)
                .filter(|(p, q)| (0..3).any(|k| p[k].abs_diff(q[k]) > 24))
                .count();
            clear as f64 / a.len() as f64
        };
        let (to_frozen, to_live) = (difference(&shown, &frozen), difference(&shown, &live));
        eprintln!("{name}: {to_frozen:.3} from the frozen frame, {to_live:.3} from the live one");
        assert!(
            to_frozen == 0.0 && to_live > 0.05,
            "{name}: {to_frozen} of the pixels differ from the frozen frame, {to_live} from \
             the live one"
        );
    };

    // At 3.2 s the clip shows media second 5.4, where the moving bar crosses the
    // region; the region keeps showing second 2.
    assert_frozen(&mut h, secs(1.5), secs(3.2), "46-freeze-region");
    assert_eq!(region(&mut h), Some(added), "probing left no trace");
    let transform = app(&mut h)
        .project()
        .timeline
        .clip(clip)
        .unwrap()
        .transform
        .clone();

    // The bottom right handle resizes the region; its top left corner stays.
    let before = added.rect;
    let m = map(&mut h);
    let [x, y] = m.apply(
        handle_point(before, Grab::Corner(2))[0],
        handle_point(before, Grab::Corner(2))[1],
    );
    let from = egui::pos2(x, y);
    let to = from + egui::vec2(-60.0, -40.0);
    drag_between(&mut h, from, to);
    let after = region(&mut h).unwrap().rect;
    let target = m.invert([to.x, to.y]).unwrap();
    assert_eq!([after[0], after[1]], [before[0], before[1]]);
    assert!(
        (after[0] + after[2] - target[0]).abs() < 0.003
            && (after[1] + after[3] - target[1]).abs() < 0.003,
        "{after:?} ends at {target:?}"
    );
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(region(&mut h).unwrap().rect, before, "one undo step");
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(region(&mut h).unwrap().rect, after);

    // Dragging the inside moves it; the clip itself stays where it is.
    let before = after;
    let m = map(&mut h);
    let [x, y] = m.apply(
        handle_point(before, Grab::Body)[0],
        handle_point(before, Grab::Body)[1],
    );
    let from = egui::pos2(x, y);
    let to = from + egui::vec2(-150.0, -90.0);
    drag_between(&mut h, from, to);
    let after = region(&mut h).unwrap().rect;
    let [u0, v0] = m.invert([from.x, from.y]).unwrap();
    let [u1, v1] = m.invert([to.x, to.y]).unwrap();
    assert!(
        (after[0] - (before[0] + u1 - u0)).abs() < 0.003
            && (after[1] - (before[1] + v1 - v0)).abs() < 0.003,
        "{before:?} moved to {after:?}"
    );
    assert!((after[2] - before[2]).abs() < 1e-6 && (after[3] - before[3]).abs() < 1e-6);
    assert_eq!(
        app(&mut h).project().timeline.clip(clip).unwrap().transform,
        transform
    );
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(region(&mut h).unwrap().rect, before, "one undo step");
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);

    // Use frame at playhead takes the media frame shown there.
    app(&mut h).state.playhead = secs(2.0);
    settle(&mut h);
    h.get_by_label_contains("Use frame at playhead")
        .scroll_to_me();
    settle(&mut h);
    h.get_by_label_contains("Use frame at playhead").click();
    settle(&mut h);
    assert_eq!(region(&mut h).unwrap().frame, secs(3.0));
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(region(&mut h).unwrap().frame, secs(2.0), "one undo step");
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);

    // Esc ends the canvas editing and keeps the clip selected; the next one deselects.
    assert_eq!(editing(&mut h), Some(clip));
    h.key_press(Key::Escape);
    settle(&mut h);
    assert_eq!(editing(&mut h), None);
    assert_eq!(app(&mut h).state.selection, [clip]);
    h.key_press(Key::Escape);
    settle(&mut h);
    assert!(app(&mut h).state.selection.is_empty());

    // Russian labels are the longest.
    app(&mut h).state.selection = vec![clip];
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::Russian));
    settle(&mut h);
    h.get_by_label("Править на холсте").scroll_to_me();
    settle(&mut h);
    h.get_by_label("Править на холсте").click();
    settle(&mut h);
    assert_eq!(editing(&mut h), Some(clip));
    // The region now keeps media second 3 (shown at 2 s) while the clip plays on: at
    // about 1.87 s it shows media frame 82, where the moving bar crosses the region.
    assert_frozen(
        &mut h,
        secs(2.0),
        secs(0.5 + 82.0 / 60.0),
        "47-freeze-region-ru",
    );
    app(&mut h).set_language(&ctx, Some(Language::English));
}

#[path = "scenarios/menu_hover.rs"]
mod menu_hover;

#[test]
fn main_menu_hover_scenarios() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    menu_hover::switching_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn main_menu_close_and_keyboard_controls() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    menu_hover::closing_and_keyboard_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn main_menu_unrelated_popup_controls() {
    let _serial = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    menu_hover::unrelated_popup_flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/range_handles_lifecycle.rs"]
mod range_handles_lifecycle;

#[test]
fn range_handles_group_lifecycle_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    range_handles_lifecycle::groups_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn range_handles_owner_lifecycle_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    range_handles_lifecycle::owners_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn range_handles_release_lifecycle_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    range_handles_lifecycle::release_flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn range_handles_fullscreen_lifecycle_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    range_handles_lifecycle::fullscreen_flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/export_chapter_controls.rs"]
mod export_chapter_controls;

#[test]
fn export_chapter_clip_marker_controls_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    export_chapter_controls::positive(export_chapter_controls::Case::Clip);
    ct_i18n::set_language(Language::English);
}

#[test]
fn export_chapter_nested_marker_controls_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    export_chapter_controls::positive(export_chapter_controls::Case::Nested);
    ct_i18n::set_language(Language::English);
}

#[test]
fn export_chapter_eligibility_controls_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    export_chapter_controls::controls();
    ct_i18n::set_language(Language::English);
}

#[test]
fn export_chapter_container_output_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    export_chapter_controls::muxed_output();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/html_export.rs"]
mod html_export;

#[test]
fn html_export_delivery_controls_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    html_export::controls();
    ct_i18n::set_language(Language::English);
}

#[test]
fn html_export_invalid_profile_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    html_export::invalid_profile();
    ct_i18n::set_language(Language::English);
}

#[test]
fn html_export_actual_packages_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    html_export::packages();
    ct_i18n::set_language(Language::English);
}

#[test]
fn html_export_switchable_captions_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    html_export::captions();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/linked_partners.rs"]
mod linked_partners;

#[test]
fn timeline_linked_partner_indication_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    linked_partners::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn timeline_linked_partner_locks_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    linked_partners::expanded::locks();
    ct_i18n::set_language(Language::English);
}

#[test]
fn timeline_linked_partner_ownership_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    linked_partners::expanded::ownership();
    ct_i18n::set_language(Language::English);
}

#[test]
fn timeline_linked_partner_history_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    linked_partners::expanded::history();
    ct_i18n::set_language(Language::English);
}

#[test]
fn timeline_linked_partner_narrow_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    linked_partners::expanded::narrow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/caption_list.rs"]
mod caption_list;

#[test]
fn caption_list_virtualization_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_list::virtualization();
    ct_i18n::set_language(Language::English);
}

#[test]
fn caption_list_reveal_scroll_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_list::reveal_and_scroll();
    ct_i18n::set_language(Language::English);
}

#[test]
fn caption_list_narrow_unicode_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_list::narrow_unicode();
    ct_i18n::set_language(Language::English);
}

#[test]
fn caption_list_gesture_history_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_list::gesture_history();
    ct_i18n::set_language(Language::English);
}

#[test]
fn caption_list_overlap_order_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_list::overlap_order();
    ct_i18n::set_language(Language::English);
}

#[test]
fn caption_list_stable_identity_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_list::stable_row_identity();
    ct_i18n::set_language(Language::English);
}

#[test]
fn caption_lane_content_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_list::lane_content_fonts();
    ct_i18n::set_language(Language::English);
}

#[test]
fn caption_list_content_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_list::list_content_fonts();
    ct_i18n::set_language(Language::English);
}

#[test]
fn caption_editor_content_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_list::editor_content_fonts();
    ct_i18n::set_language(Language::English);
}

#[test]
fn caption_content_edit_history_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_list::content_edit_history();
    ct_i18n::set_language(Language::English);
}

#[test]
fn caption_overscan_content_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_list::overscan_content_fonts();
    ct_i18n::set_language(Language::English);
}

#[test]
fn caption_hidden_editor_content_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_list::hidden_editor_content_fonts();
    ct_i18n::set_language(Language::English);
}

#[test]
fn caption_hidden_lane_content_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_list::hidden_lane_content_fonts();
    ct_i18n::set_language(Language::English);
}

#[test]
fn annotation_hidden_editor_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    annotation_content_fonts::visibility::clipped_editor();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/annotation_content_fonts.rs"]
mod annotation_content_fonts;

#[test]
fn annotation_editor_content_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    annotation_content_fonts::editor();
    ct_i18n::set_language(Language::English);
}

#[test]
fn annotation_timeline_content_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    annotation_content_fonts::timeline();
    ct_i18n::set_language(Language::English);
}

#[test]
fn annotation_editor_accessible_name_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    annotation_content_fonts::accessible_name();
    ct_i18n::set_language(Language::English);
}

#[test]
fn annotation_first_typing_content_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    annotation_content_fonts::first_typing();
    ct_i18n::set_language(Language::English);
}

#[test]
fn annotation_first_paste_content_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    annotation_content_fonts::first_paste();
    ct_i18n::set_language(Language::English);
}

#[test]
fn annotation_heading_content_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    annotation_content_fonts::visibility::heading_only();
    ct_i18n::set_language(Language::English);
}

#[test]
fn annotation_displayed_name_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    annotation_content_fonts::visibility::displayed_names_only();
    ct_i18n::set_language(Language::English);
}

#[test]
fn annotation_label_visibility_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    annotation_content_fonts::visibility::label_geometry();
    ct_i18n::set_language(Language::English);
}

#[test]
fn annotation_locked_partner_fonts_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    annotation_content_fonts::visibility::locked_partner();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_list_editing_provenance_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::editing_provenance();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_list_narrow_languages_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::narrow_languages();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_content_fonts_paste_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::content_fonts_paste();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_content_fonts_clip_tooltip_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::content_fonts_clip_tooltip();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_content_fonts_localized_inputs_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::content_fonts_localized_inputs();
    ct_i18n::set_language(Language::English);
}

#[test]
fn marker_content_fonts_localized_presentation_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    marker_list::content_fonts_localized_presentation();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/properties_behavior.rs"]
mod properties_behavior;

#[test]
fn properties_behavior_typing_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    properties_behavior::typing();
    ct_i18n::set_language(Language::English);
}

#[test]
fn properties_behavior_pointer_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    properties_behavior::pointer();
    ct_i18n::set_language(Language::English);
}

#[test]
fn properties_behavior_timing_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    properties_behavior::timing();
    ct_i18n::set_language(Language::English);
}

#[test]
fn properties_behavior_context_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    properties_behavior::context();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/group_name_fonts.rs"]
mod group_name_fonts;

#[test]
fn group_name_fonts_editor_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    group_name_fonts::editor();
    ct_i18n::set_language(Language::English);
}

#[test]
fn group_name_fonts_tab_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    group_name_fonts::tab();
    ct_i18n::set_language(Language::English);
}

#[test]
fn group_name_fonts_timeline_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    group_name_fonts::timeline();
    ct_i18n::set_language(Language::English);
}

#[test]
fn group_name_fonts_paste_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    group_name_fonts::paste();
    ct_i18n::set_language(Language::English);
}

#[test]
fn group_name_fonts_disabled_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    group_name_fonts::disabled();
    ct_i18n::set_language(Language::English);
}

#[test]
fn group_name_fonts_heading_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    group_name_fonts::heading();
    ct_i18n::set_language(Language::English);
}

#[test]
fn group_name_fonts_hidden_editor_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    group_name_fonts::hidden_editor();
    ct_i18n::set_language(Language::English);
}

#[test]
fn group_name_fonts_labels_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    group_name_fonts::labels();
    ct_i18n::set_language(Language::English);
}

#[test]
fn group_name_fonts_hidden_tab_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    group_name_fonts::hidden_tab();
    ct_i18n::set_language(Language::English);
}

#[test]
fn group_name_fonts_localized_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    group_name_fonts::localized();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/proxy_queue.rs"]
mod proxy_queue;

#[test]
fn preview_proxy_batch_explicit_selection_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    proxy_queue::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn preview_proxy_batch_players_and_exports_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    preview_proxy::batch_flow();
    ct_i18n::set_language(Language::English);
}

#[path = "../../../tools/test_support/failure_artifacts.rs"]
mod failure_artifacts;

#[test]
#[ignore = "requires owned models, declared public input and adjacent verified helper"]
fn caption_generate_chosen_audio_native_localized_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_generation_video_native::flow_choice();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/caption_generation_long_native.rs"]
mod caption_generation_long_native;

#[test]
#[ignore = "requires owned models, declared public input and adjacent verified helper"]
fn caption_generate_long_video_short_crop_native_localized_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_generation_long_native::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/caption_generation_long.rs"]
mod caption_generation_long;

#[test]
fn caption_generate_long_source_short_crop_controls_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    caption_generation_long::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/e20_alignment_baseline.rs"]
mod e20_alignment_baseline;

#[test]
fn e20_existing_palette_two_imported_audio_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    e20_alignment_baseline::flow(false);
    ct_i18n::set_language(Language::English);
}

#[test]
fn e20_align_audio_missing_command_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    e20_alignment_baseline::flow(true);
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/e20_alignment_ui.rs"]
mod e20_alignment_ui;

#[test]
fn e20_alignment_localized_review_audition_apply_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    e20_alignment_ui::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/timed_layout_ui.rs"]
mod timed_layout_ui;

#[test]
fn timed_layout_review_preview_apply_undo_reopen_scenario() {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    timed_layout_ui::flow();
}

#[path = "scenarios/timed_layout_portrait.rs"]
mod timed_layout_portrait;
#[path = "scenarios/timed_layout_portrait_export.rs"]
mod timed_layout_portrait_export;

#[test]
fn timed_layout_nested_portrait_encoded_export_scenario() {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    timed_layout_portrait::flow();
}

#[cfg(windows)]
#[path = "scenarios/automation_ui.rs"]
mod automation_ui;

#[cfg(windows)]
#[test]
fn local_automation_explicit_session_and_output_grants_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    automation_ui::flow();
    ct_i18n::set_language(Language::English);
}

#[cfg(windows)]
#[test]
fn local_automation_explicit_input_approval_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    automation_ui::input_grants();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/training_ui.rs"]
mod training_ui;

#[test]
fn html_training_authoring_apply_cancel_history_and_persistence_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    training_ui::flow();
    ct_i18n::set_language(Language::English);
}

#[test]
fn html_training_quiz_types_weights_apply_undo_and_persistence_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    training_ui::quiz_types();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/scorm_export.rs"]
mod scorm_export;

#[test]
fn scorm12_export_delivery_selection_queue_and_cancel_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    scorm_export::controls();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/svg_artwork.rs"]
mod svg_artwork;

#[test]
fn svg_artwork_import_color_history_and_embedded_persistence_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    svg_artwork::flow();
    ct_i18n::set_language(Language::English);
}

#[path = "scenarios/lottie_artwork.rs"]
mod lottie_artwork;

#[test]
fn lottie_artwork_import_color_history_and_embedded_persistence_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    lottie_artwork::flow();
    ct_i18n::set_language(Language::English);
}

#[cfg(windows)]
#[path = "scenarios/screenshot_tutorial.rs"]
mod screenshot_tutorial;

#[cfg(windows)]
#[test]
fn screenshot_tutorial_review_insert_history_and_package_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    screenshot_tutorial::flow();
    ct_i18n::set_language(Language::English);
}

#[cfg(windows)]
#[path = "scenarios/custom_color.rs"]
mod custom_color;

#[cfg(windows)]
#[test]
fn custom_color_review_preview_apply_undo_export_and_reopen_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    custom_color::flow();
    ct_i18n::set_language(Language::English);
}
