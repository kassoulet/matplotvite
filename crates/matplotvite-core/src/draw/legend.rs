//! Legend obstacle collection and placement.

use super::markers::{draw_marker, marker_shape, MarkerShape};
use super::*;

use crate::model::Legend;

use plotters::element::{Drawable, PointCollection};
use plotters_backend::{BackendCoord, DrawingErrorKind};

/// Candidate axes-fraction placements for `loc="best"`, in matplotlib's
/// preference order (`AnchoredOffsetbox.codes`). Ties keep the earlier entry.
const BEST_LOCS: [&str; 10] = [
    "upper right",
    "upper left",
    "lower left",
    "lower right",
    "right",
    "center left",
    "center right",
    "lower center",
    "upper center",
    "center",
];

/// Per-artist vertex cap for the `"best"` scorer: the score only needs a
/// representative sample, and dense series should not be copied per candidate.
const LEGEND_SCORE_VERTICES: usize = 1024;

/// Pixel-space geometry of the drawn artists, mirroring matplotlib's
/// `Legend._auto_legend_data`: line paths, collection offsets and patch boxes.
#[derive(Default)]
struct LegendObstacles {
    lines: Vec<Vec<(f64, f64)>>,
    offsets: Vec<(f64, f64)>,
    boxes: Vec<(f64, f64, f64, f64)>,
}

impl LegendObstacles {
    fn push_line(&mut self, mut pts: Vec<(f64, f64)>) {
        // Bound the work for artists that emit thousands of small paths.
        if pts.len() < 2 || self.lines.len() >= 4096 {
            return;
        }
        if pts.len() > LEGEND_SCORE_VERTICES {
            let stride = pts.len().div_ceil(LEGEND_SCORE_VERTICES);
            let Some(&last) = pts.last() else {
                return;
            };
            let mut thinned = Vec::with_capacity(LEGEND_SCORE_VERTICES + 1);
            thinned.extend(pts.iter().step_by(stride).copied());
            thinned.push(last);
            pts = thinned;
        }
        self.lines.push(pts);
    }

    fn push_point(&mut self, (x, y): (f64, f64)) {
        if x.is_finite() && y.is_finite() && self.offsets.len() < 8192 {
            self.offsets.push((x, y));
        }
    }

    /// matplotlib's badness: containment counts for line vertices and point
    /// offsets, box overlaps for filled patches, plus one per line that touches
    /// the candidate box.
    fn badness(&self, x: f64, y: f64, w: f64, h: f64) -> usize {
        let (x0, y0, x1, y1) = (x, y, x + w, y + h);
        let inside = |p: (f64, f64)| p.0 >= x0 && p.0 <= x1 && p.1 >= y0 && p.1 <= y1;
        let mut badness = self.offsets.iter().filter(|p| inside(**p)).count();
        for line in &self.lines {
            badness += line.iter().filter(|p| inside(**p)).count();
            if line.iter().any(|p| inside(*p)) || polyline_crosses_box(line, x0, y0, x1, y1) {
                badness += 1;
            }
        }
        badness
            + self
                .boxes
                .iter()
                .filter(|b| box_overlaps(b, x0, y0, x1, y1))
                .count()
    }
}

fn segments_cross(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> bool {
    let cross = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let (d1, d2) = (cross(c, d, a), cross(c, d, b));
    let (d3, d4) = (cross(a, b, c), cross(a, b, d));
    ((d1 > 0.0) != (d2 > 0.0)) && ((d3 > 0.0) != (d4 > 0.0))
}

fn polyline_crosses_box(line: &[(f64, f64)], x0: f64, y0: f64, x1: f64, y1: f64) -> bool {
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    line.windows(2)
        .any(|seg| (0..4).any(|i| segments_cross(seg[0], seg[1], corners[i], corners[(i + 1) % 4])))
}

fn box_overlaps(b: &(f64, f64, f64, f64), x0: f64, y0: f64, x1: f64, y1: f64) -> bool {
    b.0 < x1 && x0 < b.2 && b.1 < y1 && y0 < b.3
}

fn legend_anchor(loc: &str) -> (f64, f64) {
    match loc {
        "upper left" => (0.0, 1.0),
        "lower left" => (0.0, 0.0),
        "lower right" => (1.0, 0.0),
        "center" => (0.5, 0.5),
        "center left" => (0.0, 0.5),
        "center right" | "right" => (1.0, 0.5),
        "upper center" => (0.5, 1.0),
        "lower center" => (0.5, 0.0),
        _ => (1.0, 1.0),
    }
}

fn anchored_legend_pos(
    ax: f64,
    ay: f64,
    loc: &str,
    box_w: f64,
    box_h: f64,
    rect: (i32, i32, i32, i32),
) -> (f64, f64) {
    let (left, top, right, bottom) = rect;
    let px = left as f64 + ax * (right - left) as f64;
    let py = bottom as f64 - ay * (bottom - top) as f64;
    let x = if loc.contains("right") {
        px - box_w
    } else if loc.contains("left") {
        px
    } else {
        px - box_w / 2.0
    };
    let y = if loc.contains("upper") {
        py
    } else if loc.contains("lower") {
        py - box_h
    } else {
        py - box_h / 2.0
    };
    (
        x.clamp(left as f64, (right as f64 - box_w).max(left as f64)),
        y.clamp(top as f64, (bottom as f64 - box_h).max(top as f64)),
    )
}

/// Score every candidate placement and keep the least-overlapping one, stopping
/// at the first zero-badness candidate like matplotlib.
fn best_legend_pos(
    obstacles: &LegendObstacles,
    box_w: f64,
    box_h: f64,
    rect: (i32, i32, i32, i32),
) -> (f64, f64) {
    let mut best = anchored_legend_pos(1.0, 1.0, "upper right", box_w, box_h, rect);
    let mut best_badness = usize::MAX;
    for loc in BEST_LOCS {
        let (ax, ay) = legend_anchor(loc);
        let pos = anchored_legend_pos(ax, ay, loc, box_w, box_h, rect);
        let badness = obstacles.badness(pos.0, pos.1, box_w, box_h);
        if badness < best_badness {
            best_badness = badness;
            best = pos;
        }
        if badness == 0 {
            break;
        }
    }
    best
}

pub(super) fn legend_corner_radius(font_size: f64) -> f64 {
    // Matplotlib's rounded legend box scales with the text, not the canvas.
    (font_size * 0.5).clamp(3.0, 12.0)
}

pub(super) fn draw_rounded_frame<DB: DrawingBackend>(
    area: &DrawingArea<DB, plotters::coord::Shift>,
    rect: (f64, f64, f64, f64),
    fill: RGBAColor,
    border: RGBAColor,
    radius: f64,
) -> Result<(), Box<dyn std::error::Error>>
where
    DB::ErrorType: 'static,
{
    let (x, y, w, h) = rect;
    let r = radius.min(w / 2.0).min(h / 2.0);
    let mut pts = Vec::with_capacity(20);
    let corners = [
        (
            x + r,
            y + r,
            std::f64::consts::PI,
            1.5 * std::f64::consts::PI,
        ),
        (
            x + w - r,
            y + r,
            1.5 * std::f64::consts::PI,
            2.0 * std::f64::consts::PI,
        ),
        (x + w - r, y + h - r, 0.0, 0.5 * std::f64::consts::PI),
        (
            x + r,
            y + h - r,
            0.5 * std::f64::consts::PI,
            std::f64::consts::PI,
        ),
    ];
    for (cx, cy, start, end) in corners {
        for i in 0..=4 {
            let angle = start + (end - start) * i as f64 / 4.0;
            pts.push(((cx + r * angle.cos()) as i32, (cy + r * angle.sin()) as i32));
        }
    }
    area.draw(&Polygon::new(pts.clone(), fill.filled()))?;
    let mut outline = pts;
    if let Some(first) = outline.first().copied() {
        outline.push(first);
    }
    area.draw(&PathElement::new(outline, border.stroke_width(1)))?;
    Ok(())
}

/// Break `label` into lines no wider than `max_w`. Break between words when
/// the text allows it and cut a single word that is too long. Keep at most
/// `max_lines` lines and mark a cut with "..." so lost text stays visible.
fn wrap_label(label: &str, max_w: f64, fs: f64, max_lines: usize) -> (Vec<String>, bool) {
    // Allow a few pixels past the text column: the box keeps 8 px of right
    // padding, so a label that only just overflows stays on one line instead
    // of being cut in the middle of a word.
    const SLACK: f64 = 4.0;
    let fits = |s: &str| max_w > 0.0 && crate::fonts::text_width(s, fs) <= max_w + SLACK;
    if label.is_empty() || max_w <= 0.0 || fits(label) {
        return (vec![label.to_string()], false);
    }
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in label.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{current} {word}")
        };
        if fits(&candidate) {
            current = candidate;
            continue;
        }
        if !current.is_empty() {
            lines.push(std::mem::take(&mut current));
        }
        if fits(word) {
            current = word.to_string();
            continue;
        }
        for ch in word.chars() {
            current.push(ch);
            if !fits(&current) && current.chars().count() > 1 {
                let tail = current.pop().unwrap_or_default();
                lines.push(std::mem::take(&mut current));
                current.push(tail);
            }
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    let limit = max_lines.max(1);
    let mut cut = false;
    if lines.len() > limit {
        cut = true;
        lines.truncate(limit);
        if let Some(last) = lines.last_mut() {
            let mut trimmed = last.clone();
            while !trimmed.is_empty() && !fits(&format!("{trimmed}...")) {
                trimmed.pop();
            }
            if !trimmed.is_empty() {
                *last = format!("{trimmed}...");
            }
        }
    }
    (lines, cut)
}

/// Geometry of the legend box at one font size.
struct LegendBox {
    fs: f64,
    title_fs: f64,
    labels: Vec<Vec<String>>,
    col_w: f64,
    row_h: f64,
    row_heights: Vec<f64>,
    title_lines: Vec<String>,
    title_line_h: f64,
    title_h: f64,
    box_w: f64,
    box_h: f64,
    cut: bool,
}

/// Height of each legend row, wide enough for the tallest label in it.
fn row_heights_for(labels: &[Vec<String>], rows: usize, row_h: f64) -> Vec<f64> {
    let mut heights = vec![row_h; rows.max(1)];
    for (i, lines) in labels.iter().enumerate() {
        let row = i % heights.len();
        heights[row] = heights[row].max(lines.len() as f64 * row_h);
    }
    heights
}

/// Lay the legend out at `fs`, with the box kept inside `rect` (width, height).
/// `row_scale` sets the line spacing as a multiple of the font size.
fn legend_box(
    entries: &[LegendEntry],
    opts: &Legend,
    rect: (f64, f64),
    fs: f64,
    row_scale: f64,
) -> LegendBox {
    let (rect_w, rect_h) = rect;
    let ratio = opts.title_fontsize.max(6.0) / opts.fontsize.max(6.0);
    let title_fs = (fs * ratio).max(6.0);
    let cols = opts.ncol.max(1);
    let rows = entries.len().div_ceil(cols).max(1);
    let row_h = fs * row_scale;
    // Size the box to the widest label, then shrink it to the axes rectangle:
    // a box wider than its panel cannot be placed inside it.
    let label_w = entries
        .iter()
        .map(|e| crate::fonts::text_width(&e.label, fs))
        .fold(0.0, f64::max);
    let box_w = ((label_w + 36.0) * cols as f64 + 8.0).min(rect_w);
    let col_w = ((box_w - 8.0) / cols as f64).max(1.0);
    let text_w = (col_w - 36.0).max(0.0);
    let (title_lines, mut cut) = if opts.title.is_empty() {
        (Vec::new(), false)
    } else {
        wrap_label(&opts.title, (box_w - 8.0).max(0.0), title_fs, 2)
    };
    let title_line_h = title_fs * 1.5;
    let title_h = title_lines.len() as f64 * title_line_h;
    // Wrap each label into the width it has. A label only loses text when the
    // rectangle is too short for the lines it needs at this spacing.
    let wrap = |cap: usize| -> (Vec<Vec<String>>, bool) {
        let mut collected: Vec<Vec<String>> = Vec::with_capacity(entries.len());
        let mut lost = false;
        for entry in entries {
            let (lines, cropped) = wrap_label(&entry.label, text_w, fs, cap);
            lost = lost || cropped;
            collected.push(lines);
        }
        (collected, lost)
    };
    let (first, width_cut) = wrap(usize::MAX);
    cut = cut || width_cut;
    let mut labels = first;
    let mut row_heights = row_heights_for(&labels, rows, row_h);
    let heights = |heights: &[f64]| title_h + heights.iter().sum::<f64>() + 8.0;
    if heights(&row_heights) > rect_h {
        let room = (rect_h - title_h - 8.0).max(row_h);
        let cap = ((room / (rows as f64 * row_h)).floor() as usize).max(1);
        let (tight, lost) = wrap(cap);
        labels = tight;
        cut = cut || lost;
        row_heights = row_heights_for(&labels, rows, row_h);
    }
    let box_h = heights(&row_heights).min(rect_h);
    LegendBox {
        fs,
        title_fs,
        labels,
        col_w,
        row_h,
        row_heights,
        title_lines,
        title_line_h,
        title_h,
        box_w,
        box_h,
        cut,
    }
}

/// A 20px legend line swatch, dashed when the artist keeps a dash pattern.
fn draw_line_swatch<DB: DrawingBackend>(
    area: &DrawingArea<DB, plotters::coord::Shift>,
    x: f64,
    y: f64,
    c: RGBAColor,
    width: u32,
    dash: Option<(f64, f64)>,
) -> Result<(), Box<dyn std::error::Error>>
where
    DB::ErrorType: 'static,
{
    let end = [(x as i32, y as i32), ((x + 20.0) as i32, y as i32)];
    match dash {
        Some((dash, gap)) => super::polyline::draw_dashed(area, &end, c, width, dash, gap),
        None => {
            area.draw(&PathElement::new(end.to_vec(), c.stroke_width(width)))?;
            Ok(())
        }
    }
}

/// Draw the legend myself so placement, columns, title and frame options all
/// work; plotters' built-in legend only supports a single column.
fn draw_legend<DB: DrawingBackend>(
    area: &DrawingArea<DB, plotters::coord::Shift>,
    rect: (i32, i32, i32, i32),
    entries: &[LegendEntry],
    opts: &Legend,
    obstacles: &LegendObstacles,
    text: RGBAColor,
    dpi: f64,
) -> Result<(), Box<dyn std::error::Error>>
where
    DB::ErrorType: 'static,
{
    if entries.is_empty() {
        return Ok(());
    }
    let (rect_w, rect_h) = ((rect.2 - rect.0) as f64, (rect.3 - rect.1) as f64);
    let fs = text_px(opts.fontsize.max(6.0), dpi);
    let mut laid = legend_box(entries, opts, (rect_w, rect_h), fs, 1.6);
    if laid.cut {
        // Tighter line spacing keeps a label whole before it has to be cut.
        laid = legend_box(entries, opts, (rect_w, rect_h), fs, 1.35);
    }
    if laid.cut {
        // Last resort: step the text down a point at a time so the labels fit
        // whole. A smaller legend still reads better than a cut one.
        let max_pt = opts.fontsize.max(6.0).round() as u32;
        for pt in (6..max_pt).rev() {
            let candidate = legend_box(
                entries,
                opts,
                (rect_w, rect_h),
                text_px(pt as f64, dpi),
                1.35,
            );
            let fits = !candidate.cut;
            laid = candidate;
            if fits {
                break;
            }
        }
    }
    let LegendBox {
        fs,
        title_fs,
        labels,
        col_w,
        row_h,
        row_heights,
        title_lines,
        title_line_h,
        title_h,
        box_w,
        box_h,
        ..
    } = laid;
    let rows = row_heights.len().max(1);
    let loc = opts.loc.as_str();
    let (x, y) = if let Some((ax, ay)) = opts.anchor {
        anchored_legend_pos(ax, ay, loc, box_w, box_h, rect)
    } else if loc == "best" {
        best_legend_pos(obstacles, box_w, box_h, rect)
    } else {
        let (ax, ay) = legend_anchor(loc);
        anchored_legend_pos(ax, ay, loc, box_w, box_h, rect)
    };
    if opts.frameon {
        draw_rounded_frame(
            area,
            (x, y, box_w, box_h),
            RGBAColor(255, 255, 255, 0.8),
            RGBAColor(204, 204, 204, 1.0),
            legend_corner_radius(fs),
        )?;
    }
    let title_style = (opts.family.as_str(), title_fs.round() as u32)
        .into_font()
        .color(&text);
    for (i, line) in title_lines.iter().enumerate() {
        area.draw(&Text::new(
            line.clone(),
            (
                (x + box_w / 2.0) as i32,
                (y + title_line_h * (i as f64 + 0.5)) as i32,
            ),
            title_style
                .clone()
                .pos(Pos::new(HPos::Center, VPos::Center)),
        ))?;
    }
    for (i, entry) in entries.iter().enumerate() {
        let col = i / rows;
        let row = i % rows;
        let cx = x + 6.0 + col as f64 * col_w;
        let top = y + title_h + 4.0 + row_heights[..row].iter().sum::<f64>();
        let cy = top + row_h / 2.0;
        match &entry.swatch {
            LegendSwatch::Line(c, w, dash) => draw_line_swatch(area, cx, cy, *c, *w, *dash)?,
            LegendSwatch::LineMarker(c, w, dash, marker) => {
                draw_line_swatch(area, cx, cy, *c, *w, *dash)?;
                draw_marker(
                    area,
                    (0, 0),
                    ((cx + 10.0) as i32, cy as i32),
                    4.0,
                    *c,
                    *c,
                    1,
                    *marker,
                )?;
            }
            LegendSwatch::Marker(c, marker) => draw_marker(
                area,
                (0, 0),
                ((cx + 10.0) as i32, cy as i32),
                4.0,
                *c,
                *c,
                1,
                *marker,
            )?,
            LegendSwatch::Rect(c) | LegendSwatch::Collection(c) => area.draw(&Rectangle::new(
                [
                    ((cx + 2.0) as i32, (cy - 5.0) as i32),
                    ((cx + 22.0) as i32, (cy + 5.0) as i32),
                ],
                c.filled(),
            ))?,
        }
        let style = (opts.family.as_str(), fs.round() as u32)
            .into_font()
            .color(&text);
        for (k, line) in labels[i].iter().enumerate() {
            area.draw(&Text::new(
                line.clone(),
                ((cx + 28.0) as i32, (top + row_h * (k as f64 + 0.5)) as i32),
                style.clone().pos(Pos::new(HPos::Left, VPos::Center)),
            ))?;
        }
    }
    Ok(())
}

/// Length of a swatch line in pixels, matching `draw_line_swatch`.
const SWATCH_LEN: f64 = 20.0;

/// One pixel part of a plotters-managed legend swatch, relative to the left
/// end of the line. The plotters legend hands its draw closure a backend and a
/// pixel, not a drawing area, so that fallback cannot call `draw_line_swatch`
/// or `draw_marker`; it draws these parts instead and keeps the dash pattern
/// and the marker shape the entry carries.
#[derive(Clone)]
enum SwatchPart {
    Line {
        from: (i32, i32),
        to: (i32, i32),
        color: RGBAColor,
        width: u32,
    },
    Polygon {
        points: Vec<(i32, i32)>,
        color: RGBAColor,
    },
    Disc {
        center: (i32, i32),
        radius: u32,
        color: RGBAColor,
    },
}

/// A swatch the plotters legend can draw, translated to the pixel it asks for.
struct SwatchElement {
    parts: Vec<SwatchPart>,
    at: (i32, i32),
}

impl<'a> PointCollection<'a, (i32, i32)> for &'a SwatchElement {
    type Point = &'a (i32, i32);
    type IntoIter = std::iter::Once<&'a (i32, i32)>;
    fn point_iter(self) -> Self::IntoIter {
        std::iter::once(&self.at)
    }
}

impl<DB: DrawingBackend> Drawable<DB> for SwatchElement {
    fn draw<I: Iterator<Item = BackendCoord>>(
        &self,
        mut pos: I,
        backend: &mut DB,
        _parent_dim: (u32, u32),
    ) -> Result<(), DrawingErrorKind<DB::ErrorType>> {
        let (dx, dy) = pos.next().unwrap_or(self.at);
        for part in &self.parts {
            match part {
                SwatchPart::Line {
                    from,
                    to,
                    color,
                    width,
                } => backend.draw_line(
                    (dx + from.0, dy + from.1),
                    (dx + to.0, dy + to.1),
                    &color.stroke_width(*width),
                )?,
                SwatchPart::Polygon { points, color } => backend
                    .draw_path(points.iter().map(|p| (dx + p.0, dy + p.1)), &color.filled())?,
                SwatchPart::Disc {
                    center,
                    radius,
                    color,
                } => backend.draw_circle(
                    (dx + center.0, dy + center.1),
                    *radius,
                    &color.filled(),
                    true,
                )?,
            }
        }
        Ok(())
    }
}

/// The parts of one entry's swatch: the line with its dash pattern, then the
/// marker shape. The marker keeps the 4px drop the fallback always used, so it
/// sits where it did before.
fn swatch_parts(swatch: &LegendSwatch) -> Vec<SwatchPart> {
    let mut parts = Vec::new();
    let (color, width, dash, marker) = match *swatch {
        LegendSwatch::Line(c, w, d) => (c, w, d, None),
        LegendSwatch::LineMarker(c, w, d, m) => (c, w, d, Some(m)),
        LegendSwatch::Marker(c, m) => (c, 0, None, Some(m)),
        LegendSwatch::Rect(_) | LegendSwatch::Collection(_) => return parts,
    };
    if let Some((dash, gap)) = dash {
        let mut start = 0.0;
        while start < SWATCH_LEN {
            let end = (start + dash.max(1.0)).min(SWATCH_LEN);
            parts.push(SwatchPart::Line {
                from: (start.round() as i32, 0),
                to: (end.round() as i32, 0),
                color,
                width,
            });
            start = end + gap.max(0.0);
        }
    } else if width > 0 {
        parts.push(SwatchPart::Line {
            from: (0, 0),
            to: (SWATCH_LEN as i32, 0),
            color,
            width,
        });
    }
    if let Some(marker) = marker {
        let center = (10, 4);
        let span = 8.0;
        let map = |(vx, vy): (f64, f64)| {
            (
                (center.0 as f64 + vx * span).round() as i32,
                (center.1 as f64 - vy * span).round() as i32,
            )
        };
        match marker_shape(marker) {
            MarkerShape::Polygon(verts) => parts.push(SwatchPart::Polygon {
                points: verts.iter().map(|v| map(*v)).collect(),
                color,
            }),
            MarkerShape::Strokes(segs) => {
                for (a, b) in segs {
                    parts.push(SwatchPart::Line {
                        from: map(a),
                        to: map(b),
                        color,
                        width: 1,
                    });
                }
            }
            MarkerShape::Circle(frac) => parts.push(SwatchPart::Disc {
                center,
                radius: (4.0 * frac + 0.5).round().max(1.0) as u32,
                color,
            }),
        }
    }
    parts
}

/// Keep the rows a legend asks for, in the order it asks for them.
///
/// `legend(handles=...)` lists exactly the rows it was given, in its own order.
/// A row names its artist by creation stamp, so the same handle twice fills two
/// rows; a stamp the model does not carry falls back to the first free entry
/// that has the row's label.
fn legend_rows(entries: &mut Vec<LegendEntry>, legend: &Legend) {
    let kind = |entry: &LegendEntry| match &entry.swatch {
        LegendSwatch::Line(..) | LegendSwatch::LineMarker(..) | LegendSwatch::Marker(..) => 0,
        LegendSwatch::Rect(_) => 1,
        LegendSwatch::Collection(_) => 2,
    };
    if legend.explicit {
        let mut taken = vec![false; entries.len()];
        let mut rows: Vec<LegendEntry> = Vec::with_capacity(legend.order.len());
        for wanted in &legend.order {
            let mut slot = None;
            if wanted.key != 0 {
                slot = (0..entries.len()).find(|&i| !taken[i] && entries[i].key == wanted.key);
                // The stamp is taken: the same handle again, so repeat its row.
                if slot.is_none() {
                    slot = (0..entries.len()).find(|&i| entries[i].key == wanted.key);
                }
            }
            if slot.is_none() {
                slot = (0..entries.len()).find(|&i| !taken[i] && entries[i].label == wanted.label);
            }
            let Some(slot) = slot else {
                continue;
            };
            taken[slot] = true;
            rows.push(entries[slot].clone());
        }
        *entries = rows;
    } else {
        entries.sort_by_key(|entry| {
            let seen = legend
                .order
                .iter()
                .position(|row| row.label == entry.label);
            (seen.unwrap_or(usize::MAX), kind(entry))
        });
    }
    if legend.labels.is_empty() {
        // Matplotlib hides artists whose label starts with an underscore from
        // automatic legends (`_nolegend_` is the common sentinel).
        entries.retain(|entry| !entry.label.starts_with('_'));
    } else {
        for (entry, label) in entries.iter_mut().zip(&legend.labels) {
            entry.label = label.clone();
        }
    }
}

/// Draw a figure-level legend from the rows every panel collected. A figure
/// legend has no panel to score against, so `loc="best"` takes its first
/// candidate, the upper right, as Matplotlib does.
pub(super) fn draw_figure_legend<DB: DrawingBackend>(
    area: &DrawingArea<DB, plotters::coord::Shift>,
    rect: (i32, i32, i32, i32),
    entries: &[LegendEntry],
    legend: &Legend,
    text: RGBAColor,
    dpi: f64,
) -> Result<(), Box<dyn std::error::Error>>
where
    DB::ErrorType: 'static,
{
    let mut rows = entries.to_vec();
    legend_rows(&mut rows, legend);
    draw_legend(
        area,
        rect,
        &rows,
        legend,
        &LegendObstacles::default(),
        text,
        dpi,
    )
}

/// Collect the pixel geometry of drawn artists, then place the custom or
/// plotters-managed legend. Keeping this together guarantees `loc="best"` sees
/// exactly the layers that were already drawn.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_legend_section<'a, DB, FX, FY>(
    area: &DrawingArea<DB, plotters::coord::Shift>,
    chart: &mut ChartContext<'a, DB, Cartesian2d<RangedCoordf64, RangedCoordf64>>,
    p: &Panel,
    entries: &mut Vec<LegendEntry>,
    tx: &FX,
    ty: &FY,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    fg: RGBAColor,
    dpi: f64,
    custom_legend: bool,
) -> Result<(), Box<dyn std::error::Error>>
where
    DB: DrawingBackend + 'a,
    DB::ErrorType: 'static,
    FX: Fn(f64) -> f64,
    FY: Fn(f64) -> f64,
{
    // Matplotlib lists handles in artist creation order; artists the model did
    // not stamp keep their draw order after the stamped ones, lines first.
    legend_rows(entries, &p.legend);
    // A plotters legend keeps the full width of its labels and cannot wrap, so
    // a wide label runs past the panel edge. Use the manual renderer whenever
    // the natural box would not fit the axes rectangle it must stay in.
    let legend_fs = text_px(p.legend.fontsize.max(6.0), dpi);
    let widest = entries
        .iter()
        .map(|e| crate::fonts::text_width(&e.label, legend_fs))
        .fold(0.0, f64::max);
    let natural_w = (widest + 36.0) * p.legend.ncol.max(1) as f64 + 8.0;
    let area_rect = {
        let base = area.get_base_pixel();
        let pa = chart.plotting_area();
        let tl = pa.map_coordinate(&(x0, y1));
        let br = pa.map_coordinate(&(x1, y0));
        (tl.0 - base.0, tl.1 - base.1, br.0 - base.0, br.1 - base.1)
    };
    let custom_legend = custom_legend || natural_w > (area_rect.2 - area_rect.0) as f64;
    let legend_obstacles = if custom_legend && p.legend.loc == "best" {
        let pa = chart.plotting_area();
        let base = area.get_base_pixel();
        let mut obstacles = LegendObstacles::default();
        let to_px = |x: f64, y: f64| {
            let (px, py) = pa.map_coordinate(&(tx(x), ty(y)));
            (px as f64 - base.0 as f64, py as f64 - base.1 as f64)
        };
        let sample = |xs: &OwnedArray1, ys: &OwnedArray1| -> Vec<(f64, f64)> {
            let (xs, ys) = (xs.as_array(), ys.as_array());
            let n = xs.len().min(ys.len());
            let stride = n.div_ceil(LEGEND_SCORE_VERTICES).max(1);
            (0..n)
                .step_by(stride)
                .map(|i| to_px(xs[i], ys[i]))
                .collect()
        };
        for s in &p.series {
            obstacles.push_line(sample(&s.x, &s.y));
        }
        for bar in &p.bars {
            let (left, bottom) = (bar.left.as_array(), bar.bottom.as_array());
            let (width, height) = (bar.width.as_array(), bar.height.as_array());
            for i in 0..left
                .len()
                .min(bottom.len())
                .min(width.len())
                .min(height.len())
            {
                let (ax0, ay0) = to_px(left[i], bottom[i]);
                let (ax1, ay1) = to_px(left[i] + width[i], bottom[i] + height[i]);
                obstacles
                    .boxes
                    .push((ax0.min(ax1), ay0.min(ay1), ax0.max(ax1), ay0.max(ay1)));
            }
        }
        for band in &p.bands {
            obstacles.push_line(sample(&band.x, &band.y));
        }
        for sc in &p.scatter {
            let (xs, ys) = (sc.x.as_array(), sc.y.as_array());
            let n = xs.len().min(ys.len());
            let stride = n.div_ceil(LEGEND_SCORE_VERTICES).max(1);
            for i in (0..n).step_by(stride) {
                obstacles.push_point(to_px(xs[i], ys[i]));
            }
        }
        for err in &p.errors {
            let (xs, ys) = (err.0.as_array(), err.1.as_array());
            let n = xs.len().min(ys.len());
            let stride = n.div_ceil(LEGEND_SCORE_VERTICES).max(1);
            for i in (0..n).step_by(stride) {
                obstacles.push_point(to_px(xs[i], ys[i]));
            }
        }
        for patch in &p.patches {
            match patch.kind.as_str() {
                "rect" => {
                    let (ax0, ay0) = to_px(patch.x, patch.y);
                    let (ax1, ay1) = to_px(patch.x + patch.width, patch.y + patch.height);
                    obstacles
                        .boxes
                        .push((ax0.min(ax1), ay0.min(ay1), ax0.max(ax1), ay0.max(ay1)));
                }
                "circle" => {
                    let (cx, cy) = to_px(patch.x, patch.y);
                    let (rx, _) = to_px(patch.x + patch.width, patch.y);
                    let (_, ry) = to_px(patch.x, patch.y + patch.width);
                    let (rx, ry) = ((rx - cx).abs(), (ry - cy).abs());
                    let ring = (0..16)
                        .map(|i| {
                            let t = i as f64 / 16.0 * std::f64::consts::TAU;
                            (cx + rx * t.cos(), cy + ry * t.sin())
                        })
                        .collect();
                    obstacles.push_line(ring);
                }
                _ => {
                    let pts = patch
                        .points
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| to_px(pair[0], pair[1]))
                        .collect();
                    obstacles.push_line(pts);
                }
            }
        }
        for coll in &p.collections {
            let n = coll.points.len() / 2;
            let stride = n.div_ceil(LEGEND_SCORE_VERTICES).max(1);
            for i in (0..n).step_by(stride) {
                obstacles.push_point(to_px(coll.points[i * 2], coll.points[i * 2 + 1]));
            }
            for seg in &coll.segments {
                let pts = seg
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| to_px(pair[0], pair[1]))
                    .collect();
                obstacles.push_line(pts);
            }
        }
        obstacles
    } else {
        LegendObstacles::default()
    };
    if p.legend.show && custom_legend {
        draw_legend(
            area,
            area_rect,
            entries,
            &p.legend,
            &legend_obstacles,
            fg,
            dpi,
        )?;
    } else if p.legend.show {
        let loc = p.legend.loc.as_str();
        let position = match loc {
            "upper left" => SeriesLabelPosition::UpperLeft,
            "upper center" => SeriesLabelPosition::UpperMiddle,
            "lower left" => SeriesLabelPosition::LowerLeft,
            "lower center" => SeriesLabelPosition::LowerMiddle,
            "lower right" => SeriesLabelPosition::LowerRight,
            "center left" => SeriesLabelPosition::MiddleLeft,
            "center right" | "right" => SeriesLabelPosition::MiddleRight,
            "center" => SeriesLabelPosition::MiddleRight,
            _ => SeriesLabelPosition::UpperRight,
        };
        // Registered here, after sorting, so plotters lists them in order.
        for entry in entries.iter() {
            let blank = || {
                std::iter::once(Rectangle::new(
                    [(0.0f64, 0.0f64), (0.0f64, 0.0f64)],
                    RGBColor(0, 0, 0).mix(0.0).filled(),
                ))
            };
            let label = entry.label.as_str();
            match entry.swatch.clone() {
                LegendSwatch::Rect(c) | LegendSwatch::Collection(c) => {
                    chart
                        .draw_series(blank())?
                        .label(label)
                        .legend(move |(x, y)| {
                            Rectangle::new([(x, y - 3), (x + 20, y + 7)], c.filled())
                        });
                }
                swatch => {
                    let parts = swatch_parts(&swatch);
                    chart
                        .draw_series(blank())?
                        .label(label)
                        .legend(move |at| SwatchElement {
                            parts: parts.clone(),
                            at,
                        });
                }
            }
        }
        let mut labels = chart.configure_series_labels();
        labels.position(position).label_font((
            p.legend.family.as_str(),
            text_px(p.legend.fontsize.max(6.0), dpi).round() as u32,
        ));
        if p.legend.frameon {
            labels
                .background_style(RGBAColor(255, 255, 255, 0.92))
                .border_style(RGBColor(200, 200, 200))
                .margin(12)
                .legend_area_size(24);
        } else {
            labels
                .background_style(TRANSPARENT)
                .border_style(TRANSPARENT);
        }
        labels.draw()?;
    }
    Ok(())
}
