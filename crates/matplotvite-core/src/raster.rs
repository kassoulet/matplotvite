//! Direct PNG panel rendering. Panels are drawn by plotters' bitmap backend at
//! an integer oversampling factor, box-filtered down to logical resolution, and
//! composited into one opaque pixmap. This bypasses the SVG document entirely
//! for the common raster path.

use plotters::backend::BitMapBackend;
use plotters::prelude::*;
use rayon::prelude::*;

use crate::draw::draw_panel;
use crate::model::Panel;
use crate::scale::ScaleBackend;

/// Oversampling factor. Three samples per axis give a curve edge about ten
/// coverage levels, which is smooth at 100% and costs about two thirds of four
/// samples; two samples left visible steps along a shallow curve.
pub(crate) const OVERSAMPLE: u32 = 3;

/// Match the figure-canvas budget in `lib.rs`.
const MAX_CANVAS_AREA: u64 = 67_108_864;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PanelRect {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) w: u32,
    pub(crate) h: u32,
}

fn split_evenly(from: i32, to: i32, n: usize, idx: usize) -> i32 {
    let size = (to - from) as usize;
    from + idx as i32 * (size / n) as i32 + idx.min(size % n) as i32
}

/// The logical canvas rectangle that `draw_panel` would occupy in the SVG path.
pub(crate) fn panel_rect(size: (u32, u32), grid: (usize, usize), p: &Panel) -> Option<PanelRect> {
    let (w, h) = (size.0 as i32, size.1 as i32);
    let (rows, cols) = grid;
    if rows == 0 || cols == 0 {
        return None;
    }
    let (x0, y0, x1, y1) = match p.bounds {
        Some((x, y, pw, ph)) => {
            let left = (x * w as f64).round() as i32;
            let top = ((1.0 - y - ph) * h as f64).round() as i32;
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
            (
                split_evenly(0, w, cols, col),
                split_evenly(0, h, rows, row),
                split_evenly(0, w, cols, col + 1),
                split_evenly(0, h, rows, row + 1),
            )
        }
    };
    let (x0, y0) = (x0.clamp(0, w), y0.clamp(0, h));
    let (x1, y1) = (x1.clamp(0, w), y1.clamp(0, h));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some(PanelRect {
        x: x0,
        y: y0,
        w: (x1 - x0) as u32,
        h: (y1 - y0) as u32,
    })
}

/// The samples per axis a figure of `size` may take, never more than `max`.
///
/// A figure too large for three samples per axis keeps two, so the figure
/// stays under the canvas budget. The same factor serves every panel.
fn oversample_scale(size: (u32, u32), max: u32) -> u32 {
    let area = size.0 as u64 * size.1 as u64;
    for scale in (2..=max).rev() {
        if area.saturating_mul(u64::from(scale * scale)) <= MAX_CANVAS_AREA {
            return scale;
        }
    }
    1
}

fn downsample(
    rgb: &[u8],
    width: u32,
    height: u32,
    scale: u32,
) -> Result<tiny_skia::Pixmap, String> {
    let mut pixmap =
        tiny_skia::Pixmap::new(width, height).ok_or("failed to allocate panel pixmap")?;
    let row_len = width as usize;
    let source_stride = row_len * scale as usize * 3;

    // A single sample has nothing to average: copy the colour and set the
    // pixel opaque. A gesture in flight takes this path, so it must be cheap.
    if scale == 1 {
        for (src, dst) in rgb.as_chunks::<3>().0.iter().zip(pixmap.pixels_mut()) {
            if let Some(px) =
                tiny_skia::PremultipliedColorU8::from_rgba(src[0], src[1], src[2], 255)
            {
                *dst = px;
            }
        }
        return Ok(pixmap);
    }

    // The common path is exactly 2x2. Compute four source pixels at a time
    // and write whole rows in parallel over the destination pixmap.
    if scale == 2 {
        pixmap
            .pixels_mut()
            .par_chunks_mut(row_len)
            .enumerate()
            .for_each(|(y, row)| {
                let top = y * scale as usize * source_stride;
                let bottom = top + source_stride;
                for (x, dst) in row.iter_mut().enumerate() {
                    let left = x * 6;
                    let mut r = 0u32;
                    let mut g = 0u32;
                    let mut b = 0u32;
                    for offset in [top + left, top + left + 3, bottom + left, bottom + left + 3] {
                        r += rgb[offset] as u32;
                        g += rgb[offset + 1] as u32;
                        b += rgb[offset + 2] as u32;
                    }
                    if let Some(px) = tiny_skia::PremultipliedColorU8::from_rgba(
                        (r / 4) as u8,
                        (g / 4) as u8,
                        (b / 4) as u8,
                        255,
                    ) {
                        *dst = px;
                    }
                }
            });
        return Ok(pixmap);
    }

    let samples = (scale * scale) as u64;
    pixmap
        .pixels_mut()
        .par_chunks_mut(row_len)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, dst) in row.iter_mut().enumerate() {
                let (mut r, mut g, mut b) = (0u64, 0u64, 0u64);
                for sy in 0..scale {
                    for sx in 0..scale {
                        let px = x * scale as usize + sx as usize;
                        let py = y * scale as usize + sy as usize;
                        let offset = (py * width as usize * scale as usize + px) * 3;
                        r += rgb[offset] as u64;
                        g += rgb[offset + 1] as u64;
                        b += rgb[offset + 2] as u64;
                    }
                }
                if let Some(px) = tiny_skia::PremultipliedColorU8::from_rgba(
                    (r / samples) as u8,
                    (g / samples) as u8,
                    (b / samples) as u8,
                    255,
                ) {
                    *dst = px;
                }
            }
        });
    Ok(pixmap)
}

fn render_panel(
    p: &Panel,
    rect: PanelRect,
    scale: u32,
    background: [u8; 3],
    cache: Option<&crate::decimate::DecimationCache>,
) -> Result<tiny_skia::Pixmap, String> {
    let (pw, ph) = (rect.w, rect.h);
    let (bw, bh) = (pw * scale, ph * scale);
    let mut rgb = vec![0u8; bw as usize * bh as usize * 3];
    for px in rgb.as_chunks_mut::<3>().0 {
        *px = background;
    }
    {
        let backend = BitMapBackend::with_buffer(&mut rgb, (bw, bh));
        let area = ScaleBackend::new(backend, scale).into_drawing_area();
        let mut overlays = Vec::new();
        // `text_px` compensates for the SVG backend's 1.24 font divisor; the
        // bitmap backend applies the font size directly.
        draw_panel(
            &area,
            p,
            &mut overlays,
            0,
            false,
            cache,
            crate::draw::Content::BitmapImages,
            p.dpi / 1.24,
            1.0,
            &mut None,
        )
        .map_err(|e| e.to_string())?;
        area.present().map_err(|e| e.to_string())?;
    }
    downsample(&rgb, pw, ph, scale)
}

fn panel_work(p: &Panel) -> usize {
    let mut count = 0usize;
    for s in &p.series {
        count = count.saturating_add(s.x.as_array().len().min(s.y.as_array().len()));
    }
    for sc in &p.scatter {
        count = count.saturating_add(sc.x.as_array().len().min(sc.y.as_array().len()));
    }
    for e in &p.errors {
        count = count.saturating_add(e.0.as_array().len());
    }
    for c in &p.contours {
        count = count.saturating_add(c.0.as_array().len().saturating_mul(c.1.as_array().len()));
    }
    for b in &p.bars {
        count = count.saturating_add(b.left.as_array().len());
    }
    for b in &p.bands {
        count = count.saturating_add(b.x.as_array().len());
    }
    for patch in &p.patches {
        count = count.saturating_add(patch.points.len() / 2 + 1);
    }
    for coll in &p.collections {
        count = count.saturating_add(coll.points.len() / 2);
        for segment in &coll.segments {
            count = count.saturating_add(segment.len() / 2);
        }
    }
    for image in &p.images {
        count = count.saturating_add(image.0.as_array().len() / 3);
    }
    count
}

/// Matches the dense marker-layer threshold in `draw_panel`.
const DENSE_MARKER_THRESHOLD: usize = 4_096;

/// The direct path pays off for large images, where it avoids PNG encoding,
/// base64 and a resvg decode. Small images are cheaper through the SVG path.
const DIRECT_IMAGE_MIN_PIXELS: usize = 512 * 512;

/// The SVG path batches dense marker layers into one bitmap overlay. Direct
/// rendering draws every marker separately at 2x, which is much slower for
/// scatter-heavy panels, so those stay on the SVG path.
fn has_dense_markers(p: &Panel) -> bool {
    let scatter = p
        .scatter
        .iter()
        .map(|sc| sc.x.as_array().len().min(sc.y.as_array().len()))
        .sum::<usize>();
    let series = p
        .series
        .iter()
        .filter(|s| !s.marker.is_none() && s.markersize > 0.0)
        .map(|s| s.x.as_array().len().min(s.y.as_array().len()))
        .sum::<usize>();
    let collections = p
        .collections
        .iter()
        .map(|coll| coll.points.len() / 2)
        .sum::<usize>();
    scatter >= DENSE_MARKER_THRESHOLD
        || series >= DENSE_MARKER_THRESHOLD
        || collections >= DENSE_MARKER_THRESHOLD
}

/// Direct bitmap rendering has a fixed oversampling cost, so it pays off on
/// multi-panel figures and panels with enough primitives to amortise it. Tiny
/// single-panel plots and marker-heavy panels keep the faster SVG + resvg path.
pub fn direct_eligible(panels: &[Panel]) -> bool {
    // Twin and explicitly positioned panels are overlays, not separate grid
    // cells. The direct path paints each panel opaquely and copies its whole
    // rectangle, so it would erase the primary panel underneath; the SVG path
    // layers them on one transparent document instead.
    if panels
        .iter()
        .any(|panel| !panel.twin.is_empty() || panel.bounds.is_some())
    {
        return false;
    }
    if panels.iter().any(has_dense_markers) {
        return false;
    }
    if panels.iter().any(|panel| {
        panel.images.iter().any(|image| {
            let array = image.0.as_array();
            let shape = array.shape();
            // The direct bitmap path samples nearest-neighbour only. Keep
            // explicit smoothing on the SVG path, where resvg honours it.
            shape[0].saturating_mul(shape[1]) < DIRECT_IMAGE_MIN_PIXELS
                || !matches!(image.7.as_str(), "nearest" | "none")
        })
    }) {
        return false;
    }
    panels.len() > 1
        || panels.iter().fold(0usize, |total, panel| {
            total.saturating_add(panel_work(panel))
        }) >= 1_000
}

/// Render all panels directly into one opaque RGBA pixmap.
///
/// `max_samples` is the most samples per axis this frame may take; a window
/// frame drawn during a gesture asks for one, so it costs a third of the pixel
/// work of a saved figure.
pub fn render_png(
    size: (u32, u32),
    grid: (usize, usize),
    panels: &[Panel],
    background: [u8; 3],
    max_samples: u32,
) -> Result<tiny_skia::Pixmap, String> {
    render_png_cached(size, grid, panels, background, max_samples, None)
}

/// Render all panels directly into one opaque RGBA pixmap, sharing the summary
/// of every dense series with the frames that follow in the same window.
pub(crate) fn render_png_cached(
    size: (u32, u32),
    grid: (usize, usize),
    panels: &[Panel],
    background: [u8; 3],
    max_samples: u32,
    cache: Option<&crate::decimate::DecimationCache>,
) -> Result<tiny_skia::Pixmap, String> {
    let scale = oversample_scale(size, max_samples);
    let rendered: Vec<Result<(PanelRect, tiny_skia::Pixmap), String>> = panels
        .par_iter()
        .map(|p| {
            let rect = panel_rect(size, grid, p).ok_or("subplot index out of range")?;
            let pixmap = render_panel(p, rect, scale, background, cache)?;
            Ok((rect, pixmap))
        })
        .collect();
    let mut out =
        tiny_skia::Pixmap::new(size.0, size.1).ok_or("failed to allocate figure pixmap")?;
    out.fill(tiny_skia::Color::from_rgba8(
        background[0],
        background[1],
        background[2],
        255,
    ));
    for (rect, panel) in rendered.into_iter().collect::<Result<Vec<_>, String>>()? {
        let (dst, src) = (out.data_mut(), panel.data());
        let src_stride = rect.w as usize * 4;
        let dst_stride = size.0 as usize * 4;
        for row in 0..rect.h as usize {
            let s = row * src_stride;
            let d = (rect.y as usize + row) * dst_stride + rect.x as usize * 4;
            dst[d..d + src_stride].copy_from_slice(&src[s..s + src_stride]);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{downsample, oversample_scale, OVERSAMPLE};

    #[test]
    fn a_large_figure_keeps_fewer_samples() {
        assert_eq!(oversample_scale((960, 400), OVERSAMPLE), OVERSAMPLE);
        // Over the four-sample budget, inside the two-sample one.
        assert_eq!(oversample_scale((4096, 4096), OVERSAMPLE), 2);
        assert_eq!(oversample_scale((8192, 8192), OVERSAMPLE), 1);
        // A preview frame asks for one sample and gets it.
        assert_eq!(oversample_scale((960, 400), 1), 1);
    }

    #[test]
    fn a_single_sample_copies_the_source_pixels() {
        let (width, height) = (3u32, 2u32);
        let mut rgb = vec![0u8; (width * height * 3) as usize];
        for (index, byte) in rgb.iter_mut().enumerate() {
            *byte = (index * 3) as u8;
        }
        let out = downsample(&rgb, width, height, 1).unwrap();
        assert_eq!((out.width(), out.height()), (width, height));
        // The last pixel keeps its own colour, and every pixel is opaque.
        assert_eq!(&out.data()[..4], &[0, 3, 6, 255]);
        assert_eq!(&out.data()[20..24], &[45, 48, 51, 255]);
    }

    #[test]
    fn downsample_2x2_reads_the_correct_source_rows() {
        let (width, height) = (4u32, 4u32);
        let mut rgb = vec![0u8; (width * height * 3) as usize];
        for row in 0..height {
            for col in 0..width {
                let i = ((row * width + col) * 3) as usize;
                rgb[i] = (row * 10 + col) as u8;
            }
        }
        let out = downsample(&rgb, 2, 2, 2).unwrap();
        // Output row 0 averages source rows 0 and 1; row 1 averages rows 2 and 3.
        assert_eq!(out.data()[0], 5);
        assert_eq!(out.data()[2 * 4], 25);
    }
}
