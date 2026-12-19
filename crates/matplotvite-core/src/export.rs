use std::collections::HashMap;
#[cfg(feature = "plotters")]
use std::sync::{Arc, Mutex, OnceLock};

use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref};
#[cfg(feature = "plotters")]
use plotters::prelude::*;
#[cfg(feature = "plotters")]
use plotters::style::text_anchor::{HPos, Pos, VPos};
#[cfg(feature = "plotters")]
use plotters::style::IntoFont;
#[cfg(feature = "plotters")]
use rayon::prelude::*;

#[cfg(feature = "plotters")]
use crate::cache::{cached, PanelCache};
use crate::color::RGBAColor;
#[cfg(feature = "plotters")]
use crate::draw::{draw_figure_legend, draw_label, draw_panel, text_px};
use crate::fonts::{fontdb, pdf_options};
use crate::image::{base64, image_png_parts};
#[cfg(feature = "plotters")]
use crate::model::LegendEntry;
#[cfg(feature = "plotters")]
use crate::model::Panel;
use crate::model::{FigureImage, Legend, PngCompression, Suptitle, TextItem};

/// Figure-level marks (title, text, legend and border) drawn after every panel.
pub struct FigureDecorations<'a> {
    pub suptitle: Option<Suptitle<'a>>,
    pub texts: &'a [TextItem],
    pub edgecolor: Option<RGBAColor>,
    /// Figure-level legend options; its rows come from the panels, so they are
    /// passed to `decoration_fragment` separately.
    pub legend: Option<&'a Legend>,
}

impl FigureDecorations<'_> {
    pub fn is_empty(&self) -> bool {
        self.suptitle.is_none()
            && self.edgecolor.is_none()
            && self.texts.is_empty()
            && self.legend.is_none()
    }
}

/// Convert SVG markup into a single-page vector PDF. `dpi` sets the physical
/// page size: the SVG's pixel dimensions are treated as `dpi` pixels per inch.
/// Tight output crops the page in the same parse that builds the content.
pub fn render_pdf(
    svg: &str,
    dpi: f64,
    size: (u32, u32),
    tight: bool,
    background: Option<RGBAColor>,
) -> Result<Vec<u8>, String> {
    let tree = svg2pdf::usvg::Tree::from_str(svg, &pdf_options()).map_err(|e| e.to_string())?;
    let crop = if tight {
        pdf_bounds(&tree, size).unwrap_or((0, 0, size.0, size.1))
    } else {
        (0, 0, size.0, size.1)
    };
    let mut pdf = Pdf::new();
    let mut alloc = Ref::new(1);
    let catalog_id = alloc.bump();
    let page_tree_id = alloc.bump();
    let mut page_ids = Vec::new();
    pdf.catalog(catalog_id).pages(page_tree_id);
    pdf_add_page(
        &mut pdf,
        &mut alloc,
        page_tree_id,
        &mut page_ids,
        &tree,
        dpi,
        size,
        crop,
        background,
    )?;
    pdf.pages(page_tree_id)
        .kids(page_ids.iter().copied())
        .count(page_ids.len() as i32);
    Ok(pdf.finish())
}

/// Build one PDF from several SVG pages, as `PdfPages` needs.
pub fn render_pdf_pages(svgs: &[Vec<u8>], dpis: &[f64]) -> Result<Vec<u8>, String> {
    if svgs.len() != dpis.len() {
        return Err("PDF page count and DPI list differ".into());
    }
    let mut pdf = Pdf::new();
    let mut alloc = Ref::new(1);
    let catalog_id = alloc.bump();
    let page_tree_id = alloc.bump();
    let mut page_ids = Vec::new();
    pdf.catalog(catalog_id).pages(page_tree_id);
    for (svg, dpi) in svgs.iter().zip(dpis) {
        let text = std::str::from_utf8(svg).map_err(|e| e.to_string())?;
        let tree =
            svg2pdf::usvg::Tree::from_str(text, &pdf_options()).map_err(|e| e.to_string())?;
        let (w, h) = (
            tree.size().width().round() as u32,
            tree.size().height().round() as u32,
        );
        pdf_add_page(
            &mut pdf,
            &mut alloc,
            page_tree_id,
            &mut page_ids,
            &tree,
            *dpi,
            (w, h),
            (0, 0, w, h),
            None,
        )?;
    }
    pdf.pages(page_tree_id)
        .kids(page_ids.iter().copied())
        .count(page_ids.len() as i32);
    Ok(pdf.finish())
}

#[allow(clippy::too_many_arguments)]
fn pdf_add_page(
    pdf: &mut Pdf,
    alloc: &mut Ref,
    page_tree_id: Ref,
    page_ids: &mut Vec<Ref>,
    tree: &svg2pdf::usvg::Tree,
    dpi: f64,
    size: (u32, u32),
    (crop_x, crop_y, crop_w, crop_h): Bbox,
    background: Option<RGBAColor>,
) -> Result<(), String> {
    let scale = (72.0 / dpi) as f32;
    let full_w = size.0 as f32 * scale;
    let full_h = size.1 as f32 * scale;
    let page_w = crop_w as f32 * scale;
    let page_h = crop_h as f32 * scale;
    let page_id = alloc.bump();
    let content_id = alloc.bump();
    let svg_name = Name(b"S1");

    let (svg_chunk, svg_id) = svg2pdf::to_chunk(tree, svg2pdf::ConversionOptions::default())
        .map_err(|e| e.to_string())?;
    let mut map = HashMap::new();
    let svg_chunk = svg_chunk.renumber(|old| *map.entry(old).or_insert_with(|| alloc.bump()));
    let svg_id = *map.get(&svg_id).ok_or("failed to remap embedded SVG")?;

    let mut page = pdf.page(page_id);
    page.media_box(Rect::new(0.0, 0.0, page_w, page_h));
    page.parent(page_tree_id);
    page.contents(content_id);
    let mut resources = page.resources();
    resources.x_objects().pair(svg_name, svg_id);
    resources.finish();
    page.finish();

    // The SVG is embedded as a 1x1 XObject, so scale it to the full figure and
    // then shift the requested crop to the page origin. PDF y grows upwards.
    let mut content = Content::new();
    if let Some([r, g, b, _]) = background_pixel(background) {
        // PDF has no figure transparency; match the PNG path by pre-blending
        // the background colour over white.
        content.set_fill_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        content.rect(0.0, 0.0, page_w, page_h);
        content.fill_nonzero();
    }
    content
        .transform([
            full_w,
            0.0,
            0.0,
            full_h,
            -(crop_x as f32) * scale,
            -((size.1 - crop_y - crop_h) as f32) * scale,
        ])
        .x_object(svg_name);
    pdf.stream(content_id, &content.finish());
    pdf.extend(&svg_chunk);
    page_ids.push(page_id);
    Ok(())
}

/// Geometric bounds for the PDF copy of `usvg`, rounded outwards to whole
/// canvas pixels so the page is not clipped by fractional geometry.
fn pdf_bounds(tree: &svg2pdf::usvg::Tree, (w, h): (u32, u32)) -> Option<Bbox> {
    let (x0, y0, x1, y1) = pdf_group_bounds(tree.root())?;
    if !x0.is_finite() || !y0.is_finite() || !x1.is_finite() || !y1.is_finite() {
        return None;
    }
    let x0 = x0.floor().clamp(0.0, w as f32);
    let y0 = y0.floor().clamp(0.0, h as f32);
    let x1 = x1.ceil().clamp(0.0, w as f32);
    let y1 = y1.ceil().clamp(0.0, h as f32);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some((x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32))
}

/// usvg 0.45 applies an image's viewBox transform to its bounding box twice,
/// so an image group reports a huge rectangle. Rebuild image bounds from the
/// intrinsic image size and its absolute transform instead.
fn pdf_node_bounds(node: &svg2pdf::usvg::Node) -> Option<(f32, f32, f32, f32)> /* left, top, right, bottom */
{
    match node {
        svg2pdf::usvg::Node::Group(group) => pdf_group_bounds(group),
        svg2pdf::usvg::Node::Image(image) => {
            let size = image.size();
            let rect = svg2pdf::usvg::Rect::from_xywh(0.0, 0.0, size.width(), size.height())?;
            let rect = rect.transform(image.abs_transform())?;
            Some((rect.left(), rect.top(), rect.right(), rect.bottom()))
        }
        _ => {
            let rect = node.abs_stroke_bounding_box();
            Some((rect.left(), rect.top(), rect.right(), rect.bottom()))
        }
    }
}

fn pdf_group_bounds(group: &svg2pdf::usvg::Group) -> Option<(f32, f32, f32, f32)> {
    let mut bounds: Option<(f32, f32, f32, f32)> = None;
    for child in group.children() {
        let Some((l, t, r, b)) = pdf_node_bounds(child) else {
            continue;
        };
        bounds = Some(match bounds {
            Some((bl, bt, br, bb)) => (bl.min(l), bt.min(t), br.max(r), bb.max(b)),
            None => (l, t, r, b),
        });
    }
    bounds
}

/// The fill used by the rasterised and vector figure background. `None` keeps
/// the figure transparent.
pub fn figure_background(transparent: bool, facecolor: Option<RGBAColor>) -> Option<RGBAColor> {
    if transparent {
        None
    } else {
        Some(facecolor.unwrap_or(RGBAColor(255, 255, 255, 1.0)))
    }
}

/// The body of an SVG document, without its root tag.
#[cfg(feature = "plotters")]
pub(crate) fn svg_body(svg: &str) -> &str {
    let Some(start) = svg.find('>') else {
        return "";
    };
    let Some(end) = svg.rfind("</svg>") else {
        return "";
    };
    &svg[start + 1..end]
}

/// The body of an SVG document that may carry an XML declaration before the
/// root `<svg>` element.
#[cfg(feature = "ruviz")]
pub(crate) fn svg_body_unprefixed(svg: &str) -> &str {
    let Some(root) = svg.find("<svg") else {
        return "";
    };
    let Some(start) = svg[root..].find('>').map(|end| root + end) else {
        return "";
    };
    let Some(end) = svg.rfind("</svg>") else {
        return "";
    };
    if end <= start {
        return "";
    }
    &svg[start + 1..end]
}

/// One panel's drawn SVG body, its overlay elements, and the legend rows the
/// drawing pass collected for a figure-level legend.
#[cfg(feature = "plotters")]
struct PanelFragment {
    body: String,
    overlays: Vec<String>,
    legend: Vec<LegendEntry>,
}

#[cfg(feature = "plotters")]
fn fragment_bytes(fragment: &PanelFragment) -> usize {
    fragment.body.len()
        + fragment.overlays.iter().map(String::len).sum::<usize>()
        + fragment
            .legend
            .iter()
            .map(|entry| entry.label.len() + std::mem::size_of::<LegendEntry>())
            .sum::<usize>()
}

#[cfg(feature = "plotters")]
static PANEL_CACHE: OnceLock<Mutex<PanelCache<PanelFragment>>> = OnceLock::new();

/// Draw one panel into a full-size transparent SVG and return its body. Each
/// fragment uses absolute canvas coordinates, so the bodies can simply be
/// concatenated in panel order.
#[cfg(feature = "plotters")]
fn panel_fragment(
    size: (u32, u32),
    grid: (usize, usize),
    p: &Panel,
    top_pad: i32,
    raster_scatter: bool,
) -> Result<PanelFragment, String> {
    let (w, h) = size;
    let mut svg = String::new();
    let mut overlays = Vec::new();
    let collected;
    {
        let root = SVGBackend::with_string(&mut svg, size).into_drawing_area();
        let content = root.margin(top_pad, 0, 0, 0);
        let cells = content.split_evenly(grid);
        let gap = if p.twin_reserve.is_empty() {
            0
        } else {
            (p.twin_gap * w as f64).round() as i32
        };
        collected = match p.bounds {
            Some((x, y, pw, ph)) => {
                let left = (x * w as f64).round() as i32;
                let top = ((1.0 - y - ph) * h as f64).round() as i32;
                let right = (w as f64 - (x + pw) * w as f64).round() as i32;
                let bottom = (y * h as f64).round() as i32;
                let area = root.margin(top.max(0), bottom.max(0), left.max(0), right.max(0));
                draw_panel(
                    &area,
                    p,
                    &mut overlays,
                    gap,
                    raster_scatter,
                    false,
                    p.dpi,
                    1.0 / 1.24,
                )
                .map_err(|e| e.to_string())?
            }
            None => draw_panel(
                cells.get(p.pos).ok_or("subplot index out of range")?,
                p,
                &mut overlays,
                gap,
                raster_scatter,
                false,
                p.dpi,
                1.0 / 1.24,
            )
            .map_err(|e| e.to_string())?,
        };
        root.present().map_err(|e| e.to_string())?;
    }
    Ok(PanelFragment {
        body: apply_gid_groups(svg_body(&svg)),
        overlays,
        legend: collected,
    })
}

/// Turn the boundary text elements drawn by `draw_gid_marker` into SVG
/// groups. Sealing elements stay complete in the fragment, so remove the whole
/// `<text>...</text>` and put `<g id="...">` (or `</g>`) in its place.
#[cfg(feature = "plotters")]
fn apply_gid_groups(body: &str) -> String {
    const PREFIX: &str = "__matplotvite_gid_";
    let mut out = String::with_capacity(body.len());
    let mut rest = 0usize;
    while let Some(offset) = body[rest..].find(PREFIX) {
        let at = rest + offset;
        let Some(tag_start) = body[..at].rfind("<text") else {
            break;
        };
        let Some(close) = body[at..].find("</text>") else {
            break;
        };
        let tag_end = at + close + "</text>".len();
        let after = &body[at + PREFIX.len()..];
        let kind = after.as_bytes().first().copied();
        let hex = after
            .get(2..)
            .and_then(|tail| tail.find("__").map(|end| &tail[..end]))
            .unwrap_or("");
        let gid = decode_hex(hex).unwrap_or_default();
        out.push_str(&body[rest..tag_start]);
        if !gid.is_empty() {
            if kind == Some(b'o') {
                out.push_str(&format!("<g id=\"{}\">", escape_xml(&gid)));
            } else if kind == Some(b'c') {
                out.push_str("</g>");
            }
        }
        rest = tag_end;
    }
    out.push_str(&body[rest..]);
    out
}

#[cfg(feature = "plotters")]
fn decode_hex(hex: &str) -> Option<String> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes = hex
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

pub(crate) fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(feature = "plotters")]
fn fragment_key(
    size: (u32, u32),
    grid: (usize, usize),
    p: &Panel,
    top_pad: i32,
    raster_scatter: bool,
) -> String {
    // `cache_key` is a 160-bit SHA-1 digest; keep all of it instead of
    // folding it into a 64-bit hash. Raster and vector output differ for dense
    // scatter, so the mode is part of the key too.
    format!(
        "{}:{}x{}:{}x{}:{}:{}",
        p.cache_key,
        size.0,
        size.1,
        grid.0,
        grid.1,
        top_pad,
        if raster_scatter { 1 } else { 0 }
    )
}

/// Reuse the encoded/drawn fragment of an unchanged panel; only dirty panels
/// are handed back to the drawing code (and to Rayon).
#[cfg(feature = "plotters")]
fn cached_panel_fragment(
    size: (u32, u32),
    grid: (usize, usize),
    p: &Panel,
    top_pad: i32,
    raster_scatter: bool,
) -> Result<Arc<PanelFragment>, String> {
    if p.cache_key.is_empty() {
        return panel_fragment(size, grid, p, top_pad, raster_scatter).map(Arc::new);
    }
    let key = fragment_key(size, grid, p, top_pad, raster_scatter);
    cached(&PANEL_CACHE, &key, || {
        let fragment = panel_fragment(size, grid, p, top_pad, raster_scatter)?;
        let bytes = fragment_bytes(&fragment);
        Ok((fragment, bytes))
    })
}

/// Figure-level decorations (title, text, legend and border), drawn after all
/// panels. `legend_entries` holds the rows those panels collected.
#[cfg(feature = "plotters")]
fn decoration_fragment(
    size: (u32, u32),
    decorations: &FigureDecorations<'_>,
    legend_entries: &[LegendEntry],
    dpi: f64,
) -> Result<String, String> {
    let (w, h) = size;
    let mut svg = String::new();
    {
        let root = SVGBackend::with_string(&mut svg, size).into_drawing_area();
        if let Some(ref s) = decorations.suptitle {
            let style = (s.family, text_px(s.size.max(6.0), dpi).round() as u32)
                .into_font()
                .color(&BLACK);
            root.draw(&Text::new(
                s.text.to_string(),
                ((s.x * w as f64) as i32, ((1.0 - s.y) * h as f64) as i32),
                style.pos(Pos::new(HPos::Center, VPos::Center)),
            ))
            .map_err(|e| e.to_string())?;
        }
        for (x, y, text, colour, size, ha, va, bbox, rotation, family, offset) in decorations.texts
        {
            // Figure coordinates are fractions of the canvas, like `fig.text`.
            draw_label(
                &root,
                (0, 0),
                (
                    (x * w as f64) as i32 + (offset.0 * dpi / 72.0).round() as i32,
                    ((1.0 - y) * h as f64) as i32 - (offset.1 * dpi / 72.0).round() as i32,
                ),
                text,
                colour.rgba(),
                text_px(*size, dpi).max(1.0),
                ha,
                va,
                bbox.as_ref(),
                *rotation,
                1.0 / 1.24,
                family,
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some(legend) = decorations.legend {
            // The figure legend collects every panel's rows, so it is placed in
            // figure space: `loc` and `bbox_to_anchor` are figure fractions.
            draw_figure_legend(
                &root,
                (0, 0, w as i32, h as i32),
                legend_entries,
                legend,
                RGBAColor(0, 0, 0, 1.0),
                dpi,
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some(ec) = decorations.edgecolor {
            root.draw(&Rectangle::new(
                [(0, 0), (w as i32 - 1, h as i32 - 1)],
                ec.stroke_width(1),
            ))
            .map_err(|e| e.to_string())?;
        }
        root.present().map_err(|e| e.to_string())?;
    }
    Ok(svg_body(&svg).to_string())
}

/// A root SVG containing only the figure background; panels are inserted later.
#[cfg(feature = "plotters")]
fn background_fragment(size: (u32, u32), background: Option<RGBAColor>) -> Result<String, String> {
    let mut svg = String::new();
    {
        let root = SVGBackend::with_string(&mut svg, size).into_drawing_area();
        if let Some(bg) = background {
            root.fill(&bg).map_err(|e| e.to_string())?;
        }
        root.present().map_err(|e| e.to_string())?;
    }
    Ok(svg)
}

/// Encoding mode for the figure: DPI scales point-based text, and raster
/// formats may use raster marker layers.
pub struct RenderOutput {
    pub dpi: f64,
    pub raster: bool,
    /// Compute tight bounds from SVG geometry (vector output) instead of
    /// rasterising the whole figure just to measure it.
    pub tight_bounds: bool,
}

/// Render all panels to an SVG string via plotters. Independent panels are
/// rasterised/drawn concurrently with Rayon and concatenated in panel order.
#[cfg(feature = "plotters")]
pub fn render_svg(
    size: (u32, u32),
    grid: (usize, usize),
    panels: &[Panel],
    figure_images: &[FigureImage],
    background: Option<RGBAColor>,
    decorations: FigureDecorations<'_>,
    output: RenderOutput,
) -> Result<(String, Option<Bbox>), String> {
    let dpi = output.dpi;
    // A figure title reserves a band at the top so it never overlaps the first
    // row of panels.
    let top_pad = decorations
        .suptitle
        .as_ref()
        .map(|s| (text_px(s.size, dpi.max(1.0)) * 1.6).round() as i32 + 8)
        .unwrap_or(0);
    let fragments: Vec<Arc<PanelFragment>> = panels
        .par_iter()
        .map(|p| cached_panel_fragment(size, grid, p, top_pad, output.raster))
        .collect::<Result<_, String>>()?;
    // A figure-level legend lists the rows every panel collected while it drew,
    // in panel order, so its swatches match the panel legends exactly.
    let legend_entries: Vec<LegendEntry> = fragments
        .iter()
        .flat_map(|fragment| fragment.legend.iter().cloned())
        .collect();
    let decoration_svg = if decorations.is_empty() {
        None
    } else {
        Some(decoration_fragment(
            size,
            &decorations,
            &legend_entries,
            dpi,
        )?)
    };
    let figure_images_svg = figure_images_fragment(size, figure_images)?;

    // Build the document in one pass. Inserting each fragment before
    // `</svg>` shifted the whole tail once per panel and overlay. The figure
    // background is added after measuring so it cannot hide the content bounds.
    let body = background_fragment(size, None)?;
    // Tight bounds must be measured without the full-page background; all
    // other output can write the background in place instead of shifting the
    // completed document once.
    let background_body = if background.is_some() && !output.tight_bounds {
        Some(background_fragment(size, background)?)
    } else {
        None
    };
    let insert_at = body
        .rfind("</svg>")
        .ok_or("rendered SVG has no closing tag")?;
    let overlay_count = fragments.iter().map(|f| f.overlays.len()).sum::<usize>();
    let extra = fragments.iter().map(|f| fragment_bytes(f)).sum::<usize>()
        + decoration_svg.as_ref().map_or(0, String::len)
        + figure_images_svg.len()
        + fragments.len()
        + overlay_count
        + if decoration_svg.is_some() { 1 } else { 0 };
    let mut svg = String::with_capacity(body.len() + extra);
    svg.push_str(&body[..insert_at]);
    if let Some(background_body) = &background_body {
        svg.push_str(svg_body(background_body));
    }
    svg.push_str(&figure_images_svg);
    for fragment in &fragments {
        svg.push_str(&fragment.body);
        svg.push('\n');
    }
    for fragment in &fragments {
        for overlay in &fragment.overlays {
            svg.push_str(overlay);
            svg.push('\n');
        }
    }
    if let Some(decoration) = &decoration_svg {
        svg.push_str(decoration);
        svg.push('\n');
    }
    svg.push_str(&body[insert_at..]);
    let bounds = if output.tight_bounds {
        svg_bounds(&svg, size)
    } else {
        None
    };
    if output.tight_bounds && background.is_some() {
        let background = background_fragment(size, background)?;
        let background = svg_body(&background);
        let root_end = svg.find('>').ok_or("rendered SVG has no root tag")? + 1;
        svg.insert_str(root_end, background);
    }
    Ok((svg, bounds))
}

/// Figure images are embedded at their natural size, outside the panel canvas
/// budget, so bound both their dimensions and the base64 bytes they add.
const MAX_FIGURE_IMAGE_DIM: usize = 16_384;
const MAX_FIGURE_IMAGE_PIXELS: usize = 1 << 26;
const MAX_FIGURE_IMAGE_BYTES: usize = 64 * 1024 * 1024;

fn base64_len(bytes: usize) -> usize {
    bytes.div_ceil(3) * 4
}

/// SVG for images placed directly on the figure canvas. These sit under every
/// panel, in figure pixel coordinates with the origin at the lower-left.
pub(crate) fn figure_images_fragment(
    size: (u32, u32),
    images: &[FigureImage],
) -> Result<String, String> {
    let mut out = String::new();
    let canvas_h = size.1 as i64;
    let mut embedded_bytes = 0usize;
    for (data, cmap, vmin, vmax, opacity, _origin_upper, xo, yo) in images {
        let arr = data.as_array();
        let shape = arr.shape();
        let (ih, iw) = match shape {
            [h, w] => (*h, *w),
            [h, w, c] if *c == 3 || *c == 4 => (*h, *w),
            _ => return Err("figimage expects a 2-D or (H, W, 3|4) array".into()),
        };
        if iw == 0 || ih == 0 {
            continue;
        }
        if iw > MAX_FIGURE_IMAGE_DIM || ih > MAX_FIGURE_IMAGE_DIM {
            return Err(format!(
                "figimage dimensions ({ih}x{iw}) exceed maximum allowed dimension of \
                 {MAX_FIGURE_IMAGE_DIM}px"
            ));
        }
        let pixels = iw
            .checked_mul(ih)
            .ok_or_else(|| format!("figimage dimensions {ih}x{iw} overflow"))?;
        if pixels > MAX_FIGURE_IMAGE_PIXELS {
            return Err(format!(
                "figimage pixel count ({pixels}) exceeds maximum allowed \
                 ({MAX_FIGURE_IMAGE_PIXELS}px)"
            ));
        }
        let png = image_png_parts(arr, *cmap, *vmin, *vmax, *opacity)?;
        embedded_bytes = embedded_bytes
            .checked_add(base64_len(png.len()))
            .ok_or("figimage embedded payload size overflow")?;
        if embedded_bytes > MAX_FIGURE_IMAGE_BYTES {
            return Err(format!(
                "figimage embedded base64 payload ({embedded_bytes} bytes) exceeds \
                 maximum allowed ({MAX_FIGURE_IMAGE_BYTES} bytes)"
            ));
        }
        let x = *xo;
        let y = canvas_h - *yo - ih as i64;
        out.push_str(&format!(
            "<image x=\"{x}\" y=\"{y}\" width=\"{iw}\" height=\"{ih}\" \
             preserveAspectRatio=\"none\" style=\"image-rendering:pixelated\" \
             href=\"data:image/png;base64,{}\"/>\n",
            base64(&png)
        ));
    }
    Ok(out)
}

/// Parse `svg` with the embedded font database.
///
/// usvg takes the fonts as a resolver next to the options, not inside them.
fn parse_svg(svg: &str) -> Result<usvg::Tree, String> {
    let resolver = usvg::FontdbResolver::new(fontdb);
    let resolvers = usvg::Resolvers {
        font: &resolver,
        ..Default::default()
    };
    usvg::Tree::from_str(svg, &usvg::Options::default(), &resolvers).map_err(|e| e.to_string())
}

/// Geometric bounds of the drawn content, including strokes and text, in\n/// canvas pixels. The figure background is deliberately absent from `svg`.
pub(crate) fn svg_bounds(svg: &str, (w, h): (u32, u32)) -> Option<Bbox> {
    let tree = parse_svg(svg).ok()?;
    let rect = tree.root().abs_stroke_bounding_box()?;
    if !rect.width().is_finite() || !rect.height().is_finite() {
        return None;
    }
    let x0 = rect.left().floor().clamp(0.0, w as f32);
    let y0 = rect.top().floor().clamp(0.0, h as f32);
    let x1 = rect.right().ceil().clamp(0.0, w as f32);
    let y1 = rect.bottom().ceil().clamp(0.0, h as f32);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some((x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32))
}

/// One clipped group, in document order, and whether its clip can be kept.
struct ClipPlan {
    id: String,
    drop_it: bool,
}

/// Rasterise an SVG string via resvg + tiny-skia.
/// Fonts embedded in `build_fontdb()` are used — no system fonts needed.
pub fn rasterize(
    svg: &str,
    w: u32,
    h: u32,
    transparent: bool,
) -> Result<tiny_skia::Pixmap, String> {
    let tree = {
        let _stage = crate::profile::scope("svg_parse");
        parse_svg(svg)?
    };
    let tree = match unclip_covered_groups(svg, &tree) {
        Some(unclipped) => {
            let _stage = crate::profile::scope("svg_parse");
            parse_svg(&unclipped)?
        }
        None => tree,
    };
    let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or("failed to allocate pixmap")?;
    if !transparent {
        pixmap.fill(tiny_skia::Color::WHITE);
    }
    {
        let _stage = crate::profile::scope("svg_render");
        resvg::render(
            &tree,
            tiny_skia::Transform::identity(),
            &mut pixmap.as_mut(),
        );
    }
    Ok(pixmap)
}

/// Remove `clip-path` from groups whose content already sits inside the clip.
///
/// resvg renders every group with a clip path into its own layer and applies
/// the clip as a full-frame mask, even when the clip removes nothing. That
/// costs a few milliseconds per panel on a 640x480 canvas. When a group's
/// stroked extent lies at least a pixel inside a rectangular clip path, the
/// same pixels come out without the clip, so drop that attribute and return
/// the edited SVG. Returns `None` when nothing can be dropped, or when the
/// SVG text does not match the parsed tree.
fn unclip_covered_groups(svg: &str, tree: &usvg::Tree) -> Option<String> {
    let mut plan = Vec::new();
    collect_clip_plan(svg, tree.root(), &mut plan);
    if !plan.iter().any(|entry| entry.drop_it) {
        return None;
    }
    const PREFIX: &str = " clip-path=\"url(#";
    let mut out = String::with_capacity(svg.len());
    let mut cursor = 0usize;
    let mut index = 0usize;
    while let Some(rel) = svg[cursor..].find(PREFIX) {
        let start = cursor + rel;
        let id_start = start + PREFIX.len();
        let id_end = id_start + svg[id_start..].find(')')?;
        let end = id_end + 2;
        if svg.get(id_end..end)? != ")\"" {
            return None;
        }
        let entry = plan.get(index)?;
        if entry.id != svg[id_start..id_end] {
            return None;
        }
        out.push_str(&svg[cursor..start]);
        if !entry.drop_it {
            out.push_str(&svg[start..end]);
        }
        cursor = end;
        index += 1;
    }
    if index != plan.len() {
        return None;
    }
    out.push_str(&svg[cursor..]);
    Some(out)
}

/// Record `group`'s own clip (if any) and then its children, in document order.
fn collect_clip_plan(svg: &str, group: &usvg::Group, plan: &mut Vec<ClipPlan>) {
    if let Some(clip) = group.clip_path() {
        plan.push(ClipPlan {
            id: clip.id().to_string(),
            drop_it: clip_is_covered(svg, group, clip),
        });
    }
    for node in group.children() {
        if let usvg::Node::Group(child) = node {
            collect_clip_plan(svg, child, plan);
        }
    }
}

/// Whether `group` clips to nothing: a plain rectangular clip path, in the
/// group's own axes, with every stroked pixel at least a pixel inside it.
fn clip_is_covered(svg: &str, group: &usvg::Group, clip: &usvg::ClipPath) -> bool {
    if !group.filters().is_empty()
        || group.mask().is_some()
        || clip.clip_path().is_some()
        || !clip.transform().is_identity()
    {
        return false;
    }
    let Some((x, y, width, height)) = clip_rect(svg, clip.id()) else {
        return false;
    };
    let Some(content) = group.stroke_bounding_box() else {
        return false;
    };
    const MARGIN: f32 = 1.0;
    content.left() >= x + MARGIN
        && content.top() >= y + MARGIN
        && content.right() <= x + width - MARGIN
        && content.bottom() <= y + height - MARGIN
}

/// The rectangle of `<clipPath id="id"><rect x y width height/></clipPath>`.
/// Returns `None` for any other shape, so a non-rectangular clip is never
/// dropped.
fn clip_rect(svg: &str, id: &str) -> Option<(f32, f32, f32, f32)> {
    let open_tag = format!("<clipPath id=\"{id}\">");
    let start = svg.find(&open_tag)?;
    let rest = &svg[start + open_tag.len()..];
    let rest = rest.strip_prefix("<rect ")?;
    let end = rest.find("/>")?;
    let (mut x, mut y, mut width, mut height) = (None, None, None, None);
    for attr in rest[..end].split_whitespace() {
        let (name, value) = attr.split_once("=")?;
        let value: f32 = value.trim_matches('"').parse().ok()?;
        match name {
            "x" => x = Some(value),
            "y" => y = Some(value),
            "width" => width = Some(value),
            "height" => height = Some(value),
            _ => return None,
        }
    }
    Some((x?, y?, width?, height?))
}

/// Encode a pixmap as PNG. This matches `tiny_skia::Pixmap::encode_png`
/// (including alpha demultiplication) but exposes the compression level because
/// the default level dominates save time for typical figure sizes.
///
/// `opaque` means every pixel has alpha 255, which holds whenever the figure is
/// composited over a solid background. Premultiplied and straight-alpha pixels
/// are then identical, so the buffer is encoded directly instead of being
/// copied and demultiplied first. That removes a full-frame pass (and a
/// full-frame allocation) from the common save path.
pub fn encode_png(
    pixmap: &tiny_skia::Pixmap,
    compression: PngCompression,
    opaque: bool,
) -> Result<Vec<u8>, png::EncodingError> {
    let (width, height) = (pixmap.width(), pixmap.height());
    if opaque {
        encode_png_data(pixmap.data(), width, height, compression)
    } else {
        let rgba = demultiply(pixmap);
        encode_png_data(&rgba, width, height, compression)
    }
}

/// Convert a premultiplied pixmap to straight-alpha RGBA in one allocation.
/// `Pixmap::to_owned().take_demultiplied()` did the same conversion but first
/// cloned the entire pixmap.
fn demultiply(pixmap: &tiny_skia::Pixmap) -> Vec<u8> {
    let mut rgba = pixmap.data().to_vec();
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        match a {
            0 => px[..3].fill(0),
            255 => {}
            _ => {
                for c in &mut px[..3] {
                    *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
    }
    rgba
}

fn encode_png_data(
    rgba: &[u8],
    width: u32,
    height: u32,
    compression: PngCompression,
) -> Result<Vec<u8>, png::EncodingError> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(compression.to_png());
        encoder.set_filter(png::Filter::Sub);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(rgba)?;
    }
    Ok(out)
}

/// Encode a pixmap as lossless WebP, matching the PNG alpha handling.
pub fn encode_webp(pixmap: &tiny_skia::Pixmap) -> Result<Vec<u8>, String> {
    let rgba = demultiply(pixmap);
    let encoded =
        webp::Encoder::from_rgba(&rgba, pixmap.width(), pixmap.height()).encode_lossless();
    Ok(encoded.to_vec())
}

/// Encode a pixmap as Encapsulated PostScript.
///
/// PostScript has no alpha channel, so transparent pixels are blended over
/// white. The Level-2 `image` operator paints the raster, written as ASCII
/// hex so the EPS stays a text file; the page size is the raster at `dpi`
/// pixels per inch, matching the PDF path's physical size.
pub fn encode_eps(pixmap: &tiny_skia::Pixmap, dpi: f64) -> Vec<u8> {
    use std::fmt::Write as _;

    let (width, height) = (pixmap.width(), pixmap.height());
    let scale = 72.0 / dpi.max(f64::MIN_POSITIVE);
    let point_w = (width as f64 * scale).round().max(1.0) as u32;
    let point_h = (height as f64 * scale).round().max(1.0) as u32;
    let mut out = String::with_capacity(pixmap.data().len() * 2 + 512);
    out.push_str("%!PS-Adobe-3.0 EPSF-3.0\n");
    out.push_str("%%Creator: matplotvite\n");
    let _ = writeln!(out, "%%BoundingBox: 0 0 {point_w} {point_h}");
    out.push_str("%%Pages: 1\n%%EndComments\n%%Page: 1 1\n");
    let _ = writeln!(
        out,
        "gsave {point_w} {point_h} scale\n\
         /DeviceRGB setcolorspace\n\
         << /ImageType 1 /Width {width} /Height {height} /BitsPerComponent 8 \
         /Decode [0 1 0 1 0 1] /ImageMatrix [{width} 0 0 -{height} 0 {height}] \
         /DataSource currentfile /ASCIIHexDecode filter >> image"
    );
    let mut line_len = 0usize;
    for px in pixmap.data().as_chunks::<4>().0 {
        let alpha = px[3] as u32;
        let channel = |c: u8| -> u32 {
            // Premultiplied -> straight alpha -> blend over white.
            let straight = (c as u32 * 255 + alpha / 2) / alpha.max(1);
            (straight.min(255) * alpha + 255 * (255 - alpha) + 127) / 255
        };
        let (r, g, b) = if alpha == 0 {
            (255, 255, 255)
        } else {
            (channel(px[0]), channel(px[1]), channel(px[2]))
        };
        let _ = write!(out, "{r:02x}{g:02x}{b:02x}");
        line_len += 6;
        if line_len >= 72 {
            out.push('\n');
            line_len = 0;
        }
    }
    if line_len != 0 {
        out.push('\n');
    }
    out.push_str(">\ngrestore\nshowpage\n%%EOF\n");
    out.into_bytes()
}

pub type Bbox = (u32, u32, u32, u32); // x, y, width, height

/// The opaque pixel produced by painting `background` over the rasteriser's
/// white canvas. `None` means the figure is transparent.
pub fn background_pixel(background: Option<RGBAColor>) -> Option<[u8; 4]> {
    background.map(|c| {
        let a = c.3.clamp(0.0, 1.0);
        let channel = |v: u8| (v as f64 * a + 255.0 * (1.0 - a)).round() as u8;
        [channel(c.0), channel(c.1), channel(c.2), 255]
    })
}

/// Smallest rectangle containing drawn pixels, or `None` if the figure is blank.
pub fn content_bbox(pixmap: &tiny_skia::Pixmap, background: Option<[u8; 4]>) -> Option<Bbox> {
    let (w, h) = (pixmap.width(), pixmap.height());
    let data = pixmap.data();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
    let mut found = false;
    for (y, row) in data.chunks_exact(w as usize * 4).enumerate() {
        let mut row_found = false;
        for (x, px) in row.as_chunks::<4>().0.iter().enumerate() {
            let drawn = match background {
                None => px[3] != 0,
                Some(bg) => px.as_slice() != bg.as_slice(),
            };
            if drawn {
                row_found = true;
                x0 = x0.min(x as u32);
                x1 = x1.max(x as u32);
            }
        }
        if row_found {
            found = true;
            y0 = y0.min(y as u32);
            y1 = y as u32;
        }
    }
    found.then(|| (x0, y0, x1 - x0 + 1, y1 - y0 + 1))
}

/// Copy `bbox` out of a pixmap — used for `bbox_inches="tight"` PNGs.
pub fn crop_pixmap(
    pixmap: &tiny_skia::Pixmap,
    (bx, by, bw, bh): Bbox,
) -> Result<tiny_skia::Pixmap, String> {
    let mut out = tiny_skia::Pixmap::new(bw, bh).ok_or("failed to allocate pixmap")?;
    let (src, sw) = (pixmap.data(), pixmap.width());
    let src_stride = sw as usize * 4;
    let dst_stride = bw as usize * 4;
    let x_offset = bx as usize * 4;
    let dst = out.data_mut();
    for y in 0..bh as usize {
        let s = (by as usize + y) * src_stride + x_offset;
        let d = y * dst_stride;
        dst[d..d + dst_stride].copy_from_slice(&src[s..s + dst_stride]);
    }
    Ok(out)
}

/// Remove `name="..."` from an SVG tag string.
pub fn drop_attr(tag: &str, name: &str) -> String {
    let pat = format!("{name}=\"");
    let Some(i) = tag.find(&pat) else {
        return tag.to_string();
    };
    let start = if i > 0 && tag.as_bytes()[i - 1] == b' ' {
        i - 1
    } else {
        i
    };
    let vstart = i + pat.len();
    let vend = tag[vstart..]
        .find('"')
        .map(|j| vstart + j + 1)
        .unwrap_or(tag.len());
    format!("{}{}", &tag[..start], &tag[vend..])
}

/// Crop an SVG by rewriting its root width/height/viewBox — stays vector.
pub fn svg_tight(svg: &str, (bx, by, bw, bh): Bbox) -> Option<String> {
    let start = svg.find("<svg")?;
    let end = start + svg[start..].find('>')?;
    let mut tag = svg[start..end].to_string();
    for attr in ["width", "height", "viewBox"] {
        tag = drop_attr(&tag, attr);
    }
    let tag = format!("{tag} width=\"{bw}\" height=\"{bh}\" viewBox=\"{bx} {by} {bw} {bh}\"");
    Some(format!("{}{}{}", &svg[..start], tag, &svg[end..]))
}

#[cfg(all(test, feature = "plotters"))]
mod tests {
    use super::*;

    #[test]
    fn gid_markers_become_svg_groups() {
        let body = concat!(
            "<text x=\"0\" y=\"0\">__matplotvite_gid_o_6c696e65__</text>",
            "<polyline points=\"0,0 1,1\"/>",
            "<text x=\"0\" y=\"0\">__matplotvite_gid_c_6c696e65__</text>"
        );
        assert_eq!(
            apply_gid_groups(body),
            "<g id=\"line\"><polyline points=\"0,0 1,1\"/></g>"
        );
    }

    #[test]
    fn gid_attributes_are_escaped() {
        let body = concat!(
            "<text>__matplotvite_gid_o_6126623c22__</text>",
            "<text>__matplotvite_gid_c_6126623c22__</text>"
        );
        assert_eq!(apply_gid_groups(body), "<g id=\"a&amp;b&lt;&quot;\"></g>");
    }
}

#[cfg(test)]
mod clip_tests {
    use super::*;

    const CLIP_HEAD: &str = r##"<svg width="20" height="20" xmlns="http://www.w3.org/2000/svg"><defs><clipPath id="c"><rect x="2" y="2" width="16" height="16"/></clipPath></defs>"##;

    #[test]
    fn covered_clip_is_dropped_and_pixels_match() {
        let group = r##"<g clip-path="url(#c)"><rect x="6" y="6" width="5" height="5" fill="#FF0000"/></g>"##;
        let clipped = format!("{CLIP_HEAD}{group}</svg>");
        let plain = format!(
            "{CLIP_HEAD}{}</svg>",
            r##"<g><rect x="6" y="6" width="5" height="5" fill="#FF0000"/></g>"##
        );
        let tree = parse_svg(&clipped).unwrap();
        let trimmed = unclip_covered_groups(&clipped, &tree).expect("clip is inside");
        assert!(!trimmed.contains("clip-path"));
        let a = rasterize(&clipped, 20, 20, false).unwrap();
        let b = rasterize(&plain, 20, 20, false).unwrap();
        assert_eq!(a.data(), b.data());
    }

    #[test]
    fn clip_that_cuts_content_is_kept() {
        let clipped = format!(
            "{CLIP_HEAD}{}</svg>",
            r##"<g clip-path="url(#c)"><rect x="0" y="0" width="12" height="12" fill="#FF0000"/></g>"##
        );
        let plain = format!(
            "{CLIP_HEAD}{}</svg>",
            r##"<g><rect x="0" y="0" width="12" height="12" fill="#FF0000"/></g>"##
        );
        let tree = parse_svg(&clipped).unwrap();
        assert!(unclip_covered_groups(&clipped, &tree).is_none());
        let a = rasterize(&clipped, 20, 20, false).unwrap();
        let b = rasterize(&plain, 20, 20, false).unwrap();
        assert_ne!(a.data(), b.data());
    }
}
