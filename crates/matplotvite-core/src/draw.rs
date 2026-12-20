use plotters::coord::types::RangedCoordf64;
use plotters::prelude::*;
use plotters::style::text_anchor::{HPos, Pos, VPos};
use plotters::style::IntoFont;

use crate::color::{color, RGBAColor};
use crate::image::{base64, image_png_for_size, image_rgb};
use crate::layout::{aspect_datalim, auto_ticks, axis_bounds, panel_ranges, range, tick_target};
use crate::model::{
    DrawStyle, LegendEntry, LegendSwatch, Marker, OwnedArray1, Panel, PngCompression,
};

use crate::scale::{asinh_scale, logit, symlog};

mod axes;
mod bars;
mod collection;
mod colorbar;
mod contour;
mod image;
mod legend;
mod markers;
mod polyline;
mod quiver;
mod series;
mod text;
pub use text::draw_label;
mod ticks;

/// Plotters' SVG backend divides text sizes by 1.24; matplotlib sizes are
/// points at `dpi`. Convert once so both land on the same pixel size.
pub fn text_px(size: f64, dpi: f64) -> f64 {
    size * dpi.max(1.0) / 72.0 * 1.24
}

#[allow(clippy::too_many_arguments)]
fn hex_encode(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(text.len() * 2);
    for byte in text.bytes() {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Mark the start or end of an artist carrying an SVG `gid`. The exporter
/// turns these text elements into `<g id="...">` / `</g>` after drawing, since
/// plotters' SVG backend has no hook for raw attributes.
pub fn draw_gid_marker<DB: DrawingBackend>(
    area: &DrawingArea<DB, plotters::coord::Shift>,
    gid: &str,
    opening: bool,
) -> Result<(), Box<dyn std::error::Error>>
where
    DB::ErrorType: 'static,
{
    let marker = format!(
        "__matplotvite_gid_{}_{}__",
        if opening { 'o' } else { 'c' },
        hex_encode(gid)
    );
    area.draw(&Text::new(marker, (0, 0), ("sans-serif", 1u32).into_font()))?;
    Ok(())
}

/// Draw the figure-level legend: one box over the whole canvas, built from the
/// rows every panel collected while it drew.
pub(crate) fn draw_figure_legend<DB: DrawingBackend>(
    area: &DrawingArea<DB, plotters::coord::Shift>,
    rect: (i32, i32, i32, i32),
    entries: &[LegendEntry],
    legend: &crate::model::Legend,
    text: RGBAColor,
    dpi: f64,
) -> Result<(), Box<dyn std::error::Error>>
where
    DB::ErrorType: 'static,
{
    legend::draw_figure_legend(area, rect, entries, legend, text, dpi)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_panel<DB: DrawingBackend>(
    area: &DrawingArea<DB, plotters::coord::Shift>,
    p: &Panel,
    overlays: &mut Vec<String>,
    twin_gap_px: i32,
    raster_scatter: bool,
    draw_images: bool,
    dpi: f64,
    line_scale: f64,
) -> Result<Vec<LegendEntry>, Box<dyn std::error::Error>>
where
    DB::ErrorType: 'static,
{
    let colorbar = p.colorbar.as_ref();
    let colorbar_horizontal = colorbar.map(|item| item.7 == "horizontal").unwrap_or(false);
    let fg = p
        .foreground
        .map(|c| c.rgba())
        .unwrap_or_else(|| color("#000000"));
    let twin_reserve = p.twin_reserve.as_str();
    let (mut x0, mut x1, mut y0, mut y1) = panel_ranges(p);
    // Log axes are laid out in log10 space: the ranges and every mapped point are
    // transformed, and the tick labels are converted back to powers of ten.
    let base = if p.log_base > 1.0 { p.log_base } else { 10.0 };
    let tx = |v: f64| {
        if p.x.log {
            v.max(f64::MIN_POSITIVE).log(base)
        } else if p.x.symlog {
            symlog(v, p.x.symlog_linthresh, 10.0, 1.0)
        } else if p.x.logit {
            logit(v)
        } else if p.x.asinh {
            asinh_scale(v, p.x.asinh_linear_width)
        } else {
            v
        }
    };
    let ty = |v: f64| {
        if p.y.log {
            v.max(f64::MIN_POSITIVE).log(base)
        } else if p.y.symlog {
            symlog(v, p.y.symlog_linthresh, 10.0, 1.0)
        } else if p.y.logit {
            logit(v)
        } else if p.y.asinh {
            asinh_scale(v, p.y.asinh_linear_width)
        } else {
            v
        }
    };
    if p.x.log || p.x.symlog || p.x.logit || p.x.asinh {
        (x0, x1) = (tx(x0), tx(x1));
        if x1 <= x0 {
            x1 = x0 + 1.0;
        }
    }
    if p.y.log || p.y.symlog || p.y.logit || p.y.asinh {
        (y0, y1) = (ty(y0), ty(y1));
        if y1 <= y0 {
            y1 = y0 + 1.0;
        }
    }
    // Apply matplotlib's default 5% autoscale margin in the (possibly
    // log-transformed) coordinate space. Explicit limits bypass it unchanged.
    (x0, x1) = axis_bounds((x0, x1), p.x.lim.map(|(lo, hi)| (tx(lo), tx(hi))));
    (y0, y1) = axis_bounds((y0, y1), p.y.lim.map(|(lo, hi)| (ty(lo), ty(hi))));
    // A fixed aspect either shrinks the plotting box (matplotlib's
    // adjustable="box", the set_aspect/imshow default) or bends the data
    // limits so the box keeps its size (adjustable="datalim", chosen by
    // axis("equal")).
    let title_size = text_px(p.title_size.unwrap_or(12.0).max(6.0), dpi)
        .max(6.0)
        .round() as u32;
    let custom_legend = p.legend.show && p.legend.is_custom();
    let mut entries: Vec<LegendEntry> = Vec::new();
    // Exact plotting boxes from `bounds`/`plot_bounds`: left, bottom, right,
    // top insets in pixels inside the panel area. Plain subplots and
    // `add_axes` panels carry both, so the plot area keeps Matplotlib's
    // figure-fraction position instead of shrinking around its labels.
    let exact_plot = if p.colorbar.is_none() && p.twin_reserve.is_empty() {
        p.bounds
            .zip(p.plot_bounds)
            .and_then(|((bx, by, bw, bh), (px, py, pw, ph))| {
                let finite = [bx, by, bw, bh, px, py, pw, ph]
                    .iter()
                    .all(|v| v.is_finite());
                if !finite || bw <= 0.0 || bh <= 0.0 || pw <= 0.0 || ph <= 0.0 {
                    return None;
                }
                let (aw, ah) = area.dim_in_pixel();
                let scale_x = aw as f64 / bw;
                let scale_y = ah as f64 / bh;
                let left = ((px - bx) * scale_x).round().clamp(0.0, aw as f64) as u32;
                let right = (((bx + bw) - (px + pw)) * scale_x)
                    .round()
                    .clamp(0.0, aw as f64) as u32;
                let bottom = ((py - by) * scale_y).round().clamp(0.0, ah as f64) as u32;
                let top = (((by + bh) - (py + ph)) * scale_y)
                    .round()
                    .clamp(0.0, ah as f64) as u32;
                if left + right >= aw || bottom + top >= ah {
                    return None;
                }
                Some((left, bottom, right, top))
            })
    } else {
        None
    };
    let plot_exact = exact_plot.is_some();
    let exact_axes = p.axes_bounds && !plot_exact;
    // Fixed margins at 25 px + 45 px label bands only fit tall panels. On a
    // short subplot row they consume the whole cell, leaving a few pixels for
    // the data (Matplotlib budgets these margins as a fraction of the axes).
    let panel_h = area.dim_in_pixel().1 as f64;
    let margin = (panel_h / 10.0).clamp(4.0, 25.0).round() as u32;
    let xs_for_grid: Vec<f64> = match &p.ticks.xticks {
        Some(values) => values.iter().map(|&v| tx(v)).collect(),
        None => auto_ticks(x0, x1, p.x.log),
    };
    let ys_for_grid: Vec<f64> = match &p.ticks.yticks {
        Some(values) => values.iter().map(|&v| ty(v)).collect(),
        None => auto_ticks(y0, y1, p.y.log),
    };
    let ys_for_labels = &ys_for_grid;
    let ylabels: Vec<String> = match (&p.ticks.yticklabels, &p.ticks.yticks) {
        (Some(labels), Some(_)) => (0..ys_for_labels.len())
            .map(|i| labels.get(i).cloned().unwrap_or_default())
            .collect(),
        _ => {
            let format = ticks::tick_format(ys_for_labels);
            ys_for_labels
                .iter()
                .map(|v| {
                    if p.y.log {
                        ticks::log_label(*v, base)
                    } else {
                        ticks::tick_label(*v, format)
                    }
                })
                .collect()
        }
    };
    let desc_size = text_px(
        p.x.label_size
            .unwrap_or(10.0)
            .max(p.y.label_size.unwrap_or(10.0))
            .max(6.0),
        dpi,
    )
    .round() as u32;
    // The tick-label band and the axis description share `label_area`. Measure
    // the actual tick strings so a large `labelsize` reserves room for both
    // instead of drawing the axis label on top of the tick labels.
    let tick_px = text_px(
        p.ticks
            .xstyle
            .labelsize
            .max(p.ticks.ystyle.labelsize)
            .max(6.0),
        dpi,
    );
    let y_tick_width = ylabels
        .iter()
        .map(|label| crate::fonts::text_width(label, tick_px))
        .fold(0.0, f64::max);
    let x_desc_pad = if p.x.label.is_empty() {
        0.0
    } else {
        desc_size as f64 + 6.0
    };
    let y_desc_pad = if p.y.label.is_empty() {
        0.0
    } else {
        desc_size as f64 + 6.0
    };
    let max_label_w = (area.dim_in_pixel().0 as f64 * 0.45).max(40.0);
    let max_label_h = (panel_h * 0.45).max(30.0);
    let y_label_area = (y_tick_width + y_desc_pad + 6.0)
        .max(40.0)
        .min(max_label_w)
        .round() as u32;
    // Exact boxes still need room for their axis descriptions beside the tick
    // labels; `_render_bounds` reserves the same extra band outside the rect.
    let (x_label_area, y_label_area) = if let Some((left, bottom, _, _)) = exact_plot {
        (bottom, left)
    } else if exact_axes {
        (
            30 + x_desc_pad.round() as u32,
            40 + y_desc_pad.round() as u32,
        )
    } else {
        (
            (tick_px * 1.15 + x_desc_pad + 6.0)
                .max(30.0)
                .min(max_label_h)
                .round() as u32,
            y_label_area,
        )
    };
    let shrunk_area;
    let mut builder = ChartBuilder::on(area);
    if let Some((_, _, right, top)) = exact_plot {
        builder.margin(0);
        builder.margin_right(right);
        builder.margin_top(top);
    } else if exact_axes {
        // `add_axes`/insets already include their label margins in `bounds`.
        // Keep the chart plotting area on the requested rectangle instead of
        // adding the normal panel margin a second time.
        builder.margin(0);
        builder.margin_right(25);
        builder.margin_top(25);
        if colorbar_horizontal {
            builder.margin_bottom(110);
        }
    } else {
        builder.margin(margin);
        if colorbar.is_some() {
            if colorbar_horizontal {
                builder.margin_bottom(110);
            } else {
                builder.margin_right(125);
            }
        } else if twin_reserve == "y" {
            builder.margin_right(10 + twin_gap_px);
        } else if twin_reserve == "x" {
            builder.margin_top(10 + twin_gap_px);
        }
    }
    // An equal-aspect panel may rebuild its chart after measuring the plotting
    // area. Leave the caption empty for that probe so it cannot be drawn twice.
    // An empty caption still reserves a title band in plotters, which shifts
    // untitled panels down and breaks axes-rectangle placement.
    if p.aspect.is_none() && !p.title.is_empty() && !exact_axes && !plot_exact {
        builder.caption(
            &p.title,
            (
                p.title_family.as_deref().unwrap_or(&p.font_family),
                title_size,
            )
                .into_font()
                .color(&fg),
        );
    }
    let mut chart = builder
        .x_label_area_size(x_label_area)
        .y_label_area_size(y_label_area)
        .build_cartesian_2d(x0..x1, y0..y1)?;
    if let Some(scale) = p.aspect {
        let (pw, ph) = chart.plotting_area().dim_in_pixel();
        let mut target: Option<DrawingArea<DB, plotters::coord::Shift>> = None;
        if pw > 8 && ph > 8 {
            if p.aspect_datalim {
                ((x0, x1), (y0, y1)) =
                    aspect_datalim((x0, x1), (y0, y1), scale, (pw as f64, ph as f64));
            } else {
                let ratio = (x1 - x0).abs() / (y1 - y0).abs() / scale;
                if ratio.is_finite() && ratio > 0.0 {
                    let mut dw = 0i32;
                    let mut dh = 0i32;
                    if pw as f64 / ph as f64 > ratio {
                        dw = (pw as f64 - ratio * ph as f64).round() as i32;
                    } else {
                        dh = (ph as f64 - pw as f64 / ratio).round() as i32;
                    }
                    if dw > 0 || dh > 0 {
                        // Shrinking the panel and rebuilding with the same
                        // margins centres the box. A plain `add_axes` panel is
                        // tight around its rectangle, so the box stays centred
                        // on the requested rectangle.
                        shrunk_area = area.margin(dh / 2, dh - dh / 2, dw / 2, dw - dw / 2);
                        target = Some(shrunk_area);
                    }
                }
            }
        }
        let mut rb = match &target {
            Some(a) => ChartBuilder::on(a),
            None => ChartBuilder::on(area),
        };
        // `add_axes`/insets already include their label margins in `bounds`, so
        // the aspect rebuild repeats their exact margins instead of adding the
        // normal panel margin a second time.
        if let Some((_, _, right, top)) = exact_plot {
            rb.margin(0);
            rb.margin_right(right);
            rb.margin_top(top);
        } else if exact_axes {
            rb.margin(0);
            rb.margin_right(25);
            rb.margin_top(25);
            if colorbar_horizontal {
                rb.margin_bottom(110);
            }
        } else {
            rb.margin(margin);
            if colorbar.is_some() {
                if colorbar_horizontal {
                    rb.margin_bottom(110);
                } else {
                    rb.margin_right(125);
                }
            } else if twin_reserve == "y" {
                rb.margin_right(10 + twin_gap_px);
            } else if twin_reserve == "x" {
                rb.margin_top(10 + twin_gap_px);
            }
        }
        // `add_axes` titles sit above the axes box and are drawn after the
        // chart, so they must not take a caption band here.
        if !p.title.is_empty() && !exact_axes && !plot_exact {
            rb.caption(
                &p.title,
                (
                    p.title_family.as_deref().unwrap_or(&p.font_family),
                    title_size,
                )
                    .into_font()
                    .color(&fg),
            );
        }
        chart = rb
            .x_label_area_size(x_label_area)
            .y_label_area_size(y_label_area)
            .build_cartesian_2d(x0..x1, y0..y1)?;
    }
    if let Some(fc) = p.facecolor {
        chart.plotting_area().fill(&fc.rgba())?;
    }
    axes::draw_axes(
        area,
        &mut chart,
        p,
        (x0, x1, y0, y1),
        desc_size,
        &xs_for_grid,
        &ys_for_grid,
        base,
        twin_gap_px,
        dpi,
        fg,
    )?;
    if (exact_axes || plot_exact) && !p.title.is_empty() {
        // `add_axes` titles sit above the requested axes box rather than
        // taking a caption band out of it.
        let base = area.get_base_pixel();
        let pa = chart.plotting_area();
        let tl = pa.map_coordinate(&(x0, y1));
        let br = pa.map_coordinate(&(x1, y0));
        draw_label(
            area,
            base,
            ((tl.0 + br.0) / 2 - base.0, tl.1 - base.1 - 6),
            &p.title,
            fg,
            title_size as f64,
            "center",
            "bottom",
            None,
            0.0,
            line_scale,
            p.title_family.as_deref().unwrap_or(&p.font_family),
        )?;
    }
    contour::draw_filled_contours(area, &chart, p, &tx, &ty)?;
    // Filled areas (`fill_between`/`fill`): closed data-space polygons.
    {
        let chart_area = chart.plotting_area();
        let base = area.get_base_pixel();
        let mut legend_bands: Vec<(String, RGBAColor, u32)> = Vec::new();
        for band in &p.bands {
            if !band.gid.is_empty() {
                draw_gid_marker(area, &band.gid, true)?;
            }
            'band: {
                let (xs, ys) = (band.x.as_array(), band.y.as_array());
                if xs.len() < 3 || xs.len() != ys.len() {
                    break 'band;
                }
                let alpha = band.alpha.unwrap_or(1.0).clamp(0.0, 1.0);
                let map = |x: f64, y: f64| {
                    let (px, py) = chart_area.map_coordinate(&(tx(x), ty(y)));
                    (px - base.0, py - base.1)
                };
                // Batched bands carry one closed ring and one RGB triple per cell;
                // hexbin uses this to avoid one Python dict per hexagon.
                if band.cells > 0
                    && band.cell_colors.len() == band.cells * 6
                    && xs.len() % band.cells == 0
                {
                    let per_cell = xs.len() / band.cells;
                    let parse = |h: &str| u8::from_str_radix(h, 16).unwrap_or(0);
                    for k in 0..band.cells {
                        let start = k * per_cell;
                        let pts: Vec<(i32, i32)> = (0..per_cell)
                            .map(|i| map(xs[start + i], ys[start + i]))
                            .collect();
                        let hex = &band.cell_colors[k * 6..k * 6 + 6];
                        let col =
                            RGBAColor(parse(&hex[0..2]), parse(&hex[2..4]), parse(&hex[4..6]), 1.0)
                                .mix(alpha);
                        // Matplotlib's hexbin uses edgecolors="face". Plotters'
                        // polygon ignores strokes, so grow each cell about its
                        // centre instead: adjacent fills overlap and the white
                        // antialiased seam between them disappears.
                        let n = pts.len() as f64;
                        let cx = pts.iter().map(|p| p.0 as f64).sum::<f64>() / n;
                        let cy = pts.iter().map(|p| p.1 as f64).sum::<f64>() / n;
                        let grown: Vec<(i32, i32)> = pts
                            .iter()
                            .map(|&(x, y)| {
                                let (dx, dy) = (x as f64 - cx, y as f64 - cy);
                                let len = (dx * dx + dy * dy).sqrt().max(1.0);
                                (
                                    (x as f64 + dx / len).round() as i32,
                                    (y as f64 + dy / len).round() as i32,
                                )
                            })
                            .collect();
                        area.draw(&Polygon::new(grown, col.filled()))?;
                    }
                    if !band.label.is_empty() {
                        let hex = &band.cell_colors[..6];
                        legend_bands.push((
                            band.label.clone(),
                            RGBAColor(parse(&hex[0..2]), parse(&hex[2..4]), parse(&hex[4..6]), 1.0)
                                .mix(alpha),
                            band.key,
                        ));
                    }
                    break 'band;
                }
                let pts: Vec<(i32, i32)> =
                    xs.iter().zip(ys.iter()).map(|(x, y)| map(*x, *y)).collect();
                let col = band.color.rgba().mix(alpha);
                area.draw(&Polygon::new(pts, col.filled()))?;
                if !band.label.is_empty() {
                    legend_bands.push((band.label.clone(), col, band.key));
                }
            }
            if !band.gid.is_empty() {
                draw_gid_marker(area, &band.gid, false)?;
            }
        }
        for (label, col, key) in legend_bands {
            entries.push(LegendEntry {
                label: label.clone(),
                swatch: LegendSwatch::Collection(col),
                key,
            });
        }
    }
    bars::draw_bars_section(area, &chart, p, &tx, &ty, &mut entries)?;
    collection::draw_collection_section(
        area,
        &chart,
        p,
        &tx,
        &ty,
        &mut entries,
        raster_scatter,
        overlays,
    )?;
    series::draw_series_section(
        area,
        &mut chart,
        p,
        &tx,
        &ty,
        &mut entries,
        raster_scatter,
        overlays,
        dpi,
    )?;
    contour::draw_line_contours(area, &chart, p, &tx, &ty)?;
    quiver::draw_quiver_section(area, &chart, p, &tx, &ty, x0, x1, y0, y1, dpi)?;
    text::draw_text_section(area, &chart, p, &tx, &ty, line_scale, dpi)?;
    image::draw_panel_images(
        area,
        &chart,
        p,
        tx,
        ty,
        area.get_base_pixel(),
        draw_images,
        overlays,
    )?;
    // A figure-level legend lists these rows, so keep them before the panel's
    // own legend filters and relabels them.
    let collected = entries.clone();
    legend::draw_legend_section(
        area,
        &mut chart,
        p,
        &mut entries,
        &tx,
        &ty,
        x0,
        x1,
        y0,
        y1,
        fg,
        dpi,
        custom_legend,
    )?;
    if let Some((
        cmap,
        vmin,
        vmax,
        label,
        log,
        limits,
        base,
        orientation,
        extend,
        extendrect,
        extendfrac,
        hide_tick_labels,
    )) = colorbar
    {
        let origin = area.get_base_pixel();
        let pa = chart.plotting_area();
        let tl = pa.map_coordinate(&(x0, y1));
        let br = pa.map_coordinate(&(x1, y0));
        colorbar::draw_colorbar(
            area,
            (
                tl.0 - origin.0,
                tl.1 - origin.1,
                br.0 - origin.0,
                br.1 - origin.1,
            ),
            *cmap,
            *vmin,
            *vmax,
            label,
            *log,
            *limits,
            *base,
            orientation,
            extend,
            *extendrect,
            *extendfrac,
            *hide_tick_labels,
            line_scale,
            p.font_family.as_str(),
        )?;
    }
    Ok(collected)
}
