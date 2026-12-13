//! Interactive view session: the panels a window re-renders when the view moves.
//!
//! A session keeps the figure's panels and its last layout, so a window can
//! change the axis limits and ask for a new frame without rebuilding the figure
//! in Python or in the builder. Only the limits change; ticks, labels and
//! layout are recomputed by the renderer on every frame.

use std::convert::Infallible;
use std::sync::Arc;

use plotters::backend::DrawingBackend;
use plotters::prelude::IntoDrawingArea;
use plotters_backend::{BackendColor, BackendCoord, DrawingErrorKind};

use crate::decimate::DecimationCache;
use crate::draw::measure_axes;
use crate::layout::{axis_bounds, panel_ranges_for_frame};
use crate::model::{AxisSpec, Panel, PlotArea, RenderOptions};
use crate::raster::{direct_eligible, panel_rect, PanelRect};
use crate::render::{render_figure, render_rgba_cached, Detail, RenderError};
use crate::scale::{asinh_inverse, asinh_scale, logit, logit_inverse, symlog, symlog_inverse};

/// Which axes a gesture moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axes {
    Both,
    X,
    Y,
}

/// The frame a window wants and the one job that draws it.
///
/// A drag asks for a frame on every pointer move, so a request often arrives
/// while a job draws. The window keeps only the newest request: the frame the
/// pointer has outrun is replaced, never queued, so a drag leaves one frame of
/// work behind it and never a backlog.
#[derive(Default)]
pub struct Frames {
    /// The frame the window wants, until a job starts drawing it.
    wanted: Option<Detail>,
    /// The frame a job draws now. One job runs at a time, so its frames reach
    /// the window in the order they were asked for.
    drawing: Option<Detail>,
}

impl Frames {
    /// Ask for a frame at `detail`, replacing the frame that waits.
    pub fn ask(&mut self, detail: Detail) {
        self.wanted = Some(detail);
    }

    /// The frame to start drawing now, or `None` while a job draws or when the
    /// window wants nothing new.
    pub fn start(&mut self) -> Option<Detail> {
        if self.drawing.is_some() {
            return None;
        }
        self.drawing = self.wanted.take();
        self.drawing
    }

    /// A job has finished its frame.
    pub fn done(&mut self) {
        self.drawing = None;
    }

    /// The frame that waits, for the window's own tests.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> Option<Detail> {
        self.wanted
    }

    /// The frame a job draws now, for the window's own tests.
    #[cfg(all(test, feature = "iced"))]
    pub(crate) fn drawing(&self) -> Option<Detail> {
        self.drawing
    }
}

/// A copy of the view, ready to draw in a background task.
///
/// The window changes its limits on the UI thread, so a frame takes its own
/// copy. The panels share their series data, so the copy costs a few strings
/// and small vectors, not one pass over the points, and the drawing no longer
/// blocks the pointer.
pub struct FrameJob {
    size: (u32, u32),
    grid: (usize, usize),
    panels: Vec<Panel>,
    options: RenderOptions,
    detail: Detail,
    /// The summary of every dense series, shared with the frames around it, so
    /// a gesture does not read the points again on every frame.
    cache: Arc<DecimationCache>,
}

impl FrameJob {
    /// Draw the frame. The job borrows nothing from the session, so the window
    /// can draw it while the session keeps moving.
    pub fn render(self) -> Result<(u32, u32, Vec<u8>), RenderError> {
        render_rgba_cached(
            self.size,
            self.grid,
            &self.panels,
            &self.options,
            self.detail,
            Some(&self.cache),
        )
    }
}

/// One figure kept open: panels, options and the layout a pointer maps through.
pub struct Session {
    size: (u32, u32),
    /// The figure's own size, kept when the window resizes, so a save writes
    /// the whole figure instead of the window's crop of it.
    figure_size: (u32, u32),
    grid: (usize, usize),
    panels: Vec<Panel>,
    options: RenderOptions,
    /// The summary of every dense series, kept across frames.
    cache: Arc<DecimationCache>,
    cells: Vec<Option<PanelRect>>,
    /// Axes boxes, measured when a gesture needs them. A gesture that changes
    /// the limits drops them, because wider tick labels can move the box and
    /// the next gesture must measure the frame that is on screen.
    areas: Option<Vec<Option<PlotArea>>>,
}

impl Session {
    /// Keep `panels` for interactive rendering. The axes boxes are measured on
    /// demand, because a change to the limits can change the width of a tick
    /// label and move the box.
    pub fn new(
        size: (u32, u32),
        grid: (usize, usize),
        mut panels: Vec<Panel>,
        options: RenderOptions,
    ) -> Self {
        // The Python layer stamps a cache key that describes one save. The
        // window renders the same panel again at new limits, so a cached SVG
        // fragment would ignore the zoom; drop the key to keep every frame
        // fresh.
        for panel in &mut panels {
            panel.cache_key.clear();
        }
        let cells: Vec<Option<PanelRect>> = panels
            .iter()
            .map(|panel| panel_rect(size, grid, panel))
            .collect();
        Self {
            size,
            figure_size: size,
            grid,
            panels,
            options,
            cache: Arc::new(DecimationCache::new()),
            cells,
            areas: None,
        }
    }

    /// Measure the axes boxes when no measurement matches the limits on screen.
    fn ensure_areas(&mut self) {
        if self.areas.is_none() {
            let areas = self.measure_areas();
            self.areas = Some(areas);
        }
    }

    /// Drop the measured axes boxes after the limits move.
    ///
    /// A deeper zoom can widen the tick labels, which narrows the axes box. The
    /// old box then points at the wrong data, so the next gesture measures the
    /// frame it is pointing at.
    fn forget_areas(&mut self) {
        self.areas = None;
    }

    /// One layout pass per panel, with the dpi the renderer will use.
    fn measure_areas(&self) -> Vec<Option<PlotArea>> {
        // Plotters resolves fonts for its caption band even when only the
        // layout is measured, so the embedded faces must be registered.
        crate::fonts::register_plotters_fonts();
        // The direct bitmap path sizes its text through the same 1.24 divisor
        // the SVG backend applies internally.
        let dpi_scale = if direct_eligible(&self.panels) {
            1.24
        } else {
            1.0
        };
        self.panels
            .iter()
            .zip(&self.cells)
            .map(|(panel, cell)| measure(panel, (*cell)?, dpi_scale))
            .collect()
    }

    /// The figure's pixel size.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Follow the window's own size: later frames draw at `width` × `height`.
    ///
    /// The panel cells depend on the size and the axes boxes were measured for
    /// the old one, so the boxes are measured again on the next gesture.
    /// Returns false when the size did not change. A zero size is clamped to one
    /// pixel, because a window reports it while it is minimised.
    pub fn resize(&mut self, width: u32, height: u32) -> bool {
        let size = (width.max(1), height.max(1));
        if size == self.size {
            return false;
        }
        self.size = size;
        self.cells = self
            .panels
            .iter()
            .map(|panel| panel_rect(size, self.grid, panel))
            .collect();
        self.forget_areas();
        true
    }

    /// Render the figure at its current limits.
    pub fn frame(&self) -> Result<Vec<u8>, RenderError> {
        render_figure(self.size, self.grid, &self.panels, self.options.clone())
    }

    /// Render the figure as raw RGBA pixels, for a window that draws them
    /// itself instead of decoding a PNG.
    pub fn frame_rgba(&self, detail: Detail) -> Result<(u32, u32, Vec<u8>), RenderError> {
        render_rgba_cached(
            self.size,
            self.grid,
            &self.panels,
            &self.options,
            detail,
            Some(&self.cache),
        )
    }

    /// Take a copy of the view, so a background task can draw it while the
    /// window keeps following the pointer.
    ///
    /// A preview is drawn at half the window's size and stretched by the
    /// window, so every render path costs a quarter of the pixels while a
    /// gesture moves; the full frame follows at the window's own size.
    pub fn job(&self, detail: Detail) -> FrameJob {
        FrameJob {
            size: match detail {
                Detail::Full => self.size,
                Detail::Preview => half_size(self.size),
            },
            grid: self.grid,
            panels: self.panels.clone(),
            options: self.options.clone(),
            detail,
            cache: self.cache.clone(),
        }
    }

    /// Render the frame a save writes: the figure's own size, not the window's,
    /// at the limits the window shows now.
    ///
    /// The window follows its size, so a small window would save a small crop
    /// of a zoomed detail. The figure keeps its detail and the save still shows
    /// the limits the user chose.
    pub fn saved_frame(&self) -> Result<Vec<u8>, RenderError> {
        self.saved_frame_as(&self.options.format)
    }

    /// Render the save frame in `format`: `png`, `svg`, `pdf`, `webp` or
    /// `eps`. The window asks for the format with the name it is given, so a
    /// save can write a vector file instead of a PNG.
    pub fn saved_frame_as(&self, format: &str) -> Result<Vec<u8>, RenderError> {
        let mut options = self.options.clone();
        options.format = format.to_string();
        render_figure(self.figure_size, self.grid, &self.panels, options)
    }

    /// Zoom the panel under the figure pixel `(x, y)`.
    ///
    /// `factor` above 1 zooms in. The data point under the pointer stays under
    /// the pointer. Returns false when no panel sits there or nothing changed.
    pub fn zoom(&mut self, x: f64, y: f64, factor: f64) -> bool {
        self.zoom_axes(x, y, factor, Axes::Both)
    }

    /// Zoom only the axes the gesture asks for, so Shift or Ctrl can lock one.
    pub fn zoom_axes(&mut self, x: f64, y: f64, factor: f64, axes: Axes) -> bool {
        if !factor.is_finite() || factor <= 0.0 {
            return false;
        }
        let Some(index) = self.panel_at(x, y) else {
            return false;
        };
        self.ensure_areas();
        let Some((fx, fy)) = self.plot_fraction(index, x, y) else {
            return false;
        };
        let panel = &mut self.panels[index];
        let base = log_base(panel);
        let ((tx0, tx1), (ty0, ty1)) = axis_limits(panel);
        let want_x = matches!(axes, Axes::Both | Axes::X);
        let want_y = matches!(axes, Axes::Both | Axes::Y);
        // Work out both ranges before touching the panel, so a gesture that
        // cannot move one axis leaves the other axis alone too.
        let zoomed_x = if want_x {
            zoom_range(tx0, tx1, fx, factor)
        } else {
            None
        };
        let zoomed_y = if want_y {
            zoom_range(ty0, ty1, fy, factor)
        } else {
            None
        };
        if (want_x && zoomed_x.is_none()) || (want_y && zoomed_y.is_none()) {
            return false;
        }
        if let Some((nx0, nx1)) = zoomed_x {
            panel.x.lim = Some((
                from_axis(&panel.x, nx0, base),
                from_axis(&panel.x, nx1, base),
            ));
        }
        if let Some((ny0, ny1)) = zoomed_y {
            panel.y.lim = Some((
                from_axis(&panel.y, ny0, base),
                from_axis(&panel.y, ny1, base),
            ));
        }
        self.forget_areas();
        true
    }

    /// Move the panel under the pointer by a drag of `(dx, dy)` figure pixels.
    ///
    /// The content follows the pointer: dragging right lowers the x limits by
    /// the same fraction of the visible span.
    pub fn pan(&mut self, x: f64, y: f64, dx: f64, dy: f64) -> bool {
        if !dx.is_finite() || !dy.is_finite() || (dx == 0.0 && dy == 0.0) {
            return false;
        }
        let Some(index) = self.panel_at(x, y) else {
            return false;
        };
        self.ensure_areas();
        let Some((cell, plot)) = self.plot_area(index) else {
            return false;
        };
        let fx = dx / (cell.w as f64 * plot.w);
        let fy = dy / (cell.h as f64 * plot.h);
        let panel = &mut self.panels[index];
        let base = log_base(panel);
        let ((tx0, tx1), (ty0, ty1)) = axis_limits(panel);
        let (sx, sy) = ((tx1 - tx0) * fx, (ty1 - ty0) * fy);
        if !sx.is_finite() || !sy.is_finite() {
            return false;
        }
        // The content follows the pointer: a drag to the right shows the data
        // to the left, and y counts upward while the drag counts down.
        panel.x.lim = Some((
            from_axis(&panel.x, tx0 - sx, base),
            from_axis(&panel.x, tx1 - sx, base),
        ));
        panel.y.lim = Some((
            from_axis(&panel.y, ty0 + sy, base),
            from_axis(&panel.y, ty1 + sy, base),
        ));
        self.forget_areas();
        true
    }

    /// Return every panel to autoscale.
    pub fn reset(&mut self) -> bool {
        let mut changed = false;
        for panel in &mut self.panels {
            changed |= panel.x.lim.is_some() || panel.y.lim.is_some();
            panel.x.lim = None;
            panel.y.lim = None;
        }
        if changed {
            self.forget_areas();
        }
        changed
    }

    /// The panel's cell and axes box, once the layout has been measured.
    fn plot_area(&self, index: usize) -> Option<(PanelRect, PlotArea)> {
        Some((self.cells[index]?, self.areas.as_ref()?[index]?))
    }

    /// Where a figure pixel falls inside a panel's axes box, as 0..1 on each
    /// axis, both measured from the box's bottom-left corner.
    ///
    /// The renderer draws larger y values higher up, so the fraction counts up
    /// from the foot of the box and a zoom keeps the data under the pointer.
    fn plot_fraction(&self, index: usize, x: f64, y: f64) -> Option<(f64, f64)> {
        let (cell, plot) = self.plot_area(index)?;
        let fx = ((x - cell.x as f64) / cell.w as f64 - plot.x) / plot.w;
        let fy = ((y - cell.y as f64) / cell.h as f64 - plot.y) / plot.h;
        Some((fx.clamp(0.0, 1.0), (1.0 - fy).clamp(0.0, 1.0)))
    }

    /// The data values under the figure pixel `(x, y)`, for the hover readout.
    ///
    /// The axes boxes are measured on demand, so the values match the frame on
    /// screen. Returns `None` on a panel's margin, in a gap between panels or
    /// outside the figure, because no data sits under the pointer there.
    pub fn data_at(&mut self, x: f64, y: f64) -> Option<(f64, f64)> {
        let index = self.panel_at(x, y)?;
        self.ensure_areas();
        let (cell, plot) = self.plot_area(index)?;
        let fx = ((x - cell.x as f64) / cell.w as f64 - plot.x) / plot.w;
        let fy = ((y - cell.y as f64) / cell.h as f64 - plot.y) / plot.h;
        if !(0.0..=1.0).contains(&fx) || !(0.0..=1.0).contains(&fy) {
            return None;
        }
        let panel = &self.panels[index];
        let base = log_base(panel);
        let ((tx0, tx1), (ty0, ty1)) = axis_limits(panel);
        Some((
            from_axis(&panel.x, tx0 + fx * (tx1 - tx0), base),
            from_axis(&panel.y, ty0 + (1.0 - fy) * (ty1 - ty0), base),
        ))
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

/// Half of `size` on each axis, never smaller than one pixel.
fn half_size((width, height): (u32, u32)) -> (u32, u32) {
    ((width / 2).max(1), (height / 2).max(1))
}

/// Measure one panel's plotting area without drawing pixels.
fn measure(panel: &Panel, cell: PanelRect, dpi_scale: f64) -> Option<PlotArea> {
    let backend = NullBackend {
        width: cell.w,
        height: cell.h,
    };
    let area = backend.into_drawing_area();
    measure_axes(&area, panel, dpi_scale)
}

/// Log base used by the panel's ticks and by the zoom math.
fn log_base(panel: &Panel) -> f64 {
    if panel.log_base > 1.0 {
        panel.log_base
    } else {
        10.0
    }
}

/// The visible ranges in the space the renderer lays the axes out in.
fn axis_limits(panel: &Panel) -> ((f64, f64), (f64, f64)) {
    let base = log_base(panel);
    // A gesture sets the limits it moves, so a step reads no data range.
    let (x0, x1, y0, y1) = panel_ranges_for_frame(panel);
    let x = axis_bounds(
        (to_axis(&panel.x, x0, base), to_axis(&panel.x, x1, base)),
        panel
            .x
            .lim
            .map(|(lo, hi)| (to_axis(&panel.x, lo, base), to_axis(&panel.x, hi, base))),
    );
    let y = axis_bounds(
        (to_axis(&panel.y, y0, base), to_axis(&panel.y, y1, base)),
        panel
            .y
            .lim
            .map(|(lo, hi)| (to_axis(&panel.y, lo, base), to_axis(&panel.y, hi, base))),
    );
    (x, y)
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
    use super::{measure, zoom_range, Axes, Frames, NullBackend, Session};
    use crate::draw::draw_panel;
    use crate::fonts::SANS_FAMILY;
    use crate::model::{AxisSpec, Panel, PlotArea, RenderOptions, Series};
    use crate::raster::PanelRect;
    use crate::render::Detail;
    use plotters::prelude::IntoDrawingArea;

    /// A 640x480 session with one panel whose axes box covers 10%..90%.
    fn session() -> Session {
        let panel = Panel {
            dpi: 100.0,
            // An empty family fails the layout pass, and then no box is kept.
            font_family: SANS_FAMILY.to_string(),
            x: AxisSpec {
                lim: Some((0.0, 100.0)),
                ..Default::default()
            },
            y: AxisSpec {
                lim: Some((0.0, 200.0)),
                ..Default::default()
            },
            // A real layout pass needs something to draw, so measuring the
            // axes box gives a box instead of nothing.
            series: vec![Series {
                x: vec![0.0, 1.0, 2.0].into(),
                y: vec![0.0, 1.0, 0.0].into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        Session {
            size: (640, 480),
            figure_size: (640, 480),
            grid: (1, 1),
            panels: vec![panel],
            options: RenderOptions::default(),
            cache: std::sync::Arc::new(crate::decimate::DecimationCache::new()),
            cells: vec![Some(PanelRect {
                x: 0,
                y: 0,
                w: 640,
                h: 480,
            })],
            areas: Some(vec![Some(PlotArea {
                x: 0.1,
                y: 0.1,
                w: 0.8,
                h: 0.8,
            })]),
        }
    }

    #[test]
    fn pan_shifts_limits_with_the_drag() {
        let mut session = session();
        // The axes box is 512 px wide, so 51.2 px is a tenth of the span.
        assert!(session.pan(320.0, 240.0, 51.2, 0.0));
        let panel = &session.panels[0];
        let (x0, x1) = panel.x.lim.unwrap();
        assert!((x0 + 10.0).abs() < 1e-9, "{x0}");
        assert!((x1 - 90.0).abs() < 1e-9, "{x1}");
        assert_eq!(panel.y.lim, Some((0.0, 200.0)));
    }

    #[test]
    fn a_single_axis_zoom_leaves_the_other_axis_alone() {
        let mut session = session();
        assert!(session.zoom_axes(320.0, 240.0, 2.0, Axes::X));
        let panel = &session.panels[0];
        let (x0, x1) = panel.x.lim.unwrap();
        assert!((x0 - 25.0).abs() < 1e-9, "{x0}");
        assert!((x1 - 75.0).abs() < 1e-9, "{x1}");
        assert_eq!(panel.y.lim, Some((0.0, 200.0)));
    }

    #[test]
    fn a_two_axis_zoom_changes_both_axes_or_neither() {
        // A degenerate y range cannot zoom, so the x axis must stay as it was.
        let mut first = session();
        first.panels[0].y.lim = Some((5.0, 5.0));
        assert!(!first.zoom_axes(320.0, 240.0, 2.0, Axes::Both));
        assert_eq!(first.panels[0].x.lim, Some((0.0, 100.0)));
        assert_eq!(first.panels[0].y.lim, Some((5.0, 5.0)));

        // The same holds when x is the degenerate axis.
        let mut other = session();
        other.panels[0].x.lim = Some((5.0, 5.0));
        assert!(!other.zoom_axes(320.0, 240.0, 2.0, Axes::Both));
        assert_eq!(other.panels[0].x.lim, Some((5.0, 5.0)));
        assert_eq!(other.panels[0].y.lim, Some((0.0, 200.0)));
    }

    #[test]
    fn a_zero_length_pan_changes_nothing() {
        let mut session = session();
        assert!(!session.pan(320.0, 240.0, 0.0, 0.0));
        assert_eq!(session.panels[0].x.lim, Some((0.0, 100.0)));
        assert_eq!(session.panels[0].y.lim, Some((0.0, 200.0)));
    }

    #[test]
    fn a_limit_change_measures_the_axes_boxes_again() {
        let mut session = session();
        assert!(session.zoom(320.0, 240.0, 2.0));
        // Wider tick labels can move the axes box, so the old box is dropped.
        assert!(session.areas.is_none());
        session.ensure_areas();
        assert!(session.pan(320.0, 240.0, 10.0, 0.0));
        assert!(session.areas.is_none());
        session.ensure_areas();
        assert!(session.reset());
        assert!(session.areas.is_none());
        session.ensure_areas();
        // Nothing moved, so the measurement still matches the frame.
        assert!(!session.reset());
        assert!(session.areas.is_some());
        // A pointer outside every panel changes nothing and keeps the boxes.
        assert!(!session.zoom(-1.0, -1.0, 2.0));
        assert!(!session.pan(-1.0, -1.0, 10.0, 0.0));
        assert!(session.areas.is_some());
    }

    #[test]
    fn long_tick_labels_narrow_the_axes_box() {
        let mut session = session();
        session.forget_areas();
        session.ensure_areas();
        let short_labels = session.areas.as_ref().unwrap()[0].unwrap().w;
        session.panels[0].x.lim = Some((12_345.0, 12_346.0));
        session.panels[0].y.lim = Some((12_345.0, 12_346.0));
        session.forget_areas();
        session.ensure_areas();
        let long_labels = session.areas.as_ref().unwrap()[0].unwrap().w;
        assert!(long_labels < short_labels, "{long_labels} < {short_labels}");
    }

    #[test]
    fn a_save_writes_the_full_frame() {
        let mut session = session();
        session.options.format = "png".to_string();
        session.options.dpi = 100.0;
        // A gesture makes the window draw previews, but a save never does: it
        // writes the bytes the session draws at full quality.
        let saved = session.saved_frame_as("png").expect("a saved figure");
        assert_eq!(saved, session.frame().expect("a frame"));
    }

    #[test]
    fn a_job_draws_the_same_frame_without_the_session() {
        let mut session = session();
        session.options.format = "png".to_string();
        session.options.dpi = 100.0;
        let job = session.job(Detail::Full);
        let direct = session.frame_rgba(Detail::Full).expect("a frame");
        assert_eq!(job.render().expect("a job frame"), direct);
    }

    #[test]
    fn a_summarised_frame_draws_the_same_pixels_as_the_plain_pass() {
        // A dense line, drawn with the session's summary and without one.
        let n = 5000;
        let x: Vec<f64> = (0..n).map(|i| i as f64 / n as f64).collect();
        let y: Vec<f64> = (0..n)
            .map(|i| (x[i] * 40.0).sin() * 0.4 + (i % 97) as f64 * 0.001)
            .collect();
        let panel = Panel {
            series: vec![Series {
                x: x.into(),
                y: y.into(),
                ..Default::default()
            }],
            dpi: 100.0,
            font_family: crate::fonts::SANS_FAMILY.to_string(),
            ..Default::default()
        };
        let session = Session::new(
            (640, 480),
            (1, 1),
            vec![panel],
            RenderOptions {
                format: "png".to_string(),
                dpi: 100.0,
                ..Default::default()
            },
        );
        crate::fonts::register_plotters_fonts();
        let cached = session.frame_rgba(Detail::Full).expect("a frame");
        let plain = crate::render::render_rgba(
            session.size,
            session.grid,
            &session.panels,
            &session.options,
            Detail::Full,
        )
        .expect("a frame");
        assert_eq!(cached.2, plain.2, "the summary draws the same pixels");
        // The second frame reads the summary, not the points, and matches.
        let again = session.frame_rgba(Detail::Full).expect("a frame");
        assert_eq!(cached.2, again.2);
    }

    #[test]
    fn a_preview_frame_is_drawn_at_half_the_window_size() {
        let mut figure = session();
        figure.options.dpi = 100.0;
        let preview = figure.job(Detail::Preview).render().expect("a preview");
        // The window stretches it, so a gesture costs a quarter of the pixels.
        assert_eq!((preview.0, preview.1), (320, 240));
        let full = figure.job(Detail::Full).render().expect("a full frame");
        assert_eq!((full.0, full.1), (640, 480));
        // A tiny window still draws a frame.
        let mut tiny = session();
        tiny.options.dpi = 100.0;
        assert!(tiny.resize(1, 1));
        let frame = tiny.job(Detail::Preview).render().expect("a tiny preview");
        assert_eq!((frame.0, frame.1), (1, 1));
    }

    #[test]
    fn a_frame_job_shares_the_panel_data() {
        let session = session();
        let job = session.job(Detail::Preview);
        // The job copies the view, not the data: both hold one series buffer.
        let data = session.panels[0].series[0].x.as_ptr();
        assert!(!data.is_null());
        assert_eq!(
            job.panels[0].series[0].x.as_ptr(),
            data,
            "the series data is shared, not copied"
        );
    }

    #[test]
    fn only_the_newest_frame_starts() {
        let mut frames = Frames::default();
        frames.ask(Detail::Preview);
        assert_eq!(frames.start(), Some(Detail::Preview));
        // One job at a time: a newer request waits behind it, and replaces the
        // one it found.
        frames.ask(Detail::Preview);
        frames.ask(Detail::Full);
        assert_eq!(frames.start(), None, "a job draws, so nothing starts");
        assert_eq!(frames.waiting(), Some(Detail::Full));
        frames.done();
        // The newest request starts at once, and a frame is never drawn twice.
        assert_eq!(frames.start(), Some(Detail::Full));
        frames.done();
        assert_eq!(frames.start(), None);
    }

    #[test]
    fn resize_follows_the_window_size() {
        let mut session = session();
        assert!(session.resize(800, 600));
        assert_eq!(session.size(), (800, 600));
        let cell = session.cells[0].expect("one cell");
        assert_eq!((cell.x, cell.y, cell.w, cell.h), (0, 0, 800, 600));
        // The axes box was measured for the old size, so it is measured again.
        assert!(session.areas.is_none());
        session.ensure_areas();
        assert!(session.areas.is_some());
        assert!(!session.resize(800, 600));
        // A minimised window reports zero; the session keeps a drawable size.
        assert!(session.resize(0, 0));
        assert_eq!(session.size(), (1, 1));
    }

    #[test]
    fn a_save_keeps_the_figure_size_and_the_current_limits() {
        let mut session = session();
        session.options.format = "png".to_string();
        session.options.dpi = 100.0;
        assert!(session.resize(320, 240));
        assert!(session.zoom(160.0, 120.0, 2.0));
        let png = session.saved_frame().expect("render the figure");
        let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(png[20..24].try_into().unwrap());
        // The window is 320x240, but the save writes the whole figure.
        assert_eq!((width, height), (640, 480));
        // The panel keeps the limits the gesture set, not the autoscaled ones.
        let (x0, x1) = session.panels[0].x.lim.expect("zoomed x limits");
        assert!(x0 > 0.0 && x1 < 100.0, "{x0}..{x1}");
    }

    #[test]
    fn a_save_writes_the_format_it_is_asked_for() {
        let mut session = session();
        // The fixture keeps default options, and a render needs a dpi.
        session.options.dpi = 100.0;
        let png = session.saved_frame_as("png").expect("render a PNG");
        assert!(png.starts_with(b"\x89PNG"), "a PNG header");
        let svg = session.saved_frame_as("svg").expect("render an SVG");
        assert!(svg.starts_with(b"<svg"), "an SVG header");
        let pdf = session.saved_frame_as("pdf").expect("render a PDF");
        assert!(pdf.starts_with(b"%PDF"), "a PDF header");
    }

    /// A 320x300 session with two autoscaled panels side by side.
    fn two_panels() -> Session {
        let panel = |pos: usize| Panel {
            pos,
            dpi: 100.0,
            font_family: SANS_FAMILY.to_string(),
            series: vec![Series {
                x: vec![0.0, 1.0, 2.0].into(),
                y: vec![0.0, 1.0, 0.0].into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        Session {
            size: (320, 300),
            figure_size: (320, 300),
            grid: (1, 2),
            panels: vec![panel(0), panel(1)],
            options: RenderOptions {
                format: "png".to_string(),
                dpi: 100.0,
                ..Default::default()
            },
            cache: std::sync::Arc::new(crate::decimate::DecimationCache::new()),
            // Both panels are 160 px wide. The boxes are measured on the first
            // gesture, as a window does.
            cells: vec![
                Some(PanelRect {
                    x: 0,
                    y: 0,
                    w: 160,
                    h: 300,
                }),
                Some(PanelRect {
                    x: 160,
                    y: 0,
                    w: 160,
                    h: 300,
                }),
            ],
            areas: None,
        }
    }

    #[test]
    fn reset_restores_a_two_panel_frame_after_a_zoom_and_a_pan() {
        let mut session = two_panels();
        let autoscaled = session.frame().expect("draw the autoscaled frame");
        // The wheel zooms the left panel and the drag pans the right one, so
        // every panel has moved before the reset.
        assert!(session.zoom(80.0, 150.0, 1.2));
        assert!(session.pan(240.0, 150.0, 40.0, 0.0));
        assert_ne!(
            session.frame().expect("draw the moved frame"),
            autoscaled,
            "the two gestures must change both panels"
        );
        // This is what Home does in the window: every panel goes back to
        // autoscale, so the bytes match the first frame exactly.
        assert!(session.reset());
        assert_eq!(
            session.frame().expect("draw the reset frame"),
            autoscaled,
            "reset must restore every panel, not just the one under the pointer"
        );
    }

    #[test]
    fn reset_returns_to_autoscale() {
        let mut session = session();
        assert!(session.zoom(320.0, 240.0, 2.0));
        assert!(session.reset());
        assert_eq!(session.panels[0].x.lim, None);
        assert_eq!(session.panels[0].y.lim, None);
        assert!(!session.reset());
    }

    #[test]
    fn zoom_keeps_the_anchor_fixed() {
        let (t0, t1) = (0.0, 100.0);
        let (n0, n1) = zoom_range(t0, t1, 0.25, 2.0).unwrap();
        // The anchor sits at 25, so the new span is 12.5..62.5.
        assert!((n0 - 12.5).abs() < 1e-9, "{n0}");
        assert!((n1 - 62.5).abs() < 1e-9, "{n1}");
    }

    #[test]
    fn data_at_maps_the_axes_box_to_the_limits() {
        let mut session = session();
        // The box covers 10%..90% of the 640x480 cell, x is 0..100 and y 0..200.
        let centre = session
            .data_at(320.0, 240.0)
            .expect("a value at the centre");
        assert!((centre.0 - 50.0).abs() < 1e-9, "{}", centre.0);
        assert!((centre.1 - 100.0).abs() < 1e-9, "{}", centre.1);
        // The renderer draws larger y values higher up.
        let top = session.data_at(320.0, 48.0).expect("a value at the top");
        assert!((top.1 - 200.0).abs() < 1e-6, "{}", top.1);
        let bottom = session.data_at(320.0, 432.0).expect("a value at the foot");
        assert!(bottom.1.abs() < 1e-6, "{}", bottom.1);
        // A pointer on the margin or outside the figure has no value.
        assert_eq!(session.data_at(10.0, 240.0), None);
        assert_eq!(session.data_at(-5.0, 240.0), None);
    }

    #[test]
    fn a_downward_drag_moves_the_limits_up() {
        let mut session = session();
        // 48 px is an eighth of the 384 px box, so y moves by 25 of its 200.
        assert!(session.pan(320.0, 240.0, 0.0, 48.0));
        let (y0, y1) = session.panels[0].y.lim.expect("the new y limits");
        // Dragging the content down shows the data above it, not below it.
        assert!((y0 - 25.0).abs() < 1e-6, "{y0}");
        assert!((y1 - 225.0).abs() < 1e-6, "{y1}");
    }

    #[test]
    fn a_zoom_keeps_the_end_of_the_axis_the_pointer_is_on() {
        // The foot of the box keeps the smaller y value and the top the larger
        // one, so a zoom at either edge holds that edge in place.
        let mut at_foot = session();
        assert!(at_foot.zoom(320.0, 432.0, 2.0));
        let (y0, y1) = at_foot.panels[0].y.lim.expect("the new y limits");
        assert!(y0.abs() < 1e-6, "{y0}");
        assert!((y1 - 100.0).abs() < 1e-6, "{y1}");

        let mut at_top = session();
        assert!(at_top.zoom(320.0, 48.0, 2.0));
        let (y0, y1) = at_top.panels[0].y.lim.expect("the new y limits");
        assert!((y0 - 100.0).abs() < 1e-6, "{y0}");
        assert!((y1 - 200.0).abs() < 1e-6, "{y1}");
    }

    #[test]
    fn zoom_rejects_degenerate_ranges() {
        assert!(zoom_range(0.0, 0.0, 0.5, 2.0).is_none());
        assert!(zoom_range(5.0, 1.0, 0.5, 2.0).is_none());
    }

    #[test]
    fn a_layout_pass_finds_the_same_axes_box_as_a_drawn_frame() {
        // The measuring pass skips the data artists, so it must still land on
        // the box the renderer draws: the pointer maps through it.
        crate::fonts::register_plotters_fonts();
        let session = session();
        let panel = &session.panels[0];
        let cell = PanelRect {
            x: 0,
            y: 0,
            w: 640,
            h: 480,
        };
        let measured = measure(panel, cell, 1.24).expect("a measured box");

        let backend = NullBackend {
            width: cell.w,
            height: cell.h,
        };
        let area = backend.into_drawing_area();
        let mut drawn = None;
        // The same panel with its data drawn.
        draw_panel(
            &area,
            panel,
            &mut Vec::new(),
            0,
            false,
            None,
            crate::draw::Content::All,
            panel.dpi / 1.24,
            1.0,
            &mut drawn,
        )
        .expect("a drawn frame");
        let drawn = drawn.expect("a drawn box");
        assert_eq!(
            (measured.x, measured.y, measured.w, measured.h),
            (drawn.x, drawn.y, drawn.w, drawn.h),
            "the layout pass must land on the box the frame draws"
        );
    }
}
