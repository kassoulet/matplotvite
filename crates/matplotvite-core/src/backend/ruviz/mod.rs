//! ruviz plotting backend.
//!
//! Each panel is rendered by ruviz's high-level `Plot` API and composed into
//! one SVG document. Raster, PDF and EPS output then goes through the same
//! shared pipelines as the plotters backend.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, OnceLock};

use ruviz::core::{
    ArrowStyle, Image as RuvizImage, IntoPlot, MarginConfig, Plot, PlotConfig, ShapeStyle,
    TextAlign, TextStyle, TextVAlign,
};
use ruviz::plots::{HeatmapConfig, HeatmapOrigin, ImageConfig, ImageInterpolation, ImageOrigin};
use ruviz::prelude::*;
use ruviz::render::LineStyle as RuvizLineStyle;
use ruviz::render::MarkerStyle;

use crate::color::RGBAColor;
use crate::contour::{clip_band, contour_polylines, contour_segments};
use crate::export::{
    escape_xml, figure_images_fragment, svg_body_unprefixed, svg_bounds, Bbox, FigureDecorations,
    RenderOutput,
};
use crate::fonts::SANS_FAMILY;
use crate::image::base64;
use crate::layout::{auto_ticks, auto_ticks_for, axis_bounds, panel_ranges, tick_target};
use crate::marker::{draw_circle_raster_fast, draw_marker_raster, marker_shape, MarkerShape};
use crate::model::{
    legend_rows, Arrow, AxisSpec, FigureImage, Legend, LegendEntry, LegendSwatch, Marker,
    OwnedArray1, OwnedArray2, Panel, PngCompression, QuiverUnits, Scatter,
};
use crate::profile;
use crate::scale::{asinh_inverse, asinh_scale, logit, logit_inverse, symlog, symlog_inverse};

// Focused submodules: shared primitives, ruviz plot builders, SVG overlays,
// SVG helpers, panel rendering and legends.
mod common;
use common::*;
mod series;
use series::*;
mod overlays;
use overlays::*;
mod svg;
use svg::*;
mod panel;
use panel::*;
mod legend;
use legend::*;

pub(super) struct RuvizPanelCache {
    entries: HashMap<String, Arc<(String, String)>>,
    bytes: usize,
}

impl RuvizPanelCache {
    const MAX_BYTES: usize = 64 * 1024 * 1024;
    const MAX_ENTRIES: usize = 256;

    pub(super) fn new() -> Self {
        Self {
            entries: HashMap::new(),
            bytes: 0,
        }
    }

    pub(super) fn get(&self, key: &str) -> Option<Arc<(String, String)>> {
        self.entries.get(key).cloned()
    }

    pub(super) fn insert(&mut self, key: String, body: String, texts: String) {
        let bytes = body.len() + texts.len();
        if bytes > Self::MAX_BYTES {
            return;
        }
        if self.bytes.saturating_add(bytes) > Self::MAX_BYTES
            || self.entries.len() >= Self::MAX_ENTRIES
        {
            self.entries.clear();
            self.bytes = 0;
        }
        self.bytes += bytes;
        self.entries.insert(key, Arc::new((body, texts)));
    }
}

pub(super) static RUVIZ_PANEL_CACHE: OnceLock<Mutex<RuvizPanelCache>> = OnceLock::new();

#[allow(clippy::too_many_arguments)]
pub(super) fn cached_panel_svg(
    p: &Panel,
    width: u32,
    height: u32,
    size: (u32, u32),
    panel_index: usize,
    offset: (f64, f64),
    dpi: f64,
) -> Result<Arc<(String, String)>, String> {
    if p.cache_key.is_empty() {
        let (body, texts) = render_panel_svg(p, width, height, size, panel_index, offset)?;
        return Ok(Arc::new((body, texts)));
    }
    let key = format!(
        "{}:{}x{}:{}x{}:{}:{}:{}:{:x}",
        p.cache_key,
        width,
        height,
        size.0,
        size.1,
        panel_index,
        offset.0,
        offset.1,
        dpi.to_bits()
    );
    let cache = RUVIZ_PANEL_CACHE.get_or_init(|| Mutex::new(RuvizPanelCache::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&key) {
            return Ok(hit);
        }
    }
    let (body, texts) = render_panel_svg(p, width, height, size, panel_index, offset)?;
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, body.clone(), texts.clone());
    }
    Ok(Arc::new((body, texts)))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_svg(
    size: (u32, u32),
    grid: (usize, usize),
    panels: &[Panel],
    figure_images: &[FigureImage],
    background: Option<RGBAColor>,
    decorations: FigureDecorations<'_>,
    output: RenderOutput,
) -> Result<(String, Option<Bbox>), String> {
    crate::fonts::register_ruviz_fonts();
    let dpi = output.dpi.max(1.0);
    let top_pad = decorations
        .suptitle
        .as_ref()
        .map(|s| (s.size.max(6.0) * dpi / 72.0 * 1.6).round() as i32 + 8)
        .unwrap_or(0);

    let mut panel_svg = String::new();
    let mut panel_text_svg = String::new();
    {
        let _stage = profile::scope("svg_panels");
        for (panel_index, p) in panels.iter().enumerate() {
            let Some((x, y, w, h)) = panel_rect(size, grid, p, top_pad) else {
                return Err("subplot index out of range".into());
            };
            let panel = cached_panel_svg(p, w, h, size, panel_index, (x as f64, y as f64), dpi)?;
            let (transformed, texts) = panel.as_ref();
            let _ = writeln!(
                panel_svg,
                "<g transform=\"translate({x} {y})\">{transformed}</g>"
            );
            panel_text_svg.push_str(texts);
        }
    }

    let images = figure_images_fragment(size, figure_images)?;
    let deco = if decorations.is_empty() {
        String::new()
    } else {
        let mut out = decoration_svg(size, &decorations, dpi);
        if let Some(legend) = decorations.legend {
            let fg = RGBAColor(0, 0, 0, 1.0);
            out.push_str(&figure_legend_svg(size, legend, panels, dpi, fg));
        }
        out
    };

    let mut body = String::with_capacity(panel_svg.len() + images.len() + deco.len() + 256);
    if !output.tight_bounds {
        body.push_str(&background_svg(size, background));
    }
    body.push_str(&images);
    body.push_str(&panel_svg);
    body.push_str(&panel_text_svg);
    body.push_str(&deco);

    let mut svg = format!(
        "<svg width=\"{}\" height=\"{}\" \
         xmlns=\"http://www.w3.org/2000/svg\">{}\n</svg>\n",
        size.0, size.1, body
    );
    let bounds = if output.tight_bounds {
        svg_bounds(&svg, size)
    } else {
        None
    };
    if output.tight_bounds && background.is_some() {
        let bg = background_svg(size, background);
        let root_end = svg
            .find("<svg")
            .and_then(|start| svg[start..].find('>').map(|end| start + end + 1))
            .ok_or("rendered SVG has no root tag")?;
        svg.insert_str(root_end, &bg);
    }
    let svg = {
        let _stage = profile::scope("svg_post");
        hex_svg_colors(&svg)
    };
    Ok((svg, bounds))
}
