use super::*;
use crate::EditorApp;
use ct_engine::audio_levels::LevelError;

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Inactive,
    Ready([f32; 2]),
    ReadyWaveform {
        levels: [f32; 2],
        window: Arc<ct_draw::WaveformWindow>,
    },
    ReadySpectrum {
        levels: [f32; 2],
        window: Arc<ct_draw::WaveformWindow>,
        spectrum: Option<Arc<ct_draw::SpectrumDisplay>>,
    },
    Pending,
    Failed(WorkerError),
    Unavailable(ScopeError),
    Stale,
}

impl Status {
    pub fn levels(&self) -> Option<[f32; 2]> {
        match self {
            Self::Ready(levels)
            | Self::ReadyWaveform { levels, .. }
            | Self::ReadySpectrum { levels, .. } => Some(*levels),
            _ => None,
        }
    }
    pub fn waveform(&self) -> Option<&ct_draw::WaveformWindow> {
        match self {
            Self::ReadyWaveform { window, .. } | Self::ReadySpectrum { window, .. } => Some(window),
            _ => None,
        }
    }
    pub fn spectrum(&self) -> Option<&ct_draw::SpectrumDisplay> {
        match self {
            Self::ReadySpectrum { spectrum, .. } => spectrum.as_deref(),
            _ => None,
        }
    }
    pub(super) fn signals(&self) -> Option<ct_engine::audio_levels::VisualSignals> {
        Some(ct_engine::audio_levels::VisualSignals {
            levels: self.levels()?,
            waveform: match self {
                Self::ReadyWaveform { window, .. } | Self::ReadySpectrum { window, .. } => {
                    Some(window.clone())
                }
                _ => None,
            },
            spectrum: match self {
                Self::ReadySpectrum { spectrum, .. } => spectrum.clone(),
                _ => None,
            },
        })
    }

    pub fn label_id(&self) -> Option<&'static str> {
        match self {
            Self::Pending => Some("audio-levels-pending"),
            Self::Failed(WorkerError::Level(LevelError::CacheLimit { .. })) => {
                Some("audio-levels-limit")
            }
            Self::Failed(_) => Some("audio-levels-failed"),
            Self::Unavailable(
                ScopeError::SourceLimit { .. }
                | ScopeError::BudgetExceeded { .. }
                | ScopeError::InvalidLimits,
            ) => Some("audio-source-analysis-limit"),
            Self::Unavailable(_) => Some("audio-source-unavailable"),
            Self::Stale => Some("audio-levels-stale"),
            Self::Inactive
            | Self::Ready(_)
            | Self::ReadyWaveform { .. }
            | Self::ReadySpectrum { .. } => None,
        }
    }
}

/// A nonmodal status; raw native/error prose is not exposed as untranslated UI.
pub fn show_status(ui: &mut egui::Ui, app: &mut EditorApp, status: &Status) {
    let Some(label) = status.label_id() else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(ct_i18n::tr(label));
        if matches!(status, Status::Failed(_))
            && ui.button(ct_i18n::tr("audio-levels-retry")).clicked()
        {
            commands::Command::Retry.execute(app);
        }
    });
}

/// Status only: each visual still uses its own coherent signal. One source error
/// may raise a notice, but must not hide another source's ready raster.
pub(super) fn merge(current: &mut Status, incoming: &Status) {
    fn rank(status: &Status) -> u8 {
        match status {
            Status::Inactive => 0,
            Status::Ready(_) | Status::ReadyWaveform { .. } | Status::ReadySpectrum { .. } => 1,
            Status::Pending => 2,
            Status::Stale => 3,
            Status::Unavailable(_) => 4,
            Status::Failed(_) => 5,
        }
    }
    if rank(incoming) > rank(current) {
        *current = incoming.clone();
    }
}
