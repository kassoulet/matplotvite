//! Panel rendering: convert one `Panel` into SVG through ruviz and then apply
//! the manual axis, tick placement and label restyling that ruviz lacks.

use super::*;

pub(super) fn manual_ticks_svg(p: &Panel, axes: &ManualAxes, area: &SvgPlotArea) -> String {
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
        let dash = p
            .grid
            .linestyle
            .as_ref()
            .and_then(|style| style.dash_array());
        let dash_attr = match dash {
            Some(pattern) => {
                let values: Vec<String> = pattern
                    .iter()
                    .map(|value| format!("{:.2}", value * grid_w))
                    .collect();
                format!(" stroke-dasharray=\"{}\"", values.join(" "))
            }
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

pub(super) fn twin_axis_svg(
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

pub(super) fn place_primary_y_label_svg(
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

pub(super) fn rewrite_ticks_svg(body: &str, p: &Panel, axes: &ManualAxes) -> String {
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

pub(super) fn restyle_label_svg(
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

fn manual_title_svg(p: &Panel, area: &SvgPlotArea, dpi: f64) -> String {
    let size_pt = p.title_size.unwrap_or(12.0).max(6.0);
    let size_px = size_pt * dpi / 72.0;
    let baseline = area.top - 6.0 * dpi / 72.0 - size_px * 0.2;
    let color = p
        .foreground
        .map(|c| c.rgba())
        .unwrap_or(RGBAColor(0, 0, 0, 1.0));
    let family = p
        .title_family
        .as_deref()
        .unwrap_or_else(|| panel_font_family(p));
    format!(
        "<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"{}\" font-size=\"{size_px:.2}\" fill=\"{}\" fill-opacity=\"{:.3}\" text-anchor=\"middle\">{}</text>\n",
        (area.left + area.right()) / 2.0,
        baseline,
        escape_xml(family),
        svg_rgb(color),
        color.3.clamp(0.0, 1.0),
        escape_xml(&p.title)
    )
}

pub(super) fn render_panel_svg(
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
    let build = |draw_title: bool| -> Result<Plot, String> {
        let mut plot = base_plot(
            p,
            width,
            height,
            figure_size,
            manual,
            render_size,
            draw_title,
        );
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
        let strip_count = (render_size.1 as f64 / 2.5).clamp(48.0, 360.0) as usize;
        plot = add_images(plot, p, figure_size, render_size)?;
        plot = add_bars(plot, p);
        plot = add_patches_and_collections(plot, p, strip_count);
        plot = add_series(plot, p, render_size.0 as usize);
        plot = add_errors(plot, p);
        plot = add_scatter(plot, p);
        plot = add_contours(plot, p);
        Ok(add_annotations(plot, p))
    };
    // ruviz refuses a title that is taller than the space above the frame, as
    // small panels with large titles hit. When that happens, draw the panel
    // again without the native title and place it in the SVG instead.
    let (svg, title_in_svg) = match build(true)?.render_to_svg() {
        Ok(svg) => (svg, false),
        Err(error)
            if !p.title.is_empty()
                && !uses_exact_plot(p)
                && error.to_string().contains("Cannot fit plot title") =>
        {
            (
                build(false)?.render_to_svg().map_err(|e| e.to_string())?,
                true,
            )
        }
        Err(error) => return Err(error.to_string()),
    };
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
    if (uses_exact_plot(p) || title_in_svg) && !p.title.is_empty() {
        if let Some(area) = &area {
            body.push_str(&manual_title_svg(p, area, dpi));
        }
    }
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
                .unwrap_or((0.0, 0.0, render_size.0 as f64, render_size.1 as f64));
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
            // The body is drawn at the render size and scaled to the requested
            // size at the end, so every overlay works in render coordinates.
            body.push_str(&colorbar_svg(p, area, render_size.0, render_size.1, dpi));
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
