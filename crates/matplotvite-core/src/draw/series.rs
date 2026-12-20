//! Line series, error bars and scatter markers.

use super::markers::{draw_marker, draw_marker_raster, marker_radius, MAX_MARKER_RADIUS};
use super::polyline::{
    clip_polyline, draw_dashed, draw_projected_caps, draw_solid_polyline, has_sharp_join,
    simplify_polyline,
};
use super::*;

/// Draw line series, their raster marker layer, error bars and scatter points.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_series_section<'a, DB, FX, FY>(
    area: &DrawingArea<DB, plotters::coord::Shift>,
    chart: &mut ChartContext<'a, DB, Cartesian2d<RangedCoordf64, RangedCoordf64>>,
    p: &Panel,
    tx: &FX,
    ty: &FY,
    entries: &mut Vec<LegendEntry>,
    raster_scatter: bool,
    overlays: &mut Vec<String>,
    dpi: f64,
) -> Result<(), Box<dyn std::error::Error>>
where
    DB: DrawingBackend + 'a,
    DB::ErrorType: 'static,
    FX: Fn(f64) -> f64,
    FY: Fn(f64) -> f64,
{
    let marker_total = p
        .series
        .iter()
        .filter(|s| !s.marker.is_none() && s.markersize > 0.0)
        .map(|s| s.x.as_array().len().min(s.y.as_array().len()))
        .sum::<usize>();
    let series_base = area.get_base_pixel();
    let mut series_marker_layer = if raster_scatter && marker_total >= 4096 {
        let (w, h) = area.dim_in_pixel();
        tiny_skia::Pixmap::new(w.max(1), h.max(1))
    } else {
        None
    };
    for s in &p.series {
        if !s.gid.is_empty() {
            draw_gid_marker(area, &s.gid, true)?;
        }
        let base = area.get_base_pixel();
        let xs = s.x.as_array();
        let ys = s.y.as_array();
        let n = xs.len().min(ys.len());
        let step = s.drawstyle.is_step();
        let pts: Vec<(f64, f64)> = if n > 2000 && !step {
            // Pixel-column decimation straight from the arrays: no 1M-point
            // intermediate, and the drawn path is visually unchanged.
            let chart_area = chart.plotting_area();
            simplify_polyline(
                n,
                |i| (tx(xs[i]), ty(ys[i])),
                |p| {
                    let (x, y) = chart_area.map_coordinate(p);
                    (x as f64, y as f64)
                },
            )
        } else {
            // Step drawstyles insert the corner points instead of a diagonal.
            let mut pts = Vec::with_capacity(n * 2);
            for i in 0..n {
                pts.push((tx(xs[i]), ty(ys[i])));
                if i + 1 < n {
                    match s.drawstyle {
                        DrawStyle::StepsPost => pts.push((tx(xs[i + 1]), ty(ys[i]))),
                        DrawStyle::StepsPre => pts.push((tx(xs[i]), ty(ys[i + 1]))),
                        DrawStyle::StepsMid => {
                            let mid = tx((xs[i] + xs[i + 1]) / 2.0);
                            pts.push((mid, ty(ys[i])));
                            pts.push((mid, ty(ys[i + 1])));
                        }
                        DrawStyle::Normal => {}
                    }
                }
            }
            pts
        };
        let width = s.linewidth.max(1.0).round() as u32;
        let col = match s.alpha {
            Some(a) => s.color.rgba().mix(a.clamp(0.0, 1.0)),
            None => s.color.rgba().mix(1.0),
        };
        if s.linestyle.is_hidden() {
            if !s.label.is_empty() && !s.marker.is_none() {
                entries.push(LegendEntry {
                    label: s.label.clone(),
                    swatch: LegendSwatch::Marker(col, s.marker),
                    key: s.key,
                });
            }
        } else if s.linestyle.is_dashed() {
            let lw = s.linewidth.max(1.0);
            // Matplotlib scales its dash sequences by line width.
            // Dash lengths are in points: convert them to pixels like Matplotlib.
            let px_per_pt = dpi / 72.0;
            let dash_pattern: Vec<f64> = s
                .linestyle
                .scaled_dash(lw)
                .unwrap_or_else(|| vec![lw * 3.7, lw * 1.6])
                .into_iter()
                .map(|value| value * px_per_pt)
                .collect();
            let dash_offset = s.linestyle.scaled_dash_offset(lw) * px_per_pt;
            let (px, clip) = {
                let chart_area = chart.plotting_area();
                let (xr, yr) = chart_area.get_pixel_range();
                let px: Vec<(i32, i32)> = pts
                    .iter()
                    .map(|p| {
                        let (x, y) = chart_area.map_coordinate(p);
                        (x - base.0, y - base.1)
                    })
                    .collect();
                (
                    px,
                    (
                        (xr.start - base.0) as f64,
                        (xr.end - base.0) as f64,
                        (yr.start - base.1) as f64,
                        (yr.end - base.1) as f64,
                    ),
                )
            };
            for run in clip_polyline(&px, clip) {
                draw_dashed(area, &run, col, width, &dash_pattern, dash_offset)?;
            }
            if !s.label.is_empty() {
                entries.push(LegendEntry {
                    label: s.label.clone(),
                    key: s.key,
                    swatch: if s.marker.is_none() {
                        LegendSwatch::Line(col, width, Some(dash_pattern))
                    } else {
                        LegendSwatch::LineMarker(col, width, Some(dash_pattern), s.marker)
                    },
                });
            }
        } else {
            let (px, clip) = {
                let chart_area = chart.plotting_area();
                let (xr, yr) = chart_area.get_pixel_range();
                let px: Vec<(i32, i32)> = pts
                    .iter()
                    .map(|p| {
                        let (x, y) = chart_area.map_coordinate(p);
                        (x - base.0, y - base.1)
                    })
                    .collect();
                (
                    px,
                    (
                        (xr.start - base.0) as f64,
                        (xr.end - base.0) as f64,
                        (yr.start - base.1) as f64,
                        (yr.end - base.1) as f64,
                    ),
                )
            };
            // Caps belong to the data ends only: a run cut by the axes must stop
            // flush at the spine rather than growing half a line width past it.
            for run in clip_polyline(&px, clip) {
                let caps = (
                    px.first() == Some(&run[0]),
                    px.last() == Some(&run[run.len() - 1]),
                );
                if has_sharp_join(&run, width) {
                    draw_solid_polyline(area, &run, col, width)?;
                } else {
                    area.draw(&PathElement::new(run.clone(), col.stroke_width(width)))?;
                }
                draw_projected_caps(area, &run, col, width, caps)?;
            }
            if !s.label.is_empty() {
                entries.push(LegendEntry {
                    label: s.label.clone(),
                    key: s.key,
                    swatch: if s.marker.is_none() {
                        LegendSwatch::Line(col, width, None)
                    } else {
                        LegendSwatch::LineMarker(col, width, None, s.marker)
                    },
                });
            }
        }
        if !s.marker.is_none() && s.markersize > 0.0 {
            let stroked = s.marker.is_stroked();
            let (fill_color, edge_color) = if stroked {
                let c = s.mec.unwrap_or(s.color);
                (c, c)
            } else {
                (s.mfc.unwrap_or(s.color), s.mec.unwrap_or(s.color))
            };
            let shade = |c: crate::color::Color| match s.alpha {
                Some(a) => c.rgba().mix(a.clamp(0.0, 1.0)),
                None => c.rgba().mix(1.0),
            };
            let (fill, edge) = (shade(fill_color), shade(edge_color));
            let r = marker_radius(s.markersize * s.markersize);
            let stroke = s.mew.max(1.0).round() as u32;
            let chart_area = chart.plotting_area();
            let (clip_x, clip_y) = chart_area.get_pixel_range();
            for (xv, yv) in xs.iter().zip(ys.iter()) {
                let (px, py) = chart_area.map_coordinate(&(tx(*xv), ty(*yv)));
                // Markers outside the axes are clipped away like the line is.
                if !clip_x.contains(&px) || !clip_y.contains(&py) {
                    continue;
                }
                if let Some(layer) = series_marker_layer.as_mut() {
                    draw_marker_raster(
                        layer,
                        series_base,
                        (px, py),
                        r,
                        fill,
                        edge,
                        stroke,
                        s.marker,
                    );
                } else {
                    draw_marker(area, base, (px, py), r, fill, edge, stroke, s.marker)?;
                }
            }
        }
        if !s.gid.is_empty() {
            draw_gid_marker(area, &s.gid, false)?;
        }
    }
    if let Some(layer) = series_marker_layer {
        let (w, h) = area.dim_in_pixel();
        let png = crate::export::encode_png(&layer, PngCompression::Fast, false)
            .map_err(|e| e.to_string())?;
        overlays.push(format!(
            "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" \
         preserveAspectRatio=\"none\" href=\"data:image/png;base64,{}\"/>",
            series_base.0,
            series_base.1,
            w,
            h,
            base64(&png)
        ));
    }
    // Error bars: one segment per point plus optional caps, in canvas pixels.
    {
        let chart_area = chart.plotting_area();
        let base = area.get_base_pixel();
        for (x, y, ylo, yhi, xlo, xhi, c, cap) in &p.errors {
            let col = c.rgba();
            let cap = cap.round().max(0.0) as i32;
            let (ya, yb) = (ylo.as_array(), yhi.as_array());
            let (xa, xb) = (xlo.as_array(), xhi.as_array());
            let (xs_v, ys_v) = (x.as_array(), y.as_array());
            let yz = ya.iter().zip(yb.iter());
            let xz = xa.iter().zip(xb.iter());
            let it = xs_v.iter().zip(ys_v.iter());
            for ((xv, yv), ((lo, hi), (xl, xh))) in it.zip(yz.zip(xz)) {
                let (cx, cy) = chart_area.map_coordinate(&(tx(*xv), ty(*yv)));
                let (cx, cy) = (cx - base.0, cy - base.1);
                if *lo > 0.0 || *hi > 0.0 {
                    let (_, yt) = chart_area.map_coordinate(&(tx(*xv), ty(*yv + *hi)));
                    let (_, yb) = chart_area.map_coordinate(&(tx(*xv), ty(*yv - *lo)));
                    let (yt, yb) = (yt - base.1, yb - base.1);
                    area.draw(&PathElement::new(
                        vec![(cx, yt), (cx, yb)],
                        col.stroke_width(1),
                    ))?;
                    if cap > 0 {
                        for yc in [yt, yb] {
                            area.draw(&PathElement::new(
                                vec![(cx - cap, yc), (cx + cap, yc)],
                                col.stroke_width(1),
                            ))?;
                        }
                    }
                }
                if *xl > 0.0 || *xh > 0.0 {
                    let (xl_px, _) = chart_area.map_coordinate(&(tx(*xv - *xl), ty(*yv)));
                    let (xr_px, _) = chart_area.map_coordinate(&(tx(*xv + *xh), ty(*yv)));
                    let (xl_px, xr_px) = (xl_px - base.0, xr_px - base.0);
                    area.draw(&PathElement::new(
                        vec![(xl_px, cy), (xr_px, cy)],
                        col.stroke_width(1),
                    ))?;
                    if cap > 0 {
                        for xc in [xl_px, xr_px] {
                            area.draw(&PathElement::new(
                                vec![(xc, cy - cap), (xc, cy + cap)],
                                col.stroke_width(1),
                            ))?;
                        }
                    }
                }
            }
        }
    }
    // Scatter markers: per-point size and colour, so they bypass PointSeries.
    {
        let chart_area = chart.plotting_area();
        let base = area.get_base_pixel();
        let mut legend_scatter: Vec<(String, RGBAColor, Marker, u32)> = Vec::new();
        // Any raster scatter benefits from the layer: tiny_skia keeps the
        // fractional radius and anti-aliases the marker edge, which the
        // integer plotters circles cannot do.
        let mut marker_layer = if raster_scatter {
            let (w, h) = area.dim_in_pixel();
            // Falling back to per-point elements is better than failing a save.
            tiny_skia::Pixmap::new(w.max(1), h.max(1))
        } else {
            None
        };
        for sc in &p.scatter {
            let xs = sc.x.as_array();
            let ys = sc.y.as_array();
            let sizes = sc.sizes.as_array();
            let values = sc.values.as_ref().map(|v| v.as_array());
            let (cmin, cmax) = sc.clim.unwrap_or_else(|| match &values {
                Some(v) => range(v.iter().copied()),
                None => (0.0, 1.0),
            });
            let alpha = sc.alpha.clamp(0.0, 1.0);
            for i in 0..xs.len().min(ys.len()) {
                let (cx, cy) = chart_area.map_coordinate(&(tx(xs[i]), ty(ys[i])));
                // matplotlib's `s` is an area in points^2; ~1.39 px/pt at 100 dpi.
                let sz = sizes
                    .get(i)
                    .or_else(|| sizes.first())
                    .copied()
                    .unwrap_or(36.0)
                    .max(0.0);
                // Fill diameter sqrt(s) pt plus a 1 px edge: matplotlib's D is
                // 1.39 * (sqrt(s) + 1) px.
                let r = (sz.sqrt() * 0.695 + 0.35).clamp(0.5, MAX_MARKER_RADIUS);
                let col = if !sc.colors.is_empty() {
                    sc.colors[i % sc.colors.len()].rgba()
                } else if let Some(v) = &values {
                    let t = if cmax > cmin {
                        ((v[i] - cmin) / (cmax - cmin)).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    let c = sc.cmap.sample(t);
                    RGBAColor(c[0], c[1], c[2], 1.0)
                } else {
                    RGBAColor(31, 119, 180, 1.0)
                };
                let col = col.mix(alpha);
                if let Some(layer) = marker_layer.as_mut() {
                    draw_marker_raster(layer, base, (cx, cy), r, col, col, 1, sc.marker);
                } else {
                    draw_marker(area, base, (cx, cy), r, col, col, 1, sc.marker)?;
                }
            }
            if !sc.label.is_empty() {
                let icon = if sc.colors.is_empty() {
                    RGBAColor(31, 119, 180, 1.0)
                } else {
                    sc.colors[0].rgba()
                };
                legend_scatter.push((sc.label.clone(), icon.mix(alpha), sc.marker, sc.key));
            }
        }
        if let Some(layer) = marker_layer {
            let (w, h) = area.dim_in_pixel();
            let png = crate::export::encode_png(&layer, PngCompression::Fast, false)
                .map_err(|e| e.to_string())?;
            overlays.push(format!(
                "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" \
             preserveAspectRatio=\"none\" href=\"data:image/png;base64,{}\"/>",
                base.0,
                base.1,
                w,
                h,
                base64(&png)
            ));
        }
        // Registered once the plotting-area borrow is released.
        for (label, col, marker, key) in legend_scatter {
            entries.push(LegendEntry {
                label: label.clone(),
                swatch: LegendSwatch::Marker(col, marker),
                key,
            });
        }
    }
    Ok(())
}
