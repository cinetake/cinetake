//! Annotation creation, category navigation and favorite lifecycle commands.
use super::Category;
use crate::app::EditorApp;
use ct_i18n::tr;
use ct_model::annotation::{
    AnnotationKind, ShapeKind, SpectrumBandCount, SpectrumInnerRadius, SpectrumStyle, Stroke,
    TextBlock, WaveformDisplayWindow,
};
use ct_model::{Annotation, ClipId, ClipSource};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Open(Category),
    AddText,
    ToggleSketch,
    SaveFavorite,
    SetSpectrumBands(SpectrumBandCount),
    SetWaveformWindow(WaveformDisplayWindow),
    /// Switches a spectrum to another style with that style's default options.
    SetSpectrumStyle(SpectrumStyle),
    SetSpectrumInnerRadius(SpectrumInnerRadius),
    ToggleSpectrumLineFill,
}

/// Translation id of a spectrum style's name.
pub fn spectrum_style_label(style: SpectrumStyle) -> &'static str {
    match style {
        SpectrumStyle::Bars => "audio-spectrum-style-bars",
        SpectrumStyle::Radial { .. } => "audio-spectrum-style-radial",
        SpectrumStyle::Line { .. } => "audio-spectrum-style-line",
    }
}

impl Command {
    pub fn all() -> Vec<Self> {
        Category::ALL
            .into_iter()
            .map(Self::Open)
            .chain([Self::AddText, Self::ToggleSketch, Self::SaveFavorite])
            .chain(SpectrumBandCount::ALL.map(Self::SetSpectrumBands))
            .chain(WaveformDisplayWindow::ALL.map(Self::SetWaveformWindow))
            .chain(SpectrumStyle::CHOICES.map(Self::SetSpectrumStyle))
            .chain(SpectrumInnerRadius::ALL.map(Self::SetSpectrumInnerRadius))
            .chain([Self::ToggleSpectrumLineFill])
            .collect()
    }
    pub fn stable_id(self) -> String {
        match self {
            Self::Open(category) => format!("annotation.open.{}", category.label()),
            Self::AddText => "annotation.add_text".into(),
            Self::ToggleSketch => "annotation.toggle_sketch".into(),
            Self::SaveFavorite => "annotation.save_favorite".into(),
            Self::SetSpectrumBands(bands) => format!("annotation.spectrum_bands.{}", bands.count()),
            Self::SetWaveformWindow(window) => {
                format!("annotation.waveform_window.{}", window.millis())
            }
            Self::SetSpectrumStyle(style) => format!("annotation.spectrum_style.{}", style.id()),
            Self::SetSpectrumInnerRadius(radius) => {
                format!("annotation.spectrum_inner_radius.{}", radius.percent())
            }
            Self::ToggleSpectrumLineFill => "annotation.spectrum_line_fill".into(),
        }
    }
    pub fn label(self) -> String {
        match self {
            Self::Open(category) => {
                ct_i18n::tr!("palette-open-category", name = tr(category.label()))
            }
            Self::AddText => tr("prop-add-text"),
            Self::ToggleSketch => tr("sketch-animate"),
            Self::SaveFavorite => tr("annotations-add-favorite"),
            Self::SetSpectrumBands(bands) => {
                ct_i18n::tr!("palette-spectrum-bands", count = bands.count() as i64)
            }
            Self::SetWaveformWindow(window) => {
                ct_i18n::tr!(
                    "palette-waveform-window",
                    duration = i64::from(window.millis())
                )
            }
            Self::SetSpectrumStyle(style) => {
                ct_i18n::tr!(
                    "palette-spectrum-style",
                    style = tr(spectrum_style_label(style))
                )
            }
            Self::SetSpectrumInnerRadius(radius) => {
                ct_i18n::tr!(
                    "palette-spectrum-inner-radius",
                    percent = i64::from(radius.percent())
                )
            }
            Self::ToggleSpectrumLineFill => tr("audio-spectrum-line-fill"),
        }
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        if matches!(self, Self::Open(_)) {
            return true;
        }
        let Some((_, annotation)) = selected(app) else {
            return false;
        };
        match self {
            Self::AddText => {
                matches!(annotation.kind, AnnotationKind::Shape(_)) && annotation.text.is_none()
            }
            Self::ToggleSketch => matches!(
                annotation.kind,
                AnnotationKind::Shape(ShapeKind::Ellipse) | AnnotationKind::Line { .. }
            ),
            Self::SaveFavorite => true,
            Self::SetSpectrumBands(bands) => {
                annotation.kind == AnnotationKind::AudioSpectrum
                    && annotation.spectrum_bands != bands
            }
            Self::SetWaveformWindow(window) => {
                annotation.kind == AnnotationKind::AudioWaveform
                    && annotation.waveform_window_ms != window
            }
            Self::SetSpectrumStyle(style) => {
                annotation.kind == AnnotationKind::AudioSpectrum
                    && !annotation.spectrum_style.same_style(style)
            }
            Self::SetSpectrumInnerRadius(radius) => {
                annotation.kind == AnnotationKind::AudioSpectrum
                    && matches!(annotation.spectrum_style,
                        SpectrumStyle::Radial { inner_radius } if inner_radius != radius)
            }
            Self::ToggleSpectrumLineFill => {
                annotation.kind == AnnotationKind::AudioSpectrum
                    && matches!(annotation.spectrum_style, SpectrumStyle::Line { .. })
            }
            Self::Open(_) => unreachable!(),
        }
    }
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        app.finish_live_edit();
        if let Self::Open(category) = self {
            app.state.annotations.category = category;
            app.state.active_tool = super::super::tools::Tool::Annotations;
            app.settings.show_tools = true;
            return;
        }
        let (id, annotation) = selected(app).unwrap();
        if self == Self::SaveFavorite {
            let mut annotation = annotation.clone();
            // A global style preset cannot own a track in its originating project.
            if !annotation.audio_source.is_composition() {
                annotation.audio_source = ct_model::annotation::AudioVisualizerSource::Unbound;
            }
            app.settings.favorite_annotations.push(annotation);
            app.state.annotations.favorites_revision += 1;
            app.save_settings();
            app.notify(tr("annotations-favorite-added"), false);
            return;
        }
        app.edit(&self.label(), |project| {
            let at = project
                .timeline
                .find(id)
                .ok_or(ct_model::EditError::NotFound)?;
            if let ClipSource::Annotation(annotation) =
                &mut project.timeline.tracks[at.track].clips[at.index].source
            {
                match self {
                    Self::SetSpectrumBands(bands) => annotation.spectrum_bands = bands,
                    Self::SetWaveformWindow(window) => annotation.waveform_window_ms = window,
                    Self::SetSpectrumStyle(style) => annotation.spectrum_style = style,
                    Self::SetSpectrumInnerRadius(radius) => {
                        if let SpectrumStyle::Radial { inner_radius } =
                            &mut annotation.spectrum_style
                        {
                            *inner_radius = radius;
                        }
                    }
                    Self::ToggleSpectrumLineFill => {
                        if let SpectrumStyle::Line { fill } = &mut annotation.spectrum_style {
                            *fill = !*fill;
                        }
                    }
                    Self::AddText => {
                        annotation.text = Some(TextBlock {
                            text: tr("annotation-sample-text"),
                            ..TextBlock::default()
                        })
                    }
                    Self::ToggleSketch => {
                        let enabled = annotation.sketch.is_none();
                        annotation.sketch = enabled.then(ct_model::sketch::Sketch::default);
                        if enabled {
                            annotation.style.fill = None;
                            annotation.style.stroke.get_or_insert(Stroke {
                                color: [235, 64, 52, 255],
                                width: 10.0,
                                dashed: false,
                            });
                        }
                    }
                    _ => unreachable!(),
                }
            }
            Ok(())
        });
    }
}

fn selected(app: &EditorApp) -> Option<(ClipId, &Annotation)> {
    if app.is_focused_scope_locked() {
        return None;
    }
    let [id] = app.state.selection.as_slice() else {
        return None;
    };
    let at = app.project().timeline.find(*id)?;
    let track = &app.project().timeline.tracks[at.track];
    if track.locked {
        return None;
    }
    match &track.clips[at.index].source {
        ClipSource::Annotation(annotation) => Some((*id, annotation)),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub struct FavoriteCommand {
    document: u64,
    revision: u64,
    index: usize,
    annotation: Annotation,
    remove: bool,
}
impl FavoriteCommand {
    pub fn for_index(app: &EditorApp, index: usize, remove: bool) -> Option<Self> {
        Some(Self {
            document: app.doc.instance_id(),
            revision: app.state.annotations.favorites_revision,
            index,
            annotation: app.settings.favorite_annotations.get(index)?.clone(),
            remove,
        })
    }
    pub fn label(&self) -> String {
        ct_i18n::tr!(
            if self.remove {
                "palette-remove-favorite"
            } else {
                "palette-insert-favorite"
            },
            name = super::super::annotation_props::annotation_label(&self.annotation),
            index = (self.index + 1) as i64
        )
    }
    pub fn enabled(&self, app: &EditorApp) -> bool {
        self.document == app.doc.instance_id()
            && self.revision == app.state.annotations.favorites_revision
            && app.settings.favorite_annotations.get(self.index) == Some(&self.annotation)
            && (self.remove || !app.is_focused_scope_locked())
    }
    pub fn execute(&self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        app.finish_live_edit();
        if self.remove {
            app.settings.favorite_annotations.remove(self.index);
            app.state.annotations.favorites_revision += 1;
            app.save_settings();
        } else {
            app.add_annotation(self.annotation.clone(), None, app.state.playhead);
        }
    }
}
