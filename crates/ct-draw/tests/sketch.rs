use ct_model::annotation::{AnnotationKind, LineEnd, ShapeKind, Stroke};
use ct_model::sketch::Sketch;
use ct_model::{Annotation, Time};

fn ink(raster: &ct_draw::Raster) -> usize {
    raster
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0)
        .count()
}

#[test]
fn circle_line_and_arrow_draw_instead_of_fading_or_wiping() {
    for kind in [
        AnnotationKind::Shape(ShapeKind::Ellipse),
        AnnotationKind::Line {
            start: LineEnd::None,
            end: LineEnd::None,
        },
        AnnotationKind::Line {
            start: LineEnd::None,
            end: LineEnd::Arrow,
        },
    ] {
        let mut a = Annotation::shape(ShapeKind::Ellipse, [255; 4]);
        a.kind = kind;
        a.size = [160.0, 100.0];
        a.style.fill = None;
        a.style.stroke = Some(Stroke {
            color: [255, 0, 0, 255],
            width: 6.0,
            dashed: false,
        });
        a.sketch = Some(Sketch::new(Time::from_seconds(1.0)));
        let empty = ct_draw::rasterize_at(&a, 1.0, Time::ZERO).unwrap();
        let half = ct_draw::rasterize_at(&a, 1.0, Time::from_seconds(0.5)).unwrap();
        let full = ct_draw::rasterize_at(&a, 1.0, Time::from_seconds(1.0)).unwrap();
        assert_eq!(ink(&empty), 0);
        assert!(ink(&half) > ink(&full) / 3);
        assert!(ink(&half) < ink(&full) * 3 / 4);
        assert_eq!(full.rgba, ct_draw::rasterize(&a, 1.0).unwrap().rgba);
        assert!(
            half.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 255),
            "full opacity on drawn stroke"
        );
    }
}
