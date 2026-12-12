//! A per-series summary that keeps the pixel-column decimation cheap.
//!
//! A dense line is decimated one pixel column at a time: the frame keeps the
//! first, lowest, highest and last point of every column. That pass reads every
//! point, which costs about 30 ms for 2M points, and a window pays it on every
//! frame of a gesture.
//!
//! This module reads the points once, into blocks of [`BLOCK`] points, and
//! remembers each block's lowest and highest point. A frame then stands a whole
//! block in for its points when the block falls inside one column, and reads
//! only the points of the blocks that cross a column boundary. The drawing is
//! the same: a block's extremes sit in the column of the block, and a point
//! that only ties with another for the extreme row draws at the same pixel.
//!
//! A series that the summary cannot stand for is drawn by the plain pass, and
//! the cache remembers that too, so no frame checks it again.

use std::sync::{Arc, Mutex};

/// Points per block.
const BLOCK: usize = 64;

/// Summaries kept at once: a figure has a handful of dense series.
const MAX_ENTRIES: usize = 8;

#[derive(Clone, Copy)]
struct Block {
    first: usize,
    last: usize,
    low: f64,
    low_at: usize,
    high: f64,
    high_at: usize,
}

/// The blocks of one series, ready for any view.
pub(crate) struct PointBlocks {
    blocks: Vec<Block>,
}

impl PointBlocks {
    /// Read `xs` and `ys` once and summarise every block of points.
    ///
    /// Returns `None` when the plain pass must draw the series: an x that
    /// falls, or a value that is not finite, changes where the pass breaks the
    /// path, and the blocks cannot stand for that.
    pub(crate) fn build(xs: &[f64], ys: &[f64]) -> Option<Self> {
        let n = xs.len().min(ys.len());
        let mut previous = f64::NEG_INFINITY;
        for i in 0..n {
            if !xs[i].is_finite() || !ys[i].is_finite() || xs[i] < previous {
                return None;
            }
            previous = xs[i];
        }
        let mut blocks = Vec::with_capacity(n.div_ceil(BLOCK));
        let mut first = 0;
        while first < n {
            let last = (first + BLOCK).min(n) - 1;
            let (mut low, mut low_at) = (ys[first], first);
            let (mut high, mut high_at) = (ys[first], first);
            for (offset, &y) in ys[first + 1..=last].iter().enumerate() {
                let i = first + 1 + offset;
                // Strict comparisons keep the first point of a tie, like the
                // plain pass.
                if y < low {
                    low = y;
                    low_at = i;
                }
                if y > high {
                    high = y;
                    high_at = i;
                }
            }
            blocks.push(Block {
                first,
                last,
                low,
                low_at,
                high,
                high_at,
            });
            first = last + 1;
        }
        Some(Self { blocks })
    }

    /// The points the pixel-column decimation keeps, from the blocks alone.
    ///
    /// `point` gives a point of the series in data space and `map` gives its
    /// place in panel pixels, exactly as the plain pass takes them. Returns
    /// `None` when the view makes a column non-finite, so the caller draws the
    /// series the plain way.
    pub(crate) fn decimate(
        &self,
        point: &impl Fn(usize) -> (f64, f64),
        map: &impl Fn(&(f64, f64)) -> (f64, f64),
    ) -> Option<Vec<(f64, f64)>> {
        let mut out = Vec::new();
        // Column on screen, with the indices of its first, lowest, highest and
        // last point, and the running low and high values.
        let mut column: Option<(f64, [usize; 4], f64, f64)> = None;
        fn flush(
            out: &mut Vec<(f64, f64)>,
            indices: [usize; 4],
            point: &impl Fn(usize) -> (f64, f64),
        ) {
            let mut indices = indices;
            indices.sort_unstable();
            let mut previous = usize::MAX;
            for i in indices {
                if i != previous {
                    out.push(point(i));
                    previous = i;
                }
            }
        }
        for block in &self.blocks {
            let start = map(&point(block.first)).0.floor();
            let end = map(&point(block.last)).0.floor();
            if !start.is_finite() || !end.is_finite() {
                return None;
            }
            if start == end {
                // The whole block falls inside one column: its extremes and its
                // ends stand for its points.
                match &mut column {
                    Some((current, indices, low, high)) if *current == start => {
                        if block.low < *low {
                            *low = block.low;
                            indices[1] = block.low_at;
                        }
                        if block.high > *high {
                            *high = block.high;
                            indices[2] = block.high_at;
                        }
                        indices[3] = block.last;
                    }
                    _ => {
                        if let Some((_, indices, _, _)) = column.take() {
                            flush(&mut out, indices, &point);
                        }
                        column = Some((
                            start,
                            [block.first, block.low_at, block.high_at, block.last],
                            block.low,
                            block.high,
                        ));
                    }
                }
                continue;
            }
            // The block crosses a column boundary, so its points decide.
            for i in block.first..=block.last {
                let p = point(i);
                let (x, y) = map(&p);
                let current = x.floor();
                match &mut column {
                    Some((column, indices, low, high)) if *column == current => {
                        if y < *low {
                            *low = y;
                            indices[1] = i;
                        }
                        if y > *high {
                            *high = y;
                            indices[2] = i;
                        }
                        indices[3] = i;
                    }
                    _ => {
                        if let Some((_, indices, _, _)) = column.take() {
                            flush(&mut out, indices, &point);
                        }
                        column = Some((current, [i; 4], y, y));
                    }
                }
            }
        }
        if let Some((_, indices, _, _)) = column.take() {
            flush(&mut out, indices, &point);
        }
        Some(out)
    }
}

/// What a summary is keyed on: where the points start and how many there are.
///
/// The cache belongs to a session, and a session keeps its panels for as long
/// as it lives, so a buffer it holds is never freed and never reused under the
/// same address. A key that matches therefore names the same points the summary
/// was built from, and no value of the data needs to be read to tell them apart.
type Key = (usize, usize, usize);

fn key(xs: &[f64], ys: &[f64]) -> Key {
    (
        xs.as_ptr() as usize,
        ys.as_ptr() as usize,
        xs.len().min(ys.len()),
    )
}

struct Entry {
    key: Key,
    /// `None` when the series is not a shape the blocks can stand for.
    blocks: Option<Arc<PointBlocks>>,
}

/// The summaries one figure keeps across its frames.
#[derive(Default)]
pub(crate) struct DecimationCache {
    entries: Mutex<Vec<Entry>>,
}

impl DecimationCache {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The summary of this series, built the first time a frame asks for it.
    fn summary(&self, xs: &[f64], ys: &[f64]) -> Option<Arc<PointBlocks>> {
        let key = key(xs, ys);
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(index) = entries.iter().position(|entry| entry.key == key) {
            // Keep the entry in use at the back, so the least recent goes first.
            let entry = entries.remove(index);
            let blocks = entry.blocks.clone();
            entries.push(entry);
            return blocks;
        }
        let blocks = PointBlocks::build(xs, ys).map(Arc::new);
        entries.push(Entry {
            key,
            blocks: blocks.clone(),
        });
        if entries.len() > MAX_ENTRIES {
            entries.remove(0);
        }
        blocks
    }

    /// The decimated points of a dense series, or `None` to draw it the plain
    /// way. Every frame after the first reuses the summary, so a gesture does
    /// not read the points again.
    pub(crate) fn decimate(
        &self,
        xs: &[f64],
        ys: &[f64],
        point: &impl Fn(usize) -> (f64, f64),
        map: &impl Fn(&(f64, f64)) -> (f64, f64),
    ) -> Option<Vec<(f64, f64)>> {
        self.summary(xs, ys)?.decimate(point, map)
    }

    /// How many summaries are kept, for the tests.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.lock().unwrap().len()
    }
}

#[cfg(test)]
mod tests {
    use super::PointBlocks;

    fn line(n: usize) -> (Vec<f64>, Vec<f64>) {
        let x: Vec<f64> = (0..n).map(|i| i as f64 / n as f64 * 10.0).collect();
        let y: Vec<f64> = x.iter().map(|v| (v * 2.0).sin() * 3.0).collect();
        (x, y)
    }

    #[test]
    fn a_dense_rising_series_is_summarised() {
        let (x, y) = line(5000);
        assert!(PointBlocks::build(&x, &y).is_some());
    }

    #[test]
    fn a_falling_or_non_finite_series_is_left_to_the_plain_pass() {
        let (x, y) = line(4000);
        let mut falling = x.clone();
        falling.reverse();
        assert!(PointBlocks::build(&falling, &y).is_none());
        let mut broken = y.clone();
        broken[400] = f64::NAN;
        assert!(PointBlocks::build(&x, &broken).is_none());
        // Two points are all one block, and the summary keeps both of them.
        let (sx, sy) = (&x[..2], &y[..2]);
        let blocks = PointBlocks::build(sx, sy).expect("two points");
        let point = |i: usize| (sx[i], sy[i]);
        let map = |p: &(f64, f64)| *p;
        assert_eq!(
            blocks.decimate(&point, &map),
            Some(vec![(sx[0], sy[0]), (sx[1], sy[1])])
        );
    }

    #[test]
    fn the_summary_draws_the_points_the_plain_pass_keeps() {
        use crate::draw::polyline::simplify_polyline;

        let n = 30_000;
        let mut seed = 12345u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        };
        let x: Vec<f64> = (0..n).map(|i| i as f64 / n as f64 * 100.0).collect();
        let y: Vec<f64> = (0..n).map(|i| (x[i] * 0.3).sin() + next() * 2.0).collect();
        let blocks = PointBlocks::build(&x, &y).expect("a rising series");
        let point = |i: usize| (x[i], y[i]);
        let map = |p: &(f64, f64)| ((p.0 * 10.0).floor(), (p.1 * 40.0).floor());
        let summary = blocks.decimate(&point, &map).expect("a summary");
        let plain = simplify_polyline(n, point, map);
        // The same pixels, in the same order. A point that only ties with
        // another for the extreme row of its column may differ, and draws at
        // the same pixel.
        let plain: Vec<_> = plain.iter().map(&map).collect();
        let summary: Vec<_> = summary.iter().map(&map).collect();
        assert_eq!(plain, summary);
    }

    #[test]
    fn the_cache_keeps_one_summary_per_series() {
        let (x, y) = line(5000);
        let cache = super::DecimationCache::new();
        let point = |i: usize| (x[i], y[i]);
        let map = |p: &(f64, f64)| ((p.0 * 100.0).round(), (p.1 * 10.0).round());
        let first = cache.decimate(&x, &y, &point, &map).expect("a summary");
        let second = cache.decimate(&x, &y, &point, &map).expect("a summary");
        assert_eq!(first, second);
        assert_eq!(cache.len(), 1);
        // A series the blocks cannot stand for is remembered as such.
        let mut falling = x.clone();
        falling.reverse();
        assert!(cache.summary(&falling, &y).is_none());
        assert!(cache.summary(&falling, &y).is_none());
        assert_eq!(cache.len(), 2);
    }
}
