//! ruviz `Plot` builders: one `add_*` helper per panel artist.

use super::*;

pub(super) fn base_plot(
    p: &Panel,
    width: u32,
    height: u32,
    figure_size: (u32, u32),
    manual: Option<&ManualAxes>,
    render_size: (u32, u32),
    draw_title: bool,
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
    // ruviz floors its own dpi at 72, so below that it draws a canvas larger
    // than the pixel size we ask for. Render at the floor and keep the size in
    // inches the same, so the canvas stays render_w x render_h pixels.
    let render_dpi = dpi.max(72.0);
    let (render_w, render_h) = render_size;
    let mut plot = Plot::new();
    let margins = if uses_exact_plot(p) {
        plot_bounds_margins(p).or_else(|| panel_margins(p, width, height, figure_size))
    } else {
        panel_margins(p, width, height, figure_size)
    };
    if let Some(margins) = margins {
        plot = plot.plot_config(PlotConfig::builder().margins(margins).build());
    }
    plot = plot
        .size(
            render_w as f32 / render_dpi as f32,
            render_h as f32 / render_dpi as f32,
        )
        .dpi(render_dpi as u32);
    plot = plot
        .theme(theme.build())
        .grid(p.grid.show && !p.axis_off)
        .ticks(!p.axis_off)
        .font_family(panel_family)
        .font_size(base_size);
    if draw_title && !p.title.is_empty() && !uses_exact_plot(p) {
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
pub(super) const MAX_SVG_HEATMAP_CELLS: usize = 16_384;

/// Matplotlib's `auto`/`antialiased` rule: keep nearest sampling when the
/// image is upsampled by more than 3x or by an exact 1x/2x ratio on both axes,
/// otherwise filter it. Returns the size of the image in display pixels along
/// one axis.
fn image_display_span(spec: &AxisSpec, extent: (f64, f64), chart: (f64, f64), plot_px: f64) -> f64 {
    let map = |value: f64| ruviz_transform(spec, value);
    let span = match spec.lim {
        Some((low, high)) if low.is_finite() && high.is_finite() && low != high => {
            (map(high) - map(low)).abs()
        }
        _ => (chart.1 - chart.0).abs(),
    };
    let extent_span = (map(extent.1) - map(extent.0)).abs();
    if span > f64::EPSILON {
        extent_span / span * plot_px
    } else {
        plot_px
    }
}

/// Size of the image in display pixels, one entry per axis.
fn auto_display_size(
    p: &Panel,
    extent: (f64, f64, f64, f64),
    figure_size: (u32, u32),
    panel_size: (u32, u32),
) -> (f64, f64) {
    let plot_px = |fraction: Option<(f64, f64, f64, f64)>, full: u32, fallback: f64| {
        fraction
            .map(|b| full as f64 * b.2)
            .filter(|value| *value > 0.0)
            .unwrap_or(fallback)
    };
    let plot_w = plot_px(p.plot_bounds, figure_size.0, panel_size.0 as f64 * 0.775);
    let plot_h = plot_px(p.plot_bounds, figure_size.1, panel_size.1 as f64 * 0.775);
    let dispx = image_display_span(&p.x, (extent.0, extent.1), manual_axes(p).x.chart, plot_w);
    let dispy = image_display_span(&p.y, (extent.2, extent.3), manual_axes(p).y.chart, plot_h);
    (dispx, dispy)
}

/// Average an RGBA buffer down to `dw` x `dh` pixels with a box filter.
///
/// Matplotlib's `antialiased` filter averages the source pixels an output
/// pixel covers when the image is shrunk; nearest sampling would alias.
fn downsample_rgba(pixels: &[u8], w: usize, h: usize, dw: usize, dh: usize) -> Vec<u8> {
    let sx = w as f64 / dw as f64;
    let sy = h as f64 / dh as f64;
    let mut tmp = vec![0f64; dw * h * 4];
    for y in 0..h {
        for x in 0..dw {
            let x0 = x as f64 * sx;
            let x1 = x0 + sx;
            let mut sum = [0f64; 4];
            let mut total = 0f64;
            let mut i = x0.floor() as usize;
            while (i as f64) < x1 && i < w {
                let weight = ((i + 1) as f64).min(x1) - (i as f64).max(x0);
                if weight > 0.0 {
                    let base = (y * w + i) * 4;
                    for c in 0..4 {
                        sum[c] += f64::from(pixels[base + c]) * weight;
                    }
                    total += weight;
                }
                i += 1;
            }
            if total > 0.0 {
                for c in 0..4 {
                    tmp[(y * dw + x) * 4 + c] = sum[c] / total;
                }
            }
        }
    }
    let mut out = vec![0u8; dw * dh * 4];
    for y in 0..dh {
        let y0 = y as f64 * sy;
        let y1 = y0 + sy;
        let mut acc = vec![0f64; dw * 4];
        let mut total = 0f64;
        let mut j = y0.floor() as usize;
        while (j as f64) < y1 && j < h {
            let weight = ((j + 1) as f64).min(y1) - (j as f64).max(y0);
            if weight > 0.0 {
                for x in 0..dw * 4 {
                    acc[x] += tmp[j * dw * 4 + x] * weight;
                }
                total += weight;
            }
            j += 1;
        }
        for x in 0..dw * 4 {
            let value = if total > 0.0 { acc[x] / total } else { 0.0 };
            out[y * dw * 4 + x] = value.round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

fn auto_uses_nearest(
    p: &Panel,
    extent: (f64, f64, f64, f64),
    pixels: (usize, usize),
    figure_size: (u32, u32),
    panel_size: (u32, u32),
) -> bool {
    let (dispx, dispy) = auto_display_size(p, extent, figure_size, panel_size);
    let nearest_ratio = |disp: f64, count: usize| {
        let count = count as f64;
        disp > 3.0 * count || (disp - count).abs() < 0.5 || (disp - 2.0 * count).abs() < 0.5
    };
    nearest_ratio(dispx, pixels.0) && nearest_ratio(dispy, pixels.1)
}

pub(super) fn image_config(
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

pub(super) fn heatmap_config(extent: (f64, f64, f64, f64), inverted_y: bool) -> HeatmapConfig {
    HeatmapConfig::new()
        .extent(extent.0, extent.1, extent.2, extent.3)
        .origin(if inverted_y {
            HeatmapOrigin::Lower
        } else {
            HeatmapOrigin::Upper
        })
}

pub(super) fn add_images(
    mut plot: Plot,
    p: &Panel,
    figure_size: (u32, u32),
    panel_size: (u32, u32),
) -> Result<Plot, String> {
    for item in &p.images {
        let (data, cmap, vmin, vmax, extent, _origin_upper, opacity, interpolation) = item;
        let arr = data.as_array();
        let shape = arr.shape();
        let pixels = match shape {
            [h, w, _] => (*w, *h),
            [h, w] => (*w, *h),
            _ => (1, 1),
        };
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
        let use_nearest = match interpolation.as_str() {
            "nearest" | "none" => true,
            "auto" | "antialiased" => {
                auto_uses_nearest(p, *extent, pixels, figure_size, panel_size)
            }
            _ => false,
        };
        // Matplotlib's antialiased filter averages the source pixels when the
        // image is shrunk. Nearest sampling on the full image aliases, so
        // average it down to the display size first.
        let shrink = if matches!(interpolation.as_str(), "auto" | "antialiased") {
            let (dispx, dispy) = auto_display_size(p, *extent, figure_size, panel_size);
            let dw = (dispx.round().max(1.0) as usize).min(pixels.0);
            let dh = (dispy.round().max(1.0) as usize).min(pixels.1);
            if dw < pixels.0 || dh < pixels.1 {
                Some((dw, dh))
            } else {
                None
            }
        } else {
            None
        };
        let interp = if use_nearest {
            ImageInterpolation::Nearest
        } else {
            ImageInterpolation::Bilinear
        };
        let opacity = opacity.clamp(0.0, 1.0);
        match shape {
            [h, w] => {
                // Smooth sampling needs the raster image path: ruviz's heatmap
                // emits one flat-coloured cell per source pixel, so bilinear
                // interpolation has no effect there. A short table means a
                // discrete colormap with flat bands, which ruviz's heatmap
                // blends between entries, so sample the colours here instead.
                let table = cmap.rgb_table();
                let discrete = table.len() > 1 && table.len() < 64;
                if (*h).saturating_mul(*w) > MAX_SVG_HEATMAP_CELLS
                    || !matches!(interp, ImageInterpolation::Nearest)
                    || discrete
                {
                    let (lo, hi) = crate::image::image_value_range(&arr, *vmin, *vmax);
                    let span = if hi > lo { hi - lo } else { 1.0 };
                    let mut rgba = Vec::with_capacity((*h) * (*w) * 4);
                    for y in 0..*h {
                        for x in 0..*w {
                            let c = cmap.sample((arr[[y, x]] - lo) / span);
                            let a = crate::image::scaled_alpha(f64::from(c[3]), opacity);
                            rgba.extend_from_slice(&[c[0], c[1], c[2], a]);
                        }
                    }
                    let (width, height) = match shrink {
                        Some((dw, dh)) => {
                            rgba = downsample_rgba(&rgba, *w, *h, dw, dh);
                            (dw as u32, dh as u32)
                        }
                        None => (*w as u32, *h as u32),
                    };
                    let image = RuvizImage::new(width, height, rgba);
                    let cfg = image_config((xmin, xmax, ymin, ymax), inverted_y, interp);
                    plot = plot.image_with(&image, cfg).into_plot();
                } else {
                    let rows: Vec<Vec<f64>> = (0..*h)
                        .map(|y| (0..*w).map(|x| arr[[y, x]]).collect())
                        .collect();
                    // ruviz only knows a handful of base colormaps and no `_r`
                    // reversal, so hand it the full matplotlib table instead.
                    let table = cmap.rgb_table();
                    let mut cfg = heatmap_config((xmin, xmax, ymin, ymax), inverted_y);
                    cfg = if table.is_empty() {
                        cfg.cmap(cmap.name())
                    } else {
                        cfg.cmap(ColorMap::new(
                            cmap.name(),
                            table
                                .into_iter()
                                .map(|[r, g, b]| Color::from_rgb(r, g, b))
                                .collect(),
                        ))
                    };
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
                let mut rgba = Vec::with_capacity((*h) * (*w) * 4);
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
                        rgba.extend_from_slice(&[ch(0), ch(1), ch(2), a]);
                    }
                }
                let (width, height) = match shrink {
                    Some((dw, dh)) => {
                        rgba = downsample_rgba(&rgba, *w, *h, dw, dh);
                        (dw as u32, dh as u32)
                    }
                    None => (*w as u32, *h as u32),
                };
                let image = RuvizImage::new(width, height, rgba);
                let cfg = image_config((xmin, xmax, ymin, ymax), inverted_y, interp);
                plot = plot.image_with(&image, cfg).into_plot();
            }
            _ => return Err("imshow expects a 2-D array or an (H, W, 3|4) RGB(A) array".into()),
        }
    }
    Ok(plot)
}

/// Sample a colour table the way ruviz's `ColorMap::sample` does.
///
/// The two lookup rules differ: this crate takes the table entry at
/// `t * n`, ruviz interpolates between `floor(t * (n - 1))` and the next
/// entry. Cells are drawn by ruviz, so its rule is the one that names the
/// colours written into the SVG.
fn ruviz_colormap_sample(table: &[[u8; 3]], t: f64) -> [u8; 3] {
    let n = table.len();
    if n == 0 {
        return [0, 0, 0];
    }
    if t >= 1.0 {
        return table[n - 1];
    }
    let scaled = t.clamp(0.0, 1.0) * (n - 1) as f64;
    let index = (scaled.floor() as usize).min(n - 1);
    let frac = scaled - index as f64;
    let first = table[index];
    let second = table[(index + 1).min(n - 1)];
    let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * frac) as u8;
    [
        mix(first[0], second[0]),
        mix(first[1], second[1]),
        mix(first[2], second[2]),
    ]
}

/// Every `fill` an image cell can carry, in the form ruviz writes it.
///
/// Only 2-D images small enough to become one `<rect>` per cell reach this
/// list, and only their exact colours are collected, so a cell is recognised
/// by the colour ruviz sampled for it.
fn image_cell_fills(panels: &[Panel]) -> std::collections::HashSet<String> {
    let mut fills = std::collections::HashSet::new();
    for p in panels {
        for item in &p.images {
            let (data, cmap, vmin, vmax, _extent, _origin, opacity, _interpolation) = item;
            let arr = data.as_array();
            let [height, width] = *arr.shape() else {
                continue;
            };
            if height.saturating_mul(width) > MAX_SVG_HEATMAP_CELLS {
                continue;
            }
            let table = cmap.rgb_table();
            if table.is_empty() {
                continue;
            }
            let (lo, hi) = crate::image::image_value_range(&arr, *vmin, *vmax);
            let span = if hi > lo { hi - lo } else { 0.0 };
            // ruviz stores the opacity in the colour's 8-bit alpha channel.
            let alpha = (opacity.clamp(0.0, 1.0) as f32 * 255.0) as u8;
            for value in arr.iter().copied() {
                if !value.is_finite() {
                    continue;
                }
                let t = if span > 0.0 { (value - lo) / span } else { 0.5 };
                let rgb = ruviz_colormap_sample(&table, t);
                let fill = if alpha == 255 {
                    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
                } else {
                    format!(
                        "rgba({},{},{},{:.3})",
                        rgb[0],
                        rgb[1],
                        rgb[2],
                        f32::from(alpha) / 255.0
                    )
                };
                fills.insert(fill);
            }
        }
    }
    fills
}

/// Turn off anti-aliasing on the image cells of a finished SVG.
///
/// ruviz writes one anti-aliased `<rect>` per image cell. Two cells that share
/// an edge each cover half of the boundary pixel, so the background blends
/// through and every cell boundary shows as a pale seam. With
/// `shape-rendering="crispEdges"` the shared edge falls on whole pixels and the
/// seam disappears, which is how Matplotlib's raster images look. Only plain
/// filled rectangles drawn in a cell colour are touched, so stroked and
/// translucent overlays keep their anti-aliasing.
pub(super) fn seamless_image_cells(svg: &str, panels: &[Panel]) -> String {
    let fills = image_cell_fills(panels);
    if fills.is_empty() {
        return svg.to_string();
    }
    let mut out = String::with_capacity(svg.len() + fills.len() * 32);
    let mut rest = svg;
    while let Some(pos) = rest.find("<rect ") {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let Some(end) = tail.find("/>") else {
            out.push_str(tail);
            return out;
        };
        let tag = &tail[..end];
        let fill = tag
            .split_once("fill=\"")
            .map(|(_, value)| value.split('"').next().unwrap_or_default());
        let mark = fill.is_some_and(|value| fills.contains(value))
            && !tag.contains("stroke=")
            && !tag.contains("shape-rendering=")
            && !tag.contains("opacity=");
        out.push_str(tag);
        if mark {
            out.push_str(" shape-rendering=\"crispEdges\"");
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

pub(super) fn is_pie(p: &Panel) -> bool {
    p.axis_off && p.aspect == Some(1.0)
}

pub(super) fn add_bars(mut plot: Plot, p: &Panel) -> Plot {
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

pub(super) fn add_patches_and_collections(mut plot: Plot, p: &Panel, strip_count: usize) -> Plot {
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

pub(super) fn step_points(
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

pub(super) fn simplify_dense_line(
    p: &Panel,
    raw_xs: &[f64],
    raw_ys: &[f64],
    columns: usize,
) -> Option<(Vec<f64>, Vec<f64>)> {
    let columns = columns.max(1);
    if raw_xs.len() <= columns.saturating_mul(4) || raw_xs.len() < 3 {
        return None;
    }
    let linear_x = !(p.x.log || p.x.symlog || p.x.logit || p.x.asinh);
    let linear_y = !(p.y.log || p.y.symlog || p.y.logit || p.y.asinh);
    let chart_x = |v: f64| {
        if linear_x {
            v
        } else {
            ruviz_transform(&p.x, v)
        }
    };
    let chart_y = |v: f64| {
        if linear_y {
            v
        } else {
            ruviz_transform(&p.y, v)
        }
    };
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    for &x in raw_xs {
        let value = chart_x(x);
        if value.is_finite() {
            min_x = min_x.min(value);
            max_x = max_x.max(value);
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
        let x_value = chart_x(raw_xs[i]);
        let y_value = chart_y(raw_ys[i]);
        let column = (((x_value - min_x) / span) * columns as f64).floor() as i64;
        if let Some((current, idx, lo, hi)) = bucket.as_mut() {
            if *current == column {
                if y_value < *lo {
                    *lo = y_value;
                    idx[1] = i;
                }
                if y_value > *hi {
                    *hi = y_value;
                    idx[2] = i;
                }
                idx[3] = i;
                continue;
            }
        }
        if let Some((_, idx, _, _)) = bucket.take() {
            flush(idx, &mut out_x, &mut out_y);
        }
        bucket = Some((column, [i; 4], y_value, y_value));
    }
    if let Some((_, idx, _, _)) = bucket {
        flush(idx, &mut out_x, &mut out_y);
    }
    (out_x.len() < raw_xs.len()).then_some((out_x, out_y))
}

pub(super) fn add_series(mut plot: Plot, p: &Panel, columns: usize) -> Plot {
    let manual = manual_axis_scale(&p.x) || manual_axis_scale(&p.y);
    for s in &p.series {
        let view_x = s.x.as_array();
        let view_y = s.y.as_array();
        let n = view_x.len().min(view_y.len());
        if n == 0 {
            continue;
        }
        let source_xs = &view_x.as_slice().unwrap_or(&[])[..n];
        let source_ys = &view_y.as_slice().unwrap_or(&[])[..n];
        let show_markers = !s.marker.is_none() && s.markersize > 0.0;
        let native_marker = native_marker_style(s.marker);
        let native_markers = show_markers && native_marker.is_some();
        let line_visible = !s.linestyle.is_hidden();
        if !line_visible && !show_markers {
            continue;
        }
        // Only filter or copy the arrays when a point is invalid or the axis
        // needs a manual transform. Most lines use the arrays in place.
        let filtered = if source_xs
            .iter()
            .zip(source_ys)
            .all(|(&x, &y)| valid_point(x, y, p))
        {
            None
        } else {
            Some(
                source_xs
                    .iter()
                    .zip(source_ys)
                    .filter(|&(&x, &y)| valid_point(x, y, p))
                    .map(|(&x, &y)| (x, y))
                    .unzip::<f64, f64, Vec<f64>, Vec<f64>>(),
            )
        };
        let (raw_xs, raw_ys): (&[f64], &[f64]) = match &filtered {
            Some((fx, fy)) => (fx, fy),
            None => (source_xs, source_ys),
        };
        if raw_xs.is_empty() {
            continue;
        }
        let mapped = if manual {
            Some(
                raw_xs
                    .iter()
                    .zip(raw_ys)
                    .map(|(&x, &y)| (data_x(p, x), data_y(p, y)))
                    .unzip::<f64, f64, Vec<f64>, Vec<f64>>(),
            )
        } else {
            None
        };
        let (xs, ys): (&[f64], &[f64]) = match &mapped {
            Some((mx, my)) => (mx, my),
            None => (raw_xs, raw_ys),
        };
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
            let stepped = if s.drawstyle.is_step() {
                Some(step_points(raw_xs, raw_ys, s.drawstyle, p))
            } else {
                None
            };
            let simplified = if stepped.is_none() && !show_markers {
                simplify_dense_line(p, raw_xs, raw_ys, columns)
            } else {
                None
            };
            let (line_xs, line_ys): (&[f64], &[f64]) = if let Some((sx, sy)) = &stepped {
                (sx, sy)
            } else if let Some((sx, sy)) = &simplified {
                (sx, sy)
            } else {
                (xs, ys)
            };
            let mut builder = plot
                .line(line_xs, line_ys)
                .line_width(s.linewidth.max(0.1) as f32)
                .line_style(line_style(&s.linestyle, s.linewidth))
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

pub(super) fn add_errors(mut plot: Plot, p: &Panel) -> Plot {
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

pub(super) fn add_scatter(mut plot: Plot, p: &Panel) -> Plot {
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

pub(super) fn add_contours(mut plot: Plot, p: &Panel) -> Plot {
    for item in &p.contours {
        let (x, y, z, levels, linewidths, colors, cmap, _filled, opacity, _hatches) = item;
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

pub(super) fn add_annotations(mut plot: Plot, p: &Panel) -> Plot {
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
