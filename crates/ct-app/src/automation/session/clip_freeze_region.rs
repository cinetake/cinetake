//! Read saved geometry and source time without consulting media or normalizing.
use super::{ClipFreezeRegion, ClipMaskShape, ClipPoseValue, I64};
use ct_model::{Clip, effects::MaskShape};

pub(super) fn inspect(clip: &Clip) -> ClipFreezeRegion {
    let Some(saved) = clip.effects.freeze.as_ref() else {
        return ClipFreezeRegion::None {};
    };
    let [Some(left), Some(top), Some(width), Some(height)] =
        saved.rect.map(ClipPoseValue::from_saved)
    else {
        return ClipFreezeRegion::Invalid {};
    };
    let (Some(radius), Some(feather)) = (
        ClipPoseValue::from_saved(saved.radius),
        ClipPoseValue::from_saved(saved.feather),
    ) else {
        return ClipFreezeRegion::Invalid {};
    };
    ClipFreezeRegion::Finite {
        shape: match saved.shape {
            MaskShape::Rectangle => ClipMaskShape::Rectangle,
            MaskShape::Ellipse => ClipMaskShape::Ellipse,
        },
        rect: [left, top, width, height],
        radius,
        feather,
        frame: I64(saved.frame.ticks()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::{ClipSource, Time, effects::FreezeRegion};
    #[test]
    fn freeze_region_raw_read_keeps_legacy_source_ticks_and_rejects_only_nonfinite_geometry() {
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(10),
            ClipSource::Color([1; 4]),
            Time::ZERO,
            None,
        );
        assert_eq!(inspect(&clip), ClipFreezeRegion::None {});
        clip.effects.freeze = Some(FreezeRegion {
            rect: [-0.0, -4.0, 2.0, 0.0],
            radius: 900.0,
            feather: -1.0,
            frame: Time(-7),
            shape: MaskShape::Ellipse,
        });
        let value = serde_json::to_value(inspect(&clip)).unwrap();
        assert_eq!(
            value,
            serde_json::json!({"state":"finite","shape":"ellipse","rect":["-0","-4","2","0"],"radius":"900","feather":"-1","frame":"-7"})
        );
        clip.effects.freeze.as_mut().unwrap().radius = f32::NAN;
        assert_eq!(inspect(&clip), ClipFreezeRegion::Invalid {});
    }
}
