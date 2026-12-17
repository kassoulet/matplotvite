//! ruviz plotting backend.
//!
//! Each panel is rendered by ruviz's high-level `Plot` API and composed into
//! one SVG document. Raster, PDF and EPS output then goes through the same
//! shared pipelines as the plotters backend.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, OnceLock};

use ruviz::core::{
    ArrowStyle, Image as RuvizImage, IntoPlot, MarginConfig, Plot, PlotConfig, ShapeStyle,
    TextAlign, TextStyle, TextVAlign,
};
use ruviz::plots::{HeatmapConfig, HeatmapOrigin, ImageConfig, ImageInterpolation, ImageOrigin};
use ruviz::prelude::*;
use ruviz::render::LineStyle as RuvizLineStyle;
use ruviz::render::MarkerStyle;

use crate::color::RGBAColor;
use crate::contour::{clip_band, contour_polylines, contour_segments};
use crate::export::{
    escape_xml, figure_images_fragment, svg_body_unprefixed, svg_bounds, Bbox, FigureDecorations,
    RenderOutput,
};
use crate::fonts::SANS_FAMILY;
use crate::image::base64;
use crate::layout::{auto_ticks, auto_ticks_for, axis_bounds, panel_ranges, tick_target};
use crate::marker::{draw_circle_raster_fast, draw_marker_raster, marker_shape, MarkerShape};
use crate::model::{
    legend_rows, Arrow, AxisSpec, FigureImage, Legend, LegendEntry, LegendSwatch, Marker,
    OwnedArray1, OwnedArray2, Panel, PngCompression, QuiverUnits, Scatter,
};
use crate::scale::{asinh_inverse, asinh_scale, logit, logit_inverse, symlog, symlog_inverse};

/// A point that ruviz can place on both panel axes.
fn valid_point(x: f64, y: f64, p: &Panel) -> bool {
    x.is_finite() && y.is_finite() && !(p.x.log && x <= 0.0) && !(p.y.log && y <= 0.0)
}

/// Map a model colour to ruviz's colour type.
fn rgba(c: RGBAColor) -> Color {
    let a = (c.3.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::from_rgba(c.0, c.1, c.2, a)
}

/// Blend a translucent colour over a solid background.
fn blend_over(fg: RGBAColor, bg: RGBAColor) -> RGBAColor {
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
fn polygon_strips(points: &[(f64, f64)], strip_count: usize) -> Vec<(f64, f64, f64, f64)> {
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
fn add_filled_polygon(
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
fn panel_background(p: &Panel) -> RGBAColor {
    p.facecolor
        .map(|c| RGBAColor(c.rgba().0, c.rgba().1, c.rgba().2, 1.0))
        .unwrap_or(RGBAColor(255, 255, 255, 1.0))
}

fn band_cell_color(hex: &str, alpha: f64) -> RGBAColor {
    let parse = |h: &str| u8::from_str_radix(h, 16).unwrap_or(0);
    RGBAColor(
        parse(&hex[0..2]),
        parse(&hex[2..4]),
        parse(&hex[4..6]),
        alpha.clamp(0.0, 1.0),
    )
}

/// ruviz alpha expects an f32 in `0..=1`.
fn alpha_f32(value: f64) -> f32 {
    value.clamp(0.0, 1.0) as f32
}

/// The DPI both ruviz and the SVG tick overlay use for one panel.
fn panel_dpi(p: &Panel) -> f64 {
    p.dpi.round().clamp(16.0, 600.0)
}

/// ruviz clamps each side to at least one inch and rejects canvases smaller
/// than 100x100 pixels. Render small panels at that minimum and scale the
/// result back to the requested size.
fn panel_render_size(p: &Panel, width: u32, height: u32) -> (u32, u32) {
    let min = (panel_dpi(p).ceil() as u32).max(100);
    (width.max(min), height.max(min))
}

/// Convert a matplotlib marker area (`s`, in points squared) to ruviz's
/// marker diameter in points.
fn marker_size_from_area(size: f64) -> f32 {
    size.max(0.0).sqrt().clamp(1.0, 60.0) as f32
}

/// The markers ruviz can draw with its own marker set.
fn native_marker_style(marker: Marker) -> Option<MarkerStyle> {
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
fn needs_custom_marker(marker: Marker) -> bool {
    !marker.is_none() && native_marker_style(marker).is_none()
}

fn has_custom_markers(p: &Panel) -> bool {
    p.series
        .iter()
        .any(|s| s.markersize > 0.0 && needs_custom_marker(s.marker))
        || p.scatter.iter().any(|s| needs_custom_marker(s.marker))
        || p.collections.iter().any(|c| needs_custom_marker(c.marker))
}

/// Matches the dense marker-layer threshold in the plotters backend.
const DENSE_SCATTER_THRESHOLD: usize = 4_096;

fn dense_scatter(p: &Panel) -> bool {
    p.scatter
        .iter()
        .map(|s| s.x.as_array().len().min(s.y.as_array().len()))
        .sum::<usize>()
        >= DENSE_SCATTER_THRESHOLD
}

fn svg_paint(c: RGBAColor, attr: &str) -> String {
    format!(
        "{attr}=\"{}\" {attr}-opacity=\"{:.3}\"",
        svg_rgb(c),
        c.3.clamp(0.0, 1.0)
    )
}

#[allow(clippy::too_many_arguments)]
fn marker_svg(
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

fn line_style(style: crate::model::LineStyle) -> RuvizLineStyle {
    match style {
        crate::model::LineStyle::Solid => RuvizLineStyle::Solid,
        crate::model::LineStyle::Dashed => RuvizLineStyle::Dashed,
        crate::model::LineStyle::Dotted => RuvizLineStyle::Dotted,
        crate::model::LineStyle::DashDot => RuvizLineStyle::DashDot,
        crate::model::LineStyle::Hidden => RuvizLineStyle::Solid,
    }
}

fn axis_scale(spec: &crate::model::AxisSpec) -> AxisScale {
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
fn panel_rect(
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
struct AxisRange {
    /// Limits passed to ruviz: chart space for manual scales, data space for
    /// scales ruviz maps natively.
    limits: (f64, f64),
    /// Limits in linear chart space after axis transforms and padding.
    chart: (f64, f64),
}

struct ManualAxes {
    x: AxisRange,
    y: AxisRange,
}

/// True for scales ruviz has no native axis for, so the backend maps their
/// data into linear chart space itself.
fn manual_axis_scale(spec: &AxisSpec) -> bool {
    spec.logit || spec.asinh
}

/// Data-to-chart transform shared by the quiver overlay, manual ticks and the
/// scales ruviz cannot draw natively.
fn ruviz_transform(spec: &AxisSpec, value: f64) -> f64 {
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

fn ruviz_inverse(spec: &AxisSpec, value: f64) -> f64 {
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

fn data_x(p: &Panel, value: f64) -> f64 {
    if manual_axis_scale(&p.x) {
        ruviz_transform(&p.x, value)
    } else {
        value
    }
}

fn data_y(p: &Panel, value: f64) -> f64 {
    if manual_axis_scale(&p.y) {
        ruviz_transform(&p.y, value)
    } else {
        value
    }
}

fn manual_axis_range(spec: &AxisSpec, extent: (f64, f64)) -> AxisRange {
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

fn manual_axes(p: &Panel) -> ManualAxes {
    let (x0, x1, y0, y1) = panel_ranges(p);
    ManualAxes {
        x: manual_axis_range(&p.x, (x0, x1)),
        y: manual_axis_range(&p.y, (y0, y1)),
    }
}

fn panel_font_family(p: &Panel) -> &str {
    if p.font_family.is_empty() {
        SANS_FAMILY
    } else {
        p.font_family.as_str()
    }
}

fn twin_gap_px(p: &Panel, figure_size: (u32, u32), horizontal: bool) -> f64 {
    let extent = if horizontal {
        figure_size.0
    } else {
        figure_size.1
    };
    (p.twin_gap * f64::from(extent)).round()
}

/// Margins for ruviz's plot layout: reserve room for a panel colorbar, a
/// twin axis, or large tick labels. `None` keeps ruviz's defaults.
fn panel_margins(
    p: &Panel,
    width: u32,
    height: u32,
    figure_size: (u32, u32),
) -> Option<MarginConfig> {
    if let Some((_, _, _, _, _, _, _, orientation, _, _, _)) = &p.colorbar {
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

fn base_plot(
    p: &Panel,
    width: u32,
    height: u32,
    figure_size: (u32, u32),
    manual: Option<&ManualAxes>,
    render_size: (u32, u32),
) -> Plot {
    let fg = p.foreground.map(|c| rgba(c.rgba())).unwrap_or(Color::BLACK);
    let grid_color = p
        .grid
        .color
        .map(|c| rgba(c.rgba()))
        .unwrap_or_else(|| Color::from_rgb(176, 176, 176));
    let base_size =
        p.x.label_size
            .unwrap_or(10.0)
            .max(p.y.label_size.unwrap_or(10.0))
            .max(p.ticks.xstyle.labelsize.max(p.ticks.ystyle.labelsize))
            .max(6.0) as f32;
    let panel_family = panel_font_family(p);
    let mut theme = Theme::builder()
        .background(Color::WHITE)
        .foreground(fg)
        .grid_color(grid_color)
        .font(panel_family.to_string())
        .font_size(base_size)
        .title_font_size(p.title_size.unwrap_or(12.0).max(6.0) as f32)
        .legend_font_size(p.legend.fontsize.max(6.0) as f32);
    if let Some(fc) = p.facecolor {
        theme = theme.panel_background(rgba(fc.rgba()));
    }
    if p.axis_off {
        theme = theme.frame(false).tick_marks(false);
    } else if manual.is_some() {
        // The manual overlay draws its own ticks; keep ruviz's layout space
        // for the native labels, but do not draw its tick marks underneath.
        theme = theme.tick_marks(false);
    }
    let dpi = panel_dpi(p);
    let (render_w, render_h) = render_size;
    let mut plot = Plot::new();
    if let Some(margins) = panel_margins(p, width, height, figure_size) {
        plot = plot.plot_config(PlotConfig::builder().margins(margins).build());
    }
    plot = plot
        .size(render_w as f32 / dpi as f32, render_h as f32 / dpi as f32)
        .dpi(dpi as u32);
    plot = plot
        .theme(theme.build())
        .grid(p.grid.show && !p.axis_off)
        .ticks(!p.axis_off)
        .font_family(panel_family)
        .font_size(base_size);
    if !p.title.is_empty() {
        plot = plot.title(p.title.clone());
    }
    if !p.axis_off && p.twin.is_empty() {
        if !p.x.label.is_empty() {
            plot = plot.xlabel(p.x.label.clone());
        }
        if !p.y.label.is_empty() {
            plot = plot.ylabel(p.y.label.clone());
        }
    }
    plot = plot.xscale(axis_scale(&p.x)).yscale(axis_scale(&p.y));
    if let Some(axes) = manual {
        let (xlo, xhi) = axes.x.limits;
        let (ylo, yhi) = axes.y.limits;
        if xlo.is_finite() && xhi.is_finite() && xlo != xhi {
            plot = plot.xlim(xlo, xhi);
        }
        if ylo.is_finite() && yhi.is_finite() && ylo != yhi {
            plot = plot.ylim(ylo, yhi);
        }
    } else {
        if let Some((lo, hi)) = p.x.lim {
            let (lo, hi) = if manual_axis_scale(&p.x) {
                (ruviz_transform(&p.x, lo), ruviz_transform(&p.x, hi))
            } else {
                (lo, hi)
            };
            if lo.is_finite() && hi.is_finite() && lo != hi {
                plot = plot.xlim(lo, hi);
            }
        }
        if let Some((lo, hi)) = p.y.lim {
            let (lo, hi) = if manual_axis_scale(&p.y) {
                (ruviz_transform(&p.y, lo), ruviz_transform(&p.y, hi))
            } else {
                (lo, hi)
            };
            if lo.is_finite() && hi.is_finite() && lo != hi {
                plot = plot.ylim(lo, hi);
            }
        }
    }
    if let Some(aspect) = p.aspect {
        if aspect.is_finite() && aspect > 0.0 {
            plot = plot.data_aspect(aspect);
        }
    }
    plot
}

/// Above this many cells, a 2-D image is embedded as a raster instead of one
/// SVG rect per cell.
const MAX_SVG_HEATMAP_CELLS: usize = 16_384;

fn image_interpolation(name: &str) -> ImageInterpolation {
    if matches!(name, "nearest" | "none") {
        ImageInterpolation::Nearest
    } else {
        ImageInterpolation::Bilinear
    }
}

fn image_config(
    extent: (f64, f64, f64, f64),
    inverted_y: bool,
    interpolation: ImageInterpolation,
) -> ImageConfig {
    ImageConfig::new()
        .extent(extent.0, extent.1, extent.2, extent.3)
        .origin(if inverted_y {
            ImageOrigin::Lower
        } else {
            ImageOrigin::Upper
        })
        .interpolation(interpolation)
}

fn heatmap_config(extent: (f64, f64, f64, f64), inverted_y: bool) -> HeatmapConfig {
    HeatmapConfig::new()
        .extent(extent.0, extent.1, extent.2, extent.3)
        .origin(if inverted_y {
            HeatmapOrigin::Lower
        } else {
            HeatmapOrigin::Upper
        })
}

fn add_images(mut plot: Plot, p: &Panel) -> Result<Plot, String> {
    for item in &p.images {
        let (data, cmap, vmin, vmax, extent, _origin_upper, opacity, interpolation) = item;
        let arr = data.as_array();
        let shape = arr.shape();
        let xmin = extent.0.min(extent.1);
        let xmax = extent.0.max(extent.1);
        let ymin = extent.2.min(extent.3);
        let ymax = extent.2.max(extent.3);
        // The model stores image rows in visual top-to-bottom order. An
        // inverted y axis puts y-min at the top; a normal axis puts y-max there.
        let inverted_y = p.y.lim.is_some_and(|(lo, hi)| lo > hi);
        let (xmin, xmax, ymin, ymax) = if xmin < xmax && ymin < ymax {
            (xmin, xmax, ymin, ymax)
        } else {
            (0.0, 1.0, 0.0, 1.0)
        };
        let (xmin, xmax, ymin, ymax) = if manual_axis_scale(&p.x) || manual_axis_scale(&p.y) {
            let (x1, x2) = (data_x(p, xmin), data_x(p, xmax));
            let (y1, y2) = (data_y(p, ymin), data_y(p, ymax));
            (x1.min(x2), x1.max(x2), y1.min(y2), y1.max(y2))
        } else {
            (xmin, xmax, ymin, ymax)
        };
        let interp = image_interpolation(interpolation);
        let opacity = opacity.clamp(0.0, 1.0);
        match shape {
            [h, w] => {
                if (*h).saturating_mul(*w) > MAX_SVG_HEATMAP_CELLS {
                    let (lo, hi) = crate::image::image_value_range(&arr, *vmin, *vmax);
                    let span = if hi > lo { hi - lo } else { 1.0 };
                    let (width, height) = (*w as u32, *h as u32);
                    let mut pixels = Vec::with_capacity((*h) * (*w) * 4);
                    for y in 0..*h {
                        for x in 0..*w {
                            let c = cmap.sample((arr[[y, x]] - lo) / span);
                            let a = crate::image::scaled_alpha(f64::from(c[3]), opacity);
                            pixels.extend_from_slice(&[c[0], c[1], c[2], a]);
                        }
                    }
                    let image = RuvizImage::new(width, height, pixels);
                    let cfg = image_config((xmin, xmax, ymin, ymax), inverted_y, interp);
                    plot = plot.image_with(&image, cfg).into_plot();
                } else {
                    let rows: Vec<Vec<f64>> = (0..*h)
                        .map(|y| (0..*w).map(|x| arr[[y, x]]).collect())
                        .collect();
                    let mut cfg =
                        heatmap_config((xmin, xmax, ymin, ymax), inverted_y).cmap(cmap.name());
                    if let Some(lo) = vmin {
                        cfg = cfg.vmin(*lo);
                    }
                    if let Some(hi) = vmax {
                        cfg = cfg.vmax(*hi);
                    }
                    cfg = cfg.alpha(opacity as f32).colorbar(false);
                    plot = plot.heatmap_with(&rows, cfg).into_plot();
                }
            }
            [h, w, channels] if (*channels == 3 || *channels == 4) => {
                let (width, height) = (*w as u32, *h as u32);
                let mut pixels = Vec::with_capacity((*h) * (*w) * 4);
                for y in 0..*h {
                    for x in 0..*w {
                        let ch = |i: usize| -> u8 {
                            (arr[[y, x, i]].clamp(0.0, 1.0) * 255.0).round() as u8
                        };
                        let a = if *channels == 4 {
                            crate::image::scaled_alpha(f64::from(ch(3)), opacity)
                        } else {
                            crate::image::scaled_alpha(255.0, opacity)
                        };
                        pixels.extend_from_slice(&[ch(0), ch(1), ch(2), a]);
                    }
                }
                let image = RuvizImage::new(width, height, pixels);
                let cfg = image_config((xmin, xmax, ymin, ymax), inverted_y, interp);
                plot = plot.image_with(&image, cfg).into_plot();
            }
            _ => return Err("imshow expects a 2-D array or an (H, W, 3|4) RGB(A) array".into()),
        }
    }
    Ok(plot)
}

fn is_pie(p: &Panel) -> bool {
    p.axis_off && p.aspect == Some(1.0)
}

fn add_bars(mut plot: Plot, p: &Panel) -> Plot {
    for bar in &p.bars {
        let (l, b) = (bar.left.as_array(), bar.bottom.as_array());
        let (w, h) = (bar.width.as_array(), bar.height.as_array());
        let n = l.len().min(b.len()).min(w.len()).min(h.len());
        let a = bar.alpha.unwrap_or(1.0).clamp(0.0, 1.0);
        for i in 0..n {
            if (p.x.log && l[i] <= 0.0) || (p.y.log && b[i] <= 0.0) {
                continue;
            }
            let col = bar
                .colors
                .get(i % bar.colors.len().max(1))
                .map(|c| c.rgba())
                .unwrap_or(RGBAColor(31, 119, 180, 1.0));
            let mut style = ShapeStyle::new()
                .fill(rgba(col))
                .fill_alpha(alpha_f32(col.3 * a))
                .no_edge();
            if let Some(edges) = &bar.edgecolor {
                if let Some(ec) = edges.get(i % edges.len().max(1)) {
                    style = style.edge(rgba(ec.rgba())).edge_width(1.0);
                }
            }
            let (x1, x2) = (data_x(p, l[i]), data_x(p, l[i] + w[i]));
            let (y1, y2) = (data_y(p, b[i]), data_y(p, b[i] + h[i]));
            plot = plot.rect_styled(
                x1.min(x2),
                y1.min(y2),
                (x2 - x1).abs(),
                (y2 - y1).abs(),
                style,
            );
        }
    }
    plot
}

fn add_patches_and_collections(mut plot: Plot, p: &Panel, strip_count: usize) -> Plot {
    let background = panel_background(p);
    for patch in &p.patches {
        let alpha = patch.alpha.clamp(0.0, 1.0);
        let fill = patch.facecolor.map(|c| c.rgba());
        let edge = patch.edgecolor.map(|c| c.rgba());
        let mut style = ShapeStyle::new().fill_alpha(alpha_f32(alpha));
        if let Some(fc) = fill {
            style = style.fill(rgba(fc)).fill_alpha(alpha_f32(fc.3 * alpha));
        } else {
            style = style.no_fill();
        }
        if let Some(ec) = edge {
            style = style
                .edge(rgba(RGBAColor(ec.0, ec.1, ec.2, ec.3 * alpha)))
                .edge_width(patch.linewidth.max(0.1) as f32);
        } else {
            style = style.no_edge();
        }
        match patch.kind.as_str() {
            "rect" => {
                if !(p.x.log && (patch.x <= 0.0 || patch.x + patch.width <= 0.0))
                    && !(p.y.log && (patch.y <= 0.0 || patch.y + patch.height <= 0.0))
                {
                    let (x1, x2) = (data_x(p, patch.x), data_x(p, patch.x + patch.width));
                    let (y1, y2) = (data_y(p, patch.y), data_y(p, patch.y + patch.height));
                    plot = plot.rect_styled(
                        x1.min(x2),
                        y1.min(y2),
                        (x2 - x1).abs(),
                        (y2 - y1).abs(),
                        style,
                    );
                }
            }
            "circle" => {
                if !valid_point(patch.x, patch.y, p) {
                    continue;
                }
                let radius = patch.width.abs();
                let steps = 48;
                let pts: Vec<(f64, f64)> = (0..steps)
                    .map(|i| {
                        let angle = std::f64::consts::TAU * i as f64 / steps as f64;
                        (
                            patch.x + radius * angle.cos(),
                            patch.y + radius * angle.sin(),
                        )
                    })
                    .filter(|&(x, y)| valid_point(x, y, p))
                    .map(|(x, y)| (data_x(p, x), data_y(p, y)))
                    .collect();
                if let Some(fc) = fill {
                    let col = RGBAColor(fc.0, fc.1, fc.2, fc.3 * alpha);
                    if col.3 >= 1.0 {
                        plot = add_filled_polygon(plot, &pts, col, background, strip_count);
                    }
                }
                if let Some(ec) = edge {
                    if pts.len() >= 2 {
                        let mut xs: Vec<f64> = pts.iter().map(|p| p.0).collect();
                        let mut ys: Vec<f64> = pts.iter().map(|p| p.1).collect();
                        xs.push(pts[0].0);
                        ys.push(pts[0].1);
                        plot = plot
                            .line(&xs, &ys)
                            .line_width(patch.linewidth.max(0.1) as f32)
                            .color(rgba(ec))
                            .alpha(alpha_f32(alpha))
                            .into_plot();
                    }
                }
            }
            _ => {
                let pts: Vec<(f64, f64)> = patch
                    .points
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| (c[0], c[1]))
                    .filter(|&(x, y)| valid_point(x, y, p))
                    .map(|(x, y)| (data_x(p, x), data_y(p, y)))
                    .collect();
                if pts.len() < 3 {
                    continue;
                }
                if let Some(fc) = fill {
                    let col = RGBAColor(fc.0, fc.1, fc.2, fc.3 * alpha);
                    if col.3 >= 1.0 {
                        plot = add_filled_polygon(plot, &pts, col, background, strip_count);
                    }
                }
                if let Some(ec) = edge {
                    let mut xs: Vec<f64> = pts.iter().map(|p| p.0).collect();
                    let mut ys: Vec<f64> = pts.iter().map(|p| p.1).collect();
                    xs.push(pts[0].0);
                    ys.push(pts[0].1);
                    plot = plot
                        .line(&xs, &ys)
                        .line_width(patch.linewidth.max(0.1) as f32)
                        .color(rgba(ec))
                        .alpha(alpha_f32(ec.3 * alpha))
                        .into_plot();
                }
            }
        }
    }
    for coll in &p.collections {
        let alpha = coll.alpha.clamp(0.0, 1.0);
        let marker = native_marker_style(coll.marker).unwrap_or(MarkerStyle::Circle);
        let n = if needs_custom_marker(coll.marker) {
            0
        } else {
            coll.points.len() / 2
        };
        for i in 0..n {
            let x = coll.points[i * 2];
            let y = coll.points[i * 2 + 1];
            if !valid_point(x, y, p) {
                continue;
            }
            let col = coll
                .colors
                .get(i % coll.colors.len().max(1))
                .map(|c| c.rgba())
                .unwrap_or(RGBAColor(31, 119, 180, 1.0));
            let size = coll
                .sizes
                .get(i)
                .or_else(|| coll.sizes.first())
                .copied()
                .unwrap_or(36.0)
                .max(0.0);
            plot = plot
                .scatter(&[data_x(p, x)], &[data_y(p, y)])
                .marker(marker)
                .marker_size(marker_size_from_area(size))
                .color(rgba(col))
                .alpha(alpha_f32(alpha))
                .into_plot();
        }
        for (i, seg) in coll.segments.iter().enumerate() {
            if seg.len() < 4 {
                continue;
            }
            let xs: Vec<f64> = seg
                .as_chunks::<2>()
                .0
                .iter()
                .filter(|c| valid_point(c[0], c[1], p))
                .map(|c| data_x(p, c[0]))
                .collect();
            let ys: Vec<f64> = seg
                .as_chunks::<2>()
                .0
                .iter()
                .filter(|c| valid_point(c[0], c[1], p))
                .map(|c| data_y(p, c[1]))
                .collect();
            if xs.len() < 2 {
                continue;
            }
            let col = coll
                .colors
                .get(i % coll.colors.len().max(1))
                .map(|c| c.rgba())
                .unwrap_or(RGBAColor(31, 119, 180, 1.0));
            plot = plot
                .line(&xs, &ys)
                .line_width(coll.linewidth.max(0.5) as f32)
                .color(rgba(col))
                .alpha(alpha_f32(alpha))
                .into_plot();
        }
    }
    plot
}

fn step_points(
    raw_xs: &[f64],
    raw_ys: &[f64],
    style: crate::model::DrawStyle,
    p: &Panel,
) -> (Vec<f64>, Vec<f64>) {
    if !style.is_step() {
        return raw_xs
            .iter()
            .zip(raw_ys)
            .map(|(&x, &y)| (data_x(p, x), data_y(p, y)))
            .unzip();
    }
    let mut out_x = Vec::with_capacity(raw_xs.len() * 2);
    let mut out_y = Vec::with_capacity(raw_ys.len() * 2);
    for i in 0..raw_xs.len() {
        out_x.push(data_x(p, raw_xs[i]));
        out_y.push(data_y(p, raw_ys[i]));
        if i + 1 >= raw_xs.len() {
            continue;
        }
        match style {
            crate::model::DrawStyle::StepsPost => {
                out_x.push(data_x(p, raw_xs[i + 1]));
                out_y.push(data_y(p, raw_ys[i]));
            }
            crate::model::DrawStyle::StepsPre => {
                out_x.push(data_x(p, raw_xs[i]));
                out_y.push(data_y(p, raw_ys[i + 1]));
            }
            crate::model::DrawStyle::StepsMid => {
                let mid = data_x(p, (raw_xs[i] + raw_xs[i + 1]) / 2.0);
                out_x.push(mid);
                out_y.push(data_y(p, raw_ys[i]));
                out_x.push(mid);
                out_y.push(data_y(p, raw_ys[i + 1]));
            }
            crate::model::DrawStyle::Normal => {}
        }
    }
    (out_x, out_y)
}

fn simplify_dense_line(
    p: &Panel,
    raw_xs: &[f64],
    raw_ys: &[f64],
    columns: usize,
) -> Option<(Vec<f64>, Vec<f64>)> {
    let columns = columns.max(1);
    if raw_xs.len() <= columns.saturating_mul(4) || raw_xs.len() < 3 {
        return None;
    }
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    for &x in raw_xs {
        let chart_x = ruviz_transform(&p.x, x);
        if chart_x.is_finite() {
            min_x = min_x.min(chart_x);
            max_x = max_x.max(chart_x);
        }
    }
    let span = max_x - min_x;
    if !min_x.is_finite() || !span.is_finite() || span <= 0.0 {
        return None;
    }
    let flush = |idx: [usize; 4], out_x: &mut Vec<f64>, out_y: &mut Vec<f64>| {
        let mut idx = idx;
        idx.sort_unstable();
        let mut prev = usize::MAX;
        for i in idx {
            if i != prev {
                out_x.push(data_x(p, raw_xs[i]));
                out_y.push(data_y(p, raw_ys[i]));
                prev = i;
            }
        }
    };
    let mut out_x = Vec::with_capacity(columns.saturating_mul(4));
    let mut out_y = Vec::with_capacity(columns.saturating_mul(4));
    let mut bucket: Option<(i64, [usize; 4], f64, f64)> = None;
    for i in 0..raw_xs.len() {
        let chart_x = ruviz_transform(&p.x, raw_xs[i]);
        let chart_y = ruviz_transform(&p.y, raw_ys[i]);
        let column = (((chart_x - min_x) / span) * columns as f64).floor() as i64;
        if let Some((current, idx, lo, hi)) = bucket.as_mut() {
            if *current == column {
                if chart_y < *lo {
                    *lo = chart_y;
                    idx[1] = i;
                }
                if chart_y > *hi {
                    *hi = chart_y;
                    idx[2] = i;
                }
                idx[3] = i;
                continue;
            }
        }
        if let Some((_, idx, _, _)) = bucket.take() {
            flush(idx, &mut out_x, &mut out_y);
        }
        bucket = Some((column, [i; 4], chart_y, chart_y));
    }
    if let Some((_, idx, _, _)) = bucket {
        flush(idx, &mut out_x, &mut out_y);
    }
    (out_x.len() < raw_xs.len()).then_some((out_x, out_y))
}

fn add_series(mut plot: Plot, p: &Panel, columns: usize) -> Plot {
    for s in &p.series {
        let xs: Vec<f64> = s.x.as_array().iter().copied().collect();
        let ys: Vec<f64> = s.y.as_array().iter().copied().collect();
        let n = xs.len().min(ys.len());
        if n == 0 {
            continue;
        }
        let (raw_xs, raw_ys): (Vec<f64>, Vec<f64>) = (0..n)
            .filter(|&i| valid_point(xs[i], ys[i], p))
            .map(|i| (xs[i], ys[i]))
            .unzip();
        if raw_xs.is_empty() {
            continue;
        }
        let (xs, ys): (Vec<f64>, Vec<f64>) = raw_xs
            .iter()
            .zip(raw_ys.iter())
            .map(|(&x, &y)| (data_x(p, x), data_y(p, y)))
            .unzip();
        let show_markers = !s.marker.is_none() && s.markersize > 0.0;
        let native_marker = native_marker_style(s.marker);
        let native_markers = show_markers && native_marker.is_some();
        let line_visible = !s.linestyle.is_hidden();
        if !line_visible && !show_markers {
            continue;
        }
        let col = s.color.rgba();
        let alpha = alpha_f32(s.alpha.unwrap_or(1.0));
        let edge = s.mec.unwrap_or(s.color).rgba();
        let stroked = s.marker.is_stroked();
        let fill = if stroked {
            edge
        } else {
            s.mfc.unwrap_or(s.color).rgba()
        };
        let separate_markers =
            native_markers && (s.drawstyle.is_step() || !line_visible || s.mfc.is_some());
        if line_visible {
            let (line_xs, line_ys) = if s.drawstyle.is_step() {
                step_points(&raw_xs, &raw_ys, s.drawstyle, p)
            } else if show_markers {
                (xs.clone(), ys.clone())
            } else {
                simplify_dense_line(p, &raw_xs, &raw_ys, columns)
                    .unwrap_or_else(|| (xs.clone(), ys.clone()))
            };
            let mut builder = plot
                .line(&line_xs, &line_ys)
                .line_width(s.linewidth.max(0.1) as f32)
                .line_style(line_style(s.linestyle))
                .color(rgba(col))
                .alpha(alpha);
            if native_markers && !separate_markers {
                builder = builder
                    .marker(native_marker.unwrap_or(MarkerStyle::Circle))
                    .marker_size(s.markersize.max(0.5) as f32)
                    .show_markers(true)
                    .marker_edge_color(rgba(edge))
                    .marker_edge_width(s.mew.max(0.0) as f32);
            }
            plot = builder.into_plot();
        }
        if separate_markers {
            let mut builder = plot
                .scatter(&xs, &ys)
                .marker(native_marker.unwrap_or(MarkerStyle::Circle))
                .marker_size(s.markersize.max(0.5) as f32)
                .color(rgba(fill))
                .alpha(alpha);
            if s.mew > 0.0 {
                builder = builder.edge_color(rgba(edge)).edge_width(s.mew as f32);
            } else {
                builder = builder.show_edge(false);
            }
            plot = builder.into_plot();
        }
    }
    plot
}

fn add_errors(mut plot: Plot, p: &Panel) -> Plot {
    for item in &p.errors {
        let (x, y, ylo, yhi, xlo, xhi, color, cap) = item;
        let xs: Vec<f64> = x.as_array().iter().copied().collect();
        let ys: Vec<f64> = y.as_array().iter().copied().collect();
        let n = xs
            .len()
            .min(ys.len())
            .min(ylo.as_array().len())
            .min(yhi.as_array().len())
            .min(xlo.as_array().len())
            .min(xhi.as_array().len());
        let raw_xs = xs;
        let raw_ys = ys;
        let keep: Vec<usize> = (0..n)
            .filter(|&i| valid_point(raw_xs[i], raw_ys[i], p))
            .collect();
        if keep.is_empty() {
            continue;
        }
        let mut xs = Vec::with_capacity(keep.len());
        let mut ys = Vec::with_capacity(keep.len());
        let mut lower = Vec::with_capacity(keep.len());
        let mut upper = Vec::with_capacity(keep.len());
        let mut xlower = Vec::with_capacity(keep.len());
        let mut xupper = Vec::with_capacity(keep.len());
        for &i in &keep {
            let xl = xlo.as_array()[i].max(0.0);
            let xu = xhi.as_array()[i].max(0.0);
            let yl = ylo.as_array()[i].max(0.0);
            let yu = yhi.as_array()[i].max(0.0);
            if manual_axis_scale(&p.x) {
                let center = data_x(p, raw_xs[i]);
                let low = data_x(p, raw_xs[i] - xl);
                let high = data_x(p, raw_xs[i] + xu);
                xs.push(center);
                xlower.push((center - low).max(0.0));
                xupper.push((high - center).max(0.0));
            } else {
                xs.push(raw_xs[i]);
                xlower.push(xl);
                xupper.push(xu);
            }
            if manual_axis_scale(&p.y) {
                let center = data_y(p, raw_ys[i]);
                let low = data_y(p, raw_ys[i] - yl);
                let high = data_y(p, raw_ys[i] + yu);
                ys.push(center);
                lower.push((center - low).max(0.0));
                upper.push((high - center).max(0.0));
            } else {
                ys.push(raw_ys[i]);
                lower.push(yl);
                upper.push(yu);
            }
        }
        let c = rgba(color.rgba());
        let builder = plot
            .error_bars(&xs, &ys, &lower)
            .with_yerr_asymmetric(&lower, &upper)
            .with_xerr_asymmetric(&xlower, &xupper)
            .color(c)
            .cap_size(cap.max(0.0) as f32);
        plot = builder.into_plot();
    }
    plot
}

fn add_scatter(mut plot: Plot, p: &Panel) -> Plot {
    if dense_scatter(p) {
        return plot;
    }
    for Scatter {
        x,
        y,
        sizes,
        values,
        cmap,
        clim,
        colors,
        marker,
        alpha,
        ..
    } in &p.scatter
    {
        if needs_custom_marker(*marker) {
            continue;
        }
        let marker = native_marker_style(*marker).unwrap_or(MarkerStyle::Circle);
        let xs: Vec<f64> = x.as_array().iter().copied().collect();
        let ys: Vec<f64> = y.as_array().iter().copied().collect();
        let n = xs.len().min(ys.len());
        if n == 0 {
            continue;
        }
        let size_values: Vec<f64> = sizes.as_array().iter().copied().collect();
        let value_values: Option<Vec<f64>> = values
            .as_ref()
            .map(|vals| vals.as_array().iter().copied().collect());
        let (lo, hi) = clim.unwrap_or_else(|| {
            value_values
                .as_ref()
                .map(|vals| crate::layout::range(vals.iter().copied()))
                .unwrap_or((0.0, 1.0))
        });
        let a = alpha.clamp(0.0, 1.0);
        let color_at = |index: usize| -> RGBAColor {
            if !colors.is_empty() {
                colors[index % colors.len()].rgba()
            } else if let Some(vals) = &value_values {
                let value = vals.get(index).copied().unwrap_or(lo);
                let t = if hi > lo {
                    ((value - lo) / (hi - lo)).clamp(0.0, 1.0)
                } else {
                    0.5
                };
                let rgb = cmap.sample(t);
                RGBAColor(rgb[0], rgb[1], rgb[2], 1.0)
            } else {
                RGBAColor(31, 119, 180, 1.0)
            }
        };
        let size_at = |index: usize| -> f32 {
            marker_size_from_area(
                size_values
                    .get(index)
                    .or_else(|| size_values.first())
                    .copied()
                    .unwrap_or(36.0),
            )
        };
        let mut groups: Vec<(Vec<f64>, Vec<f64>, RGBAColor, f32)> = Vec::new();
        let mut group_index: HashMap<(u8, u8, u8, u8, u32), usize> = HashMap::new();
        for i in 0..n {
            if !valid_point(xs[i], ys[i], p) {
                continue;
            }
            let col = color_at(i);
            let size = size_at(i);
            let key = (
                col.0,
                col.1,
                col.2,
                (col.3.clamp(0.0, 1.0) * 255.0).round() as u8,
                size.to_bits(),
            );
            let index = if let Some(&index) = group_index.get(&key) {
                index
            } else {
                let index = groups.len();
                group_index.insert(key, index);
                groups.push((Vec::new(), Vec::new(), col, size));
                index
            };
            groups[index].0.push(data_x(p, xs[i]));
            groups[index].1.push(data_y(p, ys[i]));
        }
        if groups.is_empty() {
            continue;
        }
        for (gx, gy, col, size) in groups {
            plot = plot
                .scatter(&gx, &gy)
                .marker(marker)
                .marker_size(size)
                .color(rgba(col))
                .alpha(alpha_f32(a))
                .into_plot();
        }
    }
    plot
}

fn add_contours(mut plot: Plot, p: &Panel) -> Plot {
    for item in &p.contours {
        let (x, y, z, levels, linewidths, colors, cmap, _filled, opacity) = item;
        let Some((xs, ys, grid)) = contour_grid(p, x, y, z) else {
            continue;
        };
        if levels.is_empty() {
            continue;
        }
        let opacity = opacity.clamp(0.0, 1.0);
        let n = levels.len() as f64;
        for (li, level) in levels.iter().enumerate() {
            let base = if colors.is_empty() {
                let t = if n > 1.0 { li as f64 / (n - 1.0) } else { 0.5 };
                let c = cmap.sample(t);
                RGBAColor(c[0], c[1], c[2], 1.0)
            } else {
                colors[li % colors.len()].rgba()
            };
            let col = base.mix(opacity);
            let width = linewidths
                .get(li)
                .or_else(|| linewidths.first())
                .copied()
                .unwrap_or(2.0)
                .clamp(0.25, 64.0) as f32;
            for line in contour_polylines(contour_segments(&xs, &ys, &grid, *level)) {
                if line.len() < 2 {
                    continue;
                }
                let px: Vec<f64> = line.iter().map(|&(x, _)| data_x(p, x)).collect();
                let py: Vec<f64> = line.iter().map(|&(_, y)| data_y(p, y)).collect();
                plot = plot
                    .line(&px, &py)
                    .line_width(width)
                    .color(rgba(RGBAColor(col.0, col.1, col.2, 1.0)))
                    .alpha(alpha_f32(col.3))
                    .into_plot();
            }
        }
    }
    plot
}

#[allow(clippy::too_many_arguments)]
fn colorbar_text_svg(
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
fn colorbar_svg(p: &Panel, area: &SvgPlotArea, width: u32, height: u32, dpi: f64) -> String {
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
    )) = &p.colorbar
    else {
        return String::new();
    };
    if !vmin.is_finite() || !vmax.is_finite() {
        return String::new();
    }
    let horizontal = orientation.as_str() == "horizontal";
    let (x0, x1, y0, y1) = if horizontal {
        (
            area.left,
            area.right(),
            area.bottom() + 18.0,
            area.bottom() + 48.0,
        )
    } else {
        (
            area.right() + 18.0,
            area.right() + 48.0,
            area.top,
            area.bottom(),
        )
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
    let span = if horizontal { x1 - x0 } else { y1 - y0 };
    let tri = (span * (*extendfrac).clamp(0.0, 1.0)).round();
    let low_color = cmap.sample(0.0);
    let high_color = cmap.sample(1.0);
    let low_fill = svg_rgb(RGBAColor(low_color[0], low_color[1], low_color[2], 1.0));
    let high_fill = svg_rgb(RGBAColor(high_color[0], high_color[1], high_color[2], 1.0));
    if matches!(extend.as_str(), "min" | "both") {
        if *extendrect {
            let (rx, ry, rw, rh) = if horizontal {
                (x0 - tri, y0, tri, y1 - y0)
            } else {
                (x0, y1, x1 - x0, tri)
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
                    x0 - tri,
                    (y0 + y1) / 2.0
                )
            } else {
                format!(
                    "{x0:.2},{y1:.2} {x1:.2},{y1:.2} {:.2},{:.2}",
                    (x0 + x1) / 2.0,
                    y1 + tri
                )
            };
            let _ = writeln!(
                out,
                "<polygon points=\"{points}\" fill=\"{low_fill}\" stroke=\"{}\" stroke-width=\"1\"/>",
                svg_rgb(frame)
            );
        }
    }
    if matches!(extend.as_str(), "max" | "both") {
        if *extendrect {
            let (rx, ry, rw, rh) = if horizontal {
                (x1, y0, tri, y1 - y0)
            } else {
                (x0, y0 - tri, x1 - x0, tri)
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
                    x1 + tri,
                    (y0 + y1) / 2.0
                )
            } else {
                format!(
                    "{x0:.2},{y0:.2} {x1:.2},{y0:.2} {:.2},{:.2}",
                    (x0 + x1) / 2.0,
                    y0 - tri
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
            log_label_base(value, base)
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
        } else {
            let y = y0 + (1.0 - t) * (y1 - y0);
            let _ = writeln!(
                out,
                "<line x1=\"{:.2}\" y1=\"{y:.2}\" x2=\"{x0:.2}\" y2=\"{y:.2}\" stroke=\"{}\" stroke-width=\"1\"/>",
                x0 - 4.0,
                svg_rgb(frame)
            );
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

fn contour_polygon_svg(points: &[(f64, f64)], col: RGBAColor) -> String {
    polygon_svg(points, col, false)
}

fn seam_polygon_svg(points: &[(f64, f64)], col: RGBAColor) -> String {
    polygon_svg(points, col, true)
}

fn polygon_svg(points: &[(f64, f64)], col: RGBAColor, seam_stroke: bool) -> String {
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

fn contour_grid(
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
fn contour_fill_polygons<F>(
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
    F: FnMut(&[(f64, f64)], RGBAColor),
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
                    emit(&mapped, col);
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
                    emit(&mapped, col);
                }
            }
        }
    }
}

/// Above this many grid-band samples, filled contours become one raster
/// overlay instead of tens of thousands of SVG polygons.
const MAX_VECTOR_CONTOUR_SAMPLES: usize = 40_000;

fn contour_fill_is_dense(xs: &[f64], ys: &[f64], levels: &[f64]) -> bool {
    let bands = levels.len().saturating_sub(1);
    xs.len().saturating_mul(ys.len()).saturating_mul(bands) > MAX_VECTOR_CONTOUR_SAMPLES
}

fn append_contour_polygon(pb: &mut tiny_skia::PathBuilder, points: &[(f64, f64)]) {
    if let Some(&(x, y)) = points.first() {
        pb.move_to(x as f32, y as f32);
        for &(x, y) in &points[1..] {
            pb.line_to(x as f32, y as f32);
        }
        pb.close();
    }
}

fn filled_contours_svg(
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
    for (x, y, z, levels, _linewidths, colors, cmap, filled, opacity) in &p.contours {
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
                |points, col| {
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
                |points, col| out.push_str(&seam_polygon_svg(points, col)),
            );
        }
    }
    if !paths.is_empty() {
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
        let png = crate::export::encode_png(&pixmap, PngCompression::Fast, false)
            .map_err(|e| e.to_string())?;
        let _ = writeln!(
            out,
            "<image x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" \
             preserveAspectRatio=\"none\" href=\"data:image/png;base64,{}\"/>",
            base64(&png)
        );
    }
    Ok(out)
}

fn translucent_fills_svg(p: &Panel, axes: &ManualAxes, area: &SvgPlotArea) -> String {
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
            for k in 0..band.cells {
                let start = k * per_cell;
                let hex = &band.cell_colors[k * 6..k * 6 + 6];
                let col = band_cell_color(hex, alpha);
                let pts: Vec<(f64, f64)> = (start..start + per_cell)
                    .map(|i| (xs[i], ys[i]))
                    .filter(|&(x, y)| valid_point(x, y, p))
                    .map(|(x, y)| map(x, y))
                    .collect();
                out.push_str(&seam_polygon_svg(&pts, col));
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

fn dense_scatter_svg(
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
        for i in 0..n {
            if !valid_point(xs[i], ys[i], p) {
                continue;
            }
            let base = if !sc.colors.is_empty() {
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
            };
            let col = base.mix(alpha);
            let size = sizes
                .get(i)
                .or_else(|| sizes.first())
                .copied()
                .unwrap_or(36.0)
                .max(0.0);
            let radius = (size.sqrt() * 0.5 * dpi / 72.0).max(0.5);
            let (px, py) = map(xs[i], ys[i]);
            if !px.is_finite() || !py.is_finite() {
                continue;
            }
            if matches!(sc.marker, Marker::None | Marker::Circle) && radius <= 64.0 {
                draw_circle_raster_fast(&mut pixmap, px, py, radius, col);
            } else {
                draw_marker_raster(
                    &mut pixmap,
                    (0, 0),
                    (px.round() as i32, py.round() as i32),
                    radius,
                    col,
                    col,
                    stroke,
                    sc.marker,
                );
            }
        }
    }
    let png = crate::export::encode_png(&pixmap, PngCompression::Fast, false)
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "<image x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" \
         preserveAspectRatio=\"none\" href=\"data:image/png;base64,{}\"/>",
        base64(&png)
    ))
}

fn svg_clip_id(svg: &str) -> Option<String> {
    let clip = svg.find("<clipPath")?;
    let start = clip + svg[clip..].find("id=\"")? + 4;
    let end = start + svg[start..].find('"')?;
    Some(svg[start..end].to_string())
}

#[allow(clippy::too_many_arguments)]
fn quiver_arrow_svg(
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

fn quiver_svg(p: &Panel, axes: &ManualAxes, area: &SvgPlotArea, clip_id: Option<&str>) -> String {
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

fn add_annotations(mut plot: Plot, p: &Panel) -> Plot {
    for (text, xy, xytext, color, size, _family) in &p.annotations {
        let (x, y) = xytext.unwrap_or(*xy);
        if !valid_point(x, y, p) {
            continue;
        }
        if let Some((tx, ty)) = xytext {
            if valid_point(*tx, *ty, p) && valid_point(xy.0, xy.1, p) {
                let style = ArrowStyle::new().color(rgba(color.rgba())).line_width(1.5);
                plot = plot.arrow_styled(
                    data_x(p, *tx),
                    data_y(p, *ty),
                    data_x(p, xy.0),
                    data_y(p, xy.1),
                    style,
                );
            }
        }
        let style = TextStyle::new()
            .font_size(size.max(1.0) as f32)
            .color(rgba(color.rgba()))
            .align(TextAlign::Left)
            .valign(TextVAlign::Bottom);
        plot = plot.text_styled(data_x(p, x), data_y(p, y), text.clone(), style);
    }
    plot
}

fn texts_svg(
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

fn pie_wedges_svg(p: &Panel, axes: &ManualAxes, area: &SvgPlotArea) -> String {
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

/// Plot-area rectangle extracted from ruviz's clip path.
#[derive(Clone, Copy)]
struct SvgPlotArea {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl SvgPlotArea {
    fn right(self) -> f64 {
        self.left + self.width
    }

    fn bottom(self) -> f64 {
        self.top + self.height
    }
}

struct AxisTicks {
    positions: Vec<f64>,
    labels: Vec<String>,
}

#[derive(Clone, Copy)]
struct TickFormat {
    decimals: usize,
    scientific: bool,
}

fn minor_grid_values(major: &[f64], lo: f64, hi: f64) -> Vec<f64> {
    if major.len() < 2 {
        return Vec::new();
    }
    let step = (major[1] - major[0]).abs() / 4.0;
    if !step.is_finite() || step <= 0.0 || !lo.is_finite() || !hi.is_finite() {
        return Vec::new();
    }
    let mut values = Vec::new();
    let mut value = (lo / step).ceil() * step;
    while value <= hi && values.len() < 256 {
        if !major
            .iter()
            .any(|major| (major - value).abs() <= step * 1.0e-6)
        {
            values.push(value);
        }
        value += step;
    }
    values
}

fn tick_decimals(values: &[f64]) -> usize {
    values
        .iter()
        .map(|&v| {
            let mut a = v.abs();
            if !a.is_finite() {
                return 0;
            }
            let mut decimals = 0;
            while decimals < 4 && (a - a.round()).abs() > 1e-9 {
                a *= 10.0;
                decimals += 1;
            }
            decimals
        })
        .max()
        .unwrap_or(0)
}

fn tick_format(values: &[f64]) -> TickFormat {
    let scientific = values
        .iter()
        .any(|&v| v != 0.0 && !(1e-3..1e5).contains(&v.abs()));
    TickFormat {
        decimals: tick_decimals(values),
        scientific,
    }
}

fn tick_label(v: f64, format: TickFormat) -> String {
    let v = if v == 0.0 { 0.0 } else { v };
    let label = if format.scientific {
        format!("{v:.2e}")
    } else {
        format!("{v:.prec$}", prec = format.decimals)
    };
    label
        .strip_prefix('-')
        .map(|rest| format!("−{rest}"))
        .unwrap_or(label)
}

fn log_label_base(v: f64, base: f64) -> String {
    let value = base.powf(v);
    if !(1e-4..1e5).contains(&value) {
        format!("{value:.0e}")
    } else {
        format!("{value:.4}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

fn log_label(v: f64) -> String {
    log_label_base(v, 10.0)
}

fn format_tick_labels(positions: &[f64], spec: &AxisSpec) -> Vec<String> {
    if spec.log {
        positions.iter().map(|&v| log_label(v)).collect()
    } else if spec.asinh || spec.logit {
        let values: Vec<f64> = positions.iter().map(|&v| ruviz_inverse(spec, v)).collect();
        let format = tick_format(&values);
        values.iter().map(|&v| tick_label(v, format)).collect()
    } else {
        let format = tick_format(positions);
        positions.iter().map(|&v| tick_label(v, format)).collect()
    }
}

fn axis_ticks(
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

fn svg_attr_f64(tag: &str, name: &str) -> Option<f64> {
    let needle = format!(" {name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    tag[start..end].parse().ok()
}

fn svg_plot_area(svg: &str) -> Option<SvgPlotArea> {
    let clip = svg.find("<clipPath")?;
    let rect_start = svg[clip..].find("<rect")? + clip;
    let tag_end = svg[rect_start..].find('>')? + rect_start;
    let tag = &svg[rect_start..=tag_end];
    let area = SvgPlotArea {
        left: svg_attr_f64(tag, "x")?,
        top: svg_attr_f64(tag, "y")?,
        width: svg_attr_f64(tag, "width")?,
        height: svg_attr_f64(tag, "height")?,
    };
    if area.width > 0.0 && area.height > 0.0 {
        Some(area)
    } else {
        None
    }
}

fn map_x(value: f64, chart: (f64, f64), area: &SvgPlotArea) -> f64 {
    let span = chart.1 - chart.0;
    let t = if span.abs() > f64::EPSILON {
        (value - chart.0) / span
    } else {
        0.5
    };
    area.left + t * area.width
}

fn map_y(value: f64, chart: (f64, f64), area: &SvgPlotArea) -> f64 {
    let span = chart.1 - chart.0;
    let t = if span.abs() > f64::EPSILON {
        (value - chart.0) / span
    } else {
        0.5
    };
    area.bottom() - t * area.height
}

fn svg_rgb(c: RGBAColor) -> String {
    format!("rgb({},{},{})", c.0, c.1, c.2)
}

fn parse_rgb_call(input: &str) -> Option<(String, usize)> {
    let close = input.find(')')?;
    let mut parts = input[..close].split(',');
    let r = parts.next()?.trim().parse::<u8>().ok()?;
    let g = parts.next()?.trim().parse::<u8>().ok()?;
    let b = parts.next()?.trim().parse::<u8>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((format!("#{r:02X}{g:02X}{b:02X}"), close + 1))
}

/// Convert opaque `rgb(r,g,b)` colors to the `#RRGGBB` form plotters emits.
fn hex_svg_colors(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(pos) = rest.find("rgb(") {
        let boundary = rest[..pos]
            .chars()
            .next_back()
            .is_none_or(|ch| matches!(ch, '"' | '\'' | ':'));
        if boundary {
            if let Some((hex, used)) = parse_rgb_call(&rest[pos + 4..]) {
                out.push_str(&rest[..pos]);
                out.push_str(&hex);
                rest = &rest[pos + 4 + used..];
                continue;
            }
        }
        out.push_str(&rest[..pos + 4]);
        rest = &rest[pos + 4..];
    }
    out.push_str(rest);
    out
}

fn svg_text_anchor(ha: &str) -> &'static str {
    match ha {
        "center" => "middle",
        "right" => "end",
        _ => "start",
    }
}

fn svg_text_baseline(va: &str) -> &'static str {
    match va {
        "top" => "hanging",
        "center" => "middle",
        "bottom" => "alphabetic",
        _ => "alphabetic",
    }
}

fn svg_text_dy(va: &str, total_h: f64) -> f64 {
    match va {
        "top" => 0.0,
        "center" => -total_h / 2.0,
        "bottom" => -total_h,
        _ => 0.0,
    }
}

fn svg_text_rotation(rotation: f64, x: f64, y: f64) -> String {
    if rotation.rem_euclid(360.0) > 1e-6 {
        format!(" transform=\"rotate({rotation:.2} {x:.2} {y:.2})\"")
    } else {
        String::new()
    }
}

fn tick_rotation_transform(rotation: f64, x: f64, y: f64) -> String {
    let deg = rotation.rem_euclid(360.0);
    let angle = if (45.0..135.0).contains(&deg) {
        90.0
    } else if (135.0..225.0).contains(&deg) {
        180.0
    } else if (225.0..315.0).contains(&deg) {
        270.0
    } else {
        0.0
    };
    if angle == 0.0 {
        String::new()
    } else {
        format!(" transform=\"rotate({angle:.0} {x:.2} {y:.2})\"")
    }
}

fn manual_ticks_svg(p: &Panel, axes: &ManualAxes, area: &SvgPlotArea) -> String {
    let dpi = panel_dpi(p);
    let pt = |value: f64| value * dpi / 72.0;
    let x_ticks = axis_ticks(
        p.ticks.xticks.as_ref(),
        p.ticks.xticklabels.as_ref(),
        &p.x,
        &axes.x,
        area.width,
        55.0,
    );
    let y_ticks = axis_ticks(
        p.ticks.yticks.as_ref(),
        p.ticks.yticklabels.as_ref(),
        &p.y,
        &axes.y,
        area.height,
        45.0,
    );
    let fg = p
        .foreground
        .map(|c| c.rgba())
        .unwrap_or(RGBAColor(0, 0, 0, 1.0));
    let twin_side = p.twin.as_str();
    let mut out = String::new();
    if p.grid.show && !p.axis_off && twin_side.is_empty() {
        let base_grid = p
            .grid
            .color
            .map(|c| c.rgba())
            .unwrap_or(RGBAColor(176, 176, 176, 1.0));
        let grid_color = RGBAColor(
            base_grid.0,
            base_grid.1,
            base_grid.2,
            base_grid.3 * p.grid.alpha.unwrap_or(1.0).clamp(0.0, 1.0),
        );
        let grid_w = pt(p.grid.linewidth.unwrap_or(0.8)).max(0.1);
        let dash = p.grid.linestyle.and_then(|style| style.dash_pattern());
        let dash_attr = match dash {
            Some((on, off)) => format!(
                " stroke-dasharray=\"{:.2} {:.2}\"",
                on * grid_w,
                off * grid_w
            ),
            None => String::new(),
        };
        if p.grid.axis != "y" {
            for &value in &x_ticks.positions {
                let px = map_x(value, axes.x.chart, area);
                if px < area.left - 0.5 || px > area.right() + 0.5 {
                    continue;
                }
                let _ = writeln!(
                    out,
                    "<line x1=\"{px:.2}\" y1=\"{:.2}\" x2=\"{px:.2}\" y2=\"{:.2}\" stroke=\"{}\" stroke-width=\"{grid_w:.2}\" stroke-opacity=\"{:.3}\"{}/>",
                    area.top,
                    area.bottom(),
                    svg_rgb(grid_color),
                    grid_color.3.clamp(0.0, 1.0),
                    dash_attr
                );
            }
        }
        if p.grid.axis != "x" {
            for &value in &y_ticks.positions {
                let py = map_y(value, axes.y.chart, area);
                if py < area.top - 0.5 || py > area.bottom() + 0.5 {
                    continue;
                }
                let _ = writeln!(
                    out,
                    "<line x1=\"{:.2}\" y1=\"{py:.2}\" x2=\"{:.2}\" y2=\"{py:.2}\" stroke=\"{}\" stroke-width=\"{grid_w:.2}\" stroke-opacity=\"{:.3}\"{}/>",
                    area.left,
                    area.right(),
                    svg_rgb(grid_color),
                    grid_color.3.clamp(0.0, 1.0),
                    dash_attr
                );
            }
        }
        if p.grid.minor_show && !p.x.log && !p.y.log {
            let minor = p
                .grid
                .minor_color
                .map(|c| c.rgba())
                .unwrap_or(RGBAColor(176, 176, 176, 1.0));
            let minor = RGBAColor(
                minor.0,
                minor.1,
                minor.2,
                minor.3 * p.grid.minor_alpha.unwrap_or(1.0).clamp(0.0, 1.0),
            );
            let minor_w = pt(p.grid.minor_linewidth.unwrap_or(0.8)).max(0.1);
            if p.grid.axis != "y" {
                for value in minor_grid_values(&x_ticks.positions, axes.x.chart.0, axes.x.chart.1) {
                    let px = map_x(value, axes.x.chart, area);
                    if px < area.left - 0.5 || px > area.right() + 0.5 {
                        continue;
                    }
                    let _ = writeln!(
                        out,
                        "<line x1=\"{px:.2}\" y1=\"{:.2}\" x2=\"{px:.2}\" y2=\"{:.2}\" stroke=\"{}\" stroke-width=\"{minor_w:.2}\" stroke-opacity=\"{:.3}\"/>",
                        area.top,
                        area.bottom(),
                        svg_rgb(minor),
                        minor.3.clamp(0.0, 1.0)
                    );
                }
            }
            if p.grid.axis != "x" {
                for value in minor_grid_values(&y_ticks.positions, axes.y.chart.0, axes.y.chart.1) {
                    let py = map_y(value, axes.y.chart, area);
                    if py < area.top - 0.5 || py > area.bottom() + 0.5 {
                        continue;
                    }
                    let _ = writeln!(
                        out,
                        "<line x1=\"{:.2}\" y1=\"{py:.2}\" x2=\"{:.2}\" y2=\"{py:.2}\" stroke=\"{}\" stroke-width=\"{minor_w:.2}\" stroke-opacity=\"{:.3}\"/>",
                        area.left,
                        area.right(),
                        svg_rgb(minor),
                        minor.3.clamp(0.0, 1.0)
                    );
                }
            }
        }
    }
    let x_style = &p.ticks.xstyle;
    let y_style = &p.ticks.ystyle;
    let x_tick_color = x_style.color.map(|c| c.rgba()).unwrap_or(fg);
    let y_tick_color = y_style.color.map(|c| c.rgba()).unwrap_or(fg);
    let x_label_color = x_style.labelcolor.map(|c| c.rgba()).unwrap_or(fg);
    let y_label_color = y_style.labelcolor.map(|c| c.rgba()).unwrap_or(fg);
    let x_len = pt(if x_style.length > 0.0 {
        x_style.length
    } else {
        3.5
    });
    let y_len = pt(if y_style.length > 0.0 {
        y_style.length
    } else {
        3.5
    });
    let x_width = pt(if x_style.width > 0.0 {
        x_style.width
    } else {
        0.8
    })
    .max(0.3);
    let y_width = pt(if y_style.width > 0.0 {
        y_style.width
    } else {
        0.8
    })
    .max(0.3);
    let base_pt =
        p.x.label_size
            .unwrap_or(10.0)
            .max(p.y.label_size.unwrap_or(10.0))
            .max(x_style.labelsize.max(y_style.labelsize))
            .max(6.0);
    let x_font_pt = if x_style.labelsize > 0.0 {
        x_style.labelsize
    } else {
        base_pt
    };
    let y_font_pt = if y_style.labelsize > 0.0 {
        y_style.labelsize
    } else {
        base_pt
    };
    let x_font = pt(x_font_pt);
    let y_font = pt(y_font_pt);
    let label_pad = pt(3.0);
    let x_stroke = format!(
        "stroke=\"{}\" stroke-width=\"{x_width:.2}\" stroke-opacity=\"{:.3}\"",
        svg_rgb(x_tick_color),
        x_tick_color.3.clamp(0.0, 1.0)
    );
    let y_stroke = format!(
        "stroke=\"{}\" stroke-width=\"{y_width:.2}\" stroke-opacity=\"{:.3}\"",
        svg_rgb(y_tick_color),
        y_tick_color.3.clamp(0.0, 1.0)
    );
    if twin_side != "y" {
        for (index, &value) in x_ticks.positions.iter().enumerate() {
            let px = map_x(value, axes.x.chart, area);
            if px < area.left - 0.75 || px > area.right() + 0.75 {
                continue;
            }
            if twin_side != "x" {
                let _ = writeln!(
                    out,
                    "<line x1=\"{px:.2}\" y1=\"{:.2}\" x2=\"{px:.2}\" y2=\"{:.2}\" {x_stroke}/>",
                    area.bottom(),
                    area.bottom() - x_len
                );
            }
            let _ = writeln!(
                out,
                "<line x1=\"{px:.2}\" y1=\"{:.2}\" x2=\"{px:.2}\" y2=\"{:.2}\" {x_stroke}/>",
                area.top,
                area.top + x_len
            );
            let label = x_ticks.labels.get(index).map(String::as_str).unwrap_or("");
            if !label.is_empty() && !p.ticks.hide_xlabels {
                let baseline = if twin_side == "x" {
                    area.top - label_pad
                } else {
                    area.bottom() + x_font + label_pad
                };
                let transform = tick_rotation_transform(x_style.rotation, px, baseline);
                let _ = writeln!(
                    out,
                    "<text x=\"{px:.2}\" y=\"{baseline:.2}\"{transform} font-family=\"{}\" font-size=\"{x_font:.2}\" fill=\"{}\" fill-opacity=\"{:.3}\" text-anchor=\"middle\">{}</text>",
                    escape_xml(panel_font_family(p)),
                    svg_rgb(x_label_color),
                    x_label_color.3.clamp(0.0, 1.0),
                    escape_xml(label)
                );
            }
        }
    }
    if twin_side != "x" {
        let y_on_right = p.ticks.yside == "right" || twin_side == "y";
        for (index, &value) in y_ticks.positions.iter().enumerate() {
            let py = map_y(value, axes.y.chart, area);
            if py < area.top - 0.75 || py > area.bottom() + 0.75 {
                continue;
            }
            if twin_side != "y" {
                let _ = writeln!(
                    out,
                    "<line x1=\"{:.2}\" y1=\"{py:.2}\" x2=\"{:.2}\" y2=\"{py:.2}\" {y_stroke}/>",
                    area.left,
                    area.left + y_len
                );
            }
            let _ = writeln!(
                out,
                "<line x1=\"{:.2}\" y1=\"{py:.2}\" x2=\"{:.2}\" y2=\"{py:.2}\" {y_stroke}/>",
                area.right(),
                area.right() - y_len
            );
            let label = y_ticks.labels.get(index).map(String::as_str).unwrap_or("");
            if !label.is_empty() && !p.ticks.hide_ylabels {
                let (label_x, anchor) = if y_on_right {
                    (area.right() + label_pad, "start")
                } else {
                    (area.left - label_pad, "end")
                };
                let baseline = py + 0.35 * y_font;
                let transform = tick_rotation_transform(y_style.rotation, label_x, baseline);
                let _ = writeln!(
                    out,
                    "<text x=\"{label_x:.2}\" y=\"{baseline:.2}\"{transform} font-family=\"{}\" font-size=\"{y_font:.2}\" fill=\"{}\" fill-opacity=\"{:.3}\" text-anchor=\"{anchor}\">{}</text>",
                    escape_xml(panel_font_family(p)),
                    svg_rgb(y_label_color),
                    y_label_color.3.clamp(0.0, 1.0),
                    escape_xml(label)
                );
            }
        }
    }
    out
}

fn twin_axis_svg(
    p: &Panel,
    axes: &ManualAxes,
    area: &SvgPlotArea,
    figure_size: (u32, u32),
) -> String {
    let dpi = panel_dpi(p);
    let pt = |value: f64| value * dpi / 72.0;
    let fg = p
        .foreground
        .map(|c| c.rgba())
        .unwrap_or(RGBAColor(0, 0, 0, 1.0));
    let mut out = String::new();
    match p.twin.as_str() {
        "y" if !p.y.label.is_empty() => {
            let size = p.y.label_size.unwrap_or(10.0).max(6.0);
            let color = p.y.label_color.map(|c| c.rgba()).unwrap_or(fg);
            let family =
                p.y.label_family
                    .as_deref()
                    .unwrap_or_else(|| panel_font_family(p));
            let y_ticks = axis_ticks(
                p.ticks.yticks.as_ref(),
                p.ticks.yticklabels.as_ref(),
                &p.y,
                &axes.y,
                area.height,
                45.0,
            );
            let label_px = pt(p.ticks.ystyle.labelsize.max(6.0));
            let widest = y_ticks
                .labels
                .iter()
                .map(|label| crate::fonts::text_width(label, label_px))
                .fold(0.0, f64::max);
            let gap = twin_gap_px(p, figure_size, true);
            let x = (area.right() + 4.0 + widest + 10.0).min(area.right() + gap - 8.0);
            out.push_str(&svg_text_element(
                x,
                (area.top + area.bottom()) / 2.0,
                &p.y.label,
                color,
                pt(size),
                "center",
                "center",
                270.0,
                family,
            ));
        }
        "x" if !p.x.label.is_empty() => {
            let size = p.x.label_size.unwrap_or(10.0).max(6.0);
            let color = p.x.label_color.map(|c| c.rgba()).unwrap_or(fg);
            let family =
                p.x.label_family
                    .as_deref()
                    .unwrap_or_else(|| panel_font_family(p));
            let gap = twin_gap_px(p, figure_size, false);
            out.push_str(&svg_text_element(
                (area.left + area.right()) / 2.0,
                area.top - gap + 10.0,
                &p.x.label,
                color,
                pt(size),
                "center",
                "center",
                0.0,
                family,
            ));
        }
        _ => {}
    }
    out
}

fn place_primary_y_label_svg(
    svg: &str,
    p: &Panel,
    axes: &ManualAxes,
    area: &SvgPlotArea,
) -> String {
    if p.y.label.is_empty() || p.ticks.yside == "right" {
        return svg.to_string();
    }
    let escaped = escape_xml(&p.y.label);
    let needle = format!(">{escaped}</text>");
    let Some(pos) = svg.find(&needle) else {
        return svg.to_string();
    };
    let Some(start) = svg[..pos].rfind("<text") else {
        return svg.to_string();
    };
    let dpi = panel_dpi(p);
    let pt = |value: f64| value * dpi / 72.0;
    let x_style = &p.ticks.xstyle;
    let y_style = &p.ticks.ystyle;
    let base_pt =
        p.x.label_size
            .unwrap_or(10.0)
            .max(p.y.label_size.unwrap_or(10.0))
            .max(x_style.labelsize.max(y_style.labelsize))
            .max(6.0);
    let y_font_pt = if y_style.labelsize > 0.0 {
        y_style.labelsize
    } else {
        base_pt
    };
    let y_ticks = axis_ticks(
        p.ticks.yticks.as_ref(),
        p.ticks.yticklabels.as_ref(),
        &p.y,
        &axes.y,
        area.height,
        45.0,
    );
    let widest = if p.ticks.hide_ylabels {
        0.0
    } else {
        y_ticks
            .labels
            .iter()
            .map(|label| crate::fonts::text_width(label, pt(y_font_pt)))
            .fold(0.0, f64::max)
    };
    let label_pad = pt(3.0);
    let label_size = pt(p.y.label_size.unwrap_or(10.0).max(6.0));
    // Match Matplotlib's 4 pt labelpad: put the rotated label's right edge
    // just left of the widest tick label instead of at ruviz's fixed offset.
    let x = (area.left - label_pad - widest - pt(4.0) - 0.5 * label_size).max(2.0);
    let x_text = format!("{x:.2}");
    let Some(group_start) = svg[..start].rfind("<g transform=\"translate(") else {
        return svg.to_string();
    };
    let between = &svg[group_start..start];
    if between.contains("</g>") || between.contains("<text") {
        return svg.to_string();
    }
    let translate_start = group_start + "<g transform=\"translate(".len();
    let Some(comma_rel) = svg[translate_start..start].find(',') else {
        return svg.to_string();
    };
    let old_x = &svg[translate_start..translate_start + comma_rel];
    if old_x.trim().parse::<f64>().is_err() {
        return svg.to_string();
    }
    let mut out = String::with_capacity(svg.len());
    out.push_str(&svg[..translate_start]);
    out.push_str(&x_text);
    out.push_str(&svg[translate_start + comma_rel..]);
    out
}

fn svg_text_content(line: &str) -> Option<&str> {
    let start = line.find('>')? + 1;
    let end = line.rfind("</text>")?;
    if end < start {
        return None;
    }
    Some(line[start..end].trim())
}

fn rewrite_ticks_svg(body: &str, p: &Panel, axes: &ManualAxes) -> String {
    let Some(area) = svg_plot_area(body) else {
        return body.to_string();
    };
    let Some(group_start) = body.find("<g clip-path=\"") else {
        return body.to_string();
    };
    let overlay = manual_ticks_svg(p, axes, &area);
    let title = escape_xml(&p.title);
    let x_label = escape_xml(&p.x.label);
    let y_label = escape_xml(&p.y.label);
    let mut out = String::with_capacity(body.len() + overlay.len());
    for line in body[..group_start].split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with("<line ") {
            continue;
        }
        if trimmed.starts_with("<text ")
            && !svg_text_content(trimmed)
                .is_some_and(|text| text == title || text == x_label || text == y_label)
        {
            continue;
        }
        out.push_str(line);
    }
    out.push_str(&overlay);
    out.push_str(&body[group_start..]);
    out
}

fn set_svg_attr(tag: &str, name: &str, value: &str) -> String {
    let needle = format!(" {name}=\"");
    if let Some(start) = tag.find(&needle) {
        let value_start = start + needle.len();
        if let Some(end_rel) = tag[value_start..].find('"') {
            let end = value_start + end_rel;
            return format!("{}{}{}", &tag[..value_start], value, &tag[end..]);
        }
    }
    if let Some(end) = tag.rfind('>') {
        return format!("{} {name}=\"{}\"{}", &tag[..end], value, &tag[end..]);
    }
    tag.to_string()
}

fn restyle_label_svg(
    svg: &str,
    text: &str,
    family: Option<&str>,
    color: Option<crate::color::Color>,
    size: Option<f64>,
    default_family: &str,
    default_color: RGBAColor,
) -> String {
    let family = family.filter(|family| *family != default_family);
    let color = color
        .map(crate::color::Color::rgba)
        .filter(|color| *color != default_color);
    if text.is_empty() || (family.is_none() && color.is_none() && size.is_none()) {
        return svg.to_string();
    }
    let escaped = escape_xml(text);
    let needle = format!(">{escaped}</text>");
    let family = escape_xml(family.unwrap_or(default_family));
    let fill = svg_rgb(color.unwrap_or(default_color));
    let size = size.map(|size| format!("{size:.2}"));
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(pos) = rest.find(&needle) {
        let end = pos + needle.len();
        let Some(start) = rest[..pos].rfind("<text") else {
            break;
        };
        let tag = &rest[start..=pos];
        let mut styled = set_svg_attr(&set_svg_attr(tag, "font-family", &family), "fill", &fill);
        if let Some(size) = &size {
            styled = set_svg_attr(&styled, "font-size", size);
        }
        out.push_str(&rest[..start]);
        out.push_str(&styled);
        out.push_str(&rest[pos + 1..end]);
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn render_panel_svg(
    p: &Panel,
    width: u32,
    height: u32,
    figure_size: (u32, u32),
    panel_index: usize,
    offset: (f64, f64),
) -> Result<(String, String), String> {
    let transformed_axes = manual_axis_scale(&p.x) || manual_axis_scale(&p.y);
    // Manual-scale axes always need fixed ruviz limits, even when the frame is
    // hidden. Otherwise the ruviz series decide the bounds, and the hidden
    // contour colorbar series can shift them away from the manual mapping.
    let rotated_ticks = p.ticks.xstyle.rotation.rem_euclid(360.0) > 1e-6
        || p.ticks.ystyle.rotation.rem_euclid(360.0) > 1e-6;
    let axes = manual_axes(p);
    let manual = if transformed_axes
        || has_custom_markers(p)
        || rotated_ticks
        || p.grid.minor_show
        || (!p.axis_off
            && (!p.twin.is_empty() || p.ticks.xticks.is_some() || p.ticks.yticks.is_some()))
    {
        Some(&axes)
    } else {
        None
    };
    let render_size = panel_render_size(p, width, height);
    let mut plot = base_plot(p, width, height, figure_size, manual, render_size);
    if !p.bands.is_empty() || !p.contours.is_empty() || dense_scatter(p) {
        let (xlo, xhi) = axes.x.limits;
        if xlo.is_finite() && xhi.is_finite() && xlo != xhi {
            plot = plot.xlim(xlo, xhi);
        }
        let (ylo, yhi) = axes.y.limits;
        if ylo.is_finite() && yhi.is_finite() && ylo != yhi {
            plot = plot.ylim(ylo, yhi);
        }
    }
    let strip_count = (height as f64 / 2.5).clamp(48.0, 360.0) as usize;
    plot = add_images(plot, p)?;
    plot = add_bars(plot, p);
    plot = add_patches_and_collections(plot, p, strip_count);
    plot = add_series(plot, p, render_size.0 as usize);
    plot = add_errors(plot, p);
    plot = add_scatter(plot, p);
    plot = add_contours(plot, p);
    plot = add_annotations(plot, p);
    let svg = plot.render_to_svg().map_err(|e| e.to_string())?;
    let body = strip_canvas_background(svg_body_unprefixed(&svg));
    let body = normalize_panel_background(&body, p);
    let mut body = if p.axis_off {
        body
    } else {
        match manual {
            Some(axes) => rewrite_ticks_svg(&body, p, axes),
            None => body,
        }
    };
    let text_color = p
        .foreground
        .map(|c| c.rgba())
        .unwrap_or(RGBAColor(0, 0, 0, 1.0));
    let default_family = panel_font_family(p);
    let dpi = panel_dpi(p);
    body = restyle_label_svg(
        &body,
        &p.title,
        p.title_family.as_deref(),
        None,
        None,
        default_family,
        text_color,
    );
    body = restyle_label_svg(
        &body,
        &p.x.label,
        p.x.label_family.as_deref(),
        p.x.label_color,
        p.x.label_size.map(|size| size * dpi / 72.0),
        default_family,
        text_color,
    );
    body = restyle_label_svg(
        &body,
        &p.y.label,
        p.y.label_family.as_deref(),
        p.y.label_color,
        p.y.label_size.map(|size| size * dpi / 72.0),
        default_family,
        text_color,
    );
    let area = svg_plot_area(&body);
    if let Some(area) = &area {
        let mut filled = filled_contours_svg(p, &axes, area, render_size.0, render_size.1)?;
        filled.push_str(&translucent_fills_svg(p, &axes, area));
        if !filled.is_empty() {
            if let Some(group_start) = body.find("<g clip-path=\"") {
                if let Some(close) = body[group_start..].find(">\n") {
                    body.insert_str(group_start + close + 2, &filled);
                }
            }
        }
    }
    if !p.arrows.is_empty() {
        if let Some(area) = &area {
            let clip_id = svg_clip_id(&body);
            body.push_str(&quiver_svg(p, &axes, area, clip_id.as_deref()));
        }
    }
    if is_pie(p) {
        if let Some(area) = &area {
            body.push_str(&pie_wedges_svg(p, &axes, area));
        }
    }
    if has_custom_markers(p) {
        if let Some(area) = &area {
            let markers = custom_markers_svg(p, &axes, area);
            if !markers.is_empty() {
                if let Some(clip) = svg_clip_id(&body) {
                    body.push_str(&format!("<g clip-path=\"url(#{clip})\">{markers}</g>"));
                } else {
                    body.push_str(&markers);
                }
            }
        }
    }
    if dense_scatter(p) {
        if let Some(area) = &area {
            let scatter = dense_scatter_svg(p, &axes, area, render_size.0, render_size.1, dpi)?;
            if let Some(clip) = svg_clip_id(&body) {
                body.push_str(&format!("<g clip-path=\"url(#{clip})\">{scatter}</g>"));
            } else {
                body.push_str(&scatter);
            }
        }
    }
    if p.legend.show {
        let mut entries = collect_legend_entries(p);
        legend_rows(&mut entries, &p.legend);
        if !entries.is_empty() {
            let area = area
                .as_ref()
                .map(|a| (a.left, a.top, a.width, a.height))
                .unwrap_or((0.0, 0.0, width as f64, height as f64));
            let fg = p
                .foreground
                .map(|c| c.rgba())
                .unwrap_or(RGBAColor(0, 0, 0, 1.0));
            body.push_str(&legend_svg(
                &entries,
                &p.legend,
                area,
                dpi,
                fg,
                std::slice::from_ref(p),
            ));
        }
    }
    if p.colorbar.is_some() {
        if let Some(area) = &area {
            body.push_str(&colorbar_svg(p, area, width, height, dpi));
        }
    }
    if !p.twin.is_empty() && !p.axis_off {
        if let Some(area) = &area {
            body.push_str(&twin_axis_svg(p, &axes, area, figure_size));
        }
    }
    if manual.is_some() && !p.axis_off && p.twin.is_empty() && !p.y.label.is_empty() {
        if let Some(area) = &area {
            body = place_primary_y_label_svg(&body, p, &axes, area);
        }
    }
    let scale = (
        width as f64 / render_size.0 as f64,
        height as f64 / render_size.1 as f64,
    );
    let texts = if p.texts.is_empty() {
        String::new()
    } else if let Some(area) = &area {
        texts_svg(p, &axes, area, dpi, offset, scale)
    } else {
        String::new()
    };
    let body = if (scale.0 - 1.0).abs() > 1e-9 || (scale.1 - 1.0).abs() > 1e-9 {
        format!(
            "<g transform=\"scale({:.6} {:.6})\">{body}</g>",
            scale.0, scale.1
        )
    } else {
        body
    };
    Ok((prefix_svg_ids(&body, &format!("p{panel_index}-")), texts))
}

fn normalize_panel_background(svg: &str, p: &Panel) -> String {
    let Some(facecolor) = p.facecolor else {
        return svg.to_string();
    };
    let fill = svg_rgb(facecolor.rgba());
    let needle = format!("fill=\"{fill}\"");
    let Some(pos) = svg.find(&needle) else {
        return svg.to_string();
    };
    let Some(start) = svg[..pos].rfind("<rect") else {
        return svg.to_string();
    };
    let Some(end_rel) = svg[start..].find("/>") else {
        return svg.to_string();
    };
    let end = start + end_rel + 2;
    let tag = &svg[start..end];
    let (Some(x), Some(y), Some(width), Some(height)) = (
        svg_attr_f64(tag, "x"),
        svg_attr_f64(tag, "y"),
        svg_attr_f64(tag, "width"),
        svg_attr_f64(tag, "height"),
    ) else {
        return svg.to_string();
    };
    let alpha = facecolor.rgba().3.clamp(0.0, 1.0);
    let opacity = if (alpha - 1.0).abs() < 1e-6 {
        "1".to_string()
    } else {
        format!("{alpha:.3}")
    };
    let rect = format!(
        "<rect x=\"{:.0}\" y=\"{:.0}\" width=\"{:.0}\" height=\"{:.0}\" opacity=\"{opacity}\" fill=\"{fill}\"/>",
        x.round(),
        y.round(),
        width.round(),
        height.round()
    );
    format!("{}{}{}", &svg[..start], rect, &svg[end..])
}

/// Drop ruviz's full-canvas white background rectangle, so the figure-level
/// background and transparency stay in control. Panels still keep their
/// explicit axes facecolor.
fn strip_canvas_background(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut removed = false;
    for line in svg.split_inclusive('\n') {
        let trimmed = line.trim();
        if !removed
            && trimmed.starts_with("<rect x=\"0.00\" y=\"0.00\"")
            && trimmed.contains("fill=\"rgb(255,255,255)\"")
        {
            removed = true;
            continue;
        }
        out.push_str(line);
    }
    out
}

/// Prefix every SVG id and its references so panels in one figure cannot
/// collide (ruviz restarts clip ids at `clip1` for every plot).
fn prefix_svg_ids(svg: &str, prefix: &str) -> String {
    let mut ids = Vec::new();
    let mut rest = svg;
    while let Some(start) = rest.find("id=\"") {
        let after = &rest[start + 4..];
        let Some(end) = after.find('"') else {
            break;
        };
        let id = &after[..end];
        if !id.is_empty() {
            ids.push(id.to_string());
        }
        rest = &after[end..];
    }
    let mut out = svg.to_string();
    for id in ids {
        out = out.replace(&format!("id=\"{id}\""), &format!("id=\"{prefix}{id}\""));
        out = out.replace(&format!("url(#{id})"), &format!("url(#{prefix}{id})"));
        out = out.replace(
            &format!("href=\"#{id}\""),
            &format!("href=\"#{prefix}{id}\""),
        );
    }
    out
}

fn css_color(c: RGBAColor) -> String {
    format!(
        "rgb({},{},{})\" fill-opacity=\"{:.3}",
        c.0,
        c.1,
        c.2,
        c.3.clamp(0.0, 1.0)
    )
}

#[allow(clippy::too_many_arguments)]
fn svg_text_element(
    x: f64,
    y: f64,
    text: &str,
    c: RGBAColor,
    size: f64,
    ha: &str,
    va: &str,
    rotation: f64,
    family: &str,
) -> String {
    let anchor = svg_text_anchor(ha);
    let baseline = svg_text_baseline(va);
    let lines: Vec<&str> = text.lines().collect();
    let line_h = size * 1.2;
    let total_h = line_h * lines.len().saturating_sub(1) as f64;
    let dy0 = svg_text_dy(va, total_h);
    let transform = svg_text_rotation(rotation, x, y);
    let fill = format!(" fill=\"{}\"", css_color(c));
    let mut out = format!(
        "<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"{}\" font-size=\"{:.2}\" text-anchor=\"{}\" \
         dominant-baseline=\"{}\"{}{} >",
        x,
        y + dy0,
        escape_xml(family),
        size.max(1.0),
        anchor,
        baseline,
        transform,
        fill
    );
    for (i, line) in lines.iter().enumerate() {
        let _ = write!(
            out,
            "<tspan x=\"{:.2}\" dy=\"{:.2}\">{}</tspan>",
            x,
            if i == 0 { 0.0 } else { line_h },
            escape_xml(line)
        );
    }
    out.push_str("</text>\n");
    out
}

fn decoration_svg(size: (u32, u32), decorations: &FigureDecorations<'_>, dpi: f64) -> String {
    let (w, h) = (size.0 as f64, size.1 as f64);
    let mut out = String::new();
    if let Some(s) = &decorations.suptitle {
        let px = s.size.max(6.0) * dpi / 72.0;
        out.push_str(&svg_text_element(
            s.x * w,
            (1.0 - s.y) * h,
            s.text,
            RGBAColor(0, 0, 0, 1.0),
            px,
            "center",
            "center",
            0.0,
            s.family,
        ));
    }
    for (x, y, text, color, size, ha, va, bbox, rotation, family, offset) in decorations.texts {
        let px = size.max(1.0) * dpi / 72.0;
        let tx = x * w + offset.0 * dpi / 72.0;
        let ty = (1.0 - y) * h - offset.1 * dpi / 72.0;
        if let Some(bb) = bbox {
            let lines: Vec<&str> = text
                .split('\n')
                .map(|line| line.trim_end_matches('\r'))
                .collect();
            let line_h = px * 1.2;
            let total_h = line_h * lines.len().saturating_sub(1) as f64;
            let pad = bb.pad.max(0.0) * px;
            let width = lines
                .iter()
                .map(|line| crate::fonts::text_width(line, px))
                .fold(0.0, f64::max);
            let height = line_h * lines.len() as f64;
            let left = match ha.as_str() {
                "center" => tx - width / 2.0,
                "right" => tx - width,
                _ => tx,
            };
            let top = match va.as_str() {
                "top" => ty,
                "center" => ty - total_h / 2.0 - px / 2.0,
                "bottom" => ty - total_h - px,
                _ => ty - px,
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
        out.push_str(&svg_text_element(
            tx,
            ty,
            text,
            color.rgba(),
            px,
            ha,
            va,
            *rotation,
            family,
        ));
    }
    if let Some(ec) = decorations.edgecolor {
        out.push_str(&format!(
            "<rect x=\"0.5\" y=\"0.5\" width=\"{:.2}\" height=\"{:.2}\" fill=\"none\" \
             stroke=\"{}\" stroke-width=\"1\"/>\n",
            (w - 1.0).max(0.0),
            (h - 1.0).max(0.0),
            css_color(ec)
        ));
    }
    out
}

/// Collect legend rows from every artist, in the same order as the plotters
/// backend collects them while it draws.
fn collect_legend_entries(p: &Panel) -> Vec<LegendEntry> {
    const DEFAULT_COLOR: RGBAColor = RGBAColor(31, 119, 180, 1.0);
    let mut entries = Vec::new();
    for band in &p.bands {
        if band.label.is_empty() {
            continue;
        }
        let xs_len = band.x.as_array().len();
        let ys_len = band.y.as_array().len();
        if xs_len < 3 || xs_len != ys_len {
            continue;
        }
        let alpha = band.alpha.unwrap_or(1.0).clamp(0.0, 1.0);
        let col = if band.cells > 0
            && band.cell_colors.len() == band.cells * 6
            && xs_len.is_multiple_of(band.cells)
        {
            let hex = &band.cell_colors[..6];
            band_cell_color(hex, alpha)
        } else {
            band.color.rgba().mix(alpha)
        };
        entries.push(LegendEntry {
            label: band.label.clone(),
            swatch: LegendSwatch::Collection(col),
            key: band.key,
        });
    }
    for bar in &p.bars {
        if bar.label.is_empty() {
            continue;
        }
        let alpha = bar.alpha.unwrap_or(1.0).clamp(0.0, 1.0);
        let col = bar
            .colors
            .first()
            .map(|c| c.rgba())
            .unwrap_or(DEFAULT_COLOR)
            .mix(alpha);
        entries.push(LegendEntry {
            label: bar.label.clone(),
            swatch: LegendSwatch::Rect(col),
            key: bar.key,
        });
    }
    for patch in &p.patches {
        if patch.label.is_empty() {
            continue;
        }
        let face = patch
            .facecolor
            .map(|c| c.rgba())
            .filter(|c| c.3 > 0.0)
            .unwrap_or(DEFAULT_COLOR);
        entries.push(LegendEntry {
            label: patch.label.clone(),
            swatch: LegendSwatch::Rect(face),
            key: patch.key,
        });
    }
    for coll in &p.collections {
        if coll.label.is_empty() {
            continue;
        }
        let alpha = coll.alpha.clamp(0.0, 1.0);
        let marker = if coll.marker.is_none() {
            Marker::Circle
        } else {
            coll.marker
        };
        let icon = coll
            .colors
            .first()
            .map(|c| c.rgba())
            .unwrap_or(DEFAULT_COLOR);
        entries.push(LegendEntry {
            label: coll.label.clone(),
            swatch: LegendSwatch::Marker(icon.mix(alpha), marker),
            key: coll.key,
        });
    }
    for s in &p.series {
        if s.label.is_empty() {
            continue;
        }
        let col = s.color.rgba().mix(s.alpha.unwrap_or(1.0).clamp(0.0, 1.0));
        let width = s.linewidth.max(1.0).round() as u32;
        let swatch = if s.linestyle.is_hidden() {
            if s.marker.is_none() {
                continue;
            }
            LegendSwatch::Marker(col, s.marker)
        } else if s.linestyle.is_dashed() {
            let lw = s.linewidth.max(1.0);
            let (dash, gap) = s
                .linestyle
                .dash_pattern()
                .map(|(d, g)| (lw * d, lw * g))
                .unwrap_or((lw * 3.7, lw * 1.6));
            if s.marker.is_none() {
                LegendSwatch::Line(col, width, Some((dash, gap)))
            } else {
                LegendSwatch::LineMarker(col, width, Some((dash, gap)), s.marker)
            }
        } else if s.marker.is_none() {
            LegendSwatch::Line(col, width, None)
        } else {
            LegendSwatch::LineMarker(col, width, None, s.marker)
        };
        entries.push(LegendEntry {
            label: s.label.clone(),
            swatch,
            key: s.key,
        });
    }
    for sc in &p.scatter {
        if sc.label.is_empty() {
            continue;
        }
        let icon = sc.colors.first().map(|c| c.rgba()).unwrap_or(DEFAULT_COLOR);
        entries.push(LegendEntry {
            label: sc.label.clone(),
            swatch: LegendSwatch::Marker(icon.mix(sc.alpha.clamp(0.0, 1.0)), sc.marker),
            key: sc.key,
        });
    }
    entries
}

fn custom_markers_svg(p: &Panel, axes: &ManualAxes, area: &SvgPlotArea) -> String {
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

fn legend_line_svg(cx: f64, cy: f64, c: RGBAColor, w: u32, dash: Option<(f64, f64)>) -> String {
    let dash_attr = match dash {
        Some((d, g)) => format!(" stroke-dasharray=\"{d:.2} {g:.2}\""),
        None => String::new(),
    };
    format!(
        "<polyline points=\"{:.2},{:.2} {:.2},{:.2}\" fill=\"none\" \
         stroke=\"{}\" stroke-opacity=\"{:.3}\" stroke-width=\"{}\"{}/>\n",
        cx,
        cy,
        cx + 20.0,
        cy,
        svg_rgb(c),
        c.3.clamp(0.0, 1.0),
        w.max(1),
        dash_attr
    )
}

fn legend_marker_svg(cx: f64, cy: f64, col: RGBAColor, marker: Marker) -> String {
    let x = cx + 10.0;
    if needs_custom_marker(marker) {
        return marker_svg(x, cy, 4.0, col, col, 1.0, marker, false);
    }
    let fill = format!("fill=\"{}\"", css_color(col));
    match marker {
        Marker::None => String::new(),
        Marker::Square => format!(
            "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"6\" height=\"6\" {}/>\n",
            x - 3.0,
            cy - 3.0,
            fill
        ),
        Marker::TriangleUp => format!(
            "<polygon points=\"{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}\" {}/>\n",
            x,
            cy - 4.0,
            x + 4.0,
            cy + 3.0,
            x - 4.0,
            cy + 3.0,
            fill
        ),
        Marker::TriangleDown => format!(
            "<polygon points=\"{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}\" {}/>\n",
            x,
            cy + 4.0,
            x + 4.0,
            cy - 3.0,
            x - 4.0,
            cy - 3.0,
            fill
        ),
        Marker::Diamond => format!(
            "<polygon points=\"{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} {:.2},{:.2}\" {}/>\n",
            x,
            cy - 4.0,
            x + 4.0,
            cy,
            x,
            cy + 4.0,
            x - 4.0,
            cy,
            fill
        ),
        Marker::Plus | Marker::Cross => format!(
            "<polyline points=\"{:.2},{:.2} {:.2},{:.2}\" fill=\"none\" stroke=\"{}\" \
             stroke-opacity=\"{:.3}\" stroke-width=\"1.5\"/>\n\
             <polyline points=\"{:.2},{:.2} {:.2},{:.2}\" fill=\"none\" stroke=\"{}\" \
             stroke-opacity=\"{:.3}\" stroke-width=\"1.5\"/>\n",
            x - 4.0,
            cy,
            x + 4.0,
            cy,
            svg_rgb(col),
            col.3.clamp(0.0, 1.0),
            x,
            cy - 4.0,
            x,
            cy + 4.0,
            svg_rgb(col),
            col.3.clamp(0.0, 1.0)
        ),
        _ => format!(
            "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"3.5\" {}/>\n",
            x, cy, fill
        ),
    }
}

fn legend_frame_svg(x: f64, y: f64, w: f64, h: f64, radius: f64) -> String {
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    let corners = [
        (
            x + r,
            y + r,
            std::f64::consts::PI,
            1.5 * std::f64::consts::PI,
        ),
        (
            x + w - r,
            y + r,
            1.5 * std::f64::consts::PI,
            2.0 * std::f64::consts::PI,
        ),
        (x + w - r, y + h - r, 0.0, 0.5 * std::f64::consts::PI),
        (
            x + r,
            y + h - r,
            0.5 * std::f64::consts::PI,
            std::f64::consts::PI,
        ),
    ];
    let mut points = String::new();
    for (cx, cy, start, end) in corners {
        for i in 0..=4 {
            let angle = start + (end - start) * i as f64 / 4.0;
            let _ = write!(
                points,
                "{:.2},{:.2} ",
                cx + r * angle.cos(),
                cy + r * angle.sin()
            );
        }
    }
    format!(
        "<polygon opacity=\"0.8\" fill=\"#FFFFFF\" points=\"{}\" stroke=\"#CCCCCC\" stroke-width=\"1\"/>\n",
        points.trim_end()
    )
}

fn legend_obstacle_points(panels: &[Panel], area: (f64, f64, f64, f64)) -> Vec<(f64, f64)> {
    let plot_area = SvgPlotArea {
        left: area.0,
        top: area.1,
        width: area.2,
        height: area.3,
    };
    let mut points = Vec::new();
    for p in panels {
        let axes = manual_axes(p);
        let map = |x: f64, y: f64| {
            (
                map_x(ruviz_transform(&p.x, x), axes.x.chart, &plot_area),
                map_y(ruviz_transform(&p.y, y), axes.y.chart, &plot_area),
            )
        };
        for s in &p.series {
            for (&x, &y) in s.x.as_array().iter().zip(s.y.as_array().iter()) {
                if valid_point(x, y, p) {
                    points.push(map(x, y));
                }
            }
        }
        for sc in &p.scatter {
            for (&x, &y) in sc.x.as_array().iter().zip(sc.y.as_array().iter()) {
                if valid_point(x, y, p) {
                    points.push(map(x, y));
                }
            }
        }
        for bar in &p.bars {
            let (left, bottom) = (bar.left.as_array(), bar.bottom.as_array());
            let (width, height) = (bar.width.as_array(), bar.height.as_array());
            for i in 0..left
                .len()
                .min(bottom.len())
                .min(width.len())
                .min(height.len())
            {
                let (x, y) = (left[i] + width[i] / 2.0, bottom[i] + height[i] / 2.0);
                if valid_point(x, y, p) {
                    points.push(map(x, y));
                }
            }
        }
        if points.len() >= 4000 {
            points.truncate(4000);
            break;
        }
    }
    points
}

fn best_legend_position(
    area: (f64, f64, f64, f64),
    box_w: f64,
    box_h: f64,
    panels: &[Panel],
) -> (f64, f64) {
    let candidates = [
        (1.0, 0.0),
        (0.0, 0.0),
        (0.0, 1.0),
        (1.0, 1.0),
        (1.0, 0.5),
        (0.0, 0.5),
        (0.5, 0.0),
        (0.5, 1.0),
    ];
    let points = legend_obstacle_points(panels, area);
    let mut best = candidates[0];
    let mut best_score = f64::INFINITY;
    for (fx, fy) in candidates {
        let x = area.0 + 8.0 + (area.2 - box_w - 16.0).max(0.0) * fx;
        let y = area.1 + 8.0 + (area.3 - box_h - 16.0).max(0.0) * fy;
        let score = points
            .iter()
            .filter(|&&(px, py)| px >= x && px <= x + box_w && py >= y && py <= y + box_h)
            .count() as f64;
        if score < best_score {
            best_score = score;
            best = (fx, fy);
        }
    }
    best
}

fn legend_svg(
    entries: &[LegendEntry],
    legend: &Legend,
    area: (f64, f64, f64, f64),
    dpi: f64,
    fg: RGBAColor,
    panels: &[Panel],
) -> String {
    if entries.is_empty() {
        return String::new();
    }
    let (area_x, area_y, area_w, area_h) = area;
    let fs = legend.fontsize.max(6.0) * dpi / 72.0;
    let row_h = fs * 1.6;
    let cols = legend.ncol.max(1);
    let rows = entries.len().div_ceil(cols);
    let widest = entries
        .iter()
        .map(|entry| crate::fonts::text_width(&entry.label, fs))
        .fold(0.0, f64::max);
    let mut col_w = widest + 44.0;
    let mut box_w = col_w * cols as f64 + 12.0;
    if box_w > area_w && area_w > 0.0 {
        box_w = area_w;
        col_w = ((box_w - 12.0) / cols as f64).max(1.0);
    }
    let title_fs = legend.title_fontsize.max(6.0) * dpi / 72.0;
    let title_h = if legend.title.is_empty() {
        0.0
    } else {
        title_fs * 1.5
    };
    let box_h = row_h * rows as f64 + title_h + 12.0;
    let (mut x, mut y) = if let Some((ax, ay)) = legend.anchor {
        (
            area_x + ax * area_w - if ax > 0.5 { box_w } else { 0.0 },
            area_y + (1.0 - ay) * area_h - if ay > 0.5 { box_h } else { 0.0 },
        )
    } else {
        let (fx, fy) = match legend.loc.trim().to_ascii_lowercase().as_str() {
            "best" => best_legend_position(area, box_w, box_h, panels),
            "upper left" => (0.0, 0.0),
            "lower left" => (0.0, 1.0),
            "lower right" => (1.0, 1.0),
            "center" => (0.5, 0.5),
            "center left" => (0.0, 0.5),
            "center right" | "right" => (1.0, 0.5),
            "upper center" => (0.5, 0.0),
            "lower center" => (0.5, 1.0),
            _ => (1.0, 0.0),
        };
        (
            area_x + 8.0 + (area_w - box_w - 16.0).max(0.0) * fx,
            area_y + 8.0 + (area_h - box_h - 16.0).max(0.0) * fy,
        )
    };
    x = x.clamp(area_x, (area_x + area_w - box_w).max(area_x));
    y = y.clamp(area_y, (area_y + area_h - box_h).max(area_y));
    let mut out = String::new();
    if legend.frameon {
        let radius = (fs * 0.5).clamp(3.0, 12.0);
        out.push_str(&legend_frame_svg(x, y, box_w, box_h, radius));
    }
    if !legend.title.is_empty() {
        out.push_str(&svg_text_element(
            x + box_w / 2.0,
            y + 4.0 + title_fs * 0.5,
            &legend.title,
            fg,
            title_fs,
            "center",
            "center",
            0.0,
            &legend.family,
        ));
    }
    for (i, entry) in entries.iter().enumerate() {
        let col_index = i / rows;
        let row = i % rows;
        let cx = x + 6.0 + col_index as f64 * col_w;
        let cy = y + 6.0 + title_h + row as f64 * row_h + row_h / 2.0;
        match &entry.swatch {
            LegendSwatch::Line(c, w, dash) => {
                out.push_str(&legend_line_svg(cx, cy, *c, *w, *dash));
            }
            LegendSwatch::LineMarker(c, w, dash, marker) => {
                out.push_str(&legend_line_svg(cx, cy, *c, *w, *dash));
                out.push_str(&legend_marker_svg(cx, cy, *c, *marker));
            }
            LegendSwatch::Marker(c, marker) => {
                out.push_str(&legend_marker_svg(cx, cy, *c, *marker));
            }
            LegendSwatch::Rect(c) | LegendSwatch::Collection(c) => {
                out.push_str(&format!(
                    "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"20\" height=\"10\" fill=\"{}\"/>\n",
                    cx,
                    cy - 5.0,
                    css_color(*c)
                ));
            }
        }
        out.push_str(&svg_text_element(
            cx + 28.0,
            cy,
            &entry.label,
            fg,
            fs,
            "left",
            "center",
            0.0,
            &legend.family,
        ));
    }
    out
}

fn figure_legend_svg(
    size: (u32, u32),
    legend: &Legend,
    panels: &[Panel],
    dpi: f64,
    fg: RGBAColor,
) -> String {
    let mut entries: Vec<LegendEntry> = panels.iter().flat_map(collect_legend_entries).collect();
    legend_rows(&mut entries, legend);
    legend_svg(
        &entries,
        legend,
        (0.0, 0.0, size.0 as f64, size.1 as f64),
        dpi,
        fg,
        panels,
    )
}

fn background_svg(size: (u32, u32), background: Option<RGBAColor>) -> String {
    match background {
        Some(c) => format!(
            "<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"{}\"/>\n",
            size.0,
            size.1,
            css_color(c)
        ),
        None => String::new(),
    }
}

struct RuvizPanelCache {
    entries: HashMap<String, Arc<(String, String)>>,
    bytes: usize,
}

impl RuvizPanelCache {
    const MAX_BYTES: usize = 64 * 1024 * 1024;
    const MAX_ENTRIES: usize = 256;

    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            bytes: 0,
        }
    }

    fn get(&self, key: &str) -> Option<Arc<(String, String)>> {
        self.entries.get(key).cloned()
    }

    fn insert(&mut self, key: String, body: String, texts: String) {
        let bytes = body.len() + texts.len();
        if bytes > Self::MAX_BYTES {
            return;
        }
        if self.bytes.saturating_add(bytes) > Self::MAX_BYTES
            || self.entries.len() >= Self::MAX_ENTRIES
        {
            self.entries.clear();
            self.bytes = 0;
        }
        self.bytes += bytes;
        self.entries.insert(key, Arc::new((body, texts)));
    }
}

static RUVIZ_PANEL_CACHE: OnceLock<Mutex<RuvizPanelCache>> = OnceLock::new();

#[allow(clippy::too_many_arguments)]
fn cached_panel_svg(
    p: &Panel,
    width: u32,
    height: u32,
    size: (u32, u32),
    panel_index: usize,
    offset: (f64, f64),
    dpi: f64,
) -> Result<Arc<(String, String)>, String> {
    if p.cache_key.is_empty() {
        let (body, texts) = render_panel_svg(p, width, height, size, panel_index, offset)?;
        return Ok(Arc::new((body, texts)));
    }
    let key = format!(
        "{}:{}x{}:{}x{}:{}:{}:{}:{:x}",
        p.cache_key,
        width,
        height,
        size.0,
        size.1,
        panel_index,
        offset.0,
        offset.1,
        dpi.to_bits()
    );
    let cache = RUVIZ_PANEL_CACHE.get_or_init(|| Mutex::new(RuvizPanelCache::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&key) {
            return Ok(hit);
        }
    }
    let (body, texts) = render_panel_svg(p, width, height, size, panel_index, offset)?;
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, body.clone(), texts.clone());
    }
    Ok(Arc::new((body, texts)))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_svg(
    size: (u32, u32),
    grid: (usize, usize),
    panels: &[Panel],
    figure_images: &[FigureImage],
    background: Option<RGBAColor>,
    decorations: FigureDecorations<'_>,
    output: RenderOutput,
) -> Result<(String, Option<Bbox>), String> {
    crate::fonts::register_ruviz_fonts();
    let dpi = output.dpi.max(1.0);
    let top_pad = decorations
        .suptitle
        .as_ref()
        .map(|s| (s.size.max(6.0) * dpi / 72.0 * 1.6).round() as i32 + 8)
        .unwrap_or(0);

    let mut panel_svg = String::new();
    let mut panel_text_svg = String::new();
    for (panel_index, p) in panels.iter().enumerate() {
        let Some((x, y, w, h)) = panel_rect(size, grid, p, top_pad) else {
            return Err("subplot index out of range".into());
        };
        let panel = cached_panel_svg(p, w, h, size, panel_index, (x as f64, y as f64), dpi)?;
        let (transformed, texts) = panel.as_ref();
        let _ = writeln!(
            panel_svg,
            "<g transform=\"translate({x} {y})\">{transformed}</g>"
        );
        panel_text_svg.push_str(texts);
    }

    let images = figure_images_fragment(size, figure_images)?;
    let deco = if decorations.is_empty() {
        String::new()
    } else {
        let mut out = decoration_svg(size, &decorations, dpi);
        if let Some(legend) = decorations.legend {
            let fg = RGBAColor(0, 0, 0, 1.0);
            out.push_str(&figure_legend_svg(size, legend, panels, dpi, fg));
        }
        out
    };

    let mut body = String::with_capacity(panel_svg.len() + images.len() + deco.len() + 256);
    if !output.tight_bounds {
        body.push_str(&background_svg(size, background));
    }
    body.push_str(&images);
    body.push_str(&panel_svg);
    body.push_str(&panel_text_svg);
    body.push_str(&deco);

    let mut svg = format!(
        "<svg width=\"{}\" height=\"{}\" \
         xmlns=\"http://www.w3.org/2000/svg\">{}\n</svg>\n",
        size.0, size.1, body
    );
    let bounds = if output.tight_bounds {
        svg_bounds(&svg, size)
    } else {
        None
    };
    if output.tight_bounds && background.is_some() {
        let bg = background_svg(size, background);
        let root_end = svg
            .find("<svg")
            .and_then(|start| svg[start..].find('>').map(|end| start + end + 1))
            .ok_or("rendered SVG has no root tag")?;
        svg.insert_str(root_end, &bg);
    }
    let svg = hex_svg_colors(&svg);
    Ok((svg, bounds))
}
