//! Fresh-context content glyphs, independently of language menu/palette side effects.
use super::*;
use egui::{Context, FontId, epaint::Shape};

const CJK: &str = "日本語";

#[derive(Clone, Copy)]
pub(super) enum Surface {
    Lane,
    List,
    Editor,
}

pub(super) fn run(surface: Surface) {
    // This separate context proves that the existing platform fallback can supply
    // the fixture glyphs. It cannot accidentally prime the editor's own fonts.
    let control = Context::default();
    let mut fonts = ct_app::fonts::FontState::install(&control, Language::English);
    fonts.ensure_cjk(&control, Language::English);
    control
        .run_ui(Default::default(), |_| {})
        .drop_without_applying_deltas();
    let unavailable = missing(&control, CJK);
    assert!(
        unavailable.is_empty(),
        "HOST FONT PREREQUISITE: existing ensure_cjk cannot supply {unavailable:?}; \
         this is not a content-loading regression and must not be treated as one"
    );
    drop(control);

    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let text = if matches!(surface, Surface::Editor) {
        format!("Editor first line\n{CJK}")
    } else {
        CJK.to_owned()
    };
    let source = format!(
        "\u{feff}WEBVTT\r\n\r\n\
         first\r\n00:00:00.000 --> 00:00:01.000 align:start\r\nASCII control\r\n\r\n\
         content\r\n00:01:40.000 --> 00:01:41.000 align:start\r\n{}\r\n\r\n",
        text.replace('\n', "\r\n")
    );
    ct_app::ui::captions::import_text(app(&mut h), &source, CaptionFormat::WebVtt).unwrap();
    app(&mut h)
        .edit("Generated content fade", |project| {
            for cue in &mut project.timeline.captions.cues {
                cue.fade = CaptionFade::with_durations(
                    cue.end - cue.start,
                    Time::from_millis(200),
                    Time::from_millis(300),
                );
            }
            Ok(())
        })
        .unwrap();
    let ids: Vec<_> = app(&mut h)
        .project()
        .timeline
        .captions
        .cues
        .iter()
        .map(|cue| cue.id)
        .collect();
    let selected = match surface {
        Surface::Lane => None,
        Surface::List => Some(ids[0]),
        Surface::Editor => Some(ids[1]),
    };
    ct_app::ui::captions::select(app(&mut h), selected);
    app(&mut h).state.active_tool = match surface {
        Surface::Lane => Tool::Media,
        Surface::List | Surface::Editor => Tool::Captions,
    };
    app(&mut h).settings.show_tools = !matches!(surface, Surface::Lane);
    app(&mut h).state.playhead = Time::ZERO;
    app(&mut h).state.timeline.pixels_per_second = 120.0;
    app(&mut h).state.timeline.scroll_seconds = if matches!(surface, Surface::Lane) {
        99.5
    } else {
        0.0
    };
    let before = Snapshot::take(&mut h);
    h.run_idle();
    // A scheduled set_fonts is applied on the following pass; let the normal UI
    // settle again. No language/palette command or manual ensure call is made here.
    h.step();
    h.run_idle();

    let (painted, area, suffix) = match surface {
        Surface::Lane => {
            let label = format!("{}: {text}", tr("cap-cue"));
            let area = h.get_by_role_and_label(Role::Button, &label).rect();
            assert!(area.is_positive() && h.ctx.viewport_rect().contains_rect(area));
            (text.clone(), area, "lane")
        }
        Surface::List => {
            let label = format!(
                "{} · {text}",
                Time::from_seconds(100.0).timecode(app(&mut h).frame_rate())
            );
            let area = painted_row(&h, &label).expect("actual CJK list row is painted");
            h.get_by_label(&tr("cap-text"));
            (label, area, "list")
        }
        Surface::Editor => {
            let area = h.get_by_label(&tr("cap-text")).rect();
            assert!(area.is_positive() && h.ctx.viewport_rect().contains_rect(area));
            (text.clone(), area, "editor")
        }
    };
    assert!(
        h.output().shapes.iter().any(|shape| {
            shape.clip_rect.intersects(area) && contains_text(&shape.shape, &painted)
        }),
        "{suffix}: actual text shape, not just an accessible label, must be present"
    );
    assert_eq!(ct_i18n::language(), Language::English);
    assert_eq!(app(&mut h).settings.effective_language(), Language::English);
    assert_eq!(app(&mut h).state.timeline.captions.selected, selected);
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .captions
            .export(CaptionFormat::WebVtt),
        source
    );
    before.assert_same(&mut h);
    let missing = missing(&h.ctx, CJK);
    assert!(
        missing.is_empty(),
        "{suffix}: visible caption content requires installed glyphs in a fresh English UI \
         without opening language menus or the palette: {missing:?}"
    );
    screenshot(&mut h, &format!("phase13-caption-content-font-{suffix}-en"));
}

fn missing(ctx: &Context, text: &str) -> Vec<char> {
    ctx.fonts_mut(|fonts| {
        let font = FontId::proportional(14.0);
        text.chars()
            .filter(|ch| !ch.is_whitespace() && !fonts.has_glyph(&font, *ch))
            .collect()
    })
}

fn contains_text(shape: &Shape, expected: &str) -> bool {
    match shape {
        Shape::Text(text) => text.galley.job.text == expected,
        Shape::Vec(shapes) => shapes.iter().any(|shape| contains_text(shape, expected)),
        _ => false,
    }
}
