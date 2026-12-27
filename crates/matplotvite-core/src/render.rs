//! Figure rendering pipeline, independent of the Python bindings.

use crate::backend::render_svg;
use crate::export::{
    background_pixel, content_bbox, crop_pixmap, encode_eps, encode_png, encode_webp,
    figure_background, rasterize, render_pdf, svg_tight, FigureDecorations, RenderOutput,
};
#[cfg(all(feature = "plotters", not(feature = "ruviz")))]
use crate::fonts::register_plotters_fonts;
use crate::model::{Panel, PngCompression, RenderOptions, Suptitle};
use crate::profile;
#[cfg(feature = "plotters")]
use crate::raster::{direct_eligible, render_png};

/// Why a figure could not be rendered.
#[derive(Debug)]
pub enum RenderError {
    /// A caller-supplied dimension, format or compression was invalid.
    InvalidSize(String),
    UnsupportedFormat(String),
    InvalidCompression(String),
    CompressionWithoutPng,
    /// Drawing, rasterising or encoding failed.
    Render(String),
}

impl RenderError {
    pub fn is_value_error(&self) -> bool {
        !matches!(self, Self::Render(_))
    }

    pub fn into_message(self) -> String {
        match self {
            Self::InvalidSize(message)
            | Self::UnsupportedFormat(message)
            | Self::InvalidCompression(message)
            | Self::Render(message) => message,
            Self::CompressionWithoutPng => {
                "compression is only supported for PNG output".to_string()
            }
        }
    }
}

impl From<String> for RenderError {
    fn from(message: String) -> Self {
        Self::Render(message)
    }
}

/// Name of the plotting backend compiled into this build.
///
/// Returns `"ruviz"` for the default ruviz build, `"plotters"` when only the
/// optional plotters feature is enabled, or `"none"` when no backend feature
/// is enabled.
pub fn backend_name() -> &'static str {
    if cfg!(feature = "ruviz") {
        "ruviz"
    } else if cfg!(feature = "plotters") {
        "plotters"
    } else {
        "none"
    }
}

/// Render a figure and return its encoded bytes.
///
/// The Python layer owns path handling and format inference; this function only
/// validates its inputs, draws, and encodes. `tight` crops to drawn content.
pub fn render_figure(
    size: (u32, u32),
    grid: (usize, usize),
    panels: &[Panel],
    options: RenderOptions,
) -> Result<Vec<u8>, RenderError> {
    let RenderOptions {
        format,
        transparent,
        tight,
        dpi,
        facecolor,
        edgecolor,
        compression,
        suptitle,
        suptitle_family,
        suptitle_size,
        suptitle_x,
        suptitle_y,
        figure_texts,
        figure_images,
        figure_legend,
    } = options;
    #[cfg(all(feature = "plotters", not(feature = "ruviz")))]
    register_plotters_fonts();
    let (w, h) = size;
    // Defend against integer overflow and unconstrained allocations (DoS)
    const MAX_CANVAS_DIM: u32 = 32768;
    const MAX_CANVAS_AREA: u64 = 67_108_864; // 2^26 px (~256 MiB RGBA)
    if w == 0 || h == 0 {
        return Err(RenderError::InvalidSize(
            "size dimensions must be at least 1x1".to_string(),
        ));
    }
    if w > MAX_CANVAS_DIM || h > MAX_CANVAS_DIM {
        return Err(RenderError::InvalidSize(format!(
            "size {w}x{h} exceeds maximum dimension of {MAX_CANVAS_DIM}px"
        )));
    }
    if (w as u64) * (h as u64) > MAX_CANVAS_AREA {
        return Err(RenderError::InvalidSize(format!(
            "total canvas area of {w}x{h} exceeds maximum allowed pixel count of {MAX_CANVAS_AREA}"
        )));
    }
    if !dpi.is_finite() || dpi <= 0.0 {
        return Err(RenderError::InvalidSize(
            "dpi must be positive and finite".to_string(),
        ));
    }
    let fmt = format.to_ascii_lowercase();
    if !matches!(fmt.as_str(), "png" | "svg" | "pdf" | "webp" | "eps") {
        return Err(RenderError::UnsupportedFormat(format!(
            "unsupported format: {format:?} (use 'png', 'svg', 'pdf', 'webp', or 'eps')"
        )));
    }
    let compression = match compression {
        Some(value) => Some(PngCompression::parse(&value).ok_or_else(|| {
            RenderError::InvalidCompression(format!(
                "unsupported compression: {value:?} (use 'fast', 'default', or 'best')"
            ))
        })?),
        None => None,
    };
    if compression.is_some() && fmt != "png" {
        return Err(RenderError::CompressionWithoutPng);
    }

    let background = figure_background(transparent, facecolor.map(|c| c.rgba()));
    let title = (!suptitle.is_empty()).then_some(Suptitle {
        text: &suptitle,
        family: &suptitle_family,
        size: suptitle_size,
        x: suptitle_x,
        y: suptitle_y,
    });
    let decorations = FigureDecorations {
        suptitle: title,
        texts: &figure_texts,
        edgecolor: edgecolor.map(|c| c.rgba()),
        legend: figure_legend.as_ref(),
    };
    let output = RenderOutput {
        dpi,
        raster: matches!(fmt.as_str(), "png" | "webp" | "eps"),
        // PDF measures its own bounds while embedding the SVG, so only SVG
        // needs the extra usvg pass here.
        tight_bounds: tight && fmt == "svg",
    };

    // The direct bitmap path skips SVG generation and resvg. It currently
    // covers opaque PNGs without embedded images or figure decorations; the
    // vector path remains the fallback for everything else. Only the plotters
    // backend has a direct bitmap path.
    #[cfg(feature = "plotters")]
    if fmt == "png"
        && !transparent
        && decorations.is_empty()
        && figure_images.is_empty()
        && direct_eligible(panels)
    {
        let background = background_pixel(background)
            .map(|pixel| [pixel[0], pixel[1], pixel[2]])
            .ok_or_else(|| {
                RenderError::Render("direct PNG requires an opaque background".into())
            })?;
        let pixmap = {
            let _stage = profile::scope("draw");
            render_png(size, grid, panels, background)?
        };
        let pixmap = {
            let _stage = profile::scope("tight");
            match if tight {
                content_bbox(
                    &pixmap,
                    Some([background[0], background[1], background[2], 255]),
                )
            } else {
                None
            } {
                Some(bbox) => crop_pixmap(&pixmap, bbox)?,
                None => pixmap,
            }
        };
        let _stage = profile::scope("encode");
        return encode_png(&pixmap, compression.unwrap_or(PngCompression::Fast), true)
            .map_err(|e| RenderError::Render(e.to_string()));
    }
    // PDF receives an unbacked SVG so its single parse can measure the
    // drawn content; it paints the background onto the cropped page.
    let svg_background = if fmt == "pdf" { None } else { background };
    let (svg, bounds) = {
        let _stage = profile::scope("draw");
        render_svg(
            size,
            grid,
            panels,
            &figure_images,
            svg_background,
            decorations,
            output,
        )?
    };
    if fmt == "pdf" {
        let _stage = profile::scope("encode");
        render_pdf(&svg, dpi, size, tight, background).map_err(RenderError::Render)
    } else if fmt == "svg" {
        let _stage = profile::scope("encode");
        let svg = {
            let _stage = profile::scope("tight");
            match if tight {
                bounds.and_then(|bbox| svg_tight(&svg, bbox))
            } else {
                None
            } {
                Some(svg) => svg,
                None => svg,
            }
        };
        Ok(svg.into_bytes())
    } else {
        let pixmap = {
            let _stage = profile::scope("rasterize");
            rasterize(&svg, w, h, transparent)?
        };
        let pixmap = {
            let _stage = profile::scope("tight");
            match if tight {
                content_bbox(&pixmap, background_pixel(background))
            } else {
                None
            } {
                Some(bbox) => crop_pixmap(&pixmap, bbox)?,
                None => pixmap,
            }
        };
        let _stage = profile::scope("encode");
        if fmt == "eps" {
            Ok(encode_eps(&pixmap, dpi))
        } else if fmt == "webp" {
            encode_webp(&pixmap).map_err(RenderError::Render)
        } else {
            encode_png(
                &pixmap,
                compression.unwrap_or(PngCompression::Fast),
                !transparent,
            )
            .map_err(|e| RenderError::Render(e.to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "ruviz")]
    use crate::color::Cmap;
    use crate::color::Color;
    use crate::fonts::SANS_FAMILY;
    #[cfg(feature = "ruviz")]
    use crate::model::{
        Arrow, ArtistCollection, ArtistPatch, Band, Bar, Legend, LegendRow, Marker, OwnedArray2,
        OwnedArrayD, QuiverUnits, Scatter,
    };
    use crate::model::{AxisSpec, DrawStyle, LineStyle, Panel, RenderOptions, Series};

    fn smoke_panel() -> Panel {
        Panel {
            dpi: 100.0,
            font_family: SANS_FAMILY.to_string(),
            title: "Smoke".to_string(),
            x: AxisSpec {
                label: "x".to_string(),
                symlog_linthresh: 1.0,
                asinh_linear_width: 1.0,
                ..Default::default()
            },
            y: AxisSpec {
                label: "y".to_string(),
                symlog_linthresh: 1.0,
                asinh_linear_width: 1.0,
                ..Default::default()
            },
            title_size: Some(12.0),
            series: vec![Series {
                x: vec![0.0, 1.0, 2.0].into(),
                y: vec![0.0, 1.0, 0.0].into(),
                label: "line".to_string(),
                color: Color::parse("#1f77b4"),
                linestyle: LineStyle::Solid,
                linewidth: 1.5,
                markersize: 6.0,
                mew: 1.0,
                drawstyle: DrawStyle::default(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn smoke_options(format: &str) -> RenderOptions {
        RenderOptions {
            format: format.to_string(),
            dpi: 100.0,
            ..Default::default()
        }
    }

    #[cfg(any(feature = "plotters", feature = "ruviz"))]
    #[test]
    fn renders_a_line_to_png_without_python() {
        let png = render_figure((320, 240), (1, 1), &[smoke_panel()], smoke_options("png"))
            .expect("minimal line figure renders");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[cfg(any(feature = "plotters", feature = "ruviz"))]
    #[test]
    fn renders_a_line_to_svg_without_python() {
        let svg = render_figure((320, 240), (1, 1), &[smoke_panel()], smoke_options("svg"))
            .expect("minimal line figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        assert!(text.starts_with("<svg"));
        assert!(text.contains("Smoke"));
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_honours_explicit_ticks() {
        let mut panel = smoke_panel();
        panel.x.lim = Some((0.0, 4.0));
        panel.y.lim = Some((0.0, 4.0));
        panel.ticks.xticks = Some(vec![1.0, 3.0]);
        panel.ticks.xticklabels = Some(vec!["left tick".to_string(), "right tick".to_string()]);
        panel.ticks.yticks = Some(vec![1.0, 3.0]);
        panel.ticks.yticklabels = Some(vec!["bottom tick".to_string(), "top tick".to_string()]);
        let svg = render_figure((320, 240), (1, 1), &[panel], smoke_options("svg"))
            .expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        let attr = |tag: &str, name: &str| -> f64 {
            let needle = format!(" {name}=\"");
            let start = tag.find(&needle).expect("attribute exists") + needle.len();
            let end = tag[start..].find('"').expect("attribute closes") + start;
            tag[start..end].parse().expect("numeric attribute")
        };
        let clip = text.find("<clipPath").expect("clipPath exists");
        let rect = clip + text[clip..].find("<rect").expect("clip rect exists");
        let end = rect + text[rect..].find('>').expect("rect closes");
        let area_tag = &text[rect..=end];
        let (left, top) = (attr(area_tag, "x"), attr(area_tag, "y"));
        let (width, height) = (attr(area_tag, "width"), attr(area_tag, "height"));
        let label_pos = |label: &str| -> (f64, f64) {
            let marker = format!(">{label}</text>");
            let end = text.find(&marker).expect("custom tick label rendered");
            let start = text[..end].rfind("<text ").expect("text element starts");
            let tag = &text[start..end];
            (attr(tag, "x"), attr(tag, "y"))
        };
        let (left_x, _) = label_pos("left tick");
        let (right_x, _) = label_pos("right tick");
        assert!((left_x - (left + width * 0.25)).abs() < 1.0);
        assert!((right_x - (left + width * 0.75)).abs() < 1.0);
        let (_, bottom_y) = label_pos("bottom tick");
        let (_, top_y) = label_pos("top tick");
        assert!(bottom_y > top_y);
        assert!(((bottom_y - top_y) - height * 0.5).abs() < 1.0);
        assert!(bottom_y > top && bottom_y < top + height + 10.0);
        assert!(top_y > top - 10.0 && top_y < top + height);
        let png = render_figure((320, 240), (1, 1), &[smoke_panel()], smoke_options("png"))
            .expect("ruviz figure renders PNG");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_scatter_uses_per_point_colors_and_sizes() {
        let mut panel = smoke_panel();
        panel.series.clear();
        panel.x.lim = Some((0.0, 3.0));
        panel.y.lim = Some((0.0, 3.0));
        panel.scatter.push(Scatter {
            x: vec![0.5, 1.5, 2.5].into(),
            y: vec![0.5, 1.5, 2.5].into(),
            sizes: vec![9.0, 36.0, 81.0].into(),
            values: None,
            cmap: Cmap::parse("viridis"),
            clim: None,
            colors: vec![
                Color::parse("red"),
                Color::parse("green"),
                Color::parse("blue"),
            ],
            marker: Marker::Circle,
            alpha: 1.0,
            label: "dots".to_string(),
            key: 0,
        });
        let svg = render_figure((320, 240), (1, 1), &[panel], smoke_options("svg"))
            .expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        let hex = |name: &str| {
            let c = Color::parse(name).rgba();
            format!("#{:02X}{:02X}{:02X}", c.0, c.1, c.2)
        };
        assert!(text.contains(&hex("red")));
        assert!(text.contains(&hex("green")));
        assert!(text.contains(&hex("blue")));
        let mut radii: Vec<f64> = text
            .split("<circle ")
            .skip(1)
            .filter_map(|chunk| {
                let tag = &chunk[..chunk.find('>')?];
                let start = tag.find(" r=\"")? + 4;
                let end = tag[start..].find('"')? + start;
                tag[start..end].parse().ok()
            })
            .collect();
        radii.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        assert_eq!(radii.len(), 3);
        assert!(radii[0] < radii[1] && radii[1] < radii[2]);
        let png = render_figure((320, 240), (1, 1), &[smoke_panel()], smoke_options("png"))
            .expect("ruviz figure renders PNG");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_scatter_colors_points_by_value() {
        let mut panel = smoke_panel();
        panel.series.clear();
        panel.x.lim = Some((0.0, 2.0));
        panel.y.lim = Some((0.0, 2.0));
        let cmap = Cmap::parse("viridis");
        panel.scatter.push(Scatter {
            x: vec![0.5, 1.5].into(),
            y: vec![0.5, 1.5].into(),
            sizes: vec![36.0, 36.0].into(),
            values: Some(vec![0.0, 1.0].into()),
            cmap,
            clim: Some((0.0, 1.0)),
            colors: Vec::new(),
            marker: Marker::Circle,
            alpha: 1.0,
            label: String::new(),
            key: 0,
        });
        let svg = render_figure((320, 240), (1, 1), &[panel], smoke_options("svg"))
            .expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        for t in [0.0, 1.0] {
            let c = cmap.sample(t);
            let expected = format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
            assert!(text.contains(&expected), "missing {expected}");
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_dense_scatter_constant_arrays_match_one_element() {
        let n = 5_000;
        let make = |sizes: Vec<f64>, colors: Vec<Color>| {
            let mut panel = smoke_panel();
            panel.series.clear();
            panel.x.lim = Some((0.0, 1.0));
            panel.y.lim = Some((0.0, 1.0));
            panel.scatter.push(Scatter {
                x: (0..n)
                    .map(|i| i as f64 / n as f64)
                    .collect::<Vec<_>>()
                    .into(),
                y: (0..n)
                    .map(|i| (i % 97) as f64 / 97.0)
                    .collect::<Vec<_>>()
                    .into(),
                sizes: sizes.into(),
                values: None,
                cmap: Cmap::parse("viridis"),
                clim: None,
                colors,
                marker: Marker::Circle,
                alpha: 0.6,
                label: String::new(),
                key: 0,
            });
            render_figure((200, 150), (1, 1), &[panel], smoke_options("png"))
                .expect("ruviz dense scatter renders")
        };
        let full = make(vec![36.0; n], vec![Color::parse("blue"); n]);
        let single = make(vec![36.0], vec![Color::parse("blue")]);
        let empty = make(Vec::new(), Vec::new());
        assert_eq!(full, single);
        assert_ne!(empty, single);
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_dense_scatter_values_match_constant_colors() {
        let n = 5_000;
        let cmap = Cmap::parse("viridis");
        let table = cmap.rgb_table();
        let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
        let make = |values: Option<Vec<f64>>, colors: Vec<Color>| {
            let mut panel = smoke_panel();
            panel.series.clear();
            panel.x.lim = Some((0.0, 1.0));
            panel.y.lim = Some((0.0, 1.0));
            panel.scatter.push(Scatter {
                x: (0..n)
                    .map(|i| i as f64 / n as f64)
                    .collect::<Vec<_>>()
                    .into(),
                y: (0..n)
                    .map(|i| (i % 97) as f64 / 97.0)
                    .collect::<Vec<_>>()
                    .into(),
                sizes: vec![36.0].into(),
                values: values.map(Into::into),
                cmap,
                clim: Some((0.0, 1.0)),
                colors,
                marker: Marker::Circle,
                alpha: 0.6,
                label: String::new(),
                key: 0,
            });
            render_figure((200, 150), (1, 1), &[panel], smoke_options("png"))
                .expect("ruviz dense scatter renders")
        };
        let low = make(Some(vec![0.0; n]), Vec::new());
        let low_const = make(None, vec![Color::parse(&hex(table[0]))]);
        assert_eq!(low, low_const);
        let high = make(Some(vec![1.0; n]), Vec::new());
        let high_const = make(None, vec![Color::parse(&hex(table[table.len() - 1]))]);
        assert_eq!(high, high_const);
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_hidden_line_draws_markers_only() {
        let mut panel = smoke_panel();
        panel.series.clear();
        panel.x.lim = Some((0.0, 2.0));
        panel.y.lim = Some((0.0, 1.5));
        panel.series.push(Series {
            x: vec![0.0, 1.0, 2.0].into(),
            y: vec![0.0, 1.0, 0.0].into(),
            label: "dots".to_string(),
            color: Color::parse("red"),
            linestyle: LineStyle::Hidden,
            linewidth: 2.0,
            marker: Marker::Circle,
            markersize: 8.0,
            mfc: Some(Color::parse("green")),
            mec: Some(Color::parse("red")),
            mew: 1.0,
            ..Default::default()
        });
        let svg = render_figure((320, 240), (1, 1), &[panel], smoke_options("svg"))
            .expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        assert!(!text.contains("<polyline"));
        assert!(text.contains("#008000"));
        assert!(text.contains("#FF0000"));
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_step_series_and_alpha() {
        let mut panel = smoke_panel();
        panel.series.clear();
        panel.x.lim = Some((0.0, 2.0));
        panel.y.lim = Some((0.0, 2.5));
        panel.series.push(Series {
            x: vec![0.0, 1.0, 2.0].into(),
            y: vec![0.0, 2.0, 1.0].into(),
            label: "step".to_string(),
            color: Color::parse("blue"),
            linewidth: 2.0,
            alpha: Some(0.5),
            drawstyle: DrawStyle::StepsPost,
            ..Default::default()
        });
        let svg = render_figure((320, 240), (1, 1), &[panel], smoke_options("svg"))
            .expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        let start = text.find("<polyline").expect("step polyline drawn");
        let end = start + text[start..].find("/>").expect("polyline ends");
        let tag = &text[start..end];
        let pts_start = tag.find("points=\"").expect("points attribute") + 8;
        let pts_end = tag[pts_start..].find('"').expect("points closes") + pts_start;
        assert_eq!(tag[pts_start..pts_end].split_whitespace().count(), 5);
        let stroke = text.find("stroke=\"rgba(").expect("transparent stroke");
        let stroke = stroke + "stroke=\"rgba(".len();
        let stroke_end = text[stroke..].find(')').expect("rgba closes") + stroke;
        let alpha = text[stroke..stroke_end]
            .rsplit(',')
            .next()
            .expect("alpha part")
            .parse::<f64>()
            .expect("numeric alpha");
        assert!((alpha - 0.5).abs() < 0.05, "alpha was {alpha}");
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_quiver_keeps_one_colour_for_all_arrows() {
        let mut panel = smoke_panel();
        panel.series.clear();
        panel.x.lim = Some((-0.2, 2.2));
        panel.y.lim = Some((-0.2, 2.2));
        panel.arrows.push(Arrow {
            x: vec![0.0, 1.0].into(),
            y: vec![0.0, 1.0].into(),
            u: vec![1.0, 1.0].into(),
            v: vec![0.0, 1.0].into(),
            colors: vec![Color::parse("red"), Color::parse("red")],
            scale: Some(1.0),
            units: QuiverUnits::Width,
            scale_units: None,
            angles: "xy".to_string(),
            width: Some(0.005),
            headwidth: 3.0,
            headlength: 5.0,
            headaxislength: 4.5,
            pivot: "tail".to_string(),
        });
        let svg = render_figure((320, 240), (1, 1), &[panel], smoke_options("svg"))
            .expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        assert!(text.contains("#FF0000"));
    }

    #[cfg(feature = "ruviz")]
    fn quiver_test_arrow() -> Arrow {
        Arrow {
            x: vec![0.0].into(),
            y: vec![0.0].into(),
            u: vec![1.0].into(),
            v: vec![0.0].into(),
            colors: vec![Color::parse("red")],
            scale: Some(4.0),
            units: QuiverUnits::Width,
            scale_units: None,
            angles: "xy".to_string(),
            width: Some(0.01),
            headwidth: 3.0,
            headlength: 5.0,
            headaxislength: 4.5,
            pivot: "tail".to_string(),
        }
    }

    #[cfg(feature = "ruviz")]
    fn render_quiver_test(arrow: Arrow, size: (u32, u32)) -> String {
        let mut panel = smoke_panel();
        panel.series.clear();
        panel.x.lim = Some((0.0, 1.0));
        panel.y.lim = Some((0.0, 1.0));
        panel.arrows.push(arrow);
        let svg = render_figure(size, (1, 1), &[panel], smoke_options("svg"))
            .expect("ruviz figure renders");
        String::from_utf8(svg).expect("SVG is UTF-8")
    }

    #[cfg(feature = "ruviz")]
    fn quiver_test_area(svg: &str) -> (f64, f64) {
        let clip = svg.find("<clipPath").expect("clipPath exists");
        let rect = clip + svg[clip..].find("<rect").expect("clip rect exists");
        let end = rect + svg[rect..].find('>').expect("rect closes");
        let tag = &svg[rect..=end];
        let attr = |name: &str| -> f64 {
            let needle = format!(" {name}=\"");
            let start = tag.find(&needle).expect("attribute exists") + needle.len();
            let close = start + tag[start..].find('"').expect("attribute closes");
            tag[start..close].parse().expect("numeric attribute")
        };
        (attr("width"), attr("height"))
    }

    #[cfg(feature = "ruviz")]
    fn quiver_test_tail_tip(svg: &str) -> ((f64, f64), (f64, f64)) {
        let group = svg.find("class=\"mv-quiver\"").expect("quiver group");
        let poly = group + svg[group..].find("<polygon").expect("arrow polygon");
        let start = poly + svg[poly..].find("points=\"").expect("points") + 8;
        let end = start + svg[start..].find('"').expect("points close");
        let points: Vec<(f64, f64)> = svg[start..end]
            .split_whitespace()
            .map(|pair| {
                let (x, y) = pair.split_once(',').expect("x,y pair");
                (x.parse().expect("numeric x"), y.parse().expect("numeric y"))
            })
            .collect();
        assert_eq!(points.len(), 7);
        let tail = (
            (points[0].0 + points[6].0) / 2.0,
            (points[0].1 + points[6].1) / 2.0,
        );
        (tail, points[3])
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_quiver_units_measure_arrow_length() {
        let cases = [
            (QuiverUnits::Width, 4.0),
            (QuiverUnits::Height, 4.0),
            (QuiverUnits::Dots, 0.5),
            (QuiverUnits::Inches, 25.0),
            (QuiverUnits::X, 4.0),
            (QuiverUnits::Y, 4.0),
            (QuiverUnits::Xy, 4.0),
        ];
        for (units, scale) in cases {
            let mut arrow = quiver_test_arrow();
            arrow.units = units;
            arrow.scale = Some(scale);
            let svg = render_quiver_test(arrow, (400, 300));
            let (w, h) = quiver_test_area(&svg);
            let expected = match units {
                QuiverUnits::Width => w / scale,
                QuiverUnits::Height => h / scale,
                QuiverUnits::Dots => 1.0 / scale,
                QuiverUnits::Inches => 100.0 / scale,
                QuiverUnits::X => w / scale,
                QuiverUnits::Y => h / scale,
                QuiverUnits::Xy => w.hypot(h) / 2.0_f64.sqrt() / scale,
            };
            let (tail, tip) = quiver_test_tail_tip(&svg);
            let got = (tip.0 - tail.0).hypot(tip.1 - tail.1);
            assert!(
                (got - expected).abs() < 0.25,
                "{units:?} arrow length was {got}, expected {expected}"
            );
            assert!(tip.0 > tail.0);
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_quiver_scale_units_set_the_vector_measure() {
        let cases = [
            (None, 4.0),
            (Some(QuiverUnits::Width), 4.0),
            (Some(QuiverUnits::Height), 4.0),
            (Some(QuiverUnits::Dots), 0.5),
            (Some(QuiverUnits::Inches), 50.0),
            (Some(QuiverUnits::X), 4.0),
            (Some(QuiverUnits::Y), 4.0),
            (Some(QuiverUnits::Xy), 4.0),
        ];
        for (scale_units, scale) in cases {
            let mut arrow = quiver_test_arrow();
            arrow.scale_units = scale_units;
            arrow.scale = Some(scale);
            let mut panel = smoke_panel();
            panel.series.clear();
            panel.x.lim = Some((0.0, 2.0));
            panel.y.lim = Some((0.0, 1.0));
            panel.arrows.push(arrow);
            let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                .expect("ruviz figure renders");
            let svg = String::from_utf8(svg).expect("SVG is UTF-8");
            let (w, h) = quiver_test_area(&svg);
            let expected = match scale_units {
                None | Some(QuiverUnits::Width) => w / scale,
                Some(QuiverUnits::Height) | Some(QuiverUnits::Y) => h / scale,
                Some(QuiverUnits::Dots) => 1.0 / scale,
                Some(QuiverUnits::Inches) => 100.0 / scale,
                Some(QuiverUnits::X) => w / 2.0 / scale,
                Some(QuiverUnits::Xy) => w.hypot(h) / 5.0_f64.sqrt() / scale,
            };
            let (tail, tip) = quiver_test_tail_tip(&svg);
            let got = (tip.0 - tail.0).hypot(tip.1 - tail.1);
            assert!(
                (got - expected).abs() < 0.25,
                "{scale_units:?} arrow length was {got}, expected {expected}"
            );
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_quiver_angles_choose_the_direction_space() {
        let mut xy = quiver_test_arrow();
        xy.u = vec![1.0].into();
        xy.v = vec![1.0].into();
        xy.angles = "xy".to_string();
        let mut uv = quiver_test_arrow();
        uv.u = vec![1.0].into();
        uv.v = vec![1.0].into();
        uv.angles = "uv".to_string();
        let svg_xy = render_quiver_test(xy, (480, 320));
        let svg_uv = render_quiver_test(uv, (480, 320));
        let (w, h) = quiver_test_area(&svg_xy);
        let direction = |svg: &str| -> ((f64, f64), f64) {
            let (tail, tip) = quiver_test_tail_tip(svg);
            let (dx, dy) = (tip.0 - tail.0, tip.1 - tail.1);
            let len = dx.hypot(dy);
            ((dx / len, dy / len), len)
        };
        let (dir_xy, len_xy) = direction(&svg_xy);
        let (dir_uv, len_uv) = direction(&svg_uv);
        let xy_norm = w.hypot(h);
        let expected_xy = (w / xy_norm, -h / xy_norm);
        let expected_uv = (1.0 / 2.0_f64.sqrt(), -1.0 / 2.0_f64.sqrt());
        assert!((dir_xy.0 - expected_xy.0).abs() < 0.002);
        assert!((dir_xy.1 - expected_xy.1).abs() < 0.002);
        assert!((dir_uv.0 - expected_uv.0).abs() < 0.002);
        assert!((dir_uv.1 - expected_uv.1).abs() < 0.002);
        assert!((dir_xy.0 - dir_uv.0).abs() > 0.01);
        let expected_len = 2.0_f64.sqrt() * w / 4.0;
        assert!((len_xy - expected_len).abs() < 0.25);
        assert!((len_uv - expected_len).abs() < 0.25);
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_scales_transform_geometry() {
        let cases = [
            ("x", "logit"),
            ("y", "logit"),
            ("x", "asinh"),
            ("y", "asinh"),
        ];
        for (axis, scale) in cases {
            let (scaled_values, other_values, limits) = match scale {
                "logit" => (
                    vec![0.02, 0.5, 0.98],
                    vec![0.0, 1.0, 2.0],
                    (1e-5, 1.0 - 1e-5),
                ),
                _ => (
                    vec![-100.0, 0.0, 100.0],
                    vec![0.0, 1.0, 2.0],
                    (-100.0, 100.0),
                ),
            };
            let transform = |value: f64| -> f64 {
                if scale == "logit" {
                    crate::scale::logit(value)
                } else {
                    crate::scale::asinh_scale(value, 0.5)
                }
            };
            let scaled_chart: Vec<f64> = scaled_values.iter().map(|&v| transform(v)).collect();
            let chart_limits = (transform(limits.0), transform(limits.1));
            let (xs, ys) = if axis == "x" {
                (scaled_values.clone(), other_values.clone())
            } else {
                (other_values.clone(), scaled_values.clone())
            };
            let mut panel = smoke_panel();
            panel.series.clear();
            if axis == "x" {
                if scale == "logit" {
                    panel.x.logit = true;
                } else {
                    panel.x.asinh = true;
                    panel.x.asinh_linear_width = 0.5;
                }
                panel.x.lim = Some(limits);
                panel.y.lim = Some((0.0, 2.0));
            } else {
                if scale == "logit" {
                    panel.y.logit = true;
                } else {
                    panel.y.asinh = true;
                    panel.y.asinh_linear_width = 0.5;
                }
                panel.y.lim = Some(limits);
                panel.x.lim = Some((0.0, 2.0));
            }
            panel.series.push(Series {
                x: xs.into(),
                y: ys.into(),
                color: Color::parse("red"),
                linewidth: 2.0,
                ..Default::default()
            });
            let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                .expect("ruviz figure renders");
            let text = String::from_utf8(svg).expect("SVG is UTF-8");
            let clip = text.find("<clipPath").expect("clipPath exists");
            let rect = clip + text[clip..].find("<rect").expect("clip rect exists");
            let rect_end = rect + text[rect..].find('>').expect("rect closes");
            let rect_tag = &text[rect..=rect_end];
            let attr = |name: &str| -> f64 {
                let needle = format!(" {name}=\"");
                let start = rect_tag.find(&needle).expect("attribute exists") + needle.len();
                let close = start + rect_tag[start..].find('"').expect("attribute closes");
                rect_tag[start..close].parse().expect("numeric attribute")
            };
            let (left, top, width, height) = (attr("x"), attr("y"), attr("width"), attr("height"));
            let line_start = text.find("<polyline").expect("series polyline exists");
            let line_end = line_start + text[line_start..].find("/>").expect("polyline closes");
            let line = &text[line_start..line_end];
            let points_start = line.find("points=\"").expect("points attribute") + 8;
            let points_end = line[points_start..].find('"').expect("points close") + points_start;
            let points: Vec<(f64, f64)> = line[points_start..points_end]
                .split_whitespace()
                .map(|pair| {
                    let (x, y) = pair.split_once(',').expect("x,y pair");
                    (x.parse().expect("numeric x"), y.parse().expect("numeric y"))
                })
                .collect();
            assert_eq!(points.len(), 3);
            for i in 0..3 {
                let other_fraction = (other_values[i] - 0.0) / 2.0;
                let scaled_fraction =
                    (scaled_chart[i] - chart_limits.0) / (chart_limits.1 - chart_limits.0);
                let (fx, fy) = if axis == "x" {
                    (scaled_fraction, other_fraction)
                } else {
                    (other_fraction, scaled_fraction)
                };
                let expected_x = left + fx * width;
                let expected_y = top + (1.0 - fy) * height;
                assert!(
                    (points[i].0 - expected_x).abs() < 1.0,
                    "{axis} {scale} point {i} x was {} expected {expected_x}",
                    points[i].0
                );
                assert!(
                    (points[i].1 - expected_y).abs() < 1.0,
                    "{axis} {scale} point {i} y was {} expected {expected_y}",
                    points[i].1
                );
            }
        }
    }

    #[cfg(feature = "ruviz")]
    fn ruviz_test_scale_value(value: f64, scale: &str) -> f64 {
        if scale == "logit" {
            crate::scale::logit(value)
        } else {
            crate::scale::asinh_scale(value, 0.5)
        }
    }

    #[cfg(feature = "ruviz")]
    fn ruviz_test_scale_limits(scale: &str) -> (f64, f64) {
        if scale == "logit" {
            (1e-5, 1.0 - 1e-5)
        } else {
            (-100.0, 100.0)
        }
    }

    #[cfg(feature = "ruviz")]
    fn ruviz_test_apply_scale(spec: &mut AxisSpec, scale: &str) {
        if scale == "logit" {
            spec.logit = true;
        } else {
            spec.asinh = true;
            spec.asinh_linear_width = 0.5;
        }
    }

    #[cfg(feature = "ruviz")]
    fn ruviz_test_fraction(value: f64, limits: (f64, f64), scale: Option<&str>) -> f64 {
        let transform = |v: f64| scale.map(|s| ruviz_test_scale_value(v, s)).unwrap_or(v);
        let (low, high) = (transform(limits.0), transform(limits.1));
        (transform(value) - low) / (high - low)
    }

    #[cfg(feature = "ruviz")]
    fn ruviz_test_attr(tag: &str, name: &str) -> f64 {
        let needle = format!(" {name}=\"");
        let start = tag.find(&needle).expect("attribute exists") + needle.len();
        let end = start + tag[start..].find('"').expect("attribute closes");
        tag[start..end].parse().expect("numeric attribute")
    }

    #[cfg(feature = "ruviz")]
    fn ruviz_test_plot_area(svg: &str) -> (f64, f64, f64, f64) {
        let clip = svg.find("<clipPath").expect("clipPath exists");
        let rect = clip + svg[clip..].find("<rect").expect("clip rect exists");
        let end = rect + svg[rect..].find('>').expect("rect closes");
        let tag = &svg[rect..=end];
        (
            ruviz_test_attr(tag, "x"),
            ruviz_test_attr(tag, "y"),
            ruviz_test_attr(tag, "width"),
            ruviz_test_attr(tag, "height"),
        )
    }

    #[cfg(feature = "ruviz")]
    fn ruviz_test_data_group(svg: &str) -> &str {
        let start = svg.find("<g clip-path=").expect("data group exists");
        let end = start + svg[start..].find("</g>").expect("data group closes");
        &svg[start..end]
    }

    #[cfg(feature = "ruviz")]
    fn ruviz_test_tags<'a>(group: &'a str, element: &str) -> Vec<&'a str> {
        let needle = format!("<{element} ");
        group
            .match_indices(&needle)
            .filter_map(|(start, _)| {
                let end = start + group[start..].find("/>")? + 2;
                Some(&group[start..end])
            })
            .collect()
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_bars_use_transformed_geometry() {
        for scale in ["logit", "asinh"] {
            let (low, high) = ruviz_test_scale_limits(scale);
            let (scaled_left, scaled_width) = if scale == "logit" {
                (0.2, 0.3)
            } else {
                (-50.0, 100.0)
            };
            for axis in ["x", "y"] {
                let (left, width, bottom, height) = if axis == "x" {
                    (scaled_left, scaled_width, 0.25, 0.5)
                } else {
                    (0.25, 0.5, scaled_left, scaled_width)
                };
                let mut panel = smoke_panel();
                panel.series.clear();
                if axis == "x" {
                    ruviz_test_apply_scale(&mut panel.x, scale);
                    panel.x.lim = Some((low, high));
                    panel.y.lim = Some((0.0, 1.0));
                } else {
                    ruviz_test_apply_scale(&mut panel.y, scale);
                    panel.y.lim = Some((low, high));
                    panel.x.lim = Some((0.0, 1.0));
                }
                panel.bars.push(Bar {
                    left: vec![left].into(),
                    bottom: vec![bottom].into(),
                    width: vec![width].into(),
                    height: vec![height].into(),
                    colors: vec![Color::parse("red")],
                    edgecolor: None,
                    alpha: None,
                    label: String::new(),
                    key: 0,
                });
                let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                    .expect("ruviz figure renders");
                let text = String::from_utf8(svg).expect("SVG is UTF-8");
                let area = ruviz_test_plot_area(&text);
                let group = ruviz_test_data_group(&text);
                let tags = ruviz_test_tags(group, "rect");
                assert_eq!(tags.len(), 1, "{scale} {axis} should draw one bar");
                let tag = tags[0];
                let x_limits = if axis == "x" { (low, high) } else { (0.0, 1.0) };
                let y_limits = if axis == "y" { (low, high) } else { (0.0, 1.0) };
                let x_scale = (axis == "x").then_some(scale);
                let y_scale = (axis == "y").then_some(scale);
                let px0 = area.0 + ruviz_test_fraction(left, x_limits, x_scale) * area.2;
                let px1 = area.0 + ruviz_test_fraction(left + width, x_limits, x_scale) * area.2;
                let py0 = area.1 + (1.0 - ruviz_test_fraction(bottom, y_limits, y_scale)) * area.3;
                let py1 = area.1
                    + (1.0 - ruviz_test_fraction(bottom + height, y_limits, y_scale)) * area.3;
                let expected = (
                    px0.min(px1),
                    py0.min(py1),
                    (px1 - px0).abs(),
                    (py1 - py0).abs(),
                );
                let got = (
                    ruviz_test_attr(tag, "x"),
                    ruviz_test_attr(tag, "y"),
                    ruviz_test_attr(tag, "width"),
                    ruviz_test_attr(tag, "height"),
                );
                for (name, got, want) in [
                    ("x", got.0, expected.0),
                    ("y", got.1, expected.1),
                    ("width", got.2, expected.2),
                    ("height", got.3, expected.3),
                ] {
                    assert!(
                        (got - want).abs() < 0.5,
                        "{scale} {axis} bar {name} was {got}, expected {want}"
                    );
                }
            }
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_patches_use_transformed_geometry() {
        for scale in ["logit", "asinh"] {
            let (low, high) = ruviz_test_scale_limits(scale);
            let (scaled_x, scaled_width) = if scale == "logit" {
                (0.2, 0.3)
            } else {
                (-50.0, 100.0)
            };
            for axis in ["x", "y"] {
                let (x, width, y, height) = if axis == "x" {
                    (scaled_x, scaled_width, 0.25, 0.5)
                } else {
                    (0.25, 0.5, scaled_x, scaled_width)
                };
                let mut panel = smoke_panel();
                panel.series.clear();
                if axis == "x" {
                    ruviz_test_apply_scale(&mut panel.x, scale);
                    panel.x.lim = Some((low, high));
                    panel.y.lim = Some((0.0, 1.0));
                } else {
                    ruviz_test_apply_scale(&mut panel.y, scale);
                    panel.y.lim = Some((low, high));
                    panel.x.lim = Some((0.0, 1.0));
                }
                panel.patches.push(ArtistPatch {
                    kind: "rect".to_string(),
                    x,
                    y,
                    width,
                    height,
                    points: Vec::new(),
                    facecolor: Some(Color::parse("red")),
                    edgecolor: None,
                    linewidth: 1.0,
                    alpha: 1.0,
                    gid: String::new(),
                    label: String::new(),
                    key: 0,
                });
                let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                    .expect("ruviz figure renders");
                let text = String::from_utf8(svg).expect("SVG is UTF-8");
                let area = ruviz_test_plot_area(&text);
                let group = ruviz_test_data_group(&text);
                let tags = ruviz_test_tags(group, "rect");
                assert_eq!(tags.len(), 1, "{scale} {axis} should draw one patch");
                let tag = tags[0];
                let x_limits = if axis == "x" { (low, high) } else { (0.0, 1.0) };
                let y_limits = if axis == "y" { (low, high) } else { (0.0, 1.0) };
                let x_scale = (axis == "x").then_some(scale);
                let y_scale = (axis == "y").then_some(scale);
                let px0 = area.0 + ruviz_test_fraction(x, x_limits, x_scale) * area.2;
                let px1 = area.0 + ruviz_test_fraction(x + width, x_limits, x_scale) * area.2;
                let py0 = area.1 + (1.0 - ruviz_test_fraction(y, y_limits, y_scale)) * area.3;
                let py1 =
                    area.1 + (1.0 - ruviz_test_fraction(y + height, y_limits, y_scale)) * area.3;
                let expected = (
                    px0.min(px1),
                    py0.min(py1),
                    (px1 - px0).abs(),
                    (py1 - py0).abs(),
                );
                let got = (
                    ruviz_test_attr(tag, "x"),
                    ruviz_test_attr(tag, "y"),
                    ruviz_test_attr(tag, "width"),
                    ruviz_test_attr(tag, "height"),
                );
                for (name, got, want) in [
                    ("x", got.0, expected.0),
                    ("y", got.1, expected.1),
                    ("width", got.2, expected.2),
                    ("height", got.3, expected.3),
                ] {
                    assert!(
                        (got - want).abs() < 0.5,
                        "{scale} {axis} patch {name} was {got}, expected {want}"
                    );
                }
            }
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_scatter_uses_transformed_geometry() {
        for scale in ["logit", "asinh"] {
            let (low, high) = ruviz_test_scale_limits(scale);
            let values: Vec<f64> = if scale == "logit" {
                vec![0.02, 0.5, 0.98]
            } else {
                vec![-100.0, 0.0, 100.0]
            };
            let mut panel = smoke_panel();
            panel.series.clear();
            ruviz_test_apply_scale(&mut panel.x, scale);
            ruviz_test_apply_scale(&mut panel.y, scale);
            panel.x.lim = Some((low, high));
            panel.y.lim = Some((low, high));
            panel.scatter.push(Scatter {
                x: values.clone().into(),
                y: values.clone().into(),
                sizes: vec![36.0; values.len()].into(),
                values: None,
                cmap: Cmap::parse("viridis"),
                clim: None,
                colors: vec![Color::parse("blue")],
                marker: Marker::Circle,
                alpha: 1.0,
                label: String::new(),
                key: 0,
            });
            let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                .expect("ruviz figure renders");
            let text = String::from_utf8(svg).expect("SVG is UTF-8");
            let area = ruviz_test_plot_area(&text);
            let group = ruviz_test_data_group(&text);
            let tags = ruviz_test_tags(group, "circle");
            assert_eq!(tags.len(), values.len(), "{scale} scatter point count");
            let centers: Vec<(f64, f64)> = tags
                .iter()
                .map(|tag| (ruviz_test_attr(tag, "cx"), ruviz_test_attr(tag, "cy")))
                .collect();
            for &value in &values {
                let expected_x =
                    area.0 + ruviz_test_fraction(value, (low, high), Some(scale)) * area.2;
                let expected_y =
                    area.1 + (1.0 - ruviz_test_fraction(value, (low, high), Some(scale))) * area.3;
                assert!(
                    centers.iter().any(|&(x, y)| {
                        (x - expected_x).abs() < 0.5 && (y - expected_y).abs() < 0.5
                    }),
                    "{scale} scatter point {value} was not at ({expected_x}, {expected_y}): {centers:?}"
                );
            }
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_error_bars_use_transformed_geometry() {
        for scale in ["logit", "asinh"] {
            let (low, high) = ruviz_test_scale_limits(scale);
            let (center, error) = if scale == "logit" {
                (0.5, 0.3)
            } else {
                (0.0, 80.0)
            };
            let mut panel = smoke_panel();
            panel.series.clear();
            ruviz_test_apply_scale(&mut panel.x, scale);
            ruviz_test_apply_scale(&mut panel.y, scale);
            panel.x.lim = Some((low, high));
            panel.y.lim = Some((low, high));
            panel.errors.push((
                vec![center].into(),
                vec![center].into(),
                vec![error].into(),
                vec![error].into(),
                vec![error].into(),
                vec![error].into(),
                Color::parse("green"),
                0.0,
            ));
            let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                .expect("ruviz figure renders");
            let text = String::from_utf8(svg).expect("SVG is UTF-8");
            let area = ruviz_test_plot_area(&text);
            let group = ruviz_test_data_group(&text);
            let bars: Vec<(f64, f64, f64, f64)> = ruviz_test_tags(group, "line")
                .iter()
                .map(|tag| {
                    (
                        ruviz_test_attr(tag, "x1"),
                        ruviz_test_attr(tag, "y1"),
                        ruviz_test_attr(tag, "x2"),
                        ruviz_test_attr(tag, "y2"),
                    )
                })
                .filter(|&(x1, y1, x2, y2)| (x2 - x1).abs() > 0.01 || (y2 - y1).abs() > 0.01)
                .collect();
            assert_eq!(
                bars.len(),
                2,
                "{scale} should draw one horizontal and one vertical bar"
            );
            let map_x =
                |value: f64| area.0 + ruviz_test_fraction(value, (low, high), Some(scale)) * area.2;
            let map_y = |value: f64| {
                area.1 + (1.0 - ruviz_test_fraction(value, (low, high), Some(scale))) * area.3
            };
            let center_x = map_x(center);
            let center_y = map_y(center);
            let horizontal = bars
                .iter()
                .find(|&&(x1, y1, x2, y2)| (y1 - y2).abs() < 0.01 && (x1 - x2).abs() > 0.01)
                .expect("horizontal error bar exists");
            assert!(
                (horizontal.1 - center_y).abs() < 0.5,
                "{scale} horizontal error bar y was {}, expected {center_y}",
                horizontal.1
            );
            assert!(
                (horizontal.0.min(horizontal.2) - map_x(center - error)).abs() < 0.5,
                "{scale} horizontal error bar left end was {}, expected {}",
                horizontal.0.min(horizontal.2),
                map_x(center - error)
            );
            assert!(
                (horizontal.0.max(horizontal.2) - map_x(center + error)).abs() < 0.5,
                "{scale} horizontal error bar right end was {}, expected {}",
                horizontal.0.max(horizontal.2),
                map_x(center + error)
            );
            let vertical = bars
                .iter()
                .find(|&&(x1, y1, x2, y2)| (x1 - x2).abs() < 0.01 && (y1 - y2).abs() > 0.01)
                .expect("vertical error bar exists");
            assert!(
                (vertical.0 - center_x).abs() < 0.5,
                "{scale} vertical error bar x was {}, expected {center_x}",
                vertical.0
            );
            assert!(
                (vertical.1.min(vertical.3) - map_y(center + error)).abs() < 0.5,
                "{scale} vertical error bar top end was {}, expected {}",
                vertical.1.min(vertical.3),
                map_y(center + error)
            );
            assert!(
                (vertical.1.max(vertical.3) - map_y(center - error)).abs() < 0.5,
                "{scale} vertical error bar bottom end was {}, expected {}",
                vertical.1.max(vertical.3),
                map_y(center - error)
            );
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_steps_mid_use_data_midpoints() {
        for (x_scale, y_scale) in [("logit", "asinh"), ("asinh", "logit")] {
            let (x_low, x_high) = ruviz_test_scale_limits(x_scale);
            let (y_low, y_high) = ruviz_test_scale_limits(y_scale);
            let xs: Vec<f64> = if x_scale == "logit" {
                vec![0.02, 0.5, 0.98]
            } else {
                vec![-100.0, 0.0, 100.0]
            };
            let ys: Vec<f64> = if y_scale == "logit" {
                vec![0.02, 0.5, 0.98]
            } else {
                vec![-100.0, 0.0, 100.0]
            };
            let mut panel = smoke_panel();
            panel.series.clear();
            ruviz_test_apply_scale(&mut panel.x, x_scale);
            ruviz_test_apply_scale(&mut panel.y, y_scale);
            panel.x.lim = Some((x_low, x_high));
            panel.y.lim = Some((y_low, y_high));
            panel.series.push(Series {
                x: xs.clone().into(),
                y: ys.clone().into(),
                color: Color::parse("red"),
                linewidth: 2.0,
                drawstyle: DrawStyle::StepsMid,
                ..Default::default()
            });
            let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                .expect("ruviz figure renders");
            let text = String::from_utf8(svg).expect("SVG is UTF-8");
            let area = ruviz_test_plot_area(&text);
            let group = ruviz_test_data_group(&text);
            let tags = ruviz_test_tags(group, "polyline");
            assert_eq!(tags.len(), 1, "{x_scale}/{y_scale} should draw one line");
            let tag = tags[0];
            let points_start = tag.find("points=\"").expect("points attribute") + 8;
            let points_end = tag[points_start..].find('"').expect("points close") + points_start;
            let points: Vec<(f64, f64)> = tag[points_start..points_end]
                .split_whitespace()
                .map(|pair| {
                    let (x, y) = pair.split_once(',').expect("x,y pair");
                    (x.parse().expect("numeric x"), y.parse().expect("numeric y"))
                })
                .collect();
            let map_x = |value: f64| {
                area.0 + ruviz_test_fraction(value, (x_low, x_high), Some(x_scale)) * area.2
            };
            let map_y = |value: f64| {
                area.1 + (1.0 - ruviz_test_fraction(value, (y_low, y_high), Some(y_scale))) * area.3
            };
            let mid_x = (xs[0] + xs[1]) / 2.0;
            let mid_x2 = (xs[1] + xs[2]) / 2.0;
            let expected = [
                (map_x(xs[0]), map_y(ys[0])),
                (map_x(mid_x), map_y(ys[0])),
                (map_x(mid_x), map_y(ys[1])),
                (map_x(xs[1]), map_y(ys[1])),
                (map_x(mid_x2), map_y(ys[1])),
                (map_x(mid_x2), map_y(ys[2])),
                (map_x(xs[2]), map_y(ys[2])),
            ];
            assert_eq!(
                points.len(),
                expected.len(),
                "{x_scale}/{y_scale} step points"
            );
            for (i, ((got_x, got_y), (want_x, want_y))) in
                points.iter().zip(expected.iter()).enumerate()
            {
                assert!(
                    (got_x - want_x).abs() < 0.5 && (got_y - want_y).abs() < 0.5,
                    "{x_scale}/{y_scale} step point {i} was ({got_x}, {got_y}), expected ({want_x}, {want_y})"
                );
            }
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_auto_limits_pad_in_chart_space() {
        for scale in ["logit", "asinh"] {
            let ys: Vec<f64> = if scale == "logit" {
                vec![0.2, 0.5, 0.8]
            } else {
                vec![-50.0, 0.0, 50.0]
            };
            let chart_low = ruviz_test_scale_value(ys[0], scale);
            let chart_high = ruviz_test_scale_value(*ys.last().expect("values exist"), scale);
            let chart_limits = crate::layout::padded_range(chart_low, chart_high);
            let mut panel = smoke_panel();
            panel.series.clear();
            ruviz_test_apply_scale(&mut panel.y, scale);
            panel.x.lim = Some((0.0, 2.0));
            panel.series.push(Series {
                x: vec![0.0, 1.0, 2.0].into(),
                y: ys.clone().into(),
                color: Color::parse("red"),
                linewidth: 2.0,
                ..Default::default()
            });
            let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                .expect("ruviz figure renders");
            let text = String::from_utf8(svg).expect("SVG is UTF-8");
            let area = ruviz_test_plot_area(&text);
            let group = ruviz_test_data_group(&text);
            let tags = ruviz_test_tags(group, "polyline");
            assert_eq!(tags.len(), 1, "{scale} should draw one line");
            let tag = tags[0];
            let points_start = tag.find("points=\"").expect("points attribute") + 8;
            let points_end = tag[points_start..].find('"').expect("points close") + points_start;
            let points: Vec<(f64, f64)> = tag[points_start..points_end]
                .split_whitespace()
                .map(|pair| {
                    let (x, y) = pair.split_once(',').expect("x,y pair");
                    (x.parse().expect("numeric x"), y.parse().expect("numeric y"))
                })
                .collect();
            assert_eq!(points.len(), ys.len());
            for (i, (&(got_x, got_y), (&raw_x, &raw_y))) in points
                .iter()
                .zip([0.0, 1.0, 2.0].iter().zip(ys.iter()))
                .enumerate()
            {
                let want_x = area.0 + (raw_x / 2.0) * area.2;
                let chart_y = ruviz_test_scale_value(raw_y, scale);
                let fraction = (chart_y - chart_limits.0) / (chart_limits.1 - chart_limits.0);
                let want_y = area.1 + (1.0 - fraction) * area.3;
                assert!(
                    (got_x - want_x).abs() < 0.5 && (got_y - want_y).abs() < 0.5,
                    "{scale} auto-limit point {i} was ({got_x}, {got_y}), expected ({want_x}, {want_y})"
                );
            }
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_band_uses_transformed_geometry() {
        for scale in ["logit", "asinh"] {
            let (low, high) = ruviz_test_scale_limits(scale);
            let (x0, x1, y0, y1) = if scale == "logit" {
                (0.2, 0.5, 0.2, 0.5)
            } else {
                (-50.0, 50.0, -50.0, 50.0)
            };
            let mut panel = smoke_panel();
            panel.series.clear();
            ruviz_test_apply_scale(&mut panel.x, scale);
            ruviz_test_apply_scale(&mut panel.y, scale);
            panel.x.lim = Some((low, high));
            panel.y.lim = Some((low, high));
            panel.bands.push(Band {
                x: vec![x0, x1, x1, x0].into(),
                y: vec![y0, y0, y1, y1].into(),
                color: Color::parse("red"),
                alpha: None,
                label: String::new(),
                key: 0,
                cells: 0,
                cell_colors: String::new(),
                gid: String::new(),
            });
            let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                .expect("ruviz figure renders");
            let text = String::from_utf8(svg).expect("SVG is UTF-8");
            let area = ruviz_test_plot_area(&text);
            let group = ruviz_test_data_group(&text);
            let tags = ruviz_test_tags(group, "polygon");
            assert!(!tags.is_empty(), "{scale} band should draw a polygon");
            let tag = tags[0];
            let points_start = tag.find("points=\"").expect("points attribute") + 8;
            let points_end = tag[points_start..].find('"').expect("points close") + points_start;
            let mut bbox = (
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            );
            for pair in tag[points_start..points_end].split_whitespace() {
                let (x, y) = pair.split_once(',').expect("x,y pair");
                let x: f64 = x.parse().expect("numeric x");
                let y: f64 = y.parse().expect("numeric y");
                bbox.0 = bbox.0.min(x);
                bbox.1 = bbox.1.min(y);
                bbox.2 = bbox.2.max(x);
                bbox.3 = bbox.3.max(y);
            }
            let expected = (
                area.0 + ruviz_test_fraction(x0, (low, high), Some(scale)) * area.2,
                area.1 + (1.0 - ruviz_test_fraction(y1, (low, high), Some(scale))) * area.3,
                area.0 + ruviz_test_fraction(x1, (low, high), Some(scale)) * area.2,
                area.1 + (1.0 - ruviz_test_fraction(y0, (low, high), Some(scale))) * area.3,
            );
            for (name, got, want) in [
                ("left", bbox.0, expected.0),
                ("top", bbox.1, expected.1),
                ("right", bbox.2, expected.2),
                ("bottom", bbox.3, expected.3),
            ] {
                assert!(
                    (got - want).abs() < 0.5,
                    "{scale} band {name} was {got}, expected {want}"
                );
            }
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_image_uses_transformed_extent() {
        for scale in ["logit", "asinh"] {
            let (low, high) = ruviz_test_scale_limits(scale);
            let (x0, x1, y0, y1) = if scale == "logit" {
                (0.2, 0.5, 0.2, 0.5)
            } else {
                (-50.0, 50.0, -50.0, 50.0)
            };
            let mut panel = smoke_panel();
            panel.series.clear();
            ruviz_test_apply_scale(&mut panel.x, scale);
            ruviz_test_apply_scale(&mut panel.y, scale);
            panel.x.lim = Some((low, high));
            panel.y.lim = Some((low, high));
            panel.images.push((
                OwnedArrayD::from_array(ndarray::array![[0.0, 1.0], [1.0, 0.0]].into_dyn()),
                Cmap::parse("viridis"),
                None,
                None,
                (x0, x1, y0, y1),
                false,
                1.0,
                "nearest".to_string(),
            ));
            let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                .expect("ruviz figure renders");
            let text = String::from_utf8(svg).expect("SVG is UTF-8");
            let area = ruviz_test_plot_area(&text);
            let group = ruviz_test_data_group(&text);
            let tags = ruviz_test_tags(group, "rect");
            assert_eq!(tags.len(), 4, "{scale} image should draw four cells");
            let mut bbox = (
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            );
            for tag in tags {
                let x = ruviz_test_attr(tag, "x");
                let y = ruviz_test_attr(tag, "y");
                let width = ruviz_test_attr(tag, "width");
                let height = ruviz_test_attr(tag, "height");
                bbox.0 = bbox.0.min(x);
                bbox.1 = bbox.1.min(y);
                bbox.2 = bbox.2.max(x + width);
                bbox.3 = bbox.3.max(y + height);
            }
            let expected = (
                area.0 + ruviz_test_fraction(x0, (low, high), Some(scale)) * area.2,
                area.1 + (1.0 - ruviz_test_fraction(y1, (low, high), Some(scale))) * area.3,
                area.0 + ruviz_test_fraction(x1, (low, high), Some(scale)) * area.2,
                area.1 + (1.0 - ruviz_test_fraction(y0, (low, high), Some(scale))) * area.3,
            );
            for (name, got, want) in [
                ("left", bbox.0, expected.0),
                ("top", bbox.1, expected.1),
                ("right", bbox.2, expected.2),
                ("bottom", bbox.3, expected.3),
            ] {
                assert!(
                    (got - want).abs() < 0.5,
                    "{scale} image {name} was {got}, expected {want}"
                );
            }
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_imshow_opacity_applies_to_heatmap_cells() {
        let mut panel = smoke_panel();
        panel.series.clear();
        panel.images.push((
            OwnedArrayD::from_array(ndarray::array![[0.0, 1.0], [1.0, 0.0]].into_dyn()),
            Cmap::parse("viridis"),
            None,
            None,
            (0.0, 2.0, 0.0, 2.0),
            false,
            0.5,
            "nearest".to_string(),
        ));
        let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
            .expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        let group = ruviz_test_data_group(&text);
        let cells = ruviz_test_tags(group, "rect");
        assert_eq!(cells.len(), 4, "a small 2-D image should draw four cells");
        for tag in cells {
            let start = tag.find("rgba(").expect("cell fill is rgba") + 5;
            let end = start + tag[start..].find(')').expect("rgba closes");
            let opacity = tag[start..end]
                .rsplit(',')
                .next()
                .expect("rgba has an alpha field")
                .trim()
                .parse::<f64>()
                .expect("alpha is numeric");
            assert!(
                (opacity - 0.5).abs() < 0.01,
                "2-D image cell opacity was {opacity}, expected 0.5"
            );
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_large_imshow_embeds_a_raster_instead_of_cells() {
        let size = 160;
        let data =
            ndarray::Array2::from_shape_fn((size, size), |(y, x)| (y * size + x) as f64 % 3.0);
        let mut panel = smoke_panel();
        panel.series.clear();
        panel.images.push((
            OwnedArrayD::from_array(data.into_dyn()),
            Cmap::parse("viridis"),
            None,
            None,
            (0.0, size as f64, 0.0, size as f64),
            false,
            0.5,
            "nearest".to_string(),
        ));
        let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
            .expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        let group = ruviz_test_data_group(&text);
        assert_eq!(
            ruviz_test_tags(group, "image").len(),
            1,
            "a large 2-D image should embed one raster"
        );
        assert!(
            ruviz_test_tags(group, "rect").is_empty(),
            "a large 2-D image should not draw one rect per cell"
        );
        assert!(
            text.len() < 200_000,
            "large image SVG should stay small, got {} bytes",
            text.len()
        );
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_collection_uses_transformed_geometry() {
        for scale in ["logit", "asinh"] {
            let (low, high) = ruviz_test_scale_limits(scale);
            let (px, py, sx0, sy0, sx1, sy1) = if scale == "logit" {
                (0.5, 0.5, 0.2, 0.5, 0.5, 0.8)
            } else {
                (0.0, 0.0, -50.0, 0.0, 0.0, 50.0)
            };
            let mut panel = smoke_panel();
            panel.series.clear();
            ruviz_test_apply_scale(&mut panel.x, scale);
            ruviz_test_apply_scale(&mut panel.y, scale);
            panel.x.lim = Some((low, high));
            panel.y.lim = Some((low, high));
            panel.collections.push(ArtistCollection {
                points: vec![px, py],
                segments: vec![vec![sx0, sy0, sx1, sy1]],
                sizes: vec![36.0],
                colors: vec![Color::parse("blue")],
                marker: Marker::Circle,
                alpha: 1.0,
                linewidth: 2.0,
                label: String::new(),
                key: 0,
            });
            let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                .expect("ruviz figure renders");
            let text = String::from_utf8(svg).expect("SVG is UTF-8");
            let area = ruviz_test_plot_area(&text);
            let group = ruviz_test_data_group(&text);
            let map_x =
                |value: f64| area.0 + ruviz_test_fraction(value, (low, high), Some(scale)) * area.2;
            let map_y = |value: f64| {
                area.1 + (1.0 - ruviz_test_fraction(value, (low, high), Some(scale))) * area.3
            };
            let circles = ruviz_test_tags(group, "circle");
            assert_eq!(circles.len(), 1, "{scale} collection should draw one point");
            assert!(
                (ruviz_test_attr(circles[0], "cx") - map_x(px)).abs() < 0.5
                    && (ruviz_test_attr(circles[0], "cy") - map_y(py)).abs() < 0.5,
                "{scale} collection point was not at the transformed position"
            );
            let polylines = ruviz_test_tags(group, "polyline");
            assert_eq!(
                polylines.len(),
                1,
                "{scale} collection should draw one segment"
            );
            let tag = polylines[0];
            let points_start = tag.find("points=\"").expect("points attribute") + 8;
            let points_end = tag[points_start..].find('"').expect("points close") + points_start;
            let points: Vec<(f64, f64)> = tag[points_start..points_end]
                .split_whitespace()
                .map(|pair| {
                    let (x, y) = pair.split_once(',').expect("x,y pair");
                    (x.parse().expect("numeric x"), y.parse().expect("numeric y"))
                })
                .collect();
            assert_eq!(points.len(), 2);
            let expected = [(map_x(sx0), map_y(sy0)), (map_x(sx1), map_y(sy1))];
            for (i, ((got_x, got_y), (want_x, want_y))) in
                points.iter().zip(expected.iter()).enumerate()
            {
                assert!(
                    (got_x - want_x).abs() < 0.5 && (got_y - want_y).abs() < 0.5,
                    "{scale} collection point {i} was ({got_x}, {got_y}), expected ({want_x}, {want_y})"
                );
            }
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_annotation_uses_transformed_position() {
        for scale in ["logit", "asinh"] {
            let (low, high) = ruviz_test_scale_limits(scale);
            let (x, y) = if scale == "logit" {
                (0.5, 0.5)
            } else {
                (0.0, 0.0)
            };
            let mut panel = smoke_panel();
            panel.series.clear();
            ruviz_test_apply_scale(&mut panel.x, scale);
            ruviz_test_apply_scale(&mut panel.y, scale);
            panel.x.lim = Some((low, high));
            panel.y.lim = Some((low, high));
            panel.texts.push((
                x,
                y,
                "marker".to_string(),
                Color::parse("green"),
                10.0,
                "left".to_string(),
                "bottom".to_string(),
                None,
                0.0,
                String::new(),
                (0.0, 0.0),
            ));
            let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                .expect("ruviz figure renders");
            let text = String::from_utf8(svg).expect("SVG is UTF-8");
            let area = ruviz_test_plot_area(&text);
            let marker = ">marker</text>";
            let end = text.find(marker).expect("annotation text exists");
            let start = text[..end].rfind("<text").expect("annotation tag exists");
            let tag = &text[start..end];
            let got_x = ruviz_test_attr(tag, "x");
            let got_y = ruviz_test_attr(tag, "y");
            let want_x = area.0 + ruviz_test_fraction(x, (low, high), Some(scale)) * area.2;
            let want_y = area.1 + (1.0 - ruviz_test_fraction(y, (low, high), Some(scale))) * area.3;
            assert!(
                (got_x - want_x).abs() < 0.5 && (got_y - want_y).abs() < 0.5,
                "{scale} annotation was at ({got_x}, {got_y}), expected ({want_x}, {want_y})"
            );
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_line_contours_use_raw_interpolation() {
        for scale in ["logit", "asinh"] {
            let (low, high) = ruviz_test_scale_limits(scale);
            let (x0, x1) = if scale == "logit" {
                (0.1, 0.8)
            } else {
                (-50.0, 50.0)
            };
            let mid = (x0 + x1) / 2.0;
            let mut panel = smoke_panel();
            panel.series.clear();
            ruviz_test_apply_scale(&mut panel.x, scale);
            ruviz_test_apply_scale(&mut panel.y, scale);
            panel.x.lim = Some((low, high));
            panel.y.lim = Some((low, high));
            panel.contours.push((
                vec![x0, x1].into(),
                vec![x0, x1].into(),
                OwnedArray2::from_array(ndarray::array![[0.0, 1.0], [1.0, 0.0]]),
                vec![0.5],
                vec![2.0],
                vec![Color::parse("red")],
                Cmap::parse("viridis"),
                false,
                1.0,
                Vec::new(),
            ));
            let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                .expect("ruviz figure renders");
            let text = String::from_utf8(svg).expect("SVG is UTF-8");
            let area = ruviz_test_plot_area(&text);
            let group = ruviz_test_data_group(&text);
            let tags = ruviz_test_tags(group, "polyline");
            assert_eq!(tags.len(), 2, "{scale} should draw two contour legs");
            let map_x =
                |value: f64| area.0 + ruviz_test_fraction(value, (low, high), Some(scale)) * area.2;
            let map_y = |value: f64| {
                area.1 + (1.0 - ruviz_test_fraction(value, (low, high), Some(scale))) * area.3
            };
            let expected = [[(mid, x0), (x1, mid)], [(x0, mid), (mid, x1)]];
            for (tag, expected_leg) in tags.iter().zip(expected.iter()) {
                let points_start = tag.find("points=\"").expect("points attribute") + 8;
                let points_end =
                    tag[points_start..].find('"').expect("points close") + points_start;
                let points: Vec<(f64, f64)> = tag[points_start..points_end]
                    .split_whitespace()
                    .map(|pair| {
                        let (x, y) = pair.split_once(',').expect("x,y pair");
                        (x.parse().expect("numeric x"), y.parse().expect("numeric y"))
                    })
                    .collect();
                assert_eq!(points.len(), 2);
                for (i, (&(got_x, got_y), &(raw_x, raw_y))) in
                    points.iter().zip(expected_leg.iter()).enumerate()
                {
                    let want_x = map_x(raw_x);
                    let want_y = map_y(raw_y);
                    assert!(
                        (got_x - want_x).abs() < 0.5 && (got_y - want_y).abs() < 0.5,
                        "{scale} contour point {i} was ({got_x}, {got_y}), expected ({want_x}, {want_y})"
                    );
                }
            }
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_filled_contours_use_raw_interpolation() {
        for scale in ["logit", "asinh"] {
            let (low, high) = ruviz_test_scale_limits(scale);
            let (x0, x1) = if scale == "logit" {
                (0.1, 0.8)
            } else {
                (-50.0, 50.0)
            };
            let quarter = x0 + 0.25 * (x1 - x0);
            let three_quarters = x0 + 0.75 * (x1 - x0);
            let mut panel = smoke_panel();
            panel.series.clear();
            ruviz_test_apply_scale(&mut panel.x, scale);
            ruviz_test_apply_scale(&mut panel.y, scale);
            panel.x.lim = Some((low, high));
            panel.y.lim = Some((low, high));
            panel.contours.push((
                vec![x0, x1].into(),
                vec![x0, x1].into(),
                OwnedArray2::from_array(ndarray::array![[0.0, 1.0], [1.0, 0.0]]),
                vec![0.25, 0.75],
                vec![2.0],
                vec![Color::parse("red")],
                Cmap::parse("viridis"),
                true,
                1.0,
                Vec::new(),
            ));
            let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                .expect("ruviz figure renders");
            let text = String::from_utf8(svg).expect("SVG is UTF-8");
            let area = ruviz_test_plot_area(&text);
            let group = ruviz_test_data_group(&text);
            let tags = ruviz_test_tags(group, "polygon");
            assert!(!tags.is_empty(), "{scale} should draw filled contours");
            let map_x =
                |value: f64| area.0 + ruviz_test_fraction(value, (low, high), Some(scale)) * area.2;
            let map_y = |value: f64| {
                area.1 + (1.0 - ruviz_test_fraction(value, (low, high), Some(scale))) * area.3
            };
            let expected_vertices = [
                (map_x(quarter), map_y(x0)),
                (map_x(three_quarters), map_y(x0)),
                (map_x(x0), map_y(quarter)),
                (map_x(x0), map_y(three_quarters)),
            ];
            let mut points = Vec::new();
            for tag in tags {
                let points_start = tag.find("points=\"").expect("points attribute") + 8;
                let points_end =
                    tag[points_start..].find('"').expect("points close") + points_start;
                for pair in tag[points_start..points_end].split_whitespace() {
                    let (x, y) = pair.split_once(',').expect("x,y pair");
                    points.push((
                        x.parse::<f64>().expect("numeric x"),
                        y.parse::<f64>().expect("numeric y"),
                    ));
                }
            }
            for (want_x, want_y) in expected_vertices {
                assert!(
                    points
                        .iter()
                        .any(|&(x, y)| { (x - want_x).abs() < 0.5 && (y - want_y).abs() < 0.5 }),
                    "{scale} filled contour is missing vertex ({want_x}, {want_y})"
                );
            }
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_contours_keep_colorbar() {
        for scale in ["logit", "asinh"] {
            let (low, high) = ruviz_test_scale_limits(scale);
            let (x0, x1) = if scale == "logit" {
                (0.1, 0.8)
            } else {
                (-50.0, 50.0)
            };
            for filled in [false, true] {
                let mut panel = smoke_panel();
                panel.series.clear();
                ruviz_test_apply_scale(&mut panel.x, scale);
                ruviz_test_apply_scale(&mut panel.y, scale);
                panel.x.lim = Some((low, high));
                panel.y.lim = Some((low, high));
                panel.contours.push((
                    vec![x0, x1].into(),
                    vec![x0, x1].into(),
                    OwnedArray2::from_array(ndarray::array![[0.0, 1.0], [1.0, 0.0]]),
                    vec![0.25, 0.75],
                    vec![2.0],
                    vec![Color::parse("red")],
                    Cmap::parse("viridis"),
                    filled,
                    1.0,
                    Vec::new(),
                ));
                panel.colorbar = Some((
                    Cmap::parse("viridis"),
                    0.25,
                    0.75,
                    "height".to_string(),
                    false,
                    None,
                    10.0,
                    "vertical".to_string(),
                    "neither".to_string(),
                    false,
                    0.05,
                    false,
                ));
                let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                    .expect("ruviz figure renders");
                let text = String::from_utf8(svg).expect("SVG is UTF-8");
                let area = ruviz_test_plot_area(&text);
                let group = ruviz_test_data_group(&text);
                if filled {
                    assert!(
                        !ruviz_test_tags(group, "polygon").is_empty(),
                        "{scale} filled contour should still draw polygons"
                    );
                } else {
                    assert_eq!(
                        ruviz_test_tags(group, "polyline").len(),
                        4,
                        "{scale} line contour should still draw four legs"
                    );
                }
                let strip_rects = ruviz_test_tags(&text, "rect")
                    .into_iter()
                    .filter(|tag| ruviz_test_attr(tag, "x") > area.0 + area.2)
                    .count();
                assert!(
                    strip_rects > 10,
                    "{scale} filled={filled} should draw a colorbar strip, got {strip_rects} rects"
                );
                assert!(
                    text.contains(">height</text>"),
                    "{scale} filled={filled} should draw the colorbar label"
                );
            }
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_contour_colorbar_does_not_change_manual_limits() {
        for scale in ["logit", "asinh"] {
            let (low, high) = if scale == "logit" {
                (0.1, 0.8)
            } else {
                (-50.0, 50.0)
            };
            let chart_low = ruviz_test_scale_value(low, scale);
            let chart_high = ruviz_test_scale_value(high, scale);
            let chart_limits = crate::layout::padded_range(chart_low, chart_high);
            let mut panel = smoke_panel();
            panel.series.clear();
            panel.axis_off = true;
            ruviz_test_apply_scale(&mut panel.x, scale);
            ruviz_test_apply_scale(&mut panel.y, scale);
            panel.series.push(Series {
                x: vec![low, high].into(),
                y: vec![low, high].into(),
                color: Color::parse("red"),
                linewidth: 2.0,
                ..Default::default()
            });
            for _ in 0..2 {
                panel.contours.push((
                    vec![low, high].into(),
                    vec![low, high].into(),
                    OwnedArray2::from_array(ndarray::array![[0.0, 1.0], [1.0, 0.0]]),
                    vec![0.25, 0.75],
                    vec![2.0],
                    vec![Color::parse("red")],
                    Cmap::parse("viridis"),
                    true,
                    1.0,
                    Vec::new(),
                ));
            }
            panel.colorbar = Some((
                Cmap::parse("viridis"),
                0.25,
                0.75,
                "height".to_string(),
                false,
                None,
                10.0,
                "vertical".to_string(),
                "neither".to_string(),
                false,
                0.05,
                false,
            ));
            let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                .expect("ruviz figure renders");
            let text = String::from_utf8(svg).expect("SVG is UTF-8");
            let area = ruviz_test_plot_area(&text);
            let group = ruviz_test_data_group(&text);
            assert_eq!(
                text.matches(">height</text>").count(),
                1,
                "{scale} should draw exactly one colorbar label"
            );
            let tags = ruviz_test_tags(group, "polyline");
            let want = [low, high].map(|raw| {
                let chart = ruviz_test_scale_value(raw, scale);
                let fraction = (chart - chart_limits.0) / (chart_limits.1 - chart_limits.0);
                (
                    area.0 + fraction * area.2,
                    area.1 + (1.0 - fraction) * area.3,
                )
            });
            let found = tags.iter().any(|tag| {
                let points_start = tag.find("points=\"").expect("points attribute") + 8;
                let points_end =
                    tag[points_start..].find('"').expect("points close") + points_start;
                let points: Vec<(f64, f64)> = tag[points_start..points_end]
                    .split_whitespace()
                    .map(|pair| {
                        let (x, y) = pair.split_once(',').expect("x,y pair");
                        (x.parse().expect("numeric x"), y.parse().expect("numeric y"))
                    })
                    .collect();
                points.len() == 2
                    && points
                        .iter()
                        .zip(want)
                        .all(|(&(got_x, got_y), (want_x, want_y))| {
                            (got_x - want_x).abs() < 0.5 && (got_y - want_y).abs() < 0.5
                        })
            });
            assert!(
                found,
                "{scale} should draw the data line from ({low}, {low}) to ({high}, {high}) among {} polylines",
                tags.len()
            );
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_contours_use_one_panel_colorbar_range() {
        let low = 0.1;
        let high = 0.8;
        let mut panel = smoke_panel();
        panel.series.clear();
        ruviz_test_apply_scale(&mut panel.x, "logit");
        ruviz_test_apply_scale(&mut panel.y, "logit");
        panel.x.lim = Some((low, high));
        panel.y.lim = Some((low, high));
        let z = ndarray::array![
            [0.0, 1.0, 0.0, 1.0, 0.0],
            [1.0, 0.0, 1.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0, 0.0],
            [1.0, 0.0, 1.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0, 0.0],
        ];
        let coords: Vec<f64> = (0..5)
            .map(|i| low + (high - low) * i as f64 / 4.0)
            .collect();
        for (array, levels, cmap) in [
            (z.clone(), vec![0.25, 0.75], "viridis"),
            (
                z.mapv(|value| value * 20.0 + 25.0),
                vec![30.0, 40.0],
                "magma",
            ),
        ] {
            panel.contours.push((
                coords.clone().into(),
                coords.clone().into(),
                OwnedArray2::from_array(array),
                levels,
                vec![2.0],
                vec![Color::parse("red")],
                Cmap::parse(cmap),
                true,
                1.0,
                Vec::new(),
            ));
        }
        panel.colorbar = Some((
            Cmap::parse("viridis"),
            2.0,
            4.0,
            "height".to_string(),
            false,
            None,
            10.0,
            "vertical".to_string(),
            "neither".to_string(),
            false,
            0.05,
            false,
        ));
        let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
            .expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        assert_eq!(
            text.matches(">height</text>").count(),
            1,
            "two logit contours should draw one colorbar label"
        );
        for label in ["2.50", "3.00", "3.50"] {
            assert_eq!(
                text.matches(&format!(">{label}</text>")).count(),
                1,
                "panel colorbar tick {label} should appear once"
            );
        }
        for label in ["0.5", "30", "40"] {
            assert!(
                !text.contains(&format!(">{label}</text>")),
                "unexpected contour-range tick {label}"
            );
        }
        let group = ruviz_test_data_group(&text);
        assert!(
            !ruviz_test_tags(group, "polygon").is_empty(),
            "two logit contours should draw filled polygons"
        );
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_scatter_colorbar_uses_panel_range() {
        let mut panel = smoke_panel();
        panel.series.clear();
        panel.x.lim = Some((0.0, 10.0));
        panel.y.lim = Some((0.0, 10.0));
        panel.scatter.push(Scatter {
            x: vec![1.0, 3.0, 7.0, 9.0].into(),
            y: vec![1.0, 5.0, 3.0, 9.0].into(),
            sizes: vec![36.0; 4].into(),
            values: Some(vec![0.25, 0.25, 0.75, 0.75].into()),
            cmap: Cmap::parse("viridis"),
            clim: Some((0.25, 0.75)),
            colors: Vec::new(),
            marker: Marker::Circle,
            alpha: 1.0,
            label: String::new(),
            key: 0,
        });
        panel.colorbar = Some((
            Cmap::parse("viridis"),
            0.25,
            0.75,
            "level".to_string(),
            false,
            None,
            10.0,
            "vertical".to_string(),
            "neither".to_string(),
            false,
            0.05,
            false,
        ));
        let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
            .expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        assert_eq!(
            text.matches(">level</text>").count(),
            1,
            "scatter should draw one colorbar label"
        );
        for label in ["0.3", "0.4", "0.5", "0.6", "0.7"] {
            assert_eq!(
                text.matches(&format!(">{label}</text>")).count(),
                1,
                "scatter colorbar tick {label} should appear once"
            );
        }
        let area = ruviz_test_plot_area(&text);
        let strip_rects = ruviz_test_tags(&text, "rect")
            .into_iter()
            .filter(|tag| ruviz_test_attr(tag, "x") > area.0 + area.2)
            .count();
        assert!(
            strip_rects > 10,
            "scatter should draw a colorbar strip, got {strip_rects} rects"
        );
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_native_contours_use_one_panel_colorbar() {
        let mut panel = smoke_panel();
        panel.series.clear();
        panel.x.lim = Some((0.0, 10.0));
        panel.y.lim = Some((0.0, 10.0));
        let z = ndarray::array![
            [0.0, 1.0, 0.0, 1.0, 0.0],
            [1.0, 0.0, 1.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0, 0.0],
            [1.0, 0.0, 1.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0, 0.0],
        ];
        let coords: Vec<f64> = (0..5).map(|i| 1.0 + 7.0 * i as f64 / 4.0).collect();
        for (array, levels, cmap) in [
            (z.clone(), vec![0.25, 0.75], "viridis"),
            (
                z.mapv(|value| value * 20.0 + 25.0),
                vec![30.0, 40.0],
                "magma",
            ),
        ] {
            panel.contours.push((
                coords.clone().into(),
                coords.clone().into(),
                OwnedArray2::from_array(array),
                levels,
                vec![2.0],
                vec![Color::parse("red")],
                Cmap::parse(cmap),
                true,
                1.0,
                Vec::new(),
            ));
        }
        panel.colorbar = Some((
            Cmap::parse("viridis"),
            2.0,
            4.0,
            "height".to_string(),
            false,
            None,
            10.0,
            "vertical".to_string(),
            "neither".to_string(),
            false,
            0.05,
            false,
        ));
        let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
            .expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        assert_eq!(
            text.matches(">height</text>").count(),
            1,
            "two native contours should draw one colorbar label"
        );
        for label in ["2.50", "3.00", "3.50"] {
            assert_eq!(
                text.matches(&format!(">{label}</text>")).count(),
                1,
                "panel colorbar tick {label} should appear once"
            );
        }
        for label in ["0.5", "30", "40"] {
            assert!(
                !text.contains(&format!(">{label}</text>")),
                "unexpected contour-range tick {label}"
            );
        }
        let group = ruviz_test_data_group(&text);
        assert!(
            !ruviz_test_tags(group, "polygon").is_empty(),
            "two native contours should draw filled polygons"
        );
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_horizontal_log_colorbar_options() {
        let mut panel = smoke_panel();
        panel.series.clear();
        panel.x.lim = Some((0.1, 0.8));
        panel.y.lim = Some((0.1, 0.8));
        let coords: Vec<f64> = (0..5).map(|i| 0.1 + 0.7 * i as f64 / 4.0).collect();
        panel.contours.push((
            coords.clone().into(),
            coords.into(),
            OwnedArray2::from_array(ndarray::array![
                [0.0, 1.0, 0.0, 1.0, 0.0],
                [1.0, 0.0, 1.0, 0.0, 1.0],
                [0.0, 1.0, 0.0, 1.0, 0.0],
                [1.0, 0.0, 1.0, 0.0, 1.0],
                [0.0, 1.0, 0.0, 1.0, 0.0],
            ]),
            vec![1.0, 1000.0],
            vec![2.0],
            vec![Color::parse("red")],
            Cmap::parse("viridis"),
            true,
            1.0,
            Vec::new(),
        ));
        panel.colorbar = Some((
            Cmap::parse("viridis"),
            1.0,
            1000.0,
            "level".to_string(),
            true,
            Some((20.0, 90.0)),
            10.0,
            "horizontal".to_string(),
            "both".to_string(),
            false,
            0.1,
            false,
        ));
        let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
            .expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        assert_eq!(
            text.matches(">level</text>").count(),
            1,
            "horizontal log colorbar should draw one label"
        );
        assert_eq!(
            text.matches(">25.1189</text>").count(),
            1,
            "log colorbar should use the display limits"
        );
        assert_eq!(
            text.matches(">79.4328</text>").count(),
            1,
            "log colorbar should use the display limits"
        );
        let end = text.find(">level</text>").expect("colorbar label");
        let start = text[..end].rfind("<text").expect("label tag");
        assert!(
            !text[start..end].contains("rotate("),
            "horizontal colorbar label should not be rotated"
        );
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_uses_custom_fonts_and_rotated_ticks() {
        let mut panel = smoke_panel();
        panel.title = "Custom Title".to_string();
        panel.title_family = Some("DejaVu Sans Mono".to_string());
        panel.font_family = "DejaVu Serif".to_string();
        panel.foreground = Some(Color::parse("#ff0000"));
        panel.x.label = "X Label".to_string();
        panel.x.label_family = Some("DejaVu Serif".to_string());
        panel.x.label_color = Some(Color::parse("#00aa00"));
        panel.y.label = "Y Label".to_string();
        panel.y.label_family = Some("DejaVu Sans Mono".to_string());
        panel.y.label_color = Some(Color::parse("#0000ff"));
        panel.ticks.xstyle.rotation = 45.0;
        panel.ticks.ystyle.rotation = 90.0;

        let svg = render_figure((500, 400), (1, 1), &[panel], smoke_options("svg"))
            .expect("ruviz custom-font figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        let tag_for = |needle: &str| -> &str {
            let end = text
                .find(&format!(">{needle}</text>"))
                .unwrap_or_else(|| panic!("missing text {needle}"));
            let start = text[..end].rfind("<text").expect("text tag exists");
            &text[start..end]
        };

        let title = tag_for("Custom Title");
        assert!(title.contains("font-family=\"DejaVu Sans Mono\""));
        assert!(title.contains("fill=\"#FF0000\""));
        let x_label = tag_for("X Label");
        assert!(x_label.contains("font-family=\"DejaVu Serif\""));
        assert!(x_label.contains("fill=\"#00AA00\""));
        let y_label = tag_for("Y Label");
        assert!(y_label.contains("font-family=\"DejaVu Sans Mono\""));
        assert!(y_label.contains("fill=\"#0000FF\""));

        let rotated = text
            .find("transform=\"rotate(90")
            .expect("rotated tick label");
        let tick_start = text[..rotated].rfind("<text").expect("tick tag exists");
        let tick_end = text[tick_start..].find("</text>").expect("tick tag closes") + tick_start;
        let tick = &text[tick_start..tick_end];
        assert!(tick.contains("font-family=\"DejaVu Serif\""));
        assert!(
            text.matches("transform=\"rotate(90").count() >= 2,
            "both x and y tick labels should rotate"
        );
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_twin_y_label_and_ticks_use_right_side() {
        let mut primary = smoke_panel();
        primary.title.clear();
        primary.y.label = "left".to_string();
        primary.y.label_color = Some(Color::parse("#c44e52"));
        primary.twin_gap = 0.12;
        primary.twin_reserve = "y".to_string();
        primary.bounds = Some((0.1, 0.1, 0.8, 0.8));
        primary.axes_bounds = false;

        let mut twin = smoke_panel();
        twin.title.clear();
        twin.y.label = "right".to_string();
        twin.y.label_color = Some(Color::parse("#4c72b0"));
        twin.series = vec![Series {
            x: vec![0.0, 1.0, 2.0].into(),
            y: vec![100.0, 50.0, 10.0].into(),
            color: Color::parse("blue"),
            ..Default::default()
        }];
        twin.twin = "y".to_string();
        twin.twin_gap = 0.12;
        twin.twin_reserve = "y".to_string();
        twin.bounds = primary.bounds;
        twin.axes_bounds = false;
        twin.facecolor = Some(Color::parse("none"));
        twin.ticks.hide_xlabels = true;

        let svg = render_figure((500, 400), (1, 1), &[primary, twin], smoke_options("svg"))
            .expect("ruviz twin figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        let area = ruviz_test_plot_area(&text);
        let left = area.0;
        let right = area.0 + area.2;

        let label = text.find(">right</tspan>").expect("twin y label");
        let label_start = text[..label].rfind("<text").expect("twin y label tag");
        let label_tag = &text[label_start..label];
        let label_x = ruviz_test_attr(label_tag, "x");
        assert!(
            label_x > right,
            "twin y label should sit right of the plot area: {label_x} <= {right}"
        );
        assert!(
            label_tag.contains("rotate("),
            "twin y label should be rotated"
        );

        let tick = text.find(">100</text>").expect("twin y tick label");
        let tick_start = text[..tick].rfind("<text").expect("twin y tick tag");
        let tick_x = ruviz_test_attr(&text[tick_start..tick], "x");
        assert!(
            tick_x > right,
            "twin y ticks should sit right of the plot area: {tick_x} <= {right}"
        );

        let left_label = text.find(">left</text>").expect("primary y label");
        let left_start = text[..left_label]
            .rfind("<text")
            .expect("primary y label tag");
        let left_x = ruviz_test_attr(&text[left_start..left_label], "x");
        assert!(
            left_x < left,
            "primary y label should stay left of the plot area: {left_x} >= {left}"
        );
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_logit_and_asinh_quiver_uses_transformed_origin() {
        for scale in ["logit", "asinh"] {
            let (low, high) = ruviz_test_scale_limits(scale);
            let (x, y) = if scale == "logit" {
                (0.5, 0.5)
            } else {
                (0.0, 0.0)
            };
            let mut panel = smoke_panel();
            panel.series.clear();
            ruviz_test_apply_scale(&mut panel.x, scale);
            ruviz_test_apply_scale(&mut panel.y, scale);
            panel.x.lim = Some((low, high));
            panel.y.lim = Some((low, high));
            let mut arrow = quiver_test_arrow();
            arrow.x = vec![x].into();
            arrow.y = vec![y].into();
            arrow.u = vec![1.0].into();
            arrow.v = vec![0.0].into();
            arrow.scale = Some(4.0);
            panel.arrows.push(arrow);
            let svg = render_figure((400, 300), (1, 1), &[panel], smoke_options("svg"))
                .expect("ruviz figure renders");
            let text = String::from_utf8(svg).expect("SVG is UTF-8");
            let area = ruviz_test_plot_area(&text);
            let (tail, tip) = quiver_test_tail_tip(&text);
            let want_x = area.0 + ruviz_test_fraction(x, (low, high), Some(scale)) * area.2;
            let want_y = area.1 + (1.0 - ruviz_test_fraction(y, (low, high), Some(scale))) * area.3;
            assert!(
                (tail.0 - want_x).abs() < 0.5 && (tail.1 - want_y).abs() < 0.5,
                "{scale} quiver tail was ({}, {}), expected ({want_x}, {want_y})",
                tail.0,
                tail.1
            );
            assert!(tip.0 > tail.0 && (tip.1 - tail.1).abs() < 0.5);
        }
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_explicit_ticks_remove_native_marks_at_high_dpi() {
        let mut panel = smoke_panel();
        panel.dpi = 300.0;
        panel.x.lim = Some((0.0, 4.0));
        panel.y.lim = Some((0.0, 4.0));
        panel.ticks.xticks = Some(vec![1.0, 3.0]);
        panel.ticks.xticklabels = Some(vec!["1".to_string(), "3".to_string()]);
        panel.ticks.yticks = Some(vec![1.0, 3.0]);
        panel.ticks.yticklabels = Some(vec!["1".to_string(), "3".to_string()]);
        let mut options = smoke_options("svg");
        options.dpi = 300.0;
        let svg =
            render_figure((960, 720), (1, 1), &[panel], options).expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        let clip = text.find("<clipPath").expect("clipPath exists");
        let rect = clip + text[clip..].find("<rect").expect("clip rect exists");
        let end = rect + text[rect..].find('>').expect("rect closes");
        let tag = &text[rect..=end];
        let attr = |name: &str| -> f64 {
            let needle = format!(" {name}=\"");
            let start = tag.find(&needle).expect("attribute exists") + needle.len();
            let close = tag[start..].find('"').expect("attribute closes") + start;
            tag[start..close].parse().expect("numeric attribute")
        };
        assert!(attr("width") <= 960.0);
        assert!(attr("height") <= 720.0);
        let data = text.find("<g clip-path=").expect("data group exists");
        let close = data + text[data..].find("</g>").expect("data group closes") + 4;
        let lines_after = text[close..]
            .lines()
            .filter(|line| line.trim_start().starts_with("<line "))
            .count();
        assert_eq!(lines_after, 4, "native tick marks were not removed");
    }

    #[cfg(feature = "ruviz")]
    #[test]
    fn ruviz_legends_include_bands_patches_and_collections() {
        fn panel_order() -> Legend {
            Legend {
                show: true,
                order: vec![
                    LegendRow {
                        key: 1,
                        label: "band".to_string(),
                    },
                    LegendRow {
                        key: 2,
                        label: "patch".to_string(),
                    },
                    LegendRow {
                        key: 3,
                        label: "coll".to_string(),
                    },
                ],
                ..Default::default()
            }
        }
        fn panel_with_artists() -> Panel {
            let mut panel = smoke_panel();
            panel.bands.push(Band {
                x: vec![0.0, 1.0, 1.0, 0.0].into(),
                y: vec![0.0, 0.0, 1.0, 1.0].into(),
                color: Color::parse("red"),
                alpha: Some(0.5),
                label: "band".to_string(),
                key: 1,
                cells: 0,
                cell_colors: String::new(),
                gid: String::new(),
            });
            panel.patches.push(ArtistPatch {
                kind: "rect".to_string(),
                x: 0.0,
                y: 0.0,
                width: 0.5,
                height: 0.5,
                points: Vec::new(),
                facecolor: Some(Color::parse("green")),
                edgecolor: None,
                linewidth: 1.0,
                alpha: 1.0,
                gid: String::new(),
                label: "patch".to_string(),
                key: 2,
            });
            panel.collections.push(ArtistCollection {
                points: Vec::new(),
                segments: vec![vec![0.0, 0.0, 1.0, 1.0]],
                sizes: Vec::new(),
                colors: vec![Color::parse("blue")],
                marker: Marker::Circle,
                alpha: 1.0,
                linewidth: 1.0,
                label: "coll".to_string(),
                key: 3,
            });
            panel.legend.show = true;
            panel.legend.loc = "upper right".to_string();
            panel.legend.ncol = 1;
            panel.legend.frameon = true;
            panel.legend.fontsize = 10.0;
            panel.legend.title_fontsize = 12.0;
            panel.legend.order = panel_order().order;
            panel
        }
        let order = |text: &str| -> Vec<usize> {
            ["band", "patch", "coll", "line"]
                .iter()
                .map(|label| {
                    text.find(&format!(">{label}</tspan>"))
                        .unwrap_or_else(|| panic!("missing legend row {label}"))
                })
                .collect()
        };
        let svg = render_figure(
            (320, 240),
            (1, 1),
            &[panel_with_artists()],
            smoke_options("svg"),
        )
        .expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        let positions = order(&text);
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));

        let mut options = smoke_options("svg");
        let mut figure_legend = panel_order();
        figure_legend.loc = "upper right".to_string();
        figure_legend.ncol = 1;
        figure_legend.frameon = true;
        figure_legend.fontsize = 10.0;
        figure_legend.title_fontsize = 12.0;
        options.figure_legend = Some(figure_legend);
        let mut panel = panel_with_artists();
        panel.legend.show = false;
        let svg =
            render_figure((320, 240), (1, 1), &[panel], options).expect("ruviz figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        let positions = order(&text);
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn only_render_failures_are_not_value_errors() {
        assert!(RenderError::InvalidSize(String::new()).is_value_error());
        assert!(RenderError::UnsupportedFormat(String::new()).is_value_error());
        assert!(RenderError::InvalidCompression(String::new()).is_value_error());
        assert!(RenderError::CompressionWithoutPng.is_value_error());
        assert!(!RenderError::Render(String::new()).is_value_error());
    }
}
