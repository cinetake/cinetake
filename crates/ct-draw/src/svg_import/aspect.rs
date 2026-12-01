//! SVG 2 sections 8.2 and 8.7: map a viewBox into a checked viewport.
use super::{Matrix, Result, bounded};

pub(super) struct Aspect {
    alignment: Option<[f64; 2]>,
    slice: bool,
}

impl Aspect {
    pub(super) fn parse(text: &str) -> Result<Self> {
        let mut words = text.split_whitespace();
        let alignment = match words.next() {
            Some("none") => None,
            Some("xMinYMin") => Some([0.0, 0.0]),
            Some("xMidYMin") => Some([0.5, 0.0]),
            Some("xMaxYMin") => Some([1.0, 0.0]),
            Some("xMinYMid") => Some([0.0, 0.5]),
            Some("xMidYMid") => Some([0.5, 0.5]),
            Some("xMaxYMid") => Some([1.0, 0.5]),
            Some("xMinYMax") => Some([0.0, 1.0]),
            Some("xMidYMax") => Some([0.5, 1.0]),
            Some("xMaxYMax") => Some([1.0, 1.0]),
            _ => return Err("Invalid SVG preserveAspectRatio alignment".into()),
        };
        let slice = match words.next() {
            None | Some("meet") => false,
            Some("slice") => true,
            _ => return Err("SVG preserveAspectRatio requires meet or slice".into()),
        };
        if words.next().is_some() {
            return Err("Unexpected SVG preserveAspectRatio value".into());
        }
        Ok(Self { alignment, slice })
    }

    pub(super) fn transform(self, viewport: [u32; 2], view: [f64; 4]) -> Result<Matrix> {
        self.transform_dimensions(viewport.map(f64::from), view)
    }

    pub(super) fn transform_dimensions(self, viewport: [f64; 2], view: [f64; 4]) -> Result<Matrix> {
        let [x, y, width, height] = view;
        let [w, h] = viewport;
        let (mut sx, mut sy) = (w / width, h / height);
        let [ax, ay] = if let Some(alignment) = self.alignment {
            sx = if self.slice { sx.max(sy) } else { sx.min(sy) };
            sy = sx;
            alignment
        } else {
            // A meet/slice suffix has no effect when alignment is none.
            [0.0, 0.0]
        };
        let matrix = [
            sx,
            0.0,
            0.0,
            sy,
            (w - width * sx) * ax - x * sx,
            (h - height * sy) * ay - y * sy,
        ];
        for component in matrix {
            bounded(component)?;
        }
        Ok(matrix)
    }
}
