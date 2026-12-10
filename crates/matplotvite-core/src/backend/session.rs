//! Interactive view session: the panels a window re-renders when the view moves.
//!
//! A session keeps the figure's panels and its last layout, so a window can
//! change the axis limits and ask for a new frame without rebuilding the figure
//! in Python or in the builder. Only the limits change; ticks, labels and
//! layout are recomputed by the renderer on every frame.

use std::convert::Infallible;

use plotters::backend::DrawingBackend;
use plotters::prelude::IntoDrawingArea;
use plotters_backend::{BackendColor, BackendCoord, DrawingErrorKind};

use crate::draw::draw_panel;
use crate::layout::{axis_bounds, panel_ranges};
use crate::model::{AxisSpec, Panel, PlotArea, RenderOptions};
use crate::raster::{direct_eligible, panel_rect, PanelRect};
use crate::render::{render_figure, RenderError};
use crate::scale::{asinh_inverse, asinh_scale, logit, logit_inverse, symlog, symlog_inverse};

/// One figure kept open: panels, options and the layout a pointer maps through.
pub struct Session {
    size: (u32, u32),
    grid: (usize, usize),
    panels: Vec<Panel>,
    options: RenderOptions,
    cells: Vec<Option<PanelRect>>,
    areas: Vec<Option<PlotArea>>,
}

impl Session {
    /// Keep `panels` for interactive rendering. The layout is measured once:
    /// margins only move by the width of a tick label as the limits change.
    pub fn new(
        size: (u32, u32),
        grid: (usize, usize),
        panels: Vec<Panel>,
        options: RenderOptions,
    ) -> Self {
        // Plotters resolves fonts for its caption band even when only the
        // layout is measured, so the embedded faces must be registered.
        crate::fonts::register_plotters_fonts();
        let cells: Vec<Option<PanelRect>> = panels
            .iter()
            .map(|panel| panel_rect(size, grid, panel))
            .collect();
        // The direct bitmap path sizes its text through the same 1.24 divisor
        // the SVG backend applies internally, so measure with the dpi the
        // renderer will use.
        let dpi_scale = if direct_eligible(&panels) { 1.24 } else { 1.0 };
        let areas = panels
            .iter()
            .zip(&cells)
            .map(|(panel, cell)| measure(panel, (*cell)?, dpi_scale))
            .collect();
        Self {
            size,
            grid,
            panels,
            options,
            cells,
            areas,
        }
    }

    /// The figure's pixel size.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Render the figure at its current limits.
    pub fn frame(&self) -> Result<Vec<u8>, RenderError> {
        render_figure(self.size, self.grid, &self.panels, self.options.clone())
    }

    /// Zoom the panel under the figure pixel `(x, y)`.
    ///
    /// `factor` above 1 zooms in. The data point under the pointer stays under
    /// the pointer. Returns false when no panel sits there or nothing changed.
    pub fn zoom(&mut self, x: f64, y: f64, factor: f64) -> bool {
        if !factor.is_finite() || factor <= 0.0 {
            return false;
        }
        let Some(index) = self.panel_at(x, y) else {
            return false;
        };
        let (Some(cell), Some(plot)) = (self.cells[index], self.areas[index]) else {
            return false;
        };
        let fx = ((x - cell.x as f64) / cell.w as f64 - plot.x) / plot.w;
        let fy = ((y - cell.y as f64) / cell.h as f64 - plot.y) / plot.h;
        let (fx, fy) = (fx.clamp(0.0, 1.0), fy.clamp(0.0, 1.0));

        let panel = &mut self.panels[index];
        let base = if panel.log_base > 1.0 {
            panel.log_base
        } else {
            10.0
        };
        let (x0, x1, y0, y1) = panel_ranges(panel);
        let (tx0, tx1) = axis_bounds(
            (to_axis(&panel.x, x0, base), to_axis(&panel.x, x1, base)),
            panel
                .x
                .lim
                .map(|(lo, hi)| (to_axis(&panel.x, lo, base), to_axis(&panel.x, hi, base))),
        );
        let (ty0, ty1) = axis_bounds(
            (to_axis(&panel.y, y0, base), to_axis(&panel.y, y1, base)),
            panel
                .y
                .lim
                .map(|(lo, hi)| (to_axis(&panel.y, lo, base), to_axis(&panel.y, hi, base))),
        );
        let (Some((nx0, nx1)), Some((ny0, ny1))) = (
            zoom_range(tx0, tx1, fx, factor),
            zoom_range(ty0, ty1, fy, factor),
        ) else {
            return false;
        };
        let x_lim = (
            from_axis(&panel.x, nx0, base),
            from_axis(&panel.x, nx1, base),
        );
        let y_lim = (
            from_axis(&panel.y, ny0, base),
            from_axis(&panel.y, ny1, base),
        );
        panel.x.lim = Some(x_lim);
        panel.y.lim = Some(y_lim);
        true
    }

    /// The last panel (twin axes excluded) whose cell holds `(x, y)`.
    fn panel_at(&self, x: f64, y: f64) -> Option<usize> {
        self.panels
            .iter()
            .zip(&self.cells)
            .enumerate()
            .rev()
            .find(|(_, (panel, cell))| {
                panel.twin.is_empty()
                    && cell.is_some_and(|cell| {
                        x >= cell.x as f64
                            && x <= (cell.x + cell.w as i32) as f64
                            && y >= cell.y as f64
                            && y <= (cell.y + cell.h as i32) as f64
                    })
            })
            .map(|(index, _)| index)
    }
}

/// Measure one panel's plotting area without drawing pixels.
fn measure(panel: &Panel, cell: PanelRect, dpi_scale: f64) -> Option<PlotArea> {
    let backend = NullBackend {
        width: cell.w,
        height: cell.h,
    };
    let area = backend.into_drawing_area();
    let mut plot = None;
    draw_panel(
        &area,
        panel,
        &mut Vec::new(),
        0,
        false,
        true,
        panel.dpi / dpi_scale,
        1.0,
        &mut plot,
    )
    .ok()?;
    plot
}

/// The new axis range after zooming about `fraction` of the visible span.
fn zoom_range(t0: f64, t1: f64, fraction: f64, factor: f64) -> Option<(f64, f64)> {
    let span = t1 - t0;
    if !span.is_finite() || span <= 0.0 {
        return None;
    }
    let anchor = t0 + fraction * span;
    let inside = anchor - t0;
    let outside = t1 - anchor;
    if !inside.is_finite() || !outside.is_finite() {
        return None;
    }
    let new0 = anchor - inside / factor;
    let new1 = anchor + outside / factor;
    let min_span = 1e-9 * span.max(1.0);
    if !new0.is_finite() || !new1.is_finite() || new1 - new0 < min_span {
        return None;
    }
    Some((new0, new1))
}

/// Data value to the coordinate the renderer lays the axis out in.
fn to_axis(spec: &AxisSpec, value: f64, base: f64) -> f64 {
    if spec.log {
        value.max(f64::MIN_POSITIVE).log(base)
    } else if spec.symlog {
        symlog(value, spec.symlog_linthresh, 10.0, 1.0)
    } else if spec.logit {
        logit(value)
    } else if spec.asinh {
        asinh_scale(value, spec.asinh_linear_width)
    } else {
        value
    }
}

/// Inverse of [`to_axis`].
fn from_axis(spec: &AxisSpec, value: f64, base: f64) -> f64 {
    if spec.log {
        base.powf(value)
    } else if spec.symlog {
        symlog_inverse(value, spec.symlog_linthresh, 10.0, 1.0)
    } else if spec.logit {
        logit_inverse(value)
    } else if spec.asinh {
        asinh_inverse(value, spec.asinh_linear_width)
    } else {
        value
    }
}

/// A drawing backend that keeps only the layout, so measuring a panel costs no
/// rasterisation or encoding.
struct NullBackend {
    width: u32,
    height: u32,
}

impl DrawingBackend for NullBackend {
    type ErrorType = Infallible;

    fn get_size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn ensure_prepared(&mut self) -> Result<(), DrawingErrorKind<Self::ErrorType>> {
        Ok(())
    }

    fn present(&mut self) -> Result<(), DrawingErrorKind<Self::ErrorType>> {
        Ok(())
    }

    fn draw_pixel(
        &mut self,
        _point: BackendCoord,
        _color: BackendColor,
    ) -> Result<(), DrawingErrorKind<Self::ErrorType>> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::zoom_range;

    #[test]
    fn zoom_keeps_the_anchor_fixed() {
        let (t0, t1) = (0.0, 100.0);
        let (n0, n1) = zoom_range(t0, t1, 0.25, 2.0).unwrap();
        // The anchor sits at 25, so the new span is 12.5..62.5.
        assert!((n0 - 12.5).abs() < 1e-9, "{n0}");
        assert!((n1 - 62.5).abs() < 1e-9, "{n1}");
    }

    #[test]
    fn zoom_rejects_degenerate_ranges() {
        assert!(zoom_range(0.0, 0.0, 0.5, 2.0).is_none());
        assert!(zoom_range(5.0, 1.0, 0.5, 2.0).is_none());
    }
}
