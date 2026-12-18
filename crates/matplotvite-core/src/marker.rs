//! Marker geometry shared by both backends.

use crate::color::RGBAColor;
use crate::model::Marker;

/// Largest marker radius drawn; a bad `s` value should not ask the backend
/// to build an arbitrarily large path.
pub(crate) const MAX_MARKER_RADIUS: f64 = 4096.0;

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

/// Blend one anti-aliased filled circle straight into a premultiplied RGBA
/// pixmap. Dense scatter layers call this for the default circle marker: it
/// avoids building a tiny_skia path for every point.
#[cfg(feature = "ruviz")]
pub(crate) fn draw_circle_raster_fast(
    pixmap: &mut tiny_skia::Pixmap,
    x: f64,
    y: f64,
    r: f64,
    col: RGBAColor,
) {
    if !x.is_finite() || !y.is_finite() || col.3 <= 0.0 {
        return;
    }
    let r = r.clamp(1.0, 64.0);
    let width = pixmap.width() as i32;
    let height = pixmap.height() as i32;
    let x0 = ((x - r - 1.0).ceil() as i32).max(0);
    let x1 = ((x + r).floor() as i32).min(width - 1);
    let y0 = ((y - r - 1.0).ceil() as i32).max(0);
    let y1 = ((y + r).floor() as i32).min(height - 1);
    if x1 < x0 || y1 < y0 {
        return;
    }
    let color_alpha = col.3.clamp(0.0, 1.0) as f32;
    let stride = width as usize * 4;
    let data = pixmap.data_mut();
    let outer = r + 0.5;
    let outer2 = outer * outer;
    let inner = r - 0.5;
    let inner2 = inner * inner;
    for yy in y0..=y1 {
        let dy = yy as f64 + 0.5 - y;
        let row = yy as usize * stride;
        for xx in x0..=x1 {
            let dx = xx as f64 + 0.5 - x;
            let d2 = dx * dx + dy * dy;
            // cov = clamp(outer - sqrt(d2), 0, 1). Skip the sqrt when the
            // pixel is clearly outside or fully inside the disc; the margin
            // keeps the rounding identical to the direct formula.
            let cov = if d2 > outer2 + 1.0e-9 {
                continue;
            } else if d2 < inner2 - 1.0e-9 {
                1.0f32
            } else {
                let cov = (outer - d2.sqrt()).clamp(0.0, 1.0) as f32;
                if cov <= 0.0 {
                    continue;
                }
                cov
            };
            let sa = color_alpha * cov;
            let inv = 1.0 - sa;
            let offset = row + xx as usize * 4;
            let dst = &mut data[offset..offset + 4];
            dst[0] = (col.0 as f32 * sa + dst[0] as f32 * inv).clamp(0.0, 255.0) as u8;
            dst[1] = (col.1 as f32 * sa + dst[1] as f32 * inv).clamp(0.0, 255.0) as u8;
            dst[2] = (col.2 as f32 * sa + dst[2] as f32 * inv).clamp(0.0, 255.0) as u8;
            dst[3] = (255.0 * sa + dst[3] as f32 * inv).clamp(0.0, 255.0) as u8;
        }
    }
}

/// Paint one marker into a transparent raster layer. Dense raster scatters use
/// this instead of one SVG element per point, which keeps resvg's per-element
/// work out of the save path.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_marker_raster(
    pixmap: &mut tiny_skia::Pixmap,
    base: (i32, i32),
    pos: (i32, i32),
    r: f64,
    fill: RGBAColor,
    edge: RGBAColor,
    stroke: u32,
    marker: Marker,
) {
    let (x, y) = ((pos.0 - base.0) as f64, (pos.1 - base.1) as f64);
    // Keep the fractional radius on the dense raster path: rounding it down
    // shrank every small marker (s=4 is 1.39 px) to a hard two-pixel block
    // instead of an anti-aliased disc.
    let r = r.clamp(1.0, MAX_MARKER_RADIUS);
    let span = 2.0 * r;
    let hollow = fill.3 == 0.0;
    let map = |(vx, vy): (f64, f64)| ((x + vx * span) as f32, (y - vy * span) as f32);
    let paint_of = |col: RGBAColor| {
        let alpha = (col.3.clamp(0.0, 1.0) * 255.0).round() as u8;
        tiny_skia::Paint {
            shader: tiny_skia::Shader::SolidColor(tiny_skia::Color::from_rgba8(
                col.0, col.1, col.2, alpha,
            )),
            anti_alias: true,
            ..Default::default()
        }
    };
    let paint = paint_of(if hollow { edge } else { fill });
    match marker_shape(marker) {
        MarkerShape::Strokes(segs) => {
            let mut pb = tiny_skia::PathBuilder::new();
            for (a, b) in segs {
                let (ax, ay) = map(a);
                let (bx, by) = map(b);
                pb.move_to(ax, ay);
                pb.line_to(bx, by);
            }
            if let Some(path) = pb.finish() {
                let stroke = tiny_skia::Stroke {
                    width: stroke.max(1) as f32,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &path,
                    &paint_of(edge),
                    &stroke,
                    tiny_skia::Transform::identity(),
                    None,
                );
            }
        }
        MarkerShape::Circle(frac) => {
            let mut pb = tiny_skia::PathBuilder::new();
            pb.push_circle(x as f32, y as f32, (r * frac).max(1.0) as f32);
            if let Some(path) = pb.finish() {
                if hollow {
                    if stroke > 0 {
                        let outline = tiny_skia::Stroke {
                            width: stroke as f32,
                            ..Default::default()
                        };
                        pixmap.stroke_path(
                            &path,
                            &paint_of(edge),
                            &outline,
                            tiny_skia::Transform::identity(),
                            None,
                        );
                    }
                } else {
                    pixmap.fill_path(
                        &path,
                        &paint,
                        tiny_skia::FillRule::Winding,
                        tiny_skia::Transform::identity(),
                        None,
                    );
                    // A face-coloured edge like Matplotlib's marker linewidth.
                    if stroke > 0 {
                        let outline = tiny_skia::Stroke {
                            width: stroke as f32,
                            ..Default::default()
                        };
                        pixmap.stroke_path(
                            &path,
                            &paint,
                            &outline,
                            tiny_skia::Transform::identity(),
                            None,
                        );
                    }
                }
            }
        }
        MarkerShape::Polygon(verts) => {
            let mut pb = tiny_skia::PathBuilder::new();
            if let Some((vx, vy)) = verts.first() {
                let (px, py) = map((*vx, *vy));
                pb.move_to(px, py);
                for v in &verts[1..] {
                    let (px, py) = map(*v);
                    pb.line_to(px, py);
                }
                pb.close();
            }
            if let Some(path) = pb.finish() {
                pixmap.fill_path(
                    &path,
                    &paint,
                    tiny_skia::FillRule::Winding,
                    tiny_skia::Transform::identity(),
                    None,
                );
            }
        }
    }
}

#[cfg(all(test, feature = "ruviz"))]
mod tests {
    use super::*;

    /// Direct reference of the coverage formula used by the raster circle.
    fn reference_circle(pixmap: &mut tiny_skia::Pixmap, x: f64, y: f64, r: f64, col: RGBAColor) {
        let r = r.clamp(1.0, 64.0);
        let (width, height) = (pixmap.width() as i32, pixmap.height() as i32);
        let (x0, x1) = (
            ((x - r - 1.0).ceil() as i32).max(0),
            ((x + r).floor() as i32).min(width - 1),
        );
        let (y0, y1) = (
            ((y - r - 1.0).ceil() as i32).max(0),
            ((y + r).floor() as i32).min(height - 1),
        );
        if x1 < x0 || y1 < y0 {
            return;
        }
        let alpha = col.3.clamp(0.0, 1.0) as f32;
        let data = pixmap.data_mut();
        let stride = width as usize * 4;
        for yy in y0..=y1 {
            let dy = yy as f64 + 0.5 - y;
            for xx in x0..=x1 {
                let dx = xx as f64 + 0.5 - x;
                let cov = (r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0) as f32;
                if cov <= 0.0 {
                    continue;
                }
                let sa = alpha * cov;
                let inv = 1.0 - sa;
                let offset = yy as usize * stride + xx as usize * 4;
                let dst = &mut data[offset..offset + 4];
                dst[0] = (col.0 as f32 * sa + dst[0] as f32 * inv).clamp(0.0, 255.0) as u8;
                dst[1] = (col.1 as f32 * sa + dst[1] as f32 * inv).clamp(0.0, 255.0) as u8;
                dst[2] = (col.2 as f32 * sa + dst[2] as f32 * inv).clamp(0.0, 255.0) as u8;
                dst[3] = (255.0 * sa + dst[3] as f32 * inv).clamp(0.0, 255.0) as u8;
            }
        }
    }

    #[test]
    fn fast_raster_circle_matches_direct_formula() {
        let col = RGBAColor(31, 119, 180, 0.6);
        let mut seed = 0x1234_5678u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        for _ in 0..200 {
            let (w, h) = (32u32, 24u32);
            let mut fast = tiny_skia::Pixmap::new(w, h).unwrap();
            let mut reference = tiny_skia::Pixmap::new(w, h).unwrap();
            for py in 0..h {
                for px in 0..w {
                    let base = ((py * w + px) as u8).wrapping_mul(7);
                    for pixmap in [&mut fast, &mut reference] {
                        pixmap.pixels_mut()[(py * w + px) as usize] =
                            tiny_skia::PremultipliedColorU8::from_rgba(base, base / 2, 200, 255)
                                .unwrap();
                    }
                }
            }
            let x = next() * w as f64;
            let y = next() * h as f64;
            let r = 1.0 + next() * 5.0;
            draw_circle_raster_fast(&mut fast, x, y, r, col);
            reference_circle(&mut reference, x, y, r, col);
            assert_eq!(fast.data(), reference.data());
        }
    }
}
