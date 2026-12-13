//! A drawing backend that paints each pixel once, with anti-aliasing.
//!
//! The bitmap backend draws a panel into a buffer of samples three times the
//! size of the panel and averages the samples down. This backend sends every
//! shape to tiny-skia, which covers each pixel once and blends the coverage,
//! so a frame costs one pass of the panel instead of nine. Text is rasterised
//! at three times its size and averaged down, as the bitmap backend draws it,
//! so the letters keep one spacing and one weight on both paths.

use plotters::coord::Shift;
use plotters::prelude::IntoDrawingArea;
use plotters_backend::text_anchor::{HPos, VPos};
use plotters_backend::{
    BackendColor, BackendCoord, BackendStyle, BackendTextStyle, DrawingErrorKind,
};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

use crate::decimate::DecimationCache;
use crate::draw::{draw_panel, Content};
use crate::model::Panel;
use crate::raster::PanelRect;

/// The size `text` takes on screen, measured at [`TEXT_SCALE`] and rounded up
/// to a whole pixel.
///
/// A saved frame measures text through a backend that draws at three samples
/// per axis, so this is the measurement its layout uses too.
pub(crate) fn measured_text_size<TStyle: BackendTextStyle>(
    text: &str,
    style: &TStyle,
) -> Result<(u32, u32), plotters::style::FontError> {
    let big = crate::scale::scaled_text(style, TEXT_SCALE);
    let ((min_x, min_y), (max_x, max_y)) = big.layout_box(text)?;
    Ok((
        ((max_x - min_x) as u32).div_ceil(TEXT_SCALE),
        ((max_y - min_y) as u32).div_ceil(TEXT_SCALE),
    ))
}

/// A font failure, as a drawing error, with no backend error to carry.
fn font_error<E>(error: E) -> DrawingErrorKind<std::convert::Infallible>
where
    E: std::error::Error + Send + Sync + 'static,
{
    DrawingErrorKind::FontError(Box::new(error))
}

/// The paint for a plotters colour, or `None` when it would draw nothing.
fn paint(color: BackendColor) -> Option<Paint<'static>> {
    let alpha = color.alpha.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return None;
    }
    let mut paint = Paint::default();
    paint.set_color(tiny_skia::Color::from_rgba8(
        color.rgb.0,
        color.rgb.1,
        color.rgb.2,
        (alpha * 255.0).round() as u8,
    ));
    paint.anti_alias = true;
    Some(paint)
}

/// The stroke a plotters style asks for. Plotters counts a width in whole
/// pixels, and a line of no width still shows, so the width is at least one.
/// Every path uses a centred stroke, as plotters centres a line wider than one
/// pixel.
fn stroke<S: BackendStyle>(style: &S) -> Stroke {
    Stroke {
        width: style.stroke_width().max(1) as f32,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        miter_limit: 4.0,
        dash: None,
    }
}

/// A path through the given points, optionally closed.
fn polyline(points: &[BackendCoord], close: bool) -> Option<Path> {
    let mut builder = PathBuilder::new();
    let mut points = points.iter();
    let first = *points.next()?;
    builder.move_to(first.0 as f32, first.1 as f32);
    for point in points {
        builder.line_to(point.0 as f32, point.1 as f32);
    }
    if close {
        builder.close();
    }
    builder.finish()
}

/// The corners of a filled rectangle. Plotters counts pixels, so the far edge
/// reaches one pixel past the last one it names.
fn filled_rect(upper_left: BackendCoord, bottom_right: BackendCoord) -> Option<Path> {
    let (x0, x1) = (
        upper_left.0.min(bottom_right.0),
        upper_left.0.max(bottom_right.0) + 1,
    );
    let (y0, y1) = (
        upper_left.1.min(bottom_right.1),
        upper_left.1.max(bottom_right.1) + 1,
    );
    polyline(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], true)
}

/// The size text is drawn at before it is averaged down: the samples per axis
/// a saved frame takes.
///
/// A saved frame draws a panel at that many samples per axis, so its text is
/// rasterised at that many times the size and averaged; drawing text at the
/// final size instead rounds each letter's advance and moves the edges of a
/// box. The window draws text the same way, so both pictures share one layout
/// and one letter spacing.
const TEXT_SCALE: u32 = crate::raster::OVERSAMPLE;

/// A drawing backend that writes into a pixmap of the panel's own size.
pub(crate) struct SkiaBackend<'a> {
    pixmap: &'a mut Pixmap,
}

impl<'a> SkiaBackend<'a> {
    fn new(pixmap: &'a mut Pixmap) -> Self {
        Self { pixmap }
    }

    /// Mix one colour into the pixmap at `point`, clipped to the pixmap.
    ///
    /// The pixmap keeps premultiplied samples, so the source is mixed in
    /// premultiplied form and the alpha is carried the same way.
    fn blend(&mut self, point: BackendCoord, color: BackendColor) {
        let (width, height) = (self.pixmap.width() as i32, self.pixmap.height() as i32);
        let alpha = color.alpha.clamp(0.0, 1.0) as f32;
        if point.0 < 0 || point.1 < 0 || point.0 >= width || point.1 >= height || alpha <= 0.0 {
            return;
        }
        let index = point.1 as usize * width as usize + point.0 as usize;
        let pixels = self.pixmap.pixels_mut();
        let under = pixels[index];
        let inv = 1.0 - alpha;
        let mix = |src: u8, dst: u8| (f32::from(src) * alpha + f32::from(dst) * inv).round() as i32;
        let out_alpha = (alpha * 255.0 + f32::from(under.alpha()) * inv).round() as i32;
        let (r, g, b) = (
            mix(color.rgb.0, under.red()).min(out_alpha) as u8,
            mix(color.rgb.1, under.green()).min(out_alpha) as u8,
            mix(color.rgb.2, under.blue()).min(out_alpha) as u8,
        );
        if let Some(pixel) = tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, out_alpha as u8) {
            pixels[index] = pixel;
        }
    }
}

impl plotters_backend::DrawingBackend for SkiaBackend<'_> {
    type ErrorType = std::convert::Infallible;

    fn get_size(&self) -> (u32, u32) {
        (self.pixmap.width(), self.pixmap.height())
    }

    fn ensure_prepared(&mut self) -> Result<(), DrawingErrorKind<Self::ErrorType>> {
        Ok(())
    }

    fn present(&mut self) -> Result<(), DrawingErrorKind<Self::ErrorType>> {
        Ok(())
    }

    fn draw_pixel(
        &mut self,
        point: BackendCoord,
        color: BackendColor,
    ) -> Result<(), DrawingErrorKind<Self::ErrorType>> {
        self.blend(point, color);
        Ok(())
    }

    /// Draw text over three times its size, then average it down one pixel at a
    /// time, so the letters keep the spacing and the weight of a saved frame.
    ///
    /// Plotters hands a text draw to this method one covered pixel at a time,
    /// and each pixel carries the same colour with a coverage in its alpha, so
    /// only the coverage needs to be collected.
    fn draw_text<TStyle: BackendTextStyle>(
        &mut self,
        text: &str,
        style: &TStyle,
        pos: BackendCoord,
    ) -> Result<(), DrawingErrorKind<Self::ErrorType>> {
        let color = style.color();
        if color.alpha == 0.0 {
            return Ok(());
        }
        let big = crate::scale::scaled_text(style, TEXT_SCALE);
        let ((min_x, min_y), (max_x, max_y)) = big.layout_box(text).map_err(font_error)?;
        let (w, h) = (max_x - min_x, max_y - min_y);
        if w <= 0 || h <= 0 {
            return Ok(());
        }
        // The same placement the default text draw uses, in the enlarged space.
        let dx = match style.anchor().h_pos {
            HPos::Left => 0,
            HPos::Right => -w,
            HPos::Center => -w / 2,
        };
        let dy = match style.anchor().v_pos {
            VPos::Top => 0,
            VPos::Center => -h / 2,
            VPos::Bottom => -h,
        };
        let transform = style.transform();
        // The transform can turn the box on its side, so the buffer is the box
        // the glyphs cover once turned, at the anchor the style asks for.
        let (start_x, start_y) = (dx - min_x, dy - min_y);
        let corners = [(0, 0), (w, 0), (0, h), (w, h)]
            .map(|(x, y)| transform.transform(start_x + x, start_y + y));
        let (min_tx, min_ty) = (
            corners.iter().map(|c| c.0).min().unwrap_or(0),
            corners.iter().map(|c| c.1).min().unwrap_or(0),
        );
        let (max_tx, max_ty) = (
            corners.iter().map(|c| c.0).max().unwrap_or(0),
            corners.iter().map(|c| c.1).max().unwrap_or(0),
        );
        // The buffer holds whole blocks of samples, so its corner is a whole
        // pixel of the final picture. One spare block around the box holds a
        // glyph that reaches past it.
        let block = TEXT_SCALE as i32;
        let base_x = (min_tx - block).div_euclid(block) * block;
        let base_y = (min_ty - block).div_euclid(block) * block;
        // A length, rounded up to whole blocks.
        let up = |value: i32| (value + block - 1).div_euclid(block) * block;
        let bw = up(max_tx + block - base_x);
        let bh = up(max_ty + block - base_y);
        let mut coverage = vec![0u8; (bw * bh) as usize];
        let drawn: Result<Result<(), TStyle::FontError>, plotters::style::FontError> =
            big.draw(text, (0, 0), |x, y, pixel| {
                let (x, y) = transform.transform(x + dx - min_x, y + dy - min_y);
                let (x, y) = (x - base_x, y - base_y);
                if x < 0 || y < 0 || x >= bw || y >= bh {
                    return Ok::<(), TStyle::FontError>(());
                }
                let alpha = pixel.alpha.clamp(0.0, 1.0) as f32;
                let cell = &mut coverage[(y * bw + x) as usize];
                // One pixel may be covered twice; keep the newer coverage on top.
                *cell = (alpha * 255.0 + f32::from(*cell) * (1.0 - alpha))
                    .round()
                    .min(255.0) as u8;
                Ok(())
            });
        // The font failure and the draw failure travel in one result.
        match drawn {
            Ok(inner) => inner.map_err(font_error)?,
            Err(error) => return Err(font_error(error)),
        }
        let full = f64::from(TEXT_SCALE * TEXT_SCALE) * 255.0;
        for oy in 0..(bh / block) {
            for ox in 0..(bw / block) {
                let mut sum = 0u32;
                for sy in 0..block {
                    for sx in 0..block {
                        let x = ox * block + sx;
                        let y = oy * block + sy;
                        sum += u32::from(coverage[(y * bw + x) as usize]);
                    }
                }
                if sum == 0 {
                    continue;
                }
                let alpha = f64::from(sum as u16) / full;
                let point = (pos.0 + base_x / block + ox, pos.1 + base_y / block + oy);
                self.blend(point, BackendColor { alpha, ..color });
            }
        }
        Ok(())
    }

    /// Measure text the way a saved frame measures it, so the margins around a
    /// plot keep the same size on both paths.
    fn estimate_text_size<TStyle: BackendTextStyle>(
        &self,
        text: &str,
        style: &TStyle,
    ) -> Result<(u32, u32), DrawingErrorKind<Self::ErrorType>> {
        measured_text_size(text, style).map_err(font_error)
    }

    fn draw_line<S: BackendStyle>(
        &mut self,
        from: BackendCoord,
        to: BackendCoord,
        style: &S,
    ) -> Result<(), DrawingErrorKind<Self::ErrorType>> {
        let color = style.color();
        // A thin line along a pixel row or column lands on the pixels it names,
        // as a saved frame draws it. Only a sloped or wider line needs the
        // rasteriser, which spreads its coverage over two pixels.
        if style.stroke_width() <= 1 && (from.0 == to.0 || from.1 == to.1) {
            for y in from.1.min(to.1)..=from.1.max(to.1) {
                for x in from.0.min(to.0)..=from.0.max(to.0) {
                    self.blend((x, y), color);
                }
            }
            return Ok(());
        }
        let (Some(path), Some(paint)) = (polyline(&[from, to], false), paint(color)) else {
            return Ok(());
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke(style), Transform::identity(), None);
        Ok(())
    }

    fn draw_rect<S: BackendStyle>(
        &mut self,
        upper_left: BackendCoord,
        bottom_right: BackendCoord,
        style: &S,
        fill: bool,
    ) -> Result<(), DrawingErrorKind<Self::ErrorType>> {
        if fill {
            let Some(paint) = paint(style.color()) else {
                return Ok(());
            };
            if let Some(path) = filled_rect(upper_left, bottom_right) {
                self.pixmap.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
            return Ok(());
        }
        // The outline is four lines, as plotters draws it, so a one-pixel frame
        // covers the pixels it names and keeps the corners whole.
        let (x0, x1) = (
            upper_left.0.min(bottom_right.0),
            upper_left.0.max(bottom_right.0),
        );
        let (y0, y1) = (
            upper_left.1.min(bottom_right.1),
            upper_left.1.max(bottom_right.1),
        );
        self.draw_line((x0, y0), (x0, y1), style)?;
        self.draw_line((x0, y0), (x1, y0), style)?;
        self.draw_line((x1, y1), (x0, y1), style)?;
        self.draw_line((x1, y1), (x1, y0), style)?;
        Ok(())
    }

    fn draw_path<S: BackendStyle, I: IntoIterator<Item = BackendCoord>>(
        &mut self,
        path: I,
        style: &S,
    ) -> Result<(), DrawingErrorKind<Self::ErrorType>> {
        let points: Vec<BackendCoord> = path.into_iter().collect();
        let (Some(path), Some(paint)) = (polyline(&points, false), paint(style.color())) else {
            return Ok(());
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke(style), Transform::identity(), None);
        Ok(())
    }

    fn fill_polygon<S: BackendStyle, I: IntoIterator<Item = BackendCoord>>(
        &mut self,
        vertices: I,
        style: &S,
    ) -> Result<(), DrawingErrorKind<Self::ErrorType>> {
        let points: Vec<BackendCoord> = vertices.into_iter().collect();
        let Some(paint) = paint(style.color()) else {
            return Ok(());
        };
        if let Some(path) = polyline(&points, true) {
            self.pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        Ok(())
    }

    fn draw_circle<S: BackendStyle>(
        &mut self,
        center: BackendCoord,
        radius: u32,
        style: &S,
        fill: bool,
    ) -> Result<(), DrawingErrorKind<Self::ErrorType>> {
        let Some(paint) = paint(style.color()) else {
            return Ok(());
        };
        let mut builder = PathBuilder::new();
        builder.push_circle(center.0 as f32, center.1 as f32, radius as f32);
        let Some(path) = builder.finish() else {
            return Ok(());
        };
        if fill {
            self.pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        } else {
            self.pixmap
                .stroke_path(&path, &paint, &stroke(style), Transform::identity(), None);
        }
        Ok(())
    }

    fn blit_bitmap(
        &mut self,
        pos: BackendCoord,
        (width, height): (u32, u32),
        src: &[u8],
    ) -> Result<(), DrawingErrorKind<Self::ErrorType>> {
        // The source is RGB, one byte per channel, row by row, already mixed
        // over the panel background, so every copied pixel is opaque.
        let (panel_w, panel_h) = (self.pixmap.width(), self.pixmap.height());
        let (x0, y0) = (pos.0.max(0), pos.1.max(0));
        let (x1, y1) = (
            (pos.0 + width as i32).min(panel_w as i32),
            (pos.1 + height as i32).min(panel_h as i32),
        );
        if x1 <= x0 || y1 <= y0 {
            return Ok(());
        }
        let pixels = self.pixmap.pixels_mut();
        for y in y0..y1 {
            let row = (y - pos.1) as usize * width as usize;
            for x in x0..x1 {
                let source = (row + (x - pos.0) as usize) * 3;
                let Some(rgb) = src.get(source..source + 3) else {
                    continue;
                };
                if let Some(pixel) =
                    tiny_skia::PremultipliedColorU8::from_rgba(rgb[0], rgb[1], rgb[2], 255)
                {
                    pixels[y as usize * panel_w as usize + x as usize] = pixel;
                }
            }
        }
        Ok(())
    }
}

/// Draw one panel into a pixmap of its own size, one pass over its pixels.
pub(crate) fn render_panel_single_pass(
    panel: &Panel,
    rect: PanelRect,
    background: [u8; 3],
    cache: Option<&DecimationCache>,
) -> Result<Pixmap, String> {
    let mut pixmap = Pixmap::new(rect.w, rect.h).ok_or("failed to allocate panel pixmap")?;
    pixmap.fill(tiny_skia::Color::from_rgba8(
        background[0],
        background[1],
        background[2],
        255,
    ));
    {
        let backend = SkiaBackend::new(&mut pixmap);
        let area: plotters::drawing::DrawingArea<SkiaBackend<'_>, Shift> =
            backend.into_drawing_area();
        let mut overlays = Vec::new();
        draw_panel(
            &area,
            panel,
            &mut overlays,
            0,
            false,
            cache,
            Content::BitmapImages,
            panel.dpi / 1.24,
            1.0,
            &mut None,
        )
        .map_err(|e| e.to_string())?;
        area.present().map_err(|e| e.to_string())?;
    }
    Ok(pixmap)
}

#[cfg(test)]
mod tests {
    use plotters::style::{Color, RGBColor};
    use plotters_backend::DrawingBackend;

    use super::SkiaBackend;

    /// A white pixmap after `draw` has painted on it.
    fn painted(
        width: u32,
        height: u32,
        draw: impl FnOnce(&mut SkiaBackend<'_>),
    ) -> tiny_skia::Pixmap {
        let mut pixmap = tiny_skia::Pixmap::new(width, height).expect("a pixmap");
        pixmap.fill(tiny_skia::Color::from_rgba8(255, 255, 255, 255));
        {
            let mut backend = SkiaBackend::new(&mut pixmap);
            draw(&mut backend);
        }
        pixmap
    }

    fn rgb(pixmap: &tiny_skia::Pixmap, x: u32, y: u32) -> (u8, u8, u8) {
        let pixel = pixmap.pixel(x, y).expect("a pixel");
        (pixel.red(), pixel.green(), pixel.blue())
    }

    #[test]
    fn a_filled_rect_covers_every_pixel_it_names() {
        // Plotters counts pixels, so the far corner is inside the rectangle.
        let brush = RGBColor(0, 0, 0).filled();
        let pixmap = painted(8, 8, |backend| {
            backend.draw_rect((2, 3), (5, 6), &brush, true).unwrap();
        });
        for y in 3..=6 {
            for x in 2..=5 {
                assert_eq!(rgb(&pixmap, x, y), (0, 0, 0), "{x},{y}");
            }
        }
        for (x, y) in [(1, 3), (6, 3), (2, 2), (2, 7)] {
            assert_eq!(rgb(&pixmap, x, y), (255, 255, 255), "{x},{y}");
        }
    }

    #[test]
    fn a_one_pixel_outline_covers_the_pixels_it_names() {
        // A frame must stay on the row and column a saved frame draws, so the
        // spine is dark rather than half covered over two pixels.
        let brush = RGBColor(0, 0, 0).stroke_width(1);
        let pixmap = painted(8, 8, |backend| {
            backend.draw_rect((2, 3), (5, 6), &brush, false).unwrap();
        });
        for y in 3..=6 {
            for x in 2..=5 {
                let on_edge = x == 2 || x == 5 || y == 3 || y == 6;
                let want = if on_edge { (0, 0, 0) } else { (255, 255, 255) };
                assert_eq!(rgb(&pixmap, x, y), want, "{x},{y}");
            }
        }
        for (x, y) in [(1, 3), (6, 3), (2, 2), (2, 7)] {
            assert_eq!(rgb(&pixmap, x, y), (255, 255, 255), "{x},{y}");
        }
    }

    #[test]
    fn a_half_covered_pixel_mixes_the_two_colours() {
        let pixmap = painted(2, 2, |backend| {
            let half = plotters_backend::BackendColor {
                rgb: (255, 0, 0),
                alpha: 0.5,
            };
            backend.draw_pixel((0, 0), half).unwrap();
            // A pixel outside the pixmap is dropped, not clamped onto an edge.
            backend.draw_pixel((5, 5), half).unwrap();
        });
        // Half of red over white keeps red and takes half of the green and blue.
        assert_eq!(rgb(&pixmap, 0, 0), (255, 128, 128));
        assert_eq!(rgb(&pixmap, 1, 1), (255, 255, 255));
    }
}
