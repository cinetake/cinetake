//! Local person segmentation for background removal.
//!
//! [`Rvm`] runs the Robust Video Matting MobileNetV3 model (ONNX, opset 12) with
//! tract, a pure Rust inference engine: no native runtime, nothing downloaded at build
//! or run time. The model is recurrent: each picture's result also depends on the
//! pictures before it, so a video is processed in order and its state carried from
//! picture to picture. Pictures of one [`Rvm`] all have the size it was built for;
//! the model's shapes are fixed for that size, which lets tract optimize the graph.
//!
//! The model's alpha output is returned as one coverage byte per pixel (0 =
//! background, 255 = person). Its foreground colour output is not used.

use std::io::Cursor;
use std::sync::Arc;

use tract_onnx::prelude::*;

/// Why a model could not be built or run.
#[derive(Debug, thiserror::Error)]
pub enum SegmentError {
    #[error("unsupported picture size {width}x{height}")]
    Size { width: u32, height: u32 },
    #[error("the picture has {actual} bytes instead of {expected}")]
    Pixels { actual: usize, expected: usize },
    #[error("the model has an unexpected interface: {0}")]
    Interface(String),
    #[error("segmentation model: {0}")]
    Model(String),
}

impl From<TractError> for SegmentError {
    fn from(error: TractError) -> Self {
        Self::Model(format!("{error:#}").chars().take(1024).collect())
    }
}

/// Largest picture edge accepted (the analysis decodes at most 1920 pixels wide).
pub const MAX_EDGE: u32 = 4096;

/// The model's internal resolution factor for a picture size: about 480 pixels on the
/// long edge, as its publisher recommends (1280×720: 0.375, 1920×1080: 0.25), and the
/// full size for pictures up to 512 pixels.
pub fn downsample_ratio(width: u32, height: u32) -> f32 {
    let long = width.max(height).max(1);
    if long <= 512 {
        1.0
    } else {
        480.0 / long as f32
    }
}

type Plan = Arc<TypedSimplePlan>;

/// Robust Video Matting for pictures of one size, with its recurrent state.
pub struct Rvm {
    plan: Plan,
    width: u32,
    height: u32,
    ratio: f32,
    /// Shapes of the four recurrent states.
    shapes: [[usize; 4]; 4],
    state: Vec<Tensor>,
}

impl std::fmt::Debug for Rvm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rvm")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("ratio", &self.ratio)
            .finish_non_exhaustive()
    }
}

/// Inputs: the picture, four recurrent states and the downsample ratio. Outputs:
/// foreground, alpha and the four next states.
const INPUTS: [&str; 6] = ["src", "r1i", "r2i", "r3i", "r4i", "downsample_ratio"];
const OUTPUTS: usize = 6;

fn build(
    model: &[u8],
    width: usize,
    height: usize,
    ratio: f32,
    states: &[[usize; 4]; 4],
) -> Result<(Plan, Vec<Vec<usize>>), SegmentError> {
    let mut graph = tract_onnx::onnx().model_for_read(&mut Cursor::new(model))?;
    let names: Vec<String> = graph
        .input_outlets()?
        .iter()
        .map(|outlet| graph.node(outlet.node).name.clone())
        .collect();
    if names != INPUTS || graph.output_outlets()?.len() != OUTPUTS {
        return Err(SegmentError::Interface(format!(
            "inputs {names:?}, {} outputs",
            graph.output_outlets()?.len()
        )));
    }
    graph.set_input_fact(0, f32::fact([1, 3, height, width]).into())?;
    for (index, shape) in states.iter().enumerate() {
        graph.set_input_fact(1 + index, f32::fact(*shape).into())?;
    }
    // A known ratio turns the internal resampling sizes into constants.
    graph.set_input_fact(5, tensor1(&[ratio]).into())?;
    let typed = graph.into_typed()?;
    let shapes = typed
        .output_outlets()?
        .iter()
        .map(|outlet| {
            let fact = typed.outlet_fact(*outlet)?;
            fact.shape
                .as_concrete()
                .map(|shape| shape.to_vec())
                .ok_or_else(|| TractError::msg("output shape is not fixed"))
        })
        .collect::<TractResult<Vec<_>>>()?;
    Ok((typed.into_optimized()?.into_runnable()?, shapes))
}

impl Rvm {
    /// Builds the model from the bytes of its ONNX file for pictures of `width` ×
    /// `height`. This takes about a second; the state starts empty.
    pub fn new(model: &[u8], width: u32, height: u32) -> Result<Self, SegmentError> {
        if width < 16 || height < 16 || width > MAX_EDGE || height > MAX_EDGE {
            return Err(SegmentError::Size { width, height });
        }
        let ratio = downsample_ratio(width, height);
        let (w, h) = (width as usize, height as usize);
        // The model's own start state is 1×1×1×1 zeros, broadcast inside; zeros of
        // the real shapes are equivalent. One build with the start state reveals
        // those shapes, the second fixes them.
        let (_, outputs) = build(model, w, h, ratio, &[[1; 4]; 4])?;
        let mut shapes = [[0usize; 4]; 4];
        for (index, shape) in shapes.iter_mut().enumerate() {
            let output = &outputs[2 + index];
            *shape = <[usize; 4]>::try_from(output.as_slice())
                .map_err(|_| SegmentError::Interface(format!("state shape {output:?}")))?;
        }
        if outputs[1] != [1, 1, h, w] {
            return Err(SegmentError::Interface(format!(
                "alpha shape {:?}",
                outputs[1]
            )));
        }
        let (plan, _) = build(model, w, h, ratio, &shapes)?;
        let mut rvm = Self {
            plan,
            width,
            height,
            ratio,
            shapes,
            state: Vec::new(),
        };
        rvm.reset();
        Ok(rvm)
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Forgets the pictures seen so far (for a new, unrelated sequence).
    pub fn reset(&mut self) {
        self.state = self
            .shapes
            .iter()
            .map(|shape| Tensor::zero::<f32>(shape).expect("state tensor"))
            .collect();
    }

    /// The coverage of the next picture of the sequence: straight RGBA, rows top to
    /// bottom, of this model's size. Returns one byte per pixel.
    pub fn alpha(&mut self, rgba: &[u8]) -> Result<Vec<u8>, SegmentError> {
        let (w, h) = (self.width as usize, self.height as usize);
        let expected = w * h * 4;
        if rgba.len() != expected {
            return Err(SegmentError::Pixels {
                actual: rgba.len(),
                expected,
            });
        }
        // Planar RGB in 0..=1.
        let plane = w * h;
        let mut src = vec![0f32; 3 * plane];
        for (i, pixel) in rgba.as_chunks::<4>().0.iter().enumerate() {
            for c in 0..3 {
                src[c * plane + i] = f32::from(pixel[c]) / 255.0;
            }
        }
        let src = tract_ndarray::Array4::from_shape_vec((1, 3, h, w), src)
            .map_err(|error| SegmentError::Model(error.to_string()))?
            .into_tensor();
        let mut inputs: TVec<TValue> = tvec!(src.into());
        inputs.extend(self.state.iter().map(|state| state.clone().into()));
        inputs.push(tensor1(&[self.ratio]).into());
        let mut outputs = self.plan.run(inputs)?;
        if outputs.len() != OUTPUTS {
            return Err(SegmentError::Interface(format!(
                "{} outputs",
                outputs.len()
            )));
        }
        let next: Vec<Tensor> = outputs
            .drain(2..)
            .map(|value| value.into_tensor())
            .collect();
        let alpha = outputs.remove(1).into_tensor();
        let view = alpha.try_as_plain_ram()?;
        let values = view.as_slice::<f32>()?;
        if values.len() != plane {
            return Err(SegmentError::Interface(format!(
                "{} alpha values",
                values.len()
            )));
        }
        let coverage = values
            .iter()
            .map(|&v| {
                if v.is_finite() {
                    (v.clamp(0.0, 1.0) * 255.0).round() as u8
                } else {
                    0
                }
            })
            .collect();
        // Only a complete step advances the sequence.
        self.state = next;
        Ok(coverage)
    }
}

#[cfg(test)]
mod tests;
