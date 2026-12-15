//! Marker geometry shared by both backends.

use crate::model::Marker;

/// Marker geometry in matplotlib's normalized unit square (y up): filled
/// outlines as polygons, stroked markers as line subpaths, circles by radius.
pub(crate) enum MarkerShape {
    Polygon(Vec<(f64, f64)>),
    Strokes(Vec<((f64, f64), (f64, f64))>),
    Circle(f64),
}

/// matplotlib's marker paths, so markers we draw match its shapes exactly.
pub(crate) fn marker_shape(marker: Marker) -> MarkerShape {
    let poly = |pts: &[(f64, f64)]| MarkerShape::Polygon(pts.to_vec());
    match marker {
        Marker::Square => poly(&[(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]),
        Marker::Diamond => poly(&[(0.0, -0.5), (0.5, 0.0), (0.0, 0.5), (-0.5, 0.0)]),
        Marker::ThinDiamond => poly(&[(0.0, -0.707), (0.424, 0.0), (0.0, 0.707), (-0.424, 0.0)]),
        Marker::Pentagon => poly(&[
            (0.0, 0.5),
            (-0.476, 0.155),
            (-0.294, -0.405),
            (0.294, -0.405),
            (0.476, 0.155),
        ]),
        Marker::PlusFilled => poly(&[
            (-0.167, -0.5),
            (0.167, -0.5),
            (0.167, -0.167),
            (0.5, -0.167),
            (0.5, 0.167),
            (0.167, 0.167),
            (0.167, 0.5),
            (-0.167, 0.5),
            (-0.167, 0.167),
            (-0.5, 0.167),
            (-0.5, -0.167),
            (-0.167, -0.167),
        ]),
        Marker::Hexagon1 => poly(&[
            (0.0, 0.5),
            (-0.433, 0.25),
            (-0.433, -0.25),
            (0.0, -0.5),
            (0.433, -0.25),
            (0.433, 0.25),
        ]),
        Marker::Hexagon2 => poly(&[
            (-0.25, 0.433),
            (-0.5, 0.0),
            (-0.25, -0.433),
            (0.25, -0.433),
            (0.5, 0.0),
            (0.25, 0.433),
        ]),
        Marker::Octagon => poly(&[
            (-0.191, 0.462),
            (-0.462, 0.191),
            (-0.462, -0.191),
            (-0.191, -0.462),
            (0.191, -0.462),
            (0.462, -0.191),
            (0.462, 0.191),
            (0.191, 0.462),
        ]),
        Marker::Star => poly(&[
            (0.0, 0.5),
            (-0.112, 0.155),
            (-0.476, 0.155),
            (-0.182, -0.059),
            (-0.294, -0.405),
            (0.0, -0.191),
            (0.294, -0.405),
            (0.182, -0.059),
            (0.476, 0.155),
            (0.112, 0.155),
        ]),
        Marker::X => poly(&[
            (-0.25, -0.5),
            (0.0, -0.25),
            (0.25, -0.5),
            (0.5, -0.25),
            (0.25, 0.0),
            (0.5, 0.25),
            (0.25, 0.5),
            (0.0, 0.25),
            (-0.25, 0.5),
            (-0.5, 0.25),
            (-0.25, 0.0),
            (-0.5, -0.25),
        ]),
        Marker::TriangleUp => poly(&[(0.0, 0.5), (-0.5, -0.5), (0.5, -0.5)]),
        Marker::TriangleDown => poly(&[(0.0, -0.5), (0.5, 0.5), (-0.5, 0.5)]),
        Marker::TriangleLeft => poly(&[(-0.5, 0.0), (0.5, -0.5), (0.5, 0.5)]),
        Marker::TriangleRight => poly(&[(0.5, 0.0), (-0.5, 0.5), (-0.5, -0.5)]),
        Marker::Tick1 | Marker::Tick2 | Marker::Tick3 | Marker::Tick4 => {
            let (stem, arm_a, arm_b) = match marker {
                Marker::Tick1 => ((0.0, -0.5), (0.4, 0.25), (-0.4, 0.25)),
                Marker::Tick2 => ((0.0, 0.5), (-0.4, -0.25), (0.4, -0.25)),
                Marker::Tick3 => ((-0.5, 0.0), (0.25, -0.4), (0.25, 0.4)),
                _ => ((0.5, 0.0), (-0.25, 0.4), (-0.25, -0.4)),
            };
            MarkerShape::Strokes(vec![
                ((0.0, 0.0), stem),
                ((0.0, 0.0), arm_a),
                ((0.0, 0.0), arm_b),
            ])
        }
        Marker::Cross => {
            MarkerShape::Strokes(vec![((-0.5, -0.5), (0.5, 0.5)), ((-0.5, 0.5), (0.5, -0.5))])
        }
        Marker::Plus => {
            MarkerShape::Strokes(vec![((-0.5, 0.0), (0.5, 0.0)), ((0.0, -0.5), (0.0, 0.5))])
        }
        Marker::Vline => MarkerShape::Strokes(vec![((0.0, -0.5), (0.0, 0.5))]),
        Marker::Hline => MarkerShape::Strokes(vec![((-0.5, 0.0), (0.5, 0.0))]),
        Marker::Point => MarkerShape::Circle(0.5),
        Marker::None | Marker::Circle => MarkerShape::Circle(1.0),
    }
}
