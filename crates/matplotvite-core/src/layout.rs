use crate::model::Panel;

fn raw_range(it: impl Iterator<Item = f64>) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for v in it.filter(|v| v.is_finite()) {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    if !lo.is_finite() || !hi.is_finite() {
        (0.0, 1.0)
    } else {
        (lo, hi)
    }
}

/// Running finite min/max, so dense series are not copied just to be scanned.
struct Extent(f64, f64);

impl Extent {
    fn new() -> Self {
        Self(f64::INFINITY, f64::NEG_INFINITY)
    }

    fn push(&mut self, v: f64) {
        if v.is_finite() {
            self.0 = self.0.min(v);
            self.1 = self.1.max(v);
        }
    }

    fn extend(&mut self, it: impl IntoIterator<Item = f64>) {
        it.into_iter().for_each(|v| self.push(v));
    }

    /// `(0, 1)` when nothing finite was seen, matching `raw_range`.
    fn finish(self) -> (f64, f64) {
        if self.0.is_finite() && self.1.is_finite() {
            (self.0, self.1)
        } else {
            (0.0, 1.0)
        }
    }
}

pub fn range(it: impl Iterator<Item = f64>) -> (f64, f64) {
    let (lo, hi) = raw_range(it);
    if lo < hi {
        (lo, hi)
    } else {
        (lo - 1.0, lo + 1.0)
    }
}

/// Matplotlib's default 5% autoscale margin on each side of the data range.
///
/// Mirrors `matplotlib.transforms.nonsingular` followed by the margin
/// expansion in `Axes.autoscale_view`: a degenerate range is first widened by
/// 5% of its magnitude (or to `[-0.05, 0.05]` at zero), then the usual 5%
/// margin is applied to the resulting span.
pub fn padded_range(lo: f64, hi: f64) -> (f64, f64) {
    const MARGIN: f64 = 0.05;
    if !lo.is_finite() || !hi.is_finite() {
        return (0.0, 1.0);
    }
    let (lo, hi) = if lo == hi {
        let pad = if lo == 0.0 { MARGIN } else { lo.abs() * MARGIN };
        (lo - pad, hi + pad)
    } else {
        (lo, hi)
    };
    let pad = (hi - lo) * MARGIN;
    (lo - pad, hi + pad)
}

/// Final bounds for one axis.
///
/// Explicit limits are used verbatim; otherwise the raw data extent gets
/// matplotlib's default 5% autoscale margin.
pub fn axis_bounds(extent: (f64, f64), explicit: Option<(f64, f64)>) -> (f64, f64) {
    explicit.unwrap_or_else(|| padded_range(extent.0, extent.1))
}

/// Matplotlib's `adjustable="datalim"`: widen the shorter data span around its
/// centre so the fixed plotting area meets the requested aspect.
///
/// `scale` is the y-unit/x-unit display ratio (1.0 for `"equal"`); `plotting`
/// is the area in pixels. The axes box is left untouched, which is what
/// `axis("equal")` does, unlike `set_aspect`, which keeps the data limits and
/// shrinks the box instead.
pub fn aspect_datalim(
    (x0, x1): (f64, f64),
    (y0, y1): (f64, f64),
    scale: f64,
    plotting: (f64, f64),
) -> ((f64, f64), (f64, f64)) {
    let (pw, ph) = plotting;
    let (dx, dy) = ((x1 - x0).abs(), (y1 - y0).abs());
    if !scale.is_finite()
        || scale <= 0.0
        || !pw.is_finite()
        || !ph.is_finite()
        || pw <= 0.0
        || ph <= 0.0
        || dx <= 0.0
        || dy <= 0.0
    {
        return ((x0, x1), (y0, y1));
    }
    // Data x-units per y-unit that fills the box at this aspect.
    let want = scale * pw / ph;
    if dx / dy > want {
        let pad = (dx / want - dy) / 2.0;
        ((x0, x1), (y0 - pad, y1 + pad))
    } else if dx / dy < want {
        let pad = (dy * want - dx) / 2.0;
        ((x0 - pad, x1 + pad), (y0, y1))
    } else {
        ((x0, x1), (y0, y1))
    }
}

/// Raw data ranges for a panel: series values plus image extents. Explicit
/// limits are applied later by [`axis_bounds`], after any log transform.
pub fn panel_ranges(p: &Panel) -> (f64, f64, f64, f64) {
    let mut xs = Extent::new();
    let mut ys = Extent::new();
    for s in &p.series {
        xs.extend(s.x.as_array().iter().copied());
        ys.extend(s.y.as_array().iter().copied());
    }
    for im in &p.images {
        let (l, r, b, t) = im.4;
        xs.extend([l, r]);
        ys.extend([b, t]);
    }
    for sc in &p.scatter {
        xs.extend(sc.x.as_array().iter().copied());
        ys.extend(sc.y.as_array().iter().copied());
    }
    // Matplotlib autoscales quiver on the arrow tails only; the arrows may
    // extend past the data limits.
    for arrow in &p.arrows {
        xs.extend(arrow.x.as_array().iter().copied());
        ys.extend(arrow.y.as_array().iter().copied());
    }
    for bars in &p.bars {
        let (l, w) = (bars.left.as_array(), bars.width.as_array());
        let (b, h) = (bars.bottom.as_array(), bars.height.as_array());
        for i in 0..l.len().min(w.len()) {
            xs.extend([l[i], l[i] + w[i]]);
        }
        for i in 0..b.len().min(h.len()) {
            ys.extend([b[i], b[i] + h[i]]);
        }
    }
    for band in &p.bands {
        xs.extend(band.x.as_array().iter().copied());
        ys.extend(band.y.as_array().iter().copied());
    }
    for (x, y, ylo, yhi, xlo, xhi, _, _) in &p.errors {
        let (ya, yb) = (ylo.as_array(), yhi.as_array());
        let (xa, xb) = (xlo.as_array(), xhi.as_array());
        let (xs_v, ys_v) = (x.as_array(), y.as_array());
        let yz = ya.iter().zip(yb.iter());
        let xz = xa.iter().zip(xb.iter());
        let it = xs_v.iter().zip(ys_v.iter());
        for ((xv, yv), ((lo, hi), (xl, xh))) in it.zip(yz.zip(xz)) {
            xs.extend([*xv - *xl, *xv + *xh]);
            ys.extend([*yv - *lo, *yv + *hi]);
        }
    }
    for c in &p.contours {
        let (x, y) = (c.0.as_array(), c.1.as_array());
        if let (Some(a), Some(b)) = (x.first(), x.last()) {
            xs.extend([*a, *b]);
        }
        if let (Some(a), Some(b)) = (y.first(), y.last()) {
            ys.extend([*a, *b]);
        }
    }
    for patch in &p.patches {
        match patch.kind.as_str() {
            "rect" => {
                xs.extend([patch.x, patch.x + patch.width]);
                ys.extend([patch.y, patch.y + patch.height]);
            }
            "circle" => {
                xs.extend([patch.x - patch.width, patch.x + patch.width]);
                ys.extend([patch.y - patch.width, patch.y + patch.width]);
            }
            _ => {
                for pair in patch.points.as_chunks::<2>().0 {
                    xs.push(pair[0]);
                    ys.push(pair[1]);
                }
            }
        }
    }
    for coll in &p.collections {
        for pair in coll.points.as_chunks::<2>().0 {
            xs.push(pair[0]);
            ys.push(pair[1]);
        }
        for seg in &coll.segments {
            for pair in seg.as_chunks::<2>().0 {
                xs.push(pair[0]);
                ys.push(pair[1]);
            }
        }
    }
    let (x0, x1) = xs.finish();
    let (y0, y1) = ys.finish();
    (x0, x1, y0, y1)
}

/// Roughly `target` evenly spaced values on a 1/2/2.5/5/10 x 10^k step.
///
/// The step is the candidate whose ratio to `span / target` is closest, so a
/// span of 17.6 with eight requested ticks uses 2 rather than 5 and a 1.96
/// span uses 0.25 rather than 0.2, as Matplotlib's `MaxNLocator` does. Only
/// steps whose labels fit the budget are considered.
pub fn nice_ticks(lo: f64, hi: f64, target: usize) -> Vec<f64> {
    if hi <= lo || !lo.is_finite() || !hi.is_finite() {
        return Vec::new();
    }
    let raw = (hi - lo) / target.max(1) as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let mut step = 10.0 * mag;
    let mut best = f64::INFINITY;
    // Matplotlib's AutoLocator steps: 1, 2, 2.5, 5, 10 per decade.
    for norm in [1.0, 2.0, 2.5, 5.0, 10.0] {
        let candidate = norm * mag;
        let count =
            ((hi / candidate + 1e-9).floor() - (lo / candidate - 1e-9).ceil() + 1.0) as usize;
        if count <= target + 1 {
            let score = (candidate / raw).ln().abs();
            if score < best {
                best = score;
                step = candidate;
            }
        }
    }
    // Multiply an integer index by the step rather than adding it repeatedly:
    // accumulation left values like -5.55e-17 where Matplotlib prints 0.
    let mut index = (lo / step).ceil();
    let mut out = Vec::new();
    while index * step <= hi + step * 1e-9 && out.len() < 50 {
        let value = index * step;
        out.push(if value == 0.0 { 0.0 } else { value });
        index += 1.0;
    }
    out
}

/// Tick positions in chart space (log axes already transformed).
pub fn auto_ticks(lo: f64, hi: f64, log: bool) -> Vec<f64> {
    auto_ticks_for(lo, hi, log, 8)
}

/// Tick positions with an explicit label budget, used to keep small subplots
/// from crowding their axis labels.
pub fn auto_ticks_for(lo: f64, hi: f64, log: bool, target: usize) -> Vec<f64> {
    if log {
        let (start, end) = (lo.ceil(), hi.floor());
        if end >= start && end - start <= 12.0 {
            let mut out = Vec::new();
            let mut k = start as i64;
            while (k as f64) <= end {
                out.push(k as f64);
                k += 1;
            }
            if !out.is_empty() {
                return out;
            }
        }
    }
    nice_ticks(lo, hi, target.clamp(3, 8))
}

/// Tick positions in data space for the Python panel contract.
///
/// The renderer maps these values through the active scale, while
/// [`auto_ticks_for`] receives chart-space limits. Log ticks therefore use
/// `base^k` here instead of the integer exponent used by the renderer.
pub fn data_ticks(lo: f64, hi: f64, log: bool, base: f64, target: usize) -> Vec<f64> {
    let (lo, hi) = if hi < lo { (hi, lo) } else { (lo, hi) };
    if log {
        let base = if base > 1.0 { base } else { 10.0 };
        let start = (lo.max(f64::MIN_POSITIVE).log(base) - 1e-9).ceil();
        let end = (hi.max(f64::MIN_POSITIVE).log(base) + 1e-9).floor();
        if end >= start && end - start <= 12.0 {
            let mut out = Vec::new();
            let mut k = start as i64;
            while (k as f64) <= end {
                out.push(base.powf(k as f64));
                k += 1;
            }
            return out;
        }
    }
    let ticks = nice_ticks(lo, hi, target);
    if ticks.is_empty() {
        return (0..6)
            .map(|index| lo + (hi - lo) * index as f64 / 5.0)
            .collect();
    }
    ticks
}

/// Matplotlib's `MaxNLocator` adapts its tick budget to the axis length; keep
/// roughly one label per `pixels_per_label` pixels, never below three.
pub fn tick_target(pixels: f64, pixels_per_label: f64) -> usize {
    if !pixels.is_finite() || pixels <= 0.0 {
        return 8;
    }
    ((pixels / pixels_per_label.max(1.0)).round() as usize).clamp(3, 8)
}

/// One label style for every tick on an axis. Using the widest precision in
/// the tick set keeps whole numbers aligned with fractional neighbours
/// (`0.5, 1.0, 1.5`) instead of mixing `0.5` with `1`.
#[derive(Clone, Copy)]
pub struct TickFormat {
    pub decimals: usize,
    pub scientific: bool,
}

/// Minor tick positions: four intervals per major tick, excluding majors.
pub fn minor_grid_values(major: &[f64], lo: f64, hi: f64) -> Vec<f64> {
    if major.len() < 2 {
        return Vec::new();
    }
    let step = (major[1] - major[0]).abs() / 4.0;
    if !step.is_finite() || step <= 0.0 || !lo.is_finite() || !hi.is_finite() {
        return Vec::new();
    }
    let mut values = Vec::new();
    let mut value = (lo / step).ceil() * step;
    while value <= hi && values.len() < 256 {
        if !major
            .iter()
            .any(|major| (major - value).abs() <= step * 1.0e-6)
        {
            values.push(value);
        }
        value += step;
    }
    values
}

/// Decimal places needed to write every value in `values` without float noise.
fn tick_decimals(values: &[f64]) -> usize {
    values
        .iter()
        .map(|&v| {
            let mut a = v.abs();
            if !a.is_finite() {
                return 0;
            }
            let mut decimals = 0;
            while decimals < 4 && (a - a.round()).abs() > 1e-9 {
                a *= 10.0;
                decimals += 1;
            }
            decimals
        })
        .max()
        .unwrap_or(0)
}

pub fn tick_format(values: &[f64]) -> TickFormat {
    // A single out-of-range magnitude makes the whole axis scientific; mixing
    // plain and scientific labels on one axis is the same inconsistency.
    let scientific = values
        .iter()
        .any(|&v| v != 0.0 && !(1e-3..1e5).contains(&v.abs()));
    TickFormat {
        decimals: tick_decimals(values),
        scientific,
    }
}

/// Tick label for a linear axis: short, without float noise.
pub fn tick_label(v: f64, format: TickFormat) -> String {
    let v = if v == 0.0 { 0.0 } else { v };
    let label = if format.scientific {
        format!("{v:.2e}")
    } else {
        format!("{v:.prec$}", prec = format.decimals)
    };
    label
        .strip_prefix('-')
        .map(|rest| format!("−{rest}"))
        .unwrap_or(label)
}

/// Tick label for a log coordinate: base^v written as a plain number.
pub fn log_label(v: f64, base: f64) -> String {
    let value = base.powf(v);
    if !(1e-4..1e5).contains(&value) {
        format!("{value:.0e}")
    } else {
        format!("{value:.4}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn padded_range_adds_five_percent_on_each_side() {
        assert_eq!(padded_range(0.0, 10.0), (-0.5, 10.5));
    }

    #[test]
    fn axis_bounds_honors_explicit_limits_without_padding() {
        assert_eq!(axis_bounds((0.0, 10.0), Some((2.0, 6.0))), (2.0, 6.0));
        assert_eq!(axis_bounds((5.0, 5.0), Some((1.0, 2.0))), (1.0, 2.0));
    }

    #[test]
    fn nice_ticks_uses_the_densest_step_within_the_budget() {
        // A 17.6 span with eight ticks fits 2s (nine labels); 5s would leave
        // three, which is what the twin sample used to show.
        assert_eq!(
            nice_ticks(11.2, 28.8, 8),
            vec![12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0]
        );
    }

    #[test]
    fn nice_ticks_uses_quarter_steps_for_a_two_unit_span() {
        let ticks = nice_ticks(-0.1, 2.1, 8);
        assert_eq!(ticks, vec![0.0, 0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0]);
        assert!(ticks[0].is_sign_positive(), "zero must not print as -0");
    }

    #[test]
    fn tick_target_shrinks_the_budget_for_small_panels() {
        assert_eq!(tick_target(640.0, 55.0), 8);
        assert_eq!(tick_target(213.0, 55.0), 4);
        assert_eq!(tick_target(80.0, 55.0), 3);
        assert_eq!(tick_target(f64::NAN, 55.0), 8);
    }

    #[test]
    fn data_ticks_uses_base_powers_and_a_linear_fallback() {
        assert_eq!(
            data_ticks(1.0, 1000.0, true, 10.0, 8),
            vec![1.0, 10.0, 100.0, 1000.0]
        );
        assert_eq!(data_ticks(1.0, 8.0, true, 2.0, 8), vec![1.0, 2.0, 4.0, 8.0]);
        assert_eq!(data_ticks(2.0, 2.0, false, 10.0, 8), vec![2.0; 6]);
    }

    #[test]
    fn auto_ticks_honours_an_explicit_small_budget() {
        let ticks = auto_ticks_for(0.0, 3500.0, false, 4);
        assert!(ticks.len() <= 5, "too many ticks: {ticks:?}");
        assert_eq!(ticks.first(), Some(&0.0));
    }

    #[test]
    fn auto_ticks_uses_eight_ticks_for_a_wide_range() {
        assert_eq!(
            auto_ticks(0.0, 3500.0, false),
            vec![0.0, 500.0, 1000.0, 1500.0, 2000.0, 2500.0, 3000.0, 3500.0]
        );
    }

    #[test]
    fn aspect_datalim_expands_the_short_span() {
        // A wide box (285x180) needs 1.58 x-units per y-unit at equal aspect,
        // so x grows around its centre and y stays put.
        let (x, y) = aspect_datalim((-2.8, 2.8), (-2.2, 2.2), 1.0, (285.0, 180.0));
        let want = 285.0 / 180.0 * 4.4;
        assert_eq!(y, (-2.2, 2.2));
        assert!((y.0 - -2.2).abs() < 1e-12 && (x.1 - want / 2.0).abs() < 1e-12);
        // A tall box grows y instead.
        let (x2, y2) = aspect_datalim((-4.0, 4.0), (-1.0, 1.0), 1.0, (200.0, 400.0));
        let want2 = 8.0 * 400.0 / 200.0;
        assert_eq!(x2, (-4.0, 4.0));
        assert!((y2.1 - want2 / 2.0).abs() < 1e-12);
        // A degenerate span or box leaves the limits alone.
        assert_eq!(
            aspect_datalim((0.0, 0.0), (0.0, 1.0), 1.0, (100.0, 100.0)),
            ((0.0, 0.0), (0.0, 1.0))
        );
    }

    #[test]
    fn axis_bounds_pads_automatic_limits() {
        assert_eq!(axis_bounds((0.0, 10.0), None), (-0.5, 10.5));
        assert_eq!(axis_bounds((5.0, 5.0), None), (4.725, 5.275));
    }

    #[test]
    fn padded_range_expands_flat_data_symmetrically() {
        // Matplotlib widens the degenerate interval first, then adds the margin.
        let (lo, hi) = padded_range(0.0, 0.0);
        assert!((lo + 0.055).abs() < 1e-12 && (hi - 0.055).abs() < 1e-12);
        let (lo, hi) = padded_range(5.0, 5.0);
        assert!((lo - 4.725).abs() < 1e-12 && (hi - 5.275).abs() < 1e-12);
        let (lo, hi) = padded_range(-5.0, -5.0);
        assert!((lo + 5.275).abs() < 1e-12 && (hi + 4.725).abs() < 1e-12);
    }

    proptest! {
        #[test]
        fn generated_ticks_are_finite_sorted_and_bounded(
            lo in -1e9f64..1e9f64,
            span in 1e-6f64..1e9f64,
            target in 3usize..9,
        ) {
            let hi = lo + span;
            let ticks = nice_ticks(lo, hi, target);
            let slack = span * 1e-9;
            prop_assert!(ticks.iter().all(|value| value.is_finite()));
            prop_assert!(ticks.windows(2).all(|pair| pair[0] < pair[1]));
            prop_assert!(ticks.iter().all(|value| *value >= lo - slack && *value <= hi + slack));
            prop_assert!(ticks.len() <= target + 2);
        }

        #[test]
        fn log_data_ticks_are_integer_powers(
            base in 2.0f64..100.0f64,
            start in -6i32..6,
            span in 0i32..6,
        ) {
            let lo = base.powi(start);
            let hi = base.powi(start + span);
            let ticks = data_ticks(lo, hi, true, base, 8);
            prop_assert!(!ticks.is_empty());
            prop_assert!(ticks.windows(2).all(|pair| pair[0] < pair[1]));
            let integer_powers = ticks.iter().all(|tick| {
                let exponent = tick.log(base);
                (exponent - exponent.round()).abs() < 1e-6
            });
            prop_assert!(integer_powers);
        }
    }
}
