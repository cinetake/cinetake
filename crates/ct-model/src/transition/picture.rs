//! Normalized picture geometry shared by the compositor and transition thumbnails.
use super::{Direction, PictureTransition, Role, TransitionKind};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PictureFrame {
    pub opacity: f32,
    /// Circular reveal radius as a fraction of the distance to a canvas corner.
    pub iris: Option<f32>,
    pub iris_inverted: bool,
    /// Blur radius as a fraction of the shorter canvas dimension.
    pub blur: f32,
    /// Clockwise corners, starting at the upper left, in canvas coordinates.
    pub quad: Option<[[f32; 2]; 4]>,
    /// The departing page covers this area of the incoming page.
    pub exclude_quad: Option<[[f32; 2]; 4]>,
    pub shade: f32,
}

impl Default for PictureFrame {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            iris: None,
            iris_inverted: false,
            blur: 0.0,
            quad: None,
            exclude_quad: None,
            shade: 0.0,
        }
    }
}

impl PictureTransition {
    pub fn frame(self) -> PictureFrame {
        let p = self.progress.clamp(0.0, 1.0);
        let incoming = self.role == Role::Incoming;
        let shown = if incoming { p } else { 1.0 - p };
        let mut frame = PictureFrame::default();
        match self.kind {
            TransitionKind::Iris => {
                if self.paired && !incoming {
                    if p == 1.0 {
                        frame.opacity = 0.0;
                    } else if p > 0.0 {
                        frame.iris = Some(p);
                        frame.iris_inverted = true;
                    }
                } else if shown == 0.0 {
                    frame.opacity = 0.0;
                } else if shown < 1.0 {
                    frame.iris = Some(shown);
                }
            }
            TransitionKind::Blur => {
                frame.opacity = shown;
                frame.blur = (1.0 - shown) * 0.08;
            }
            TransitionKind::Cube(direction) => {
                if shown == 0.0 {
                    frame.opacity = 0.0;
                } else if shown < 1.0 {
                    let seam = 1.0 - p;
                    let inset = (p * std::f32::consts::PI).sin() * 0.18;
                    // The shared crease faces the viewer; outer corners recede.
                    // Both projected faces therefore form a convex cube silhouette.
                    let points = if incoming {
                        [[seam, 0.0], [1.0, inset], [1.0, 1.0 - inset], [seam, 1.0]]
                    } else {
                        [[0.0, inset], [seam, 0.0], [seam, 1.0], [0.0, 1.0 - inset]]
                    };
                    frame.quad = Some(orient(points, direction));
                    frame.shade = (1.0 - shown) * 0.25;
                }
            }
            TransitionKind::PageFlip(direction) => {
                // Reveal the next page only where the departing page has left it.
                // This also keeps transparent pictures continuous at both endpoints.
                if self.paired && incoming {
                    if p == 0.0 {
                        frame.opacity = 0.0;
                    } else if p < 1.0 {
                        frame.exclude_quad = Some(page_quad(1.0 - p, direction));
                    }
                } else if shown == 0.0 {
                    frame.opacity = 0.0;
                } else if shown < 1.0 {
                    let angle = (1.0 - shown) * std::f32::consts::FRAC_PI_2;
                    frame.quad = Some(page_quad(shown, direction));
                    frame.shade = angle.sin() * 0.4;
                }
            }
            _ => {}
        }
        frame
    }
}

fn page_quad(shown: f32, direction: Direction) -> [[f32; 2]; 4] {
    let angle = (1.0 - shown) * std::f32::consts::FRAC_PI_2;
    let edge = angle.cos();
    let inset = angle.sin() * 0.12;
    orient(
        [[0.0, 0.0], [edge, inset], [edge, 1.0 - inset], [0.0, 1.0]],
        direction,
    )
}

fn orient(points: [[f32; 2]; 4], direction: Direction) -> [[f32; 2]; 4] {
    // Reorder source corners as well as rotating the destination: the picture itself
    // stays upright when choosing another movement direction.
    let indices = match direction {
        Direction::Left => [0, 1, 2, 3],
        Direction::Right => [1, 0, 3, 2],
        Direction::Up => [0, 3, 2, 1],
        Direction::Down => [1, 2, 3, 0],
    };
    indices.map(|index| {
        let [x, y] = points[index];
        match direction {
            Direction::Left => [x, y],
            Direction::Right => [1.0 - x, y],
            Direction::Up => [y, x],
            Direction::Down => [y, 1.0 - x],
        }
    })
}
