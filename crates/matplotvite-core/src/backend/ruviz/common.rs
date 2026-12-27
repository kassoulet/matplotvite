//! Shared primitives: colours, markers, axis transforms, panel geometry and
//! tick label formatting used by both the ruviz plot builders and the SVG
//! overlays.

use super::*;

/// A point that ruviz can place on both panel axes.
pub(super) fn valid_point(x: f64, y: f64, p: &Panel) -> bool {
    x.is_finite() && y.is_finite() && !(p.x.log && x <= 0.0) && !(p.y.log && y <= 0.0)
}

/// Map a model colour to ruviz's colour type.
pub(super) fn rgba(c: RGBAColor) -> Color {
    let a = (c.3.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::from_rgba(c.0, c.1, c.2, a)
}

/// Blend a translucent colour over a solid background.
pub(super) fn blend_over(fg: RGBAColor, bg: RGBAColor) -> RGBAColor {
    let a = fg.3.clamp(0.0, 1.0);
    let mix = |f: u8, b: u8| -> u8 {
        (f as f64 * a + b as f64 * (1.0 - a))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    RGBAColor(mix(fg.0, bg.0), mix(fg.1, bg.1), mix(fg.2, bg.2), 1.0)
}

/// Horizontal strips covering the inside of a polygon.
///
/// ruviz has no public filled-polygon series, so arbitrary polygons are built
/// from thin data-space rectangles. This keeps the coordinates in data units,
/// so the normal axes mapping places them correctly.
pub(super) fn polygon_strips(
    points: &[(f64, f64)],
    strip_count: usize,
) -> Vec<(f64, f64, f64, f64)> {
    let points: Vec<(f64, f64)> = points
        .iter()
        .copied()
        .filter(|p| p.0.is_finite() && p.1.is_finite())
        .collect();
    if points.len() < 3 {
        return Vec::new();
    }
    let y_min = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let y_max = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    if !y_max.is_finite() || !y_min.is_finite() || y_max <= y_min {
        return Vec::new();
    }
    let count = strip_count.clamp(16, 400);
    let dy = (y_max - y_min) / count as f64;
    let mut out = Vec::new();
    for i in 0..count {
        let y0 = y_min + i as f64 * dy;
        let strip_h = if i + 1 < count { dy * 1.5 } else { dy };
        let yc = y0 + 0.5 * dy;
        let mut crossings = Vec::new();
        for j in 0..points.len() {
            let (x1, y1) = points[j];
            let (x2, y2) = points[(j + 1) % points.len()];
            if (y1 <= yc && y2 > yc) || (y2 <= yc && y1 > yc) {
                let t = (yc - y1) / (y2 - y1);
                crossings.push(x1 + t * (x2 - x1));
            }
        }
        crossings.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        for pair in crossings.as_chunks::<2>().0 {
            if pair[1] > pair[0] {
                out.push((pair[0], y0, pair[1] - pair[0], strip_h));
            }
        }
    }
    out
}

/// Fill a polygon with opaque blended strips, avoiding alpha overlap seams.
pub(super) fn add_filled_polygon(
    mut plot: Plot,
    points: &[(f64, f64)],
    color: RGBAColor,
    background: RGBAColor,
    strip_count: usize,
) -> Plot {
    if color.3 <= 0.0 || points.len() < 3 {
        return plot;
    }
    let blended = blend_over(color, background);
    let style = ShapeStyle::new()
        .fill(rgba(blended))
        .fill_alpha(1.0)
        .no_edge();
    for (x, y, w, h) in polygon_strips(points, strip_count) {
        plot = plot.rect_styled(x, y, w, h, style.clone());
    }
    plot
}

/// Panel background used to flatten translucent polygons.
pub(super) fn panel_background(p: &Panel) -> RGBAColor {
    p.facecolor
        .map(|c| RGBAColor(c.rgba().0, c.rgba().1, c.rgba().2, 1.0))
        .unwrap_or(RGBAColor(255, 255, 255, 1.0))
}

pub(super) fn band_cell_color(hex: &str, alpha: f64) -> RGBAColor {
    let parse = |h: &str| u8::from_str_radix(h, 16).unwrap_or(0);
    RGBAColor(
        parse(&hex[0..2]),
        parse(&hex[2..4]),
        parse(&hex[4..6]),
        alpha.clamp(0.0, 1.0),
    )
}

/// ruviz alpha expects an f32 in `0..=1`.
pub(super) fn alpha_f32(value: f64) -> f32 {
    value.clamp(0.0, 1.0) as f32
}

/// The DPI both ruviz and the SVG tick overlay use for one panel.
pub(super) fn panel_dpi(p: &Panel) -> f64 {
    p.dpi.round().clamp(16.0, 600.0)
}

/// The share of the panel the plot area covers, as (width, height) fractions.
pub(super) fn plot_area_fractions(p: &Panel) -> (f64, f64) {
    let margins = plot_bounds_margins(p);
    match margins {
        Some(MarginConfig::Proportional {
            left,
            right,
            top,
            bottom,
        }) => (
            (1.0 - f64::from(left) - f64::from(right)).max(0.0),
            (1.0 - f64::from(top) - f64::from(bottom)).max(0.0),
        ),
        _ => (0.7, 0.7),
    }
}

/// ruviz clamps each side to at least one inch and rejects canvases smaller
/// than 100x100 pixels. Render small panels at that minimum and scale the
/// result back to the requested size. It also drops the margins and uses its
/// own when the plot area would be 50 pixels or less, which pushes the plot
/// area off the axes box, so render big enough for the real plot area.
pub(super) fn panel_render_size(p: &Panel, width: u32, height: u32) -> (u32, u32) {
    let min = (panel_dpi(p).ceil() as u32).max(100);
    let (fx, fy) = plot_area_fractions(p);
    let need = |fraction: f64, have: u32| -> u32 {
        if fraction <= 0.0 || f64::from(have) * fraction > 50.0 {
            have
        } else {
            (50.5 / fraction).ceil() as u32
        }
    };
    let w = width.max(min);
    let h = height.max(min);
    (need(fx, w), need(fy, h))
}

/// Convert a matplotlib marker area (`s`, in points squared) to ruviz's
/// marker diameter in points.
pub(super) fn marker_size_from_area(size: f64) -> f32 {
    // Matplotlib's default markeredgewidth widens the face by about one point.
    (size.max(0.0).sqrt() + 1.0).clamp(1.0, 61.0) as f32
}

/// The markers ruviz can draw with its own marker set.
pub(super) fn native_marker_style(marker: Marker) -> Option<MarkerStyle> {
    Some(match marker {
        Marker::Circle => MarkerStyle::Circle,
        Marker::Square => MarkerStyle::Square,
        Marker::TriangleUp => MarkerStyle::Triangle,
        Marker::TriangleDown => MarkerStyle::TriangleDown,
        Marker::Diamond => MarkerStyle::Diamond,
        _ => return None,
    })
}

/// Markers ruviz cannot draw with its own marker set. These are drawn as SVG
/// paths from the same geometry the plotters backend uses.
pub(super) fn needs_custom_marker(marker: Marker) -> bool {
    !marker.is_none() && native_marker_style(marker).is_none()
}

pub(super) fn has_custom_markers(p: &Panel) -> bool {
    p.series
        .iter()
        .any(|s| s.markersize > 0.0 && needs_custom_marker(s.marker))
        || p.scatter.iter().any(|s| needs_custom_marker(s.marker))
        || p.collections.iter().any(|c| needs_custom_marker(c.marker))
}

/// Matches the dense marker-layer threshold in the plotters backend.
pub(super) const DENSE_SCATTER_THRESHOLD: usize = 4_096;

pub(super) fn dense_scatter(p: &Panel) -> bool {
    p.scatter
        .iter()
        .map(|s| s.x.as_array().len().min(s.y.as_array().len()))
        .sum::<usize>()
        >= DENSE_SCATTER_THRESHOLD
}

pub(super) fn line_style(style: &crate::model::LineStyle, line_width: f64) -> RuvizLineStyle {
    match style {
        crate::model::LineStyle::Solid => RuvizLineStyle::Solid,
        crate::model::LineStyle::Dashed => RuvizLineStyle::Dashed,
        crate::model::LineStyle::Dotted => RuvizLineStyle::Dotted,
        crate::model::LineStyle::DashDot => RuvizLineStyle::DashDot,
        crate::model::LineStyle::Hidden => RuvizLineStyle::Solid,
        // ruviz dash lengths are logical pixels at 100 DPI: convert the
        // Matplotlib point lengths scaled by line width to that unit.
        // ruviz dash patterns have no start offset, so only the lengths go on.
        crate::model::LineStyle::Custom { .. } => {
            let scale = 100.0 / 72.0;
            let values = style.scaled_dash(line_width.max(0.1)).unwrap_or_default();
            RuvizLineStyle::Custom(values.iter().map(|value| (value * scale) as f32).collect())
        }
    }
}

pub(super) fn axis_scale(spec: &crate::model::AxisSpec) -> AxisScale {
    if spec.log {
        AxisScale::Log
    } else if spec.symlog {
        AxisScale::SymLog {
            linthresh: spec.symlog_linthresh.abs().max(f64::MIN_POSITIVE),
        }
    } else {
        AxisScale::Linear
    }
}

/// A panel's canvas rectangle: `(x, y, width, height)` in canvas pixels.
pub(super) fn panel_rect(
    size: (u32, u32),
    grid: (usize, usize),
    p: &Panel,
    top_pad: i32,
) -> Option<(i32, i32, u32, u32)> {
    let (w, h) = (size.0 as i32, size.1 as i32);
    let (rows, cols) = grid;
    if rows == 0 || cols == 0 {
        return None;
    }
    let split = |from: i32, to: i32, n: usize, idx: usize| -> i32 {
        let span = (to - from) as usize;
        from + (idx as i32) * (span / n) as i32 + idx.min(span % n) as i32
    };
    let (x0, y0, x1, y1) = match p.bounds {
        Some((x, y, pw, ph)) => {
            let left = (x * w as f64).round() as i32;
            let top = ((1.0 - y - ph) * h as f64).round() as i32 + top_pad;
            let right = (w as f64 - (x + pw) * w as f64).round() as i32;
            let bottom = (y * h as f64).round() as i32;
            (left, top, w - right, h - bottom)
        }
        None => {
            let row = p.pos / cols;
            let col = p.pos % cols;
            if row >= rows || col >= cols {
                return None;
            }
            let content_top = top_pad.clamp(0, h);
            (
                split(0, w, cols, col),
                split(content_top, h, rows, row),
                split(0, w, cols, col + 1),
                split(content_top, h, rows, row + 1),
            )
        }
    };
    let (x0, y0) = (x0.clamp(0, w), y0.clamp(0, h));
    let (x1, y1) = (x1.clamp(0, w), y1.clamp(0, h));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some((x0, y0, (x1 - x0) as u32, (y1 - y0) as u32))
}

/// Explicit or automatic limits for one axis.
pub(super) struct AxisRange {
    /// Limits passed to ruviz: chart space for manual scales, data space for
    /// scales ruviz maps natively.
    pub(super) limits: (f64, f64),
    /// Limits in linear chart space after axis transforms and padding.
    pub(super) chart: (f64, f64),
}

pub(super) struct ManualAxes {
    pub(super) x: AxisRange,
    pub(super) y: AxisRange,
}

/// True for scales ruviz has no native axis for, so the backend maps their
/// data into linear chart space itself.
pub(super) fn manual_axis_scale(spec: &AxisSpec) -> bool {
    spec.logit || spec.asinh
}

/// Data-to-chart transform shared by the quiver overlay, manual ticks and the
/// scales ruviz cannot draw natively.
pub(super) fn ruviz_transform(spec: &AxisSpec, value: f64) -> f64 {
    if spec.log {
        value.max(f64::MIN_POSITIVE).log(10.0)
    } else if spec.symlog {
        symlog(
            value,
            spec.symlog_linthresh.abs().max(f64::MIN_POSITIVE),
            10.0,
            1.0,
        )
    } else if spec.logit {
        logit(value)
    } else if spec.asinh {
        asinh_scale(value, spec.asinh_linear_width)
    } else {
        value
    }
}

pub(super) fn ruviz_inverse(spec: &AxisSpec, value: f64) -> f64 {
    if spec.log {
        10f64.powf(value)
    } else if spec.symlog {
        symlog_inverse(
            value,
            spec.symlog_linthresh.abs().max(f64::MIN_POSITIVE),
            10.0,
            1.0,
        )
    } else if spec.logit {
        logit_inverse(value)
    } else if spec.asinh {
        asinh_inverse(value, spec.asinh_linear_width)
    } else {
        value
    }
}

pub(super) fn data_x(p: &Panel, value: f64) -> f64 {
    if manual_axis_scale(&p.x) {
        ruviz_transform(&p.x, value)
    } else {
        value
    }
}

pub(super) fn data_y(p: &Panel, value: f64) -> f64 {
    if manual_axis_scale(&p.y) {
        ruviz_transform(&p.y, value)
    } else {
        value
    }
}

pub(super) fn manual_axis_range(spec: &AxisSpec, extent: (f64, f64)) -> AxisRange {
    let manual = manual_axis_scale(spec);
    if let Some((low, high)) = spec.lim {
        if low.is_finite() && high.is_finite() && low != high {
            let chart = (ruviz_transform(spec, low), ruviz_transform(spec, high));
            return AxisRange {
                limits: if manual { chart } else { (low, high) },
                chart,
            };
        }
    }
    let (low, high) = if extent.0 <= extent.1 {
        extent
    } else {
        (extent.1, extent.0)
    };
    let transformed = spec.log || spec.symlog || manual;
    let (from, to) = if transformed {
        let from = ruviz_transform(spec, low);
        let to = ruviz_transform(spec, high);
        if to > from {
            (from, to)
        } else {
            (from, from + 1.0)
        }
    } else {
        (low, high)
    };
    let chart = axis_bounds((from, to), None);
    let limits = if manual {
        chart
    } else if transformed {
        (ruviz_inverse(spec, chart.0), ruviz_inverse(spec, chart.1))
    } else {
        chart
    };
    AxisRange { limits, chart }
}

pub(super) fn manual_axes(p: &Panel) -> ManualAxes {
    let (x0, x1, y0, y1) = panel_ranges(p);
    ManualAxes {
        x: manual_axis_range(&p.x, (x0, x1)),
        y: manual_axis_range(&p.y, (y0, y1)),
    }
}

pub(super) fn panel_font_family(p: &Panel) -> &str {
    if p.font_family.is_empty() {
        SANS_FAMILY
    } else {
        p.font_family.as_str()
    }
}

pub(super) fn twin_gap_px(p: &Panel, figure_size: (u32, u32), horizontal: bool) -> f64 {
    let extent = if horizontal {
        figure_size.0
    } else {
        figure_size.1
    };
    (p.twin_gap * f64::from(extent)).round()
}

/// Margins for ruviz's plot layout: reserve room for a panel colorbar, a
/// twin axis, or large tick labels. `None` keeps ruviz's defaults.
/// True when the panel uses its exact axes box instead of the legacy
/// content-driven margin path.
pub(super) fn uses_exact_plot(p: &Panel) -> bool {
    p.plot_bounds.is_some()
        && (p.colorbar.is_none() || p.colorbar_bounds.is_some())
        && p.twin_reserve.is_empty()
}

/// Exact plot-area margins from the panel rectangle and the target axes box.
/// Both are figure fractions, so the plot area keeps the same fractional
/// position when the figure is resized, exported at another dpi, or rendered
/// with a different aspect ratio.
pub(super) fn plot_bounds_margins(p: &Panel) -> Option<MarginConfig> {
    let (bx, by, bw, bh) = p.bounds?;
    let (px, py, pw, ph) = p.plot_bounds?;
    if !(bw > 0.0 && bh > 0.0)
        || !(px.is_finite() && py.is_finite() && pw.is_finite() && ph.is_finite())
    {
        return None;
    }
    let left = ((px - bx) / bw).clamp(0.0, 0.9);
    let right = (((bx + bw) - (px + pw)) / bw).clamp(0.0, 0.9);
    let bottom = ((py - by) / bh).clamp(0.0, 0.9);
    let top = (((by + bh) - (py + ph)) / bh).clamp(0.0, 0.9);
    if left + right >= 0.999 || bottom + top >= 0.999 {
        return None;
    }
    Some(MarginConfig::Proportional {
        left: left as f32,
        right: right as f32,
        top: top as f32,
        bottom: bottom as f32,
    })
}

pub(super) fn panel_margins(
    p: &Panel,
    width: u32,
    height: u32,
    figure_size: (u32, u32),
) -> Option<MarginConfig> {
    if p.colorbar_bounds.is_none() {
        if let Some((_, _, _, _, _, _, _, orientation, _, _, _, _)) = &p.colorbar {
            // ruviz only reserves a right margin for its own vertical colorbar.
            // Reserve the same space ourselves, and a bottom band for a horizontal
            // colorbar, so the custom panel-level colorbar never covers the data.
            let horizontal = orientation.as_str() == "horizontal";
            let right = if horizontal {
                0.1
            } else {
                (125.0 / f64::from(width)).clamp(0.1, 0.45) as f32
            };
            let bottom = if horizontal {
                (110.0 / f64::from(height)).clamp(0.11, 0.45) as f32
            } else {
                0.11
            };
            return Some(MarginConfig::Proportional {
                left: 0.125,
                right,
                top: 0.12,
                bottom,
            });
        }
    }
    if !p.twin_reserve.is_empty() {
        // Both panels share the same margins, so the overlay's right or top
        // axis sits in the gap instead of on top of the primary axes.
        let gap_x = twin_gap_px(p, figure_size, true) as f32;
        let gap_y = twin_gap_px(p, figure_size, false) as f32;
        let right = if p.twin_reserve == "y" {
            ((10.0 + gap_x) / width as f32).clamp(0.1, 0.45)
        } else {
            0.1
        };
        let top = if p.twin_reserve == "x" {
            ((10.0 + gap_y) / height as f32).clamp(0.12, 0.45)
        } else {
            0.06
        };
        return Some(MarginConfig::Proportional {
            left: 0.125,
            right,
            top,
            bottom: 0.11,
        });
    }
    if p.ticks.xstyle.labelsize > 10.0 || p.ticks.ystyle.labelsize > 10.0 {
        // ruviz keeps fixed margins when tick labels grow. Reserve extra space
        // from the label size so large labels do not cover the plot area.
        let extra_x = ((p.ticks.xstyle.labelsize - 10.0).max(0.0) * 1.2 / 72.0) as f32;
        let extra_y = ((p.ticks.ystyle.labelsize - 10.0).max(0.0) * 1.2 / 72.0) as f32;
        let left =
            (0.3168 + if p.y.label.is_empty() { 0.0 } else { 0.2223 } + extra_y).clamp(0.05, 0.7);
        let bottom =
            (0.2681 + if p.x.label.is_empty() { 0.0 } else { 0.2222 } + extra_x).clamp(0.05, 0.7);
        let top = (0.0694
            + if p.title.is_empty() {
                0.0
            } else {
                (p.title_size.unwrap_or(12.0).max(6.0) * 1.2 / 72.0 + 0.1) as f32
            })
        .clamp(0.05, 0.45);
        return Some(MarginConfig::Fixed {
            left,
            right: 0.5391,
            top,
            bottom,
        });
    }
    None
}

/// Plot-area rectangle extracted from ruviz's clip path.
#[derive(Clone, Copy)]
pub(super) struct SvgPlotArea {
    pub(super) left: f64,
    pub(super) top: f64,
    pub(super) width: f64,
    pub(super) height: f64,
}

impl SvgPlotArea {
    pub(super) fn right(self) -> f64 {
        self.left + self.width
    }

    pub(super) fn bottom(self) -> f64 {
        self.top + self.height
    }
}

pub(super) struct AxisTicks {
    pub(super) positions: Vec<f64>,
    pub(super) labels: Vec<String>,
}

pub(super) fn format_tick_labels(positions: &[f64], spec: &AxisSpec) -> Vec<String> {
    if spec.log {
        positions.iter().map(|&v| log_label(v, 10.0)).collect()
    } else if spec.asinh || spec.logit {
        let values: Vec<f64> = positions.iter().map(|&v| ruviz_inverse(spec, v)).collect();
        let format = tick_format(&values);
        values.iter().map(|&v| tick_label(v, format)).collect()
    } else {
        let format = tick_format(positions);
        positions.iter().map(|&v| tick_label(v, format)).collect()
    }
}

pub(super) fn axis_ticks(
    explicit: Option<&Vec<f64>>,
    provided_labels: Option<&Vec<String>>,
    spec: &AxisSpec,
    bounds: &AxisRange,
    pixels: f64,
    pixels_per_label: f64,
) -> AxisTicks {
    if let Some(values) = explicit {
        let mut positions = Vec::new();
        let mut labels = Vec::new();
        for (index, &raw) in values.iter().enumerate() {
            if !raw.is_finite() || (spec.log && raw <= 0.0) {
                continue;
            }
            let mapped = ruviz_transform(spec, raw);
            if !mapped.is_finite() {
                continue;
            }
            positions.push(mapped);
            if let Some(provided) = provided_labels {
                labels.push(provided.get(index).cloned().unwrap_or_default());
            }
        }
        let labels = if provided_labels.is_some() {
            labels
        } else {
            format_tick_labels(&positions, spec)
        };
        return AxisTicks { positions, labels };
    }
    let (low, high) = if bounds.chart.0 <= bounds.chart.1 {
        bounds.chart
    } else {
        (bounds.chart.1, bounds.chart.0)
    };
    let target = tick_target(pixels, pixels_per_label);
    let positions = auto_ticks_for(low, high, spec.log, target);
    let labels = format_tick_labels(&positions, spec);
    AxisTicks { positions, labels }
}

pub(super) fn map_x(value: f64, chart: (f64, f64), area: &SvgPlotArea) -> f64 {
    let span = chart.1 - chart.0;
    let t = if span.abs() > f64::EPSILON {
        (value - chart.0) / span
    } else {
        0.5
    };
    area.left + t * area.width
}

pub(super) fn map_y(value: f64, chart: (f64, f64), area: &SvgPlotArea) -> f64 {
    let span = chart.1 - chart.0;
    let t = if span.abs() > f64::EPSILON {
        (value - chart.0) / span
    } else {
        0.5
    };
    area.bottom() - t * area.height
}
