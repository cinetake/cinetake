//! Localized render refusals; old Lottie notices retain their exact key.
use ct_engine::scene_cache::{MotionBlurSampleFailure, SceneSampleError};

pub(crate) fn key(error: SceneSampleError) -> &'static str {
    match error {
        SceneSampleError::Lottie(_) => "lottie-group-sample-unavailable",
        SceneSampleError::MotionBlur(error) => match error.reason {
            MotionBlurSampleFailure::UnsupportedPictureTransition => {
                "fx-motion-camera-transition-unavailable"
            }
            MotionBlurSampleFailure::InvalidCamera | MotionBlurSampleFailure::InvalidTransform => {
                "fx-motion-camera-unavailable"
            }
        },
    }
}
