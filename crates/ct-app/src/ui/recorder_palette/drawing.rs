use ct_model::recording_drawing::DrawingTool;

/// Operations on the current recording's editable drawing stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawingCommand {
    Mode(Option<DrawingTool>),
    UndoLast,
    HideAll,
}

impl DrawingCommand {
    pub(crate) fn label_id(self) -> &'static str {
        match self {
            Self::Mode(None) => "recorder-draw-pointer",
            Self::Mode(Some(DrawingTool::Pen)) => "recorder-draw-pen",
            Self::Mode(Some(DrawingTool::Arrow)) => "annotation-arrow",
            Self::Mode(Some(DrawingTool::Rectangle)) => "shape-rectangle",
            Self::Mode(Some(DrawingTool::Highlight)) => "effect-highlight",
            Self::Mode(Some(DrawingTool::Pixelate)) => "effect-pixelate",
            Self::UndoLast => "recorder-draw-undo",
            Self::HideAll => "recorder-draw-clear",
        }
    }
}
