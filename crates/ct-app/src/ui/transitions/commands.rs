//! Explicit edge operations share the properties panel's duration/easing policy.
use crate::{app::EditorApp, ui::properties::commands::selected_clip};
use ct_model::{
    Edge,
    transition::{DEFAULT_TRANSITION, Transition, TransitionKind},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Kind(Edge, TransitionKind),
    Remove(Edge),
}
impl Command {
    pub fn all() -> Vec<Self> {
        [Edge::Start, Edge::End]
            .into_iter()
            .flat_map(|edge| {
                std::iter::once(Self::Remove(edge)).chain(
                    TransitionKind::ALL
                        .into_iter()
                        .map(move |kind| Self::Kind(edge, kind)),
                )
            })
            .collect()
    }
    fn edge(self) -> Edge {
        match self {
            Self::Kind(edge, _) | Self::Remove(edge) => edge,
        }
    }
    pub fn stable_id(self) -> String {
        let edge = if self.edge() == Edge::Start {
            "start"
        } else {
            "end"
        };
        match self {
            Self::Kind(_, kind) => format!("transition.{edge}.{}", super::kind_label(kind)),
            Self::Remove(_) => format!("transition.{edge}.remove"),
        }
    }
    pub fn label(self) -> String {
        match self {
            Self::Kind(edge, kind) => ct_i18n::tr!(
                if edge == Edge::Start {
                    "palette-transition-start"
                } else {
                    "palette-transition-end"
                },
                name = ct_i18n::tr(super::kind_label(kind))
            ),
            Self::Remove(edge) => ct_i18n::tr(if edge == Edge::Start {
                "palette-transition-remove-start"
            } else {
                "palette-transition-remove-end"
            }),
        }
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        selected_clip(app).is_some_and(|clip| {
            clip.source.has_video()
                && match self {
                    Self::Kind(..) => true,
                    Self::Remove(Edge::Start) => clip.transitions.start.is_some(),
                    Self::Remove(Edge::End) => clip.transitions.end.is_some(),
                }
        })
    }
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        let clip = selected_clip(app).unwrap();
        let id = clip.id;
        let edge = self.edge();
        let current = if edge == Edge::Start {
            clip.transitions.start
        } else {
            clip.transitions.end
        };
        let transition = match self {
            Self::Remove(_) => None,
            Self::Kind(_, kind) => Some(Transition {
                kind: current
                    .and_then(|transition| transition.kind.direction())
                    .map_or(kind, |direction| kind.with_direction(direction)),
                duration: current.map_or(DEFAULT_TRANSITION, |transition| transition.duration),
                easing: current.and_then(|transition| transition.easing),
            }),
        };
        app.finish_live_edit();
        app.edit(&self.label(), |project| {
            project.timeline.set_transition(id, edge, transition)
        });
    }
}
