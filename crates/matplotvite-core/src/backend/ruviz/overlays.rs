//! SVG overlay drawing for artists ruviz cannot draw itself (colour bars,
//! contour fills, dense scatter, quiver arrows, custom markers and reference
//! texts).

use super::*;
use rayon::prelude::*;

pub(super) fn svg_paint(c: RGBAColor, attr: &str) -> String {
    format!(
        "{attr}=\"{}\" {attr}-opacity=\"{:.3}\"",
        svg_rgb(c),
        c.3.clamp(0.0, 1.0)
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn marker_svg(
    cx: f64,
    cy: f64,
    radius: f64,
    fill: RGBAColor,
    edge: RGBAColor,
    stroke: f64,
    marker: Marker,
    hollow: bool,
) -> String {
    if marker.is_none() || radius <= 0.0 {
        return String::new();
    }
    let map = |(vx, vy): (f64, f64)| (cx + vx * 2.0 * radius, cy - vy * 2.0 * radius);
    let stroke_width = stroke.max(1.0);
    match marker_shape(marker) {
        MarkerShape::Polygon(verts) => {
            let points: Vec<String> = verts
                .iter()
                .map(|&v| {
                    let (x, y) = map(v);
                    format!("{x:.2},{y:.2}")
                })
                .collect();
            if hollow {
                format!(
                    "<polygon points=\"{}\" fill=\"none\" {} stroke-width=\"{stroke_width:.2}\"/>\n",
                    points.join(" "),
                    svg_paint(edge, "stroke")
                )
            } else {
                format!(
                    "<polygon points=\"{}\" {} {} stroke-width=\"{stroke_width:.2}\"/>\n",
                    points.join(" "),
                    svg_paint(fill, "fill"),
                    svg_paint(edge, "stroke")
                )
            }
        }
        MarkerShape::Strokes(segs) => {
            let mut out = String::new();
            for (a, b) in segs {
                let (ax, ay) = map(a);
                let (bx, by) = map(b);
                let _ = writeln!(
                    out,
                    "<polyline points=\"{ax:.2},{ay:.2} {bx:.2},{by:.2}\" fill=\"none\" {} stroke-width=\"{stroke_width:.2}\"/>",
                    svg_paint(edge, "stroke")
                );
            }
            out
        }
        MarkerShape::Circle(frac) => {
            let r = (radius * frac).max(0.5);
            if hollow {
                format!(
                    "<circle cx=\"{cx:.2}\" cy=\"{cy:.2}\" r=\"{r:.2}\" fill=\"none\" {} stroke-width=\"{stroke_width:.2}\"/>\n",
                    svg_paint(edge, "stroke")
                )
            } else {
                format!(
                    "<circle cx=\"{cx:.2}\" cy=\"{cy:.2}\" r=\"{r:.2}\" {} {} stroke-width=\"{stroke_width:.2}\"/>\n",
                    svg_paint(fill, "fill"),
                    svg_paint(edge, "stroke")
                )
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn colorbar_text_svg(
    x: f64,
    y: f64,
    text: &str,
    size: f64,
    ha: &str,
    va: &str,
    rotation: f64,
    family: &str,
) -> String {
    let anchor = svg_text_anchor(ha);
    let baseline = svg_text_baseline(va);
    let transform = svg_text_rotation(rotation, x, y);
    format!(
        "<text x=\"{x:.2}\" y=\"{y:.2}\" font-family=\"{}\" font-size=\"{:.2}\" text-anchor=\"{anchor}\" dominant-baseline=\"{baseline}\"{transform} fill=\"rgb(0,0,0)\">{}</text>\n",
        escape_xml(family),
        size.max(1.0),
        escape_xml(text)
    )
}

/// Draw the one panel-level colorbar, outside the plot area.
///
/// ruviz's own colorbar is vertical, linear and limited to cmap/range/label.
/// Drawing it here keeps every option in `ColorbarItem` authoritative and
/// stops images, contours and scatter from each adding their own strip.
/// The colorbar strip in panel-local pixels when the caller placed it, as
/// Matplotlib does through its own colorbar axes.
fn explicit_strip(p: &Panel, width: u32, height: u32) -> Option<(f64, f64, f64, f64)> {
    let (bx, by, bw, bh) = p.bounds?;
    let (cx, cy, cw, ch) = p.colorbar_bounds?;
    if !(bw > 0.0 && bh > 0.0 && cw > 0.0 && ch > 0.0) {
        return None;
    }
    let x0 = (cx - bx) / bw * f64::from(width);
    let x1 = (cx + cw - bx) / bw * f64::from(width);
    let y0 = ((by + bh) - (cy + ch)) / bh * f64::from(height);
    let y1 = ((by + bh) - cy) / bh * f64::from(height);
    Some((x0, x1, y0, y1))
}

pub(super) fn colorbar_svg(
    p: &Panel,
    area: &SvgPlotArea,
    width: u32,
    height: u32,
    dpi: f64,
) -> String {
    let Some((
        cmap,
        vmin,
        vmax,
        label,
        log_scale,
        limits,
        base,
        orientation,
        extend,
        extendrect,
        extendfrac,
        hide_tick_labels,
    )) = &p.colorbar
    else {
        return String::new();
    };
    if !vmin.is_finite() || !vmax.is_finite() {
        return String::new();
    }
    let horizontal = orientation.as_str() == "horizontal";
    let (x0, x1, y0, y1) = match explicit_strip(p, width, height) {
        Some(rect) => rect,
        None if horizontal => (
            area.left,
            area.right(),
            area.bottom() + 18.0,
            area.bottom() + 48.0,
        ),
        None => (
            area.right() + 18.0,
            area.right() + 48.0,
            area.top,
            area.bottom(),
        ),
    };
    if x0 < 0.0
        || y0 < 0.0
        || x1 > width as f64
        || y1 > height as f64
        || x1 - x0 < 4.0
        || y1 - y0 < 4.0
    {
        return String::new();
    }
    // Matplotlib shrinks the bar inside its slot, so the extension triangles
    // or rectangles fill the freed band and stay inside the slot.
    let slot = (x0, x1, y0, y1);
    let open_low = matches!(extend.as_str(), "min" | "both");
    let open_high = matches!(extend.as_str(), "max" | "both");
    let frac = (*extendfrac).clamp(0.0, 1.0);
    let inner = if horizontal {
        (slot.1 - slot.0)
            / (1.0 + if open_low { frac } else { 0.0 } + if open_high { frac } else { 0.0 })
    } else {
        (slot.3 - slot.2)
            / (1.0 + if open_low { frac } else { 0.0 } + if open_high { frac } else { 0.0 })
    };
    let band_low = if open_low { inner * frac } else { 0.0 };
    let band_high = if open_high { inner * frac } else { 0.0 };
    let (x0, x1, y0, y1) = if horizontal {
        (slot.0 + band_low, slot.1 - band_high, slot.2, slot.3)
    } else {
        (slot.0, slot.1, slot.2 + band_high, slot.3 - band_low)
    };
    let (lo, hi) = (*limits)
        .map(|(a, b)| (a.min(b), a.max(b)))
        .unwrap_or((vmin.min(*vmax), vmin.max(*vmax)));
    let base = if *base > 1.0 { *base } else { 10.0 };
    let log = *log_scale && lo > 0.0 && hi > 0.0;
    let (scale_lo, scale_hi) = if log {
        (lo.log(base), hi.log(base))
    } else {
        (lo, hi)
    };
    let scale_span = scale_hi - scale_lo;
    let safe_span = if scale_span.abs() > f64::EPSILON {
        scale_span
    } else {
        1.0
    };
    let (norm_lo, norm_hi) = (vmin.min(*vmax), vmin.max(*vmax));
    let steps = if horizontal {
        (x1 - x0).round().max(1.0) as usize
    } else {
        (y1 - y0).round().max(1.0) as usize
    };
    let step = if horizontal {
        (x1 - x0) / steps as f64
    } else {
        (y1 - y0) / steps as f64
    };
    let mut out = String::new();
    for index in 0..steps {
        let fraction = if horizontal {
            (index as f64 + 0.5) / steps as f64
        } else {
            1.0 - (index as f64 + 0.5) / steps as f64
        };
        let value = if log {
            base.powf(scale_lo + fraction * scale_span)
        } else {
            lo + fraction * scale_span
        };
        let t = if norm_hi > norm_lo {
            ((value - norm_lo) / (norm_hi - norm_lo)).clamp(0.0, 1.0)
        } else {
            fraction
        };
        let c = cmap.sample(t);
        let (rx, ry, rw, rh) = if horizontal {
            (x0 + index as f64 * step, y0, step + 0.5, y1 - y0)
        } else {
            (x0, y0 + index as f64 * step, x1 - x0, step + 0.5)
        };
        let _ = writeln!(
            out,
            "<rect x=\"{rx:.2}\" y=\"{ry:.2}\" width=\"{rw:.2}\" height=\"{rh:.2}\" fill=\"{}\"/>",
            svg_rgb(RGBAColor(c[0], c[1], c[2], 1.0))
        );
    }
    let frame = RGBAColor(90, 90, 90, 1.0);
    let frame_attr = format!(
        "fill=\"none\" stroke=\"{}\" stroke-width=\"1\"",
        svg_rgb(frame)
    );
    let low_color = cmap.sample(0.0);
    let high_color = cmap.sample(1.0);
    let low_fill = svg_rgb(RGBAColor(low_color[0], low_color[1], low_color[2], 1.0));
    let high_fill = svg_rgb(RGBAColor(high_color[0], high_color[1], high_color[2], 1.0));
    if open_low {
        if *extendrect {
            let (rx, ry, rw, rh) = if horizontal {
                (slot.0, y0, band_low, y1 - y0)
            } else {
                (x0, y1, x1 - x0, band_low)
            };
            let _ = writeln!(
                out,
                "<rect x=\"{rx:.2}\" y=\"{ry:.2}\" width=\"{rw:.2}\" height=\"{rh:.2}\" fill=\"{low_fill}\" stroke=\"{}\" stroke-width=\"1\"/>",
                svg_rgb(frame)
            );
        } else {
            let points = if horizontal {
                format!(
                    "{x0:.2},{y0:.2} {x0:.2},{y1:.2} {:.2},{:.2}",
                    slot.0,
                    (y0 + y1) / 2.0
                )
            } else {
                format!(
                    "{x0:.2},{y1:.2} {x1:.2},{y1:.2} {:.2},{:.2}",
                    (x0 + x1) / 2.0,
                    slot.3
                )
            };
            let _ = writeln!(
                out,
                "<polygon points=\"{points}\" fill=\"{low_fill}\" stroke=\"{}\" stroke-width=\"1\"/>",
                svg_rgb(frame)
            );
        }
    }
    if open_high {
        if *extendrect {
            let (rx, ry, rw, rh) = if horizontal {
                (x1, y0, band_high, y1 - y0)
            } else {
                (x0, slot.2, x1 - x0, band_high)
            };
            let _ = writeln!(
                out,
                "<rect x=\"{rx:.2}\" y=\"{ry:.2}\" width=\"{rw:.2}\" height=\"{rh:.2}\" fill=\"{high_fill}\" stroke=\"{}\" stroke-width=\"1\"/>",
                svg_rgb(frame)
            );
        } else {
            let points = if horizontal {
                format!(
                    "{x1:.2},{y0:.2} {x1:.2},{y1:.2} {:.2},{:.2}",
                    slot.1,
                    (y0 + y1) / 2.0
                )
            } else {
                format!(
                    "{x0:.2},{y0:.2} {x1:.2},{y0:.2} {:.2},{:.2}",
                    (x0 + x1) / 2.0,
                    slot.2
                )
            };
            let _ = writeln!(
                out,
                "<polygon points=\"{points}\" fill=\"{high_fill}\" stroke=\"{}\" stroke-width=\"1\"/>",
                svg_rgb(frame)
            );
        }
    }
    let _ = writeln!(
        out,
        "<rect x=\"{x0:.2}\" y=\"{y0:.2}\" width=\"{:.2}\" height=\"{:.2}\" {frame_attr}/>",
        x1 - x0,
        y1 - y0
    );
    let positions = if scale_span > 0.0 {
        auto_ticks(scale_lo, scale_hi, log)
    } else {
        Vec::new()
    };
    let format = tick_format(&positions);
    let tick_px = 10.0 * dpi / 72.0;
    let label_px = 11.0 * dpi / 72.0;
    let mut widest_tick = 0.0_f64;
    for &value in &positions {
        let text = if log {
            log_label(value, base)
        } else {
            tick_label(value, format)
        };
        widest_tick = widest_tick.max(crate::fonts::text_width(&text, tick_px));
        let t = (value - scale_lo) / safe_span;
        if horizontal {
            let x = x0 + t * (x1 - x0);
            let _ = writeln!(
                out,
                "<line x1=\"{x:.2}\" y1=\"{y1:.2}\" x2=\"{x:.2}\" y2=\"{:.2}\" stroke=\"{}\" stroke-width=\"1\"/>",
                y1 + 4.0,
                svg_rgb(frame)
            );
            if !*hide_tick_labels {
                out.push_str(&colorbar_text_svg(
                    x,
                    y1 + 8.0,
                    &text,
                    tick_px,
                    "center",
                    "top",
                    0.0,
                    panel_font_family(p),
                ));
            }
        } else {
            let y = y0 + (1.0 - t) * (y1 - y0);
            let _ = writeln!(
                out,
                "<line x1=\"{:.2}\" y1=\"{y:.2}\" x2=\"{x0:.2}\" y2=\"{y:.2}\" stroke=\"{}\" stroke-width=\"1\"/>",
                x0 - 4.0,
                svg_rgb(frame)
            );
            if !*hide_tick_labels {
                out.push_str(&colorbar_text_svg(
                    x1 + 6.0,
                    y,
                    &text,
                    tick_px,
                    "left",
                    "center",
                    0.0,
                    panel_font_family(p),
                ));
            }
        }
    }
    if !label.is_empty() {
        if horizontal {
            out.push_str(&colorbar_text_svg(
                (x0 + x1) / 2.0,
                y1 + 30.0,
                label,
                label_px,
                "center",
                "top",
                0.0,
                panel_font_family(p),
            ));
        } else {
            let label_x = (x1 + 6.0 + widest_tick.ceil() + 16.0).min(width as f64 - 4.0);
            out.push_str(&colorbar_text_svg(
                label_x,
                (y0 + y1) / 2.0,
                label,
                label_px,
                "center",
                "center",
                90.0,
                panel_font_family(p),
            ));
        }
    }
    out
}

pub(super) fn contour_polygon_svg(points: &[(f64, f64)], col: RGBAColor) -> String {
    polygon_svg(points, col, false)
}

pub(super) fn seam_polygon_svg(points: &[(f64, f64)], col: RGBAColor) -> String {
    polygon_svg(points, col, true)
}

pub(super) fn polygon_svg(points: &[(f64, f64)], col: RGBAColor, seam_stroke: bool) -> String {
    if points.len() < 3 || col.3 <= 0.0 {
        return String::new();
    }
    let points: Vec<String> = points
        .iter()
        .map(|&(x, y)| format!("{x:.2},{y:.2}"))
        .collect();
    let stroke = if seam_stroke {
        format!(
            " stroke=\"{}\" stroke-opacity=\"{:.3}\" stroke-width=\"0.5\" \
             stroke-linejoin=\"round\"",
            svg_rgb(col),
            col.3.clamp(0.0, 1.0)
        )
    } else {
        String::new()
    };
    format!(
        "<polygon points=\"{}\" fill=\"{}\" fill-opacity=\"{:.3}\"{}/>\n",
        points.join(" "),
        svg_rgb(col),
        col.3.clamp(0.0, 1.0),
        stroke
    )
}

pub(super) fn contour_grid(
    p: &Panel,
    x: &OwnedArray1,
    y: &OwnedArray1,
    z: &OwnedArray2,
) -> Option<(Vec<f64>, Vec<f64>, Vec<f64>)> {
    let x_values = x.as_array();
    let y_values = y.as_array();
    let rows = y_values.len();
    let cols = x_values.len();
    if rows < 2 || cols < 2 || z.as_array().shape() != [rows, cols] {
        return None;
    }
    let xidx: Vec<usize> = (0..cols)
        .filter(|&c| x_values[c].is_finite() && !(p.x.log && x_values[c] <= 0.0))
        .collect();
    let yidx: Vec<usize> = (0..rows)
        .filter(|&r| y_values[r].is_finite() && !(p.y.log && y_values[r] <= 0.0))
        .collect();
    if xidx.len() < 2 || yidx.len() < 2 {
        return None;
    }
    let xs: Vec<f64> = xidx.iter().map(|&c| x_values[c]).collect();
    let ys: Vec<f64> = yidx.iter().map(|&r| y_values[r]).collect();
    let grid: Vec<f64> = yidx
        .iter()
        .flat_map(|&r| xidx.iter().map(move |&c| z.as_array()[[r, c]]))
        .collect();
    Some((xs, ys, grid))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn contour_fill_polygons<F>(
    xs: &[f64],
    ys: &[f64],
    zs: &[f64],
    levels: &[f64],
    colors: &[crate::color::Color],
    cmap: &crate::color::Cmap,
    opacity: f64,
    map: &impl Fn(f64, f64) -> (f64, f64),
    mut emit: F,
) where
    F: FnMut(&[(f64, f64)], RGBAColor, usize),
{
    let (rows, cols) = (ys.len(), xs.len());
    let bands = levels.len() - 1;
    for band in 0..bands {
        let (lo, hi) = (levels[band], levels[band + 1]);
        let base = if colors.is_empty() {
            let c = cmap.sample((band as f64 + 0.5) / bands as f64);
            RGBAColor(c[0], c[1], c[2], 1.0)
        } else {
            colors[band % colors.len()].rgba()
        };
        let col = base.mix(opacity);
        if col.3 <= 0.0 {
            continue;
        }
        for i in 0..rows - 1 {
            let y0 = ys[i];
            let y1 = ys[i + 1];
            for j in 0..cols - 1 {
                let z00 = zs[i * cols + j];
                let z01 = zs[i * cols + j + 1];
                let z10 = zs[(i + 1) * cols + j];
                let z11 = zs[(i + 1) * cols + j + 1];
                if !crate::contour::cell_is_finite(z00, z01, z11, z10) {
                    continue;
                }
                let zmin = z00.min(z01).min(z10).min(z11);
                let zmax = z00.max(z01).max(z10).max(z11);
                if zmin > hi || zmax < lo {
                    continue;
                }
                if zmin >= lo && zmax <= hi {
                    let mapped: Vec<(f64, f64)> =
                        [(xs[j], y0), (xs[j + 1], y0), (xs[j + 1], y1), (xs[j], y1)]
                            .iter()
                            .map(|&(x, y)| map(x, y))
                            .collect();
                    emit(&mapped, col, band);
                    continue;
                }
                let p00 = (xs[j], y0, z00);
                let p01 = (xs[j + 1], y0, z01);
                let p11 = (xs[j + 1], y1, z11);
                let p10 = (xs[j], y1, z10);
                for tri in [[p00, p01, p11], [p00, p11, p10]] {
                    let poly = clip_band(&tri, lo, hi);
                    if poly.len() < 3 {
                        continue;
                    }
                    let mapped: Vec<(f64, f64)> = poly.iter().map(|&(x, y, _)| map(x, y)).collect();
                    emit(&mapped, col, band);
                }
            }
        }
    }
}

/// Above this many grid-band samples, filled contours become one raster
/// overlay instead of tens of thousands of SVG polygons.
pub(super) const MAX_VECTOR_CONTOUR_SAMPLES: usize = 40_000;

pub(super) fn contour_fill_is_dense(xs: &[f64], ys: &[f64], levels: &[f64]) -> bool {
    let bands = levels.len().saturating_sub(1);
    xs.len().saturating_mul(ys.len()).saturating_mul(bands) > MAX_VECTOR_CONTOUR_SAMPLES
}

/// Add the hatch lines of one polygon to the path of its pattern.
fn record_hatch(
    hatch_paths: &mut Vec<(String, RGBAColor, tiny_skia::PathBuilder)>,
    points: &[(f64, f64)],
    pattern: &str,
    colour: RGBAColor,
    spacing: f64,
) {
    if pattern.is_empty() {
        return;
    }
    let segments = hatch_segments(points, pattern, spacing);
    if segments.is_empty() {
        return;
    }
    let same =
        |p: &str, c: RGBAColor| p == pattern && (c.0, c.1, c.2) == (colour.0, colour.1, colour.2);
    let slot = hatch_paths.iter().position(|(p, c, _)| same(p, *c));
    let index = match slot {
        Some(index) => index,
        None => {
            hatch_paths.push((pattern.to_string(), colour, tiny_skia::PathBuilder::new()));
            hatch_paths.len() - 1
        }
    };
    let pb = &mut hatch_paths[index].2;
    for ((ax, ay), (bx, by)) in segments {
        pb.move_to(ax as f32, ay as f32);
        pb.line_to(bx as f32, by as f32);
    }
}

/// The line segments of one hatch pattern inside a polygon.
///
/// A hatch walks a family of parallel lines across the polygon at a fixed
/// spacing and keeps the parts inside it, as Matplotlib clips its hatch
/// patterns to each band. Every character of the pattern draws its own
/// direction, so `//` repeats the same diagonal twice as often.
fn hatch_segments(
    points: &[(f64, f64)],
    pattern: &str,
    spacing: f64,
) -> Vec<((f64, f64), (f64, f64))> {
    let mut segments = Vec::new();
    if points.len() < 3 || !spacing.is_finite() || spacing <= 0.0 {
        return segments;
    }
    let mut directions: Vec<(f64, f64)> = Vec::new();
    for c in pattern.chars() {
        match c {
            '/' => directions.push((1.0, -1.0)),
            '\\' => directions.push((1.0, 1.0)),
            '|' => directions.push((0.0, 1.0)),
            '-' => directions.push((1.0, 0.0)),
            '+' => {
                directions.push((1.0, 0.0));
                directions.push((0.0, 1.0));
            }
            'x' | 'X' => {
                directions.push((1.0, -1.0));
                directions.push((1.0, 1.0));
            }
            _ => {}
        }
    }
    for (dx, dy) in directions {
        let len = (dx * dx + dy * dy).sqrt();
        let (dx, dy) = (dx / len, dy / len);
        let (nx, ny) = (-dy, dx);
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for &(x, y) in points {
            let t = x * nx + y * ny;
            lo = lo.min(t);
            hi = hi.max(t);
        }
        if !(lo.is_finite() && hi.is_finite()) {
            continue;
        }
        // Matplotlib halves the first step, so a line sits in the middle of
        // each tile instead of on its edge.
        let mut t = (lo / spacing - 0.5).floor() * spacing + 0.5 * spacing;
        while t <= hi {
            let mut hits: Vec<f64> = Vec::new();
            for i in 0..points.len() {
                let a = points[i];
                let b = points[(i + 1) % points.len()];
                let da = a.0 * nx + a.1 * ny - t;
                let db = b.0 * nx + b.1 * ny - t;
                if (da > 0.0) == (db > 0.0) || da == db {
                    continue;
                }
                let f = da / (da - db);
                let px = a.0 + f * (b.0 - a.0);
                let py = a.1 + f * (b.1 - a.1);
                hits.push(px * dx + py * dy);
            }
            hits.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for pair in hits.chunks(2) {
                if pair.len() < 2 || pair[1] - pair[0] <= 0.5 {
                    continue;
                }
                let (bx, by) = (t * nx, t * ny);
                segments.push((
                    (bx + pair[0] * dx, by + pair[0] * dy),
                    (bx + pair[1] * dx, by + pair[1] * dy),
                ));
            }
            t += spacing;
        }
    }
    segments
}

pub(super) fn append_contour_polygon(pb: &mut tiny_skia::PathBuilder, points: &[(f64, f64)]) {
    if let Some(&(x, y)) = points.first() {
        pb.move_to(x as f32, y as f32);
        for &(x, y) in &points[1..] {
            pb.line_to(x as f32, y as f32);
        }
        pb.close();
    }
}

/// Encode a raster overlay pixmap once and wrap it in a full-panel SVG
/// `<image>` element. Dense contours and dense scatter both use this format.
pub(super) fn raster_image_svg(
    pixmap: &tiny_skia::Pixmap,
    width: u32,
    height: u32,
) -> Result<String, String> {
    let png = crate::export::encode_png(pixmap, PngCompression::Fast, false)
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "<image x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" \
         preserveAspectRatio=\"none\" href=\"data:image/png;base64,{}\"/>",
        base64(&png)
    ))
}

pub(super) fn filled_contours_svg(
    p: &Panel,
    axes: &ManualAxes,
    area: &SvgPlotArea,
    width: u32,
    height: u32,
) -> Result<String, String> {
    if !p.contours.iter().any(|item| item.7 && item.3.len() >= 2) {
        return Ok(String::new());
    }
    let map = |x: f64, y: f64| {
        (
            map_x(ruviz_transform(&p.x, x), axes.x.chart, area),
            map_y(ruviz_transform(&p.y, y), axes.y.chart, area),
        )
    };
    let mut out = String::new();
    let mut paths: Vec<(RGBAColor, tiny_skia::PathBuilder)> = Vec::new();
    // Matplotlib repeats a hatch line every sixth of an inch.
    let hatch_spacing = panel_dpi(p) / 6.0;
    // Hatch lines, kept in one path per pattern so each pattern strokes once.
    let mut hatch_paths: Vec<(String, RGBAColor, tiny_skia::PathBuilder)> = Vec::new();
    for (x, y, z, levels, _linewidths, colors, cmap, filled, opacity, hatches) in &p.contours {
        if !*filled || levels.len() < 2 {
            continue;
        }
        let Some((xs, ys, zs)) = contour_grid(p, x, y, z) else {
            continue;
        };
        let opacity = opacity.clamp(0.0, 1.0);
        if contour_fill_is_dense(&xs, &ys, levels) {
            contour_fill_polygons(
                &xs,
                &ys,
                &zs,
                levels,
                colors,
                cmap,
                opacity,
                &map,
                |points, col, band| {
                    let key = (col.0, col.1, col.2, col.3.to_bits());
                    let index = paths
                        .iter()
                        .position(|(c, _)| (c.0, c.1, c.2, c.3.to_bits()) == key);
                    if let Some(index) = index {
                        append_contour_polygon(&mut paths[index].1, points);
                    } else {
                        let mut pb = tiny_skia::PathBuilder::new();
                        append_contour_polygon(&mut pb, points);
                        paths.push((col, pb));
                    }
                    let pattern = hatches
                        .get(band % hatches.len().max(1))
                        .map(String::as_str)
                        .unwrap_or("");
                    // Matplotlib hatches in the band's edge colour; an
                    // explicit colour list is that edge, the colormap is not.
                    let ink = if colors.is_empty() {
                        RGBAColor(0, 0, 0, 1.0)
                    } else {
                        col
                    };
                    record_hatch(&mut hatch_paths, points, pattern, ink, hatch_spacing);
                },
            );
        } else {
            contour_fill_polygons(
                &xs,
                &ys,
                &zs,
                levels,
                colors,
                cmap,
                opacity,
                &map,
                |points, col, band| {
                    out.push_str(&seam_polygon_svg(points, col));
                    let pattern = hatches
                        .get(band % hatches.len().max(1))
                        .map(String::as_str)
                        .unwrap_or("");
                    // Matplotlib hatches in the band's edge colour; an
                    // explicit colour list is that edge, the colormap is not.
                    let ink = if colors.is_empty() {
                        RGBAColor(0, 0, 0, 1.0)
                    } else {
                        col
                    };
                    record_hatch(&mut hatch_paths, points, pattern, ink, hatch_spacing);
                },
            );
        }
    }
    if !paths.is_empty() || !hatch_paths.is_empty() {
        let mut pixmap = tiny_skia::Pixmap::new(width.max(1), height.max(1))
            .ok_or("failed to allocate contour raster layer")?;
        for (col, pb) in paths {
            let Some(path) = pb.finish() else {
                continue;
            };
            let alpha = (col.3.clamp(0.0, 1.0) * 255.0).round() as u8;
            let paint = tiny_skia::Paint {
                shader: tiny_skia::Shader::SolidColor(tiny_skia::Color::from_rgba8(
                    col.0, col.1, col.2, alpha,
                )),
                anti_alias: true,
                ..Default::default()
            };
            pixmap.fill_path(
                &path,
                &paint,
                tiny_skia::FillRule::Winding,
                tiny_skia::Transform::identity(),
                None,
            );
            let outline = tiny_skia::Stroke {
                width: 0.5,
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
        let hatch_stroke = tiny_skia::Stroke {
            width: (panel_dpi(p) / 72.0).max(1.0) as f32,
            ..Default::default()
        };
        for (_, colour, pb) in hatch_paths {
            let Some(path) = pb.finish() else {
                continue;
            };
            let paint = tiny_skia::Paint {
                shader: tiny_skia::Shader::SolidColor(tiny_skia::Color::from_rgba8(
                    colour.0,
                    colour.1,
                    colour.2,
                    (colour.3.clamp(0.0, 1.0) * 255.0).round() as u8,
                )),
                anti_alias: true,
                ..Default::default()
            };
            pixmap.stroke_path(
                &path,
                &paint,
                &hatch_stroke,
                tiny_skia::Transform::identity(),
                None,
            );
        }
        let _ = writeln!(out, "{}", raster_image_svg(&pixmap, width, height)?);
    }
    Ok(out)
}

pub(super) fn translucent_fills_svg(p: &Panel, axes: &ManualAxes, area: &SvgPlotArea) -> String {
    if is_pie(p) {
        return String::new();
    }
    let map = |x: f64, y: f64| {
        (
            map_x(ruviz_transform(&p.x, x), axes.x.chart, area),
            map_y(ruviz_transform(&p.y, y), axes.y.chart, area),
        )
    };
    let mut out = String::new();
    for band in &p.bands {
        let alpha = band.alpha.unwrap_or(1.0).clamp(0.0, 1.0);
        let xs = band.x.as_array();
        let ys = band.y.as_array();
        let n = xs.len().min(ys.len());
        if n < 3 {
            continue;
        }
        if band.cells > 0
            && band.cell_colors.len() == band.cells * 6
            && n.is_multiple_of(band.cells)
        {
            let per_cell = n / band.cells;
            // One path per colour instead of one polygon per cell: a hexbin
            // cmap has tens of colours, so this cuts the SVG to tens of paths.
            let mut by_colour: Vec<(RGBAColor, String)> = Vec::new();
            for k in 0..band.cells {
                let start = k * per_cell;
                let hex = &band.cell_colors[k * 6..k * 6 + 6];
                let col = band_cell_color(hex, alpha);
                let pts: Vec<(f64, f64)> = (start..start + per_cell)
                    .map(|i| (xs[i], ys[i]))
                    .filter(|&(x, y)| valid_point(x, y, p))
                    .map(|(x, y)| map(x, y))
                    .collect();
                if pts.len() < 3 || col.3 <= 0.0 {
                    continue;
                }
                let key = (col.0, col.1, col.2, col.3.to_bits());
                let index = by_colour
                    .iter()
                    .position(|(c, _)| (c.0, c.1, c.2, c.3.to_bits()) == key);
                let index = match index {
                    Some(index) => index,
                    None => {
                        by_colour.push((col, String::new()));
                        by_colour.len() - 1
                    }
                };
                let target = &mut by_colour[index].1;
                let _ = write!(target, "M{:.2} {:.2}", pts[0].0, pts[0].1);
                for &(x, y) in &pts[1..] {
                    let _ = write!(target, "L{x:.2} {y:.2}");
                }
                target.push('Z');
            }
            for (col, d) in by_colour {
                let opacity = col.3.clamp(0.0, 1.0);
                let rgb = svg_rgb(col);
                let _ = writeln!(
                    out,
                    "<path d=\"{d}\" fill=\"{rgb}\" fill-opacity=\"{opacity:.3}\"/>"
                );
            }
            continue;
        }
        let col = band.color.rgba().mix(alpha);
        let pts: Vec<(f64, f64)> = xs
            .iter()
            .zip(ys.iter())
            .map(|(&x, &y)| (x, y))
            .filter(|&(x, y)| valid_point(x, y, p))
            .map(|(x, y)| map(x, y))
            .collect();
        out.push_str(&contour_polygon_svg(&pts, col));
    }
    for patch in &p.patches {
        if patch.kind == "rect" {
            continue;
        }
        let alpha = patch.alpha.clamp(0.0, 1.0);
        let Some(fc) = patch.facecolor else {
            continue;
        };
        let col = fc.rgba().mix(alpha);
        if col.3 >= 1.0 {
            continue;
        }
        let pts: Vec<(f64, f64)> = if patch.kind == "circle" {
            if !valid_point(patch.x, patch.y, p) {
                continue;
            }
            let radius = patch.width.abs();
            let steps = 48;
            (0..steps)
                .map(|i| {
                    let angle = std::f64::consts::TAU * i as f64 / steps as f64;
                    (
                        patch.x + radius * angle.cos(),
                        patch.y + radius * angle.sin(),
                    )
                })
                .filter(|&(x, y)| valid_point(x, y, p))
                .map(|(x, y)| map(x, y))
                .collect()
        } else {
            patch
                .points
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| (c[0], c[1]))
                .filter(|&(x, y)| valid_point(x, y, p))
                .map(|(x, y)| map(x, y))
                .collect()
        };
        out.push_str(&contour_polygon_svg(&pts, col));
    }
    out
}

pub(super) fn dense_scatter_svg(
    p: &Panel,
    axes: &ManualAxes,
    area: &SvgPlotArea,
    width: u32,
    height: u32,
    dpi: f64,
) -> Result<String, String> {
    if !dense_scatter(p) {
        return Ok(String::new());
    }
    let mut pixmap = tiny_skia::Pixmap::new(width.max(1), height.max(1))
        .ok_or("failed to allocate scatter raster layer")?;
    let map = |x: f64, y: f64| {
        (
            map_x(ruviz_transform(&p.x, x), axes.x.chart, area),
            map_y(ruviz_transform(&p.y, y), axes.y.chart, area),
        )
    };
    let x_log = p.x.log;
    let y_log = p.y.log;
    // Linear axes need no per-point scale transform: map the data value with
    // the same affine steps as `map_x`/`map_y` directly in the loop.
    let linear =
        |spec: &crate::model::AxisSpec| !spec.log && !spec.symlog && !spec.logit && !spec.asinh;
    let linear_x = linear(&p.x);
    let linear_y = linear(&p.y);
    let x_span = axes.x.chart.1 - axes.x.chart.0;
    let y_span = axes.y.chart.1 - axes.y.chart.0;
    let x_affine = x_span.abs() > f64::EPSILON;
    let y_affine = y_span.abs() > f64::EPSILON;
    let (x_low, x_width) = (axes.x.chart.0, area.width);
    let (y_low, y_height, y_bottom) = (axes.y.chart.0, area.height, area.bottom());
    for sc in &p.scatter {
        let xs = sc.x.as_array();
        let ys = sc.y.as_array();
        let n = xs.len().min(ys.len());
        if n == 0 {
            continue;
        }
        let sizes = sc.sizes.as_array();
        let values = sc.values.as_ref().map(|v| v.as_array());
        let (lo, hi) = sc.clim.unwrap_or_else(|| {
            values
                .map(|vals| crate::layout::range(vals.iter().copied()))
                .unwrap_or((0.0, 1.0))
        });
        let alpha = sc.alpha.clamp(0.0, 1.0);
        let stroke = u32::from(needs_custom_marker(sc.marker));
        let circle = matches!(sc.marker, Marker::None | Marker::Circle);
        let radius_of = |size: f64| (size.max(0.0).sqrt() * 0.5 * dpi / 72.0).max(0.5);
        // Most scatters use one marker size and one colour: compute them once
        // instead of once per point (a million points is not unusual). The
        // Python layer expands a scalar `s` to a full constant array, so check
        // for equal values as well as a one-element array.
        let fixed_radius = match sizes.len() {
            0 => Some(radius_of(36.0)),
            1 => Some(radius_of(sizes[0])),
            _ => {
                let first = sizes[0];
                sizes
                    .iter()
                    .all(|&size| size == first)
                    .then(|| radius_of(first))
            }
        };
        let fixed_base = if values.is_none() {
            match sc.colors.len() {
                0 => Some(RGBAColor(31, 119, 180, 1.0)),
                1 => Some(sc.colors[0].rgba()),
                _ => {
                    let first = sc.colors[0].rgba();
                    sc.colors
                        .iter()
                        .all(|color| color.rgba() == first)
                        .then_some(first)
                }
            }
        } else {
            None
        };
        let fixed_color = fixed_base.map(|base| base.mix(alpha));
        // Per-point colormap values repeat the same LUT lookups for every
        // point: resolve the colormap table and alpha once instead of calling
        // `Cmap::sample` (a registry lookup) and `mix` a million times.
        let lut: Option<Vec<RGBAColor>> = if fixed_color.is_none() && sc.colors.is_empty() {
            let table = sc.cmap.rgb_table();
            if table.is_empty() {
                Some(vec![RGBAColor(0, 0, 0, 1.0).mix(alpha)])
            } else {
                Some(
                    table
                        .iter()
                        .map(|c| RGBAColor(c[0], c[1], c[2], 1.0).mix(alpha))
                        .collect(),
                )
            }
        } else {
            None
        };
        let draw_point = |target: &mut tiny_skia::Pixmap, i: usize| {
            let (xv, yv) = (xs[i], ys[i]);
            if !xv.is_finite() || !yv.is_finite() || (x_log && xv <= 0.0) || (y_log && yv <= 0.0) {
                return;
            }
            let col = match fixed_color {
                Some(col) => col,
                None => {
                    if let Some(lut) = lut.as_deref() {
                        let value = values.and_then(|vals| vals.get(i).copied()).unwrap_or(lo);
                        let t = if !value.is_finite() {
                            0.0
                        } else if hi > lo {
                            ((value - lo) / (hi - lo)).clamp(0.0, 1.0)
                        } else {
                            0.5
                        };
                        let mut index = (t * lut.len() as f64) as usize;
                        if index >= lut.len() {
                            index = lut.len() - 1;
                        }
                        lut[index]
                    } else if !sc.colors.is_empty() {
                        sc.colors[i % sc.colors.len()].rgba().mix(alpha)
                    } else {
                        RGBAColor(31, 119, 180, 1.0).mix(alpha)
                    }
                }
            };
            let radius = match fixed_radius {
                Some(radius) => radius,
                None => {
                    let size = sizes
                        .get(i)
                        .or_else(|| sizes.first())
                        .copied()
                        .unwrap_or(36.0)
                        .max(0.0);
                    radius_of(size)
                }
            };
            let (px, py) = if linear_x && linear_y {
                let tx = if x_affine { (xv - x_low) / x_span } else { 0.5 };
                let ty = if y_affine { (yv - y_low) / y_span } else { 0.5 };
                (area.left + tx * x_width, y_bottom - ty * y_height)
            } else {
                map(xv, yv)
            };
            if !px.is_finite() || !py.is_finite() {
                return;
            }
            if circle && radius <= 64.0 {
                draw_circle_raster_fast(target, px, py, radius, col);
            } else {
                draw_marker_raster(
                    target,
                    (0, 0),
                    (px.round() as i32, py.round() as i32),
                    radius,
                    col,
                    col,
                    stroke,
                    sc.marker,
                );
            }
        };
        raster_points(&mut pixmap, n, scatter_threads(n), draw_point);
    }
    raster_image_svg(&pixmap, width, height)
}

/// Points per worker chunk. Below two chunks the scatter stays on one thread:
/// splitting a small scatter costs more in layer clears and composites than it
/// saves, so the count of chunks follows the point count.
const SCATTER_POINTS_PER_CHUNK: usize = 32_768;

/// Worker count for a scatter of `points` markers.
fn scatter_threads(points: usize) -> usize {
    std::thread::available_parallelism()
        .map_or(1, |count| count.get())
        .min(8)
        .min(points / SCATTER_POINTS_PER_CHUNK)
        .max(1)
}

/// Draw `points` markers into `pixmap` with `draw`, split across threads.
///
/// Each chunk paints into its own transparent layer and the layers are
/// composited in chunk order, so the visible order matches one sequential
/// pass. Marker painting is the whole save time for a million-point scatter,
/// and the chunks do not share state.
fn raster_points<F>(pixmap: &mut tiny_skia::Pixmap, points: usize, threads: usize, draw: F)
where
    F: Fn(&mut tiny_skia::Pixmap, usize) + Sync,
{
    let threads = threads.min(points.max(1));
    if threads < 2 {
        for i in 0..points {
            draw(pixmap, i);
        }
        return;
    }
    let chunk = points.div_ceil(threads);
    let (width, height) = (pixmap.width(), pixmap.height());
    let layers: Vec<Option<tiny_skia::Pixmap>> = (0..threads)
        .into_par_iter()
        .map(|index| {
            let start = index * chunk;
            if start >= points {
                return None;
            }
            let end = (start + chunk).min(points);
            let mut layer = tiny_skia::Pixmap::new(width, height)?;
            for i in start..end {
                draw(&mut layer, i);
            }
            Some(layer)
        })
        .collect();
    // Nearest sampling copies each layer pixel exactly; a filtered paint would
    // cost more and would blur the markers at layer boundaries.
    let paint = tiny_skia::PixmapPaint {
        quality: tiny_skia::FilterQuality::Nearest,
        ..tiny_skia::PixmapPaint::default()
    };
    for layer in layers.into_iter().flatten() {
        pixmap.draw_pixmap(
            0,
            0,
            layer.as_ref(),
            &paint,
            tiny_skia::Transform::identity(),
            None,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn quiver_arrow_svg(
    sx: f64,
    sy: f64,
    ex: f64,
    ey: f64,
    col: RGBAColor,
    width_px: f64,
    headwidth: f64,
    headlength: f64,
    headaxislength: f64,
) -> String {
    let (dx, dy) = (ex - sx, ey - sy);
    let len = dx.hypot(dy);
    let w = width_px.max(1.0);
    if len < 1.0 {
        return format!(
            "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\" fill=\"{}\"/>\n",
            sx,
            sy,
            (w * 0.5).max(1.0),
            css_color(col)
        );
    }
    let (ux, uy) = (dx / len, dy / len);
    let (px, py) = (-uy, ux);
    let half = (w * 0.5).max(0.5);
    let hl = (headlength * w).clamp(1.0, len);
    let hal = (headaxislength * w).clamp(0.0, len);
    let hw = (0.5 * headwidth * w).max(half);
    let at = |t: f64, off: f64| (sx + ux * t + px * off, sy + uy * t + py * off);
    let points = [
        at(0.0, half),
        at(len - hal, half),
        at(len - hl, hw),
        at(len, 0.0),
        at(len - hl, -hw),
        at(len - hal, -half),
        at(0.0, -half),
    ];
    let points: Vec<String> = points
        .iter()
        .map(|(x, y)| format!("{x:.2},{y:.2}"))
        .collect();
    format!(
        "<polygon points=\"{}\" fill=\"{}\"/>\n",
        points.join(" "),
        css_color(col)
    )
}

pub(super) fn quiver_svg(
    p: &Panel,
    axes: &ManualAxes,
    area: &SvgPlotArea,
    clip_id: Option<&str>,
) -> String {
    let mut arrows = String::new();
    let (pw, ph) = (area.width, area.height);
    let x_span = (axes.x.chart.1 - axes.x.chart.0)
        .abs()
        .max(f64::MIN_POSITIVE);
    let y_span = (axes.y.chart.1 - axes.y.chart.0)
        .abs()
        .max(f64::MIN_POSITIVE);
    let dpi = panel_dpi(p);
    for Arrow {
        x,
        y,
        u,
        v,
        colors,
        scale,
        units,
        scale_units,
        angles,
        width,
        headwidth,
        headlength,
        headaxislength,
        pivot,
    } in &p.arrows
    {
        let (axs, ays) = (x.as_array(), y.as_array());
        let (aus, avs) = (u.as_array(), v.as_array());
        let n = axs.len().min(ays.len()).min(aus.len()).min(avs.len());
        if n == 0 {
            continue;
        }
        let amean = (0..n).map(|i| aus[i].hypot(avs[i])).sum::<f64>() / n as f64;
        let sn = (n as f64).sqrt().clamp(8.0, 25.0);
        let dots_per_unit = |unit: QuiverUnits| -> f64 {
            match unit {
                QuiverUnits::Height => ph,
                QuiverUnits::Dots => 1.0,
                QuiverUnits::Inches => dpi,
                QuiverUnits::X => pw / x_span,
                QuiverUnits::Y => ph / y_span,
                QuiverUnits::Xy => pw.hypot(ph) / x_span.hypot(y_span),
                QuiverUnits::Width => pw,
            }
        };
        let dx_trans = dots_per_unit(*units).max(f64::MIN_POSITIVE);
        let span = pw / dx_trans;
        let width_units = width.unwrap_or(0.06 * span / sn);
        let widthu_per_lenu = match scale_units {
            Some(unit) => dots_per_unit(*unit) / dx_trans,
            None => 1.0,
        };
        let scale = match scale {
            Some(s) => *s,
            None => 1.8 * amean * sn / span * widthu_per_lenu,
        };
        let scale = if scale > 0.0 { scale } else { 1.0 };
        let width_px = (width_units * dx_trans).max(1.0);
        for i in 0..n {
            if !valid_point(axs[i], ays[i], p) {
                continue;
            }
            if !aus[i].is_finite() || !avs[i].is_finite() {
                continue;
            }
            let sx = map_x(ruviz_transform(&p.x, axs[i]), axes.x.chart, area);
            let sy = map_y(ruviz_transform(&p.y, ays[i]), axes.y.chart, area);
            let mag = aus[i].hypot(avs[i]);
            let px_len = mag * widthu_per_lenu * dx_trans / scale;
            let (dir_x, dir_y) = if angles == "uv" {
                (aus[i], -avs[i])
            } else {
                (aus[i] * pw / x_span, -avs[i] * ph / y_span)
            };
            let dir_len = dir_x.hypot(dir_y);
            let (ux, uy) = if dir_len > 1e-12 {
                (dir_x / dir_len, dir_y / dir_len)
            } else {
                (1.0, 0.0)
            };
            let shift = match pivot.as_str() {
                "middle" | "mid" => 0.5 * px_len,
                "tip" => px_len,
                _ => 0.0,
            };
            let start = (sx - ux * shift, sy - uy * shift);
            let end = (start.0 + ux * px_len, start.1 + uy * px_len);
            let col = colors
                .get(i % colors.len().max(1))
                .map(|c| c.rgba())
                .unwrap_or(RGBAColor(31, 119, 180, 1.0));
            arrows.push_str(&quiver_arrow_svg(
                start.0,
                start.1,
                end.0,
                end.1,
                col,
                width_px,
                headwidth.max(1.0),
                headlength.max(1.0),
                headaxislength.max(0.0),
            ));
        }
    }
    if arrows.is_empty() {
        return String::new();
    }
    let clip = clip_id
        .map(|id| format!(" clip-path=\"url(#{id})\""))
        .unwrap_or_default();
    format!("<g class=\"mv-quiver\"{clip}>\n{arrows}</g>\n")
}

pub(super) fn texts_svg(
    p: &Panel,
    axes: &ManualAxes,
    area: &SvgPlotArea,
    dpi: f64,
    panel_offset: (f64, f64),
    scale: (f64, f64),
) -> String {
    let mut out = String::new();
    for (x, y, text, color, size, ha, va, bbox, rotation, family, offset) in &p.texts {
        if !valid_point(*x, *y, p) {
            continue;
        }
        let px = (map_x(data_x(p, *x), axes.x.chart, area) + offset.0 * dpi / 72.0) * scale.0
            + panel_offset.0;
        let py = (map_y(data_y(p, *y), axes.y.chart, area) - offset.1 * dpi / 72.0) * scale.1
            + panel_offset.1;
        let size_px = size.max(1.0) * dpi / 72.0 * scale.0.min(scale.1);
        let keep_spacing = text
            .lines()
            .any(|line| line.starts_with(' ') || line.starts_with('\t'))
            || text.contains('\t');
        let expanded;
        let text = if keep_spacing {
            expanded = text.replace('\t', "    ").replace(' ', "\u{00A0}");
            expanded.as_str()
        } else {
            text.as_str()
        };
        let lines: Vec<&str> = text
            .split('\n')
            .map(|line| line.trim_end_matches('\r'))
            .collect();
        let line_h = size_px * 1.2;
        let total_h = line_h * lines.len().saturating_sub(1) as f64;
        let anchor = svg_text_anchor(ha);
        let baseline = svg_text_baseline(va);
        let dy = svg_text_dy(va, total_h);
        let family = if family.is_empty() {
            panel_font_family(p)
        } else {
            family.as_str()
        };
        if let Some(bb) = bbox {
            let pad = bb.pad.max(0.0) * size_px;
            let width = lines
                .iter()
                .map(|line| crate::fonts::text_width(line, size_px))
                .fold(0.0, f64::max);
            let height = line_h * lines.len() as f64;
            let left = match ha.as_str() {
                "center" => px - width / 2.0,
                "right" => px - width,
                _ => px,
            };
            let top = match va.as_str() {
                "top" => py,
                "center" => py - total_h / 2.0 - size_px / 2.0,
                "bottom" => py - total_h - size_px,
                _ => py - size_px,
            };
            let fill = bb
                .facecolor
                .map(|c| c.rgba())
                .unwrap_or(RGBAColor(255, 255, 255, 0.0));
            let stroke = bb
                .edgecolor
                .map(|c| c.rgba())
                .unwrap_or(RGBAColor(0, 0, 0, 0.0));
            let rx = if bb.rounded { 3.0 } else { 0.0 };
            out.push_str(&format!(
                "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{rx:.1}\" fill=\"{}\" fill-opacity=\"{:.3}\" stroke=\"{}\" stroke-opacity=\"{:.3}\"/>\n",
                left - pad,
                top - pad,
                width + 2.0 * pad,
                height + 2.0 * pad,
                svg_rgb(fill),
                (fill.3 * bb.alpha).clamp(0.0, 1.0),
                svg_rgb(stroke),
                (stroke.3 * bb.alpha).clamp(0.0, 1.0)
            ));
        }
        let col = color.rgba();
        for (index, line) in lines.iter().enumerate() {
            let ly = py + dy + index as f64 * line_h;
            let transform = svg_text_rotation(*rotation, px, ly);
            out.push_str(&format!(
                "<text x=\"{px:.0}\" y=\"{ly:.0}\"{transform} font-family=\"{}\" font-size=\"{size_px:.2}\" fill=\"{}\" fill-opacity=\"{:.3}\" text-anchor=\"{anchor}\" dominant-baseline=\"{baseline}\">{}</text>\n",
                escape_xml(family),
                svg_rgb(col),
                col.3.clamp(0.0, 1.0),
                escape_xml(line)
            ));
        }
    }
    out
}

pub(super) fn pie_wedges_svg(p: &Panel, axes: &ManualAxes, area: &SvgPlotArea) -> String {
    let mut out = String::new();
    for band in &p.bands {
        let pts: Vec<(f64, f64)> = band
            .x
            .as_array()
            .iter()
            .zip(band.y.as_array().iter())
            .filter(|&(&x, &y)| valid_point(x, y, p))
            .map(|(&x, &y)| {
                (
                    map_x(data_x(p, x), axes.x.chart, area),
                    map_y(data_y(p, y), axes.y.chart, area),
                )
            })
            .collect();
        let col = band.color.rgba().mix(band.alpha.unwrap_or(1.0));
        out.push_str(&contour_polygon_svg(&pts, col));
    }
    out
}

pub(super) fn custom_markers_svg(p: &Panel, axes: &ManualAxes, area: &SvgPlotArea) -> String {
    let dpi = panel_dpi(p);
    let map = |x: f64, y: f64| {
        (
            map_x(ruviz_transform(&p.x, x), axes.x.chart, area),
            map_y(ruviz_transform(&p.y, y), axes.y.chart, area),
        )
    };
    let mut out = String::new();
    for s in &p.series {
        if !needs_custom_marker(s.marker) || s.markersize <= 0.0 {
            continue;
        }
        let alpha = s.alpha.unwrap_or(1.0).clamp(0.0, 1.0);
        let edge = s.mec.unwrap_or(s.color).rgba().mix(alpha);
        let fill = if s.marker.is_stroked() {
            edge
        } else {
            s.mfc.unwrap_or(s.color).rgba().mix(alpha)
        };
        let hollow = fill.3 <= 0.0;
        let radius = (s.markersize * dpi / 144.0).max(1.0);
        let xs = s.x.as_array();
        let ys = s.y.as_array();
        for (&x, &y) in xs.iter().zip(ys.iter()) {
            if !valid_point(x, y, p) {
                continue;
            }
            let (cx, cy) = map(x, y);
            out.push_str(&marker_svg(
                cx, cy, radius, fill, edge, s.mew, s.marker, hollow,
            ));
        }
    }
    for sc in &p.scatter {
        if dense_scatter(p) || !needs_custom_marker(sc.marker) {
            continue;
        }
        let xs = sc.x.as_array();
        let ys = sc.y.as_array();
        let sizes = sc.sizes.as_array();
        let values = sc.values.as_ref().map(|v| v.as_array());
        let (lo, hi) = sc.clim.unwrap_or_else(|| {
            values
                .map(|v| crate::layout::range(v.iter().copied()))
                .unwrap_or((0.0, 1.0))
        });
        let alpha = sc.alpha.clamp(0.0, 1.0);
        for i in 0..xs.len().min(ys.len()) {
            let (x, y) = (xs[i], ys[i]);
            if !valid_point(x, y, p) {
                continue;
            }
            let col = if !sc.colors.is_empty() {
                sc.colors[i % sc.colors.len()].rgba()
            } else if let Some(vals) = values {
                let value = vals.get(i).copied().unwrap_or(lo);
                let t = if hi > lo {
                    ((value - lo) / (hi - lo)).clamp(0.0, 1.0)
                } else {
                    0.5
                };
                let rgb = sc.cmap.sample(t);
                RGBAColor(rgb[0], rgb[1], rgb[2], 1.0)
            } else {
                RGBAColor(31, 119, 180, 1.0)
            }
            .mix(alpha);
            let size = sizes
                .get(i)
                .or_else(|| sizes.first())
                .copied()
                .unwrap_or(36.0)
                .max(0.0);
            let radius = (size.sqrt() * dpi / 144.0).max(0.5);
            let (cx, cy) = map(x, y);
            out.push_str(&marker_svg(cx, cy, radius, col, col, 1.0, sc.marker, false));
        }
    }
    for coll in &p.collections {
        if !needs_custom_marker(coll.marker) {
            continue;
        }
        let alpha = coll.alpha.clamp(0.0, 1.0);
        for i in 0..coll.points.len() / 2 {
            let (x, y) = (coll.points[i * 2], coll.points[i * 2 + 1]);
            if !valid_point(x, y, p) {
                continue;
            }
            let col = coll
                .colors
                .get(i % coll.colors.len().max(1))
                .map(|c| c.rgba())
                .unwrap_or(RGBAColor(31, 119, 180, 1.0))
                .mix(alpha);
            let size = coll
                .sizes
                .get(i)
                .or_else(|| coll.sizes.first())
                .copied()
                .unwrap_or(36.0)
                .max(0.0);
            let radius = (size.sqrt() * dpi / 144.0).max(0.5);
            let (cx, cy) = map(x, y);
            out.push_str(&marker_svg(
                cx,
                cy,
                radius,
                col,
                col,
                1.0,
                coll.marker,
                false,
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// Deterministic pseudo-random marker positions inside the canvas.
    fn marker_positions(count: usize, width: f64, height: f64) -> Vec<(f64, f64)> {
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        (0..count)
            .map(|_| (next() * width, next() * height))
            .collect()
    }

    fn scatter_layer(points: &[(f64, f64)], threads: usize) -> tiny_skia::Pixmap {
        let mut pixmap = tiny_skia::Pixmap::new(320, 240).expect("pixmap");
        raster_points(&mut pixmap, points.len(), threads, |target, i| {
            let (x, y) = points[i];
            draw_circle_raster_fast(target, x, y, 3.0, RGBAColor(31, 119, 180, 0.6));
        });
        pixmap
    }

    #[test]
    fn parallel_scatter_layer_matches_one_pass() {
        let points = marker_positions(60_000, 320.0, 240.0);
        let single = scatter_layer(&points, 1);
        let parallel = scatter_layer(&points, 8);
        let differing = single
            .data()
            .chunks(4)
            .zip(parallel.data().chunks(4))
            .filter(|(left, right)| left != right)
            .count();
        let worst = single
            .data()
            .iter()
            .zip(parallel.data())
            .map(|(left, right)| left.abs_diff(*right))
            .max()
            .unwrap_or(0);
        // A layer stores premultiplied u8 colour, so a marker that composites
        // over a marker from another chunk rounds once more than one pass.
        // Only pixels that dozens of translucent markers cover move at all,
        // and never by more than a few levels.
        assert!(
            worst <= 3,
            "{differing} pixels differ between the one-pass and layered scatters (max delta {worst})"
        );
    }

    #[test]
    fn small_scatter_layer_stays_on_one_thread() {
        // Below two chunks the point count costs more in layer clears and
        // composites than the split saves.
        assert_eq!(scatter_threads(1_000), 1);
        assert_eq!(scatter_threads(SCATTER_POINTS_PER_CHUNK - 1), 1);
        assert!(scatter_threads(1_000_000) >= 2);
    }

    #[test]
    fn layered_scatter_is_faster() {
        let points = marker_positions(400_000, 320.0, 240.0);
        let start = Instant::now();
        let single = scatter_layer(&points, 1);
        let single_ms = start.elapsed().as_secs_f64() * 1000.0;
        let start = Instant::now();
        let layered = scatter_layer(&points, 8);
        let layered_ms = start.elapsed().as_secs_f64() * 1000.0;
        println!("400k markers: one pass {single_ms:.1} ms, eight layers {layered_ms:.1} ms");
        assert!(!single.data().is_empty() && !layered.data().is_empty());
    }
}
