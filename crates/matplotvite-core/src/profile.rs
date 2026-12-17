//! Opt-in per-stage timing for the figure render pipeline.
//!
//! Profiling is off by default. `scope` then costs one thread-local flag check
//! and records nothing, so the normal render path stays unchanged. When the
//! flag is on, each guard appends its stage name and elapsed milliseconds on
//! drop. `take` returns the recorded rows and clears them, so the Python
//! profiling tool can read one savefig at a time.

use std::cell::{Cell, RefCell};
use std::time::Instant;

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static STAGES: RefCell<Vec<(&'static str, f64)>> = const { RefCell::new(Vec::new()) };
}

/// True while stage timing is enabled on this thread.
pub fn enabled() -> bool {
    ENABLED.with(Cell::get)
}

/// Turn stage timing on or off for this thread. Both directions drop rows
/// recorded before the call, so a profile always covers whole renders.
pub fn set_enabled(on: bool) {
    ENABLED.with(|flag| flag.set(on));
    STAGES.with(|stages| stages.borrow_mut().clear());
}

/// A timing guard for one pipeline stage.
pub struct Stage {
    name: &'static str,
    start: Option<Instant>,
}

impl Drop for Stage {
    fn drop(&mut self) {
        if let Some(start) = self.start {
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            STAGES.with(|stages| stages.borrow_mut().push((self.name, ms)));
        }
    }
}

/// Start timing `name` when profiling is enabled on this thread.
pub fn scope(name: &'static str) -> Stage {
    Stage {
        name,
        start: enabled().then(Instant::now),
    }
}

/// Recorded `(stage, milliseconds)` rows in completion order, and clear them.
pub fn take() -> Vec<(&'static str, f64)> {
    STAGES.with(|stages| std::mem::take(&mut *stages.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_record_nothing_while_disabled() {
        set_enabled(false);
        {
            let _stage = scope("draw");
        }
        assert!(take().is_empty());
    }

    #[test]
    fn enabled_scopes_record_each_guard_and_take_clears() {
        set_enabled(true);
        {
            let _outer = scope("draw");
            let _inner = scope("svg_post");
        }
        let rows = take();
        let names: Vec<&str> = rows.iter().map(|&(name, _)| name).collect();
        assert_eq!(names, ["svg_post", "draw"]);
        assert!(rows.iter().all(|&(_, ms)| ms >= 0.0));
        assert!(take().is_empty());
        set_enabled(false);
        set_enabled(false);
    }

    #[test]
    fn disabling_clears_pending_rows() {
        set_enabled(true);
        {
            let _stage = scope("draw");
        }
        set_enabled(false);
        assert!(take().is_empty());
    }
}
