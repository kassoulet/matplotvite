//! Figure decorations (title, texts, border) and legend layout.

use super::*;

pub(super) fn decoration_svg(
    size: (u32, u32),
    decorations: &FigureDecorations<'_>,
    dpi: f64,
) -> String {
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
pub(super) fn collect_legend_entries(p: &Panel) -> Vec<LegendEntry> {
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
            let pattern = s
                .linestyle
                .scaled_dash(lw)
                .unwrap_or_else(|| vec![lw * 3.7, lw * 1.6]);
            if s.marker.is_none() {
                LegendSwatch::Line(col, width, Some(pattern))
            } else {
                LegendSwatch::LineMarker(col, width, Some(pattern), s.marker)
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

pub(super) fn legend_line_svg(
    cx: f64,
    cy: f64,
    c: RGBAColor,
    w: u32,
    dash: Option<&[f64]>,
) -> String {
    let dash_attr = match dash {
        Some(pattern) => {
            let values: Vec<String> = pattern.iter().map(|value| format!("{value:.2}")).collect();
            format!(" stroke-dasharray=\"{}\"", values.join(" "))
        }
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

pub(super) fn legend_marker_svg(cx: f64, cy: f64, col: RGBAColor, marker: Marker) -> String {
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

pub(super) fn legend_frame_svg(x: f64, y: f64, w: f64, h: f64, radius: f64) -> String {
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

pub(super) fn legend_obstacle_points(
    panels: &[Panel],
    area: (f64, f64, f64, f64),
) -> Vec<(f64, f64)> {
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

pub(super) fn best_legend_position(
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

pub(super) fn legend_svg(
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
    let label_available = (box_w - 48.0).max(1.0);
    let label_fs = if widest > label_available {
        fs * label_available / widest
    } else {
        fs
    };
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
                out.push_str(&legend_line_svg(cx, cy, *c, *w, dash.as_deref()));
            }
            LegendSwatch::LineMarker(c, w, dash, marker) => {
                out.push_str(&legend_line_svg(cx, cy, *c, *w, dash.as_deref()));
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
            label_fs,
            "left",
            "center",
            0.0,
            &legend.family,
        ));
    }
    out
}

pub(super) fn figure_legend_svg(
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

pub(super) fn background_svg(size: (u32, u32), background: Option<RGBAColor>) -> String {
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
