//! Named speed choices shared by the palette, chips and context menus.
use crate::app::EditorApp;
use ct_i18n::tr;
use ct_model::{Animatable, Clip, ClipId, EditError, Speed, Time};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Quarter,
    Half,
    Normal,
    OneAndHalf,
    Double,
    Four,
    Eight,
    Custom,
    RangeDouble,
    RangeFour,
    RangeEight,
    RangeHalf,
    StillOne,
    StillTwo,
    StillThree,
    StillFive,
    Silence,
}

impl Command {
    pub const ALL: &'static [Self] = &[
        Self::Quarter,
        Self::Half,
        Self::Normal,
        Self::OneAndHalf,
        Self::Double,
        Self::Four,
        Self::Eight,
        Self::Custom,
        Self::RangeDouble,
        Self::RangeFour,
        Self::RangeEight,
        Self::RangeHalf,
        Self::StillOne,
        Self::StillTwo,
        Self::StillThree,
        Self::StillFive,
        Self::Silence,
    ];
    pub fn stable_id(self) -> &'static str {
        match self {
            Self::Quarter => "speed.clip.quarter",
            Self::Half => "speed.clip.half",
            Self::Normal => "speed.clip.normal",
            Self::OneAndHalf => "speed.clip.one_half",
            Self::Double => "speed.clip.double",
            Self::Four => "speed.clip.four",
            Self::Eight => "speed.clip.eight",
            Self::Custom => "speed.clip.custom",
            Self::RangeDouble => "speed.range.double",
            Self::RangeFour => "speed.range.four",
            Self::RangeEight => "speed.range.eight",
            Self::RangeHalf => "speed.range.half",
            Self::StillOne => "speed.still.one",
            Self::StillTwo => "speed.still.two",
            Self::StillThree => "speed.still.three",
            Self::StillFive => "speed.still.five",
            Self::Silence => "speed.silence",
        }
    }
    fn speed(self) -> Option<Speed> {
        Some(Speed::from_ppm(match self {
            Self::Quarter => 250_000,
            Self::Half => 500_000,
            Self::Normal => 1_000_000,
            Self::OneAndHalf => 1_500_000,
            Self::Double => 2_000_000,
            Self::Four => 4_000_000,
            Self::Eight => 8_000_000,
            _ => return None,
        }))
    }
    fn range_factor(self) -> Option<Speed> {
        Some(Speed::from_ppm(match self {
            Self::RangeDouble => 2_000_000,
            Self::RangeFour => 4_000_000,
            Self::RangeEight => 8_000_000,
            Self::RangeHalf => 500_000,
            _ => return None,
        }))
    }
    fn seconds(self) -> Option<i64> {
        match self {
            Self::StillOne => Some(1),
            Self::StillTwo => Some(2),
            Self::StillThree => Some(3),
            Self::StillFive => Some(5),
            _ => None,
        }
    }
    pub fn for_speed(speed: Speed) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|command| command.speed() == Some(speed))
    }
    pub fn for_range(factor: Speed) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|command| command.range_factor() == Some(factor))
    }
    pub fn for_still(seconds: i64) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|command| command.seconds() == Some(seconds))
    }
    pub fn label(self) -> String {
        let (category, name) = if let Some(speed) = self.speed() {
            ("prop-speed", super::chip_label(speed))
        } else if let Some(factor) = self.range_factor() {
            let name = if factor.factor() < 1.0 {
                ct_i18n::tr!("speed-range-slower", factor = 2_i64)
            } else {
                ct_i18n::tr!("speed-range-faster", factor = factor.factor() as i64)
            };
            ("speed-of-range", name)
        } else if let Some(seconds) = self.seconds() {
            ("prop-freeze", format!("{seconds} s"))
        } else {
            (
                "prop-speed",
                tr(if self == Self::Custom {
                    "speed-custom"
                } else {
                    "speed-silence-audio"
                }),
            )
        };
        ct_i18n::tr!(
            "palette-named-command",
            category = tr(category),
            name = name
        )
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        self.enabled_on(app, &app.state.selection)
    }
    pub fn enabled_on(self, app: &EditorApp, ids: &[ClipId]) -> bool {
        let timeline = &app.project().timeline;
        if self == Self::Custom {
            return matches!(ids,[id] if timeline.clip(*id).is_some_and(Clip::can_change_speed));
        }
        if app.is_focused_scope_locked() {
            return false;
        }
        if self.range_factor().is_some() {
            return range_editable(app);
        }
        if self.seconds().is_some() {
            return matches!(ids,[id] if timeline.clip(*id).is_some_and(Clip::is_still) && editable_partners(app,ids).is_some());
        }
        let Some(group) = editable_speed_group(app, ids) else {
            return false;
        };
        self != Self::Silence
            || group
                .iter()
                .filter_map(|id| timeline.clip(*id))
                .any(|clip| clip.source.has_audio() && !super::is_silenced(clip))
    }
    pub fn execute(self, app: &mut EditorApp, _ctx: &egui::Context) {
        self.execute_on(app, &app.state.selection.clone());
    }
    pub fn execute_on(self, app: &mut EditorApp, ids: &[ClipId]) {
        if !self.enabled_on(app, ids) {
            return;
        }
        if let Some(speed) = self.speed() {
            set_speed_for(app, ids, speed);
        } else if let Some(factor) = self.range_factor() {
            super::speed_of_range(app, factor);
        } else if let Some(seconds) = self.seconds() {
            let length = Time::from_millis(seconds * 1_000);
            if app
                .edit("Freeze length", |p| {
                    p.timeline.set_still_length(ids[0], length)
                })
                .is_some()
            {
                app.state.speed.freeze_length = length;
            }
        } else if self == Self::Custom {
            app.finish_live_edit();
            app.set_selection(ids.to_vec());
            app.settings.show_properties = true;
            app.state.speed.focus_speed = true;
        } else if let Some(group) = editable_speed_group(app, ids) {
            app.edit("Silence audio", |p| {
                for id in group {
                    let r = p.timeline.find(id).ok_or(EditError::NotFound)?;
                    let clip = &mut p.timeline.tracks[r.track].clips[r.index];
                    if clip.source.has_audio() {
                        clip.audio.volume = Animatable::constant(0.0);
                    }
                }
                Ok(())
            });
        }
    }
}

fn editable_partners(app: &EditorApp, ids: &[ClipId]) -> Option<Vec<ClipId>> {
    if app.is_focused_scope_locked() || ids.is_empty() {
        return None;
    }
    let timeline = &app.project().timeline;
    let group = super::with_partners(timeline, ids);
    (!group.is_empty()
        && group.iter().all(|id| {
            timeline
                .find(*id)
                .is_some_and(|r| !timeline.tracks[r.track].locked)
        }))
    .then_some(group)
}

/// Linked members are validated together; locked members are never filtered out.
pub(super) fn editable_speed_group(app: &EditorApp, ids: &[ClipId]) -> Option<Vec<ClipId>> {
    let ids: Vec<_> = ids
        .iter()
        .copied()
        .filter(|id| {
            app.project()
                .timeline
                .clip(*id)
                .is_some_and(Clip::can_change_speed)
        })
        .collect();
    editable_partners(app, &ids)
}

pub(super) fn set_speed_for(app: &mut EditorApp, ids: &[ClipId], speed: Speed) {
    let Some(group) = editable_speed_group(app, ids) else {
        return;
    };
    let rate = app.frame_rate();
    app.edit("Change speed", |p| {
        p.timeline.set_speed(&group, speed, Some(rate))
    });
}

pub(super) fn range_editable(app: &EditorApp) -> bool {
    if app.is_focused_scope_locked() {
        return false;
    }
    let Some((start, end)) = app.state.timeline.range else {
        return false;
    };
    if start < Time::ZERO || start >= end {
        return false;
    }
    let timeline = &app.project().timeline;
    // Everything after the range also moves. Preserve each complete edit/sync group.
    let moved: Vec<_> = timeline
        .tracks
        .iter()
        .filter(|track| !track.locked)
        .flat_map(|track| &track.clips)
        .filter(|clip| clip.end() > start)
        .map(|clip| clip.id)
        .collect();
    moved.is_empty() || editable_partners(app, &moved).is_some()
}
