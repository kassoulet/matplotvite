//! Small SVG string helpers: attribute parsing, colour rewriting, text
//! positioning and image/panel normalisation.

use super::*;

pub(super) fn svg_clip_id(svg: &str) -> Option<String> {
    let clip = svg.find("<clipPath")?;
    let start = clip + svg[clip..].find("id=\"")? + 4;
    let end = start + svg[start..].find('"')?;
    Some(svg[start..end].to_string())
}

pub(super) fn svg_attr_f64(tag: &str, name: &str) -> Option<f64> {
    let needle = format!(" {name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    tag[start..end].parse().ok()
}

pub(super) fn svg_plot_area(svg: &str) -> Option<SvgPlotArea> {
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

pub(super) fn svg_rgb(c: RGBAColor) -> String {
    format!("rgb({},{},{})", c.0, c.1, c.2)
}

pub(super) fn parse_rgb_call(input: &str) -> Option<(String, usize)> {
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
pub(super) fn hex_svg_colors(svg: &str) -> String {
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

pub(super) fn svg_text_anchor(ha: &str) -> &'static str {
    match ha {
        "center" => "middle",
        "right" => "end",
        _ => "start",
    }
}

pub(super) fn svg_text_baseline(va: &str) -> &'static str {
    match va {
        "top" => "hanging",
        "center" => "middle",
        "bottom" => "alphabetic",
        _ => "alphabetic",
    }
}

pub(super) fn svg_text_dy(va: &str, total_h: f64) -> f64 {
    match va {
        "top" => 0.0,
        "center" => -total_h / 2.0,
        "bottom" => -total_h,
        _ => 0.0,
    }
}

pub(super) fn svg_text_rotation(rotation: f64, x: f64, y: f64) -> String {
    if rotation.rem_euclid(360.0) > 1e-6 {
        format!(" transform=\"rotate({rotation:.2} {x:.2} {y:.2})\"")
    } else {
        String::new()
    }
}

pub(super) fn tick_rotation_transform(rotation: f64, x: f64, y: f64) -> String {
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

pub(super) fn svg_text_content(line: &str) -> Option<&str> {
    let start = line.find('>')? + 1;
    let end = line.rfind("</text>")?;
    if end < start {
        return None;
    }
    Some(line[start..end].trim())
}

pub(super) fn set_svg_attr(tag: &str, name: &str, value: &str) -> String {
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

pub(super) fn normalize_panel_background(svg: &str, p: &Panel) -> String {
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
pub(super) fn strip_canvas_background(svg: &str) -> String {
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
pub(super) fn prefix_svg_ids(svg: &str, prefix: &str) -> String {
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

pub(super) fn css_color(c: RGBAColor) -> String {
    format!(
        "rgb({},{},{})\" fill-opacity=\"{:.3}",
        c.0,
        c.1,
        c.2,
        c.3.clamp(0.0, 1.0)
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn svg_text_element(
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
