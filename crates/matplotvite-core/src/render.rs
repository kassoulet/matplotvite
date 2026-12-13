//! Figure rendering pipeline, independent of the Python bindings.

use crate::export::{
    background_pixel, content_bbox, crop_pixmap, encode_eps, encode_png, encode_webp,
    figure_background, rasterize, render_pdf, render_svg, svg_tight, FigureDecorations,
    RenderOutput,
};
use crate::fonts::register_plotters_fonts;
use crate::model::{Panel, PngCompression, RenderOptions, Suptitle};
use crate::raster::{direct_eligible, render_png, render_png_single_pass, OVERSAMPLE};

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

/// Reject a canvas that is empty, too large or has an unusable dpi.
///
/// The limits defend against integer overflow and unconstrained allocations.
fn check_canvas(size: (u32, u32), dpi: f64) -> Result<(), RenderError> {
    const MAX_CANVAS_DIM: u32 = 32768;
    const MAX_CANVAS_AREA: u64 = 67_108_864; // 2^26 px (~256 MiB RGBA)
    let (w, h) = size;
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
    Ok(())
}

/// Render a figure as raw RGBA pixels, for a window that draws them itself.
///
/// The window turns every step of a gesture into a new frame, so encoding a
/// PNG here and decoding it in the window would cost two full-frame passes per
/// frame. The direct path covers every pixel once, so a frame costs one pass
/// over the pixels whatever size the window is.
pub fn render_rgba(
    size: (u32, u32),
    grid: (usize, usize),
    panels: &[Panel],
    options: &RenderOptions,
) -> Result<(u32, u32, Vec<u8>), RenderError> {
    render_rgba_cached(size, grid, panels, options, None)
}

/// Render raw RGBA pixels, sharing the summary of every dense series with the
/// frames that follow in the same window.
pub(crate) fn render_rgba_cached(
    size: (u32, u32),
    grid: (usize, usize),
    panels: &[Panel],
    options: &RenderOptions,
    cache: Option<&crate::decimate::DecimationCache>,
) -> Result<(u32, u32, Vec<u8>), RenderError> {
    check_canvas(size, options.dpi)?;
    register_plotters_fonts();
    let (w, h) = size;
    let background = figure_background(options.transparent, options.facecolor.map(|c| c.rgba()));
    let decorations = FigureDecorations {
        suptitle: (!options.suptitle.is_empty()).then_some(Suptitle {
            text: &options.suptitle,
            family: &options.suptitle_family,
            size: options.suptitle_size,
            x: options.suptitle_x,
            y: options.suptitle_y,
        }),
        texts: &options.figure_texts,
        edgecolor: options.edgecolor.map(|c| c.rgba()),
    };
    // A window always draws pixels, so the direct bitmap path is chosen on the
    // figure's content alone, not on the format the figure would save in.
    let direct = !options.transparent
        && decorations.is_empty()
        && options.figure_images.is_empty()
        && direct_eligible(panels);
    if direct {
        let background = background_pixel(background).map(|pixel| [pixel[0], pixel[1], pixel[2]]);
        let background = background.ok_or_else(|| {
            RenderError::Render("direct PNG requires an opaque background".into())
        })?;
        // Every pixel is covered once and blended where a shape covers only
        // part of it, so a frame builds no sample buffer and reduces nothing.
        let pixmap = render_png_single_pass(size, grid, panels, background, cache)?;
        return Ok((pixmap.width(), pixmap.height(), pixmap.data().to_vec()));
    }
    let output = RenderOutput {
        dpi: options.dpi,
        raster: true,
        tight_bounds: false,
    };
    let (svg, _) = render_svg(
        size,
        grid,
        panels,
        &options.figure_images,
        background,
        decorations,
        output,
    )?;
    let pixmap = rasterize(&svg, w, h, options.transparent)?;
    // The direct path fills an opaque background, so its pixels are already
    // straight-alpha; a transparent figure needs the conversion.
    let pixels = if options.transparent {
        crate::export::demultiply(&pixmap)
    } else {
        pixmap.data().to_vec()
    };
    Ok((pixmap.width(), pixmap.height(), pixels))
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
    } = options;
    register_plotters_fonts();
    let (w, h) = size;
    check_canvas(size, dpi)?;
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
    // vector path remains the fallback for everything else.
    let direct = fmt == "png"
        && !transparent
        && decorations.is_empty()
        && figure_images.is_empty()
        && direct_eligible(panels);
    let direct_background =
        background_pixel(background).map(|pixel| [pixel[0], pixel[1], pixel[2]]);

    if direct {
        let background = direct_background.ok_or_else(|| {
            RenderError::Render("direct PNG requires an opaque background".into())
        })?;
        let pixmap = render_png(size, grid, panels, background, OVERSAMPLE)?;
        let pixmap = match if tight {
            content_bbox(
                &pixmap,
                Some([background[0], background[1], background[2], 255]),
            )
        } else {
            None
        } {
            Some(bbox) => crop_pixmap(&pixmap, bbox)?,
            None => pixmap,
        };
        return encode_png(&pixmap, compression.unwrap_or(PngCompression::Fast), true)
            .map_err(|e| RenderError::Render(e.to_string()));
    }
    // PDF receives an unbacked SVG so its single parse can measure the
    // drawn content; it paints the background onto the cropped page.
    let svg_background = if fmt == "pdf" { None } else { background };
    let (svg, bounds) = render_svg(
        size,
        grid,
        panels,
        &figure_images,
        svg_background,
        decorations,
        output,
    )?;
    if fmt == "pdf" {
        render_pdf(&svg, dpi, size, tight, background).map_err(RenderError::Render)
    } else if fmt == "svg" {
        let svg = match if tight {
            bounds.and_then(|bbox| svg_tight(&svg, bbox))
        } else {
            None
        } {
            Some(svg) => svg,
            None => svg,
        };
        Ok(svg.into_bytes())
    } else {
        let pixmap = rasterize(&svg, w, h, transparent)?;
        let pixmap = match if tight {
            content_bbox(&pixmap, background_pixel(background))
        } else {
            None
        } {
            Some(bbox) => crop_pixmap(&pixmap, bbox)?,
            None => pixmap,
        };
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
    use crate::color::Color;
    use crate::fonts::SANS_FAMILY;
    use crate::model::{
        AxisSpec, DrawStyle, Legend, LineStyle, Panel, RenderOptions, Series, TickStyle, Ticks,
    };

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

    #[test]
    fn renders_a_line_to_png_without_python() {
        let png = render_figure((320, 240), (1, 1), &[smoke_panel()], smoke_options("png"))
            .expect("minimal line figure renders");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn renders_a_line_to_svg_without_python() {
        let svg = render_figure((320, 240), (1, 1), &[smoke_panel()], smoke_options("svg"))
            .expect("minimal line figure renders");
        let text = String::from_utf8(svg).expect("SVG is UTF-8");
        assert!(text.starts_with("<svg"));
        assert!(text.contains("Smoke"));
    }

    #[test]
    fn a_window_frame_is_opaque_and_needs_no_png() {
        let options = smoke_options("png");
        let (width, height, pixels) =
            render_rgba((64, 48), (1, 1), &[smoke_panel()], &options).expect("a window frame");
        assert_eq!((width, height), (64, 48));
        // The window draws every pixel, so no alpha may be left over.
        assert!(pixels.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
    }

    #[test]
    fn a_window_frame_draws_the_same_figure_as_a_saved_one() {
        // Two panels take the direct path, so both renders draw the same panel
        // with the same text; only the coverage of a pixel differs.
        let panels = [smoke_panel(), smoke_panel()];
        let options = smoke_options("png");
        let size = (320, 240);
        let sampled = crate::raster::render_png(size, (1, 2), &panels, [255, 255, 255], OVERSAMPLE)
            .expect("a sampled frame");
        let window = render_rgba(size, (1, 2), &panels, &options).expect("a single-pass frame");
        let sampled = sampled.data();
        assert_eq!((window.0, window.1), (size.0, size.1));
        assert_eq!(window.2.len(), sampled.len());
        // The window draws every pixel, so no alpha may be left over.
        assert!(window.2.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
        // The two paths cover a pixel a little differently, but the picture is
        // the same: the average channel differs by a small part of its range.
        let total: u64 = sampled
            .iter()
            .zip(&window.2)
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        let mean = total as f64 / window.2.len() as f64;
        assert!(mean < 12.0, "the frames differ by {mean:.1} per channel");
        // Both draw the axes and the curve, so neither is blank.
        assert!(
            window
                .2
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[0] < 200)
                .count()
                > 200,
            "the single pass draws the figure"
        );
    }

    /// Rotated labels must land on the same pixels as the saved frame, because
    /// both share one layout and one letter spacing.
    #[test]
    fn a_window_frame_puts_its_rotated_labels_where_a_saved_frame_does() {
        let mut panel = smoke_panel();
        // The window takes the direct path for a panel with enough work, and
        // that path is the one this test compares.
        let n = 1500;
        let x: Vec<f64> = (0..n).map(|i| i as f64 / n as f64).collect();
        let y: Vec<f64> = x.iter().map(|v| (v * 30.0).sin()).collect();
        panel.series[0].x = x.into();
        panel.series[0].y = y.into();
        panel.ticks = Ticks {
            xticks: Some(vec![0.0, 1.0, 2.0]),
            xticklabels: Some(vec![
                "zero".to_string(),
                "one".to_string(),
                "two".to_string(),
            ]),
            xstyle: TickStyle {
                rotation: 45.0,
                labelsize: 10.0,
                ..Default::default()
            },
            ..Default::default()
        };
        panel.legend = Legend {
            family: SANS_FAMILY.to_string(),
            show: true,
            loc: "upper right".to_string(),
            fontsize: 10.0,
            frameon: true,
            ..Default::default()
        };
        let panels = [panel];
        let options = smoke_options("png");
        let size = (320u32, 240u32);
        // The saved path leaves font registration to its caller.
        register_plotters_fonts();
        let sampled = crate::raster::render_png(size, (1, 1), &panels, [255, 255, 255], OVERSAMPLE)
            .expect("a saved frame");
        let window = render_rgba(size, (1, 1), &panels, &options).expect("a window frame");
        // The band under the plot holds the rotated labels and the axis label.
        let band = |data: &[u8]| {
            let (mut min_x, mut min_y, mut max_x, mut max_y) = (u32::MAX, u32::MAX, 0, 0);
            for y in 170..size.1 as usize {
                for x in 0..size.0 as usize {
                    if data[(y * size.0 as usize + x) * 4] < 160 {
                        min_x = min_x.min(x as u32);
                        min_y = min_y.min(y as u32);
                        max_x = max_x.max(x as u32);
                        max_y = max_y.max(y as u32);
                    }
                }
            }
            (min_x, min_y, max_x, max_y)
        };
        let saved = band(sampled.data());
        let drawn = band(&window.2);
        assert!(
            saved.0 != u32::MAX && drawn.0 != u32::MAX,
            "both draw the labels"
        );
        let off = |a: u32, b: u32| a.abs_diff(b);
        assert!(
            off(saved.0, drawn.0) <= 1 && off(saved.1, drawn.1) <= 1,
            "the labels start at {saved:?} in a saved frame, {drawn:?} in the window"
        );
        assert!(
            off(saved.2, drawn.2) <= 1 && off(saved.3, drawn.3) <= 1,
            "the labels end at {saved:?} in a saved frame, {drawn:?} in the window"
        );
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
