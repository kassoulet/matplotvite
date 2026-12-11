//! Gesture math the window backends share.
//!
//! Both windows turn a wheel, a key or a drag into a `Session` call. The math
//! that maps a gesture to that call lives here, so the two windows cannot drift
//! apart.

use super::{Axes, Session};

/// One wheel notch zooms by this factor.
const WHEEL_STEP: f64 = 1.2;
/// The mouse wheel reports 40 px of travel for one notch.
const NOTCH_PIXELS: f32 = 40.0;
/// One key press pans this share of the figure.
const KEY_STEP: f64 = 0.1;

/// The zoom factor for `notches` wheel notches; negative notches zoom out.
pub(super) fn notch_factor(notches: f64) -> f64 {
    WHEEL_STEP.powf(notches)
}

/// A wheel delta in pixels, as notches.
pub(super) fn notches(pixels: f32) -> f64 {
    f64::from(pixels) / f64::from(NOTCH_PIXELS)
}

/// The factor the plus key zooms by, and the minus key by its inverse.
pub(super) fn key_zoom(inward: bool) -> f64 {
    if inward {
        WHEEL_STEP
    } else {
        1.0 / WHEEL_STEP
    }
}

/// The axes the wheel moves: Shift picks x, Ctrl picks y, else both.
pub(super) fn wheel_axes(shift: bool, control: bool) -> Axes {
    if shift {
        Axes::X
    } else if control {
        Axes::Y
    } else {
        Axes::Both
    }
}

/// How far a key press pans the view, in figure pixels; none for other keys.
///
/// The arrows move the view in their own direction, so Right shows the data to
/// the right. `key` is the lower-case key name both backends use.
pub(super) fn key_pan(key: &str, width: u32, height: u32) -> Option<(f64, f64)> {
    let (dx, dy) = match key {
        "right" => (-1.0, 0.0),
        "left" => (1.0, 0.0),
        "up" => (0.0, -1.0),
        "down" => (0.0, 1.0),
        _ => return None,
    };
    Some((
        dx * f64::from(width) * KEY_STEP,
        dy * f64::from(height) * KEY_STEP,
    ))
}

/// The data under the pointer, as the bar shows it, or an empty line.
pub(super) fn readout(session: &mut Session, x: f64, y: f64) -> String {
    match session.data_at(x, y) {
        Some((x, y)) => format!("x {x:.3}  y {y:.3}"),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{key_pan, key_zoom, notch_factor, notches, wheel_axes};
    use crate::backend::Axes;

    #[test]
    fn a_key_pans_a_tenth_of_the_figure_its_own_way() {
        // A press moves 10% of the figure: 64 px of 640, 30 px of 300.
        assert_eq!(key_pan("right", 640, 300), Some((-64.0, 0.0)));
        assert_eq!(key_pan("left", 640, 300), Some((64.0, 0.0)));
        assert_eq!(key_pan("up", 640, 300), Some((0.0, -30.0)));
        assert_eq!(key_pan("down", 640, 300), Some((0.0, 30.0)));
        // Other keys are not a pan.
        assert_eq!(key_pan("home", 640, 300), None);
    }

    #[test]
    fn the_modifiers_pick_the_wheel_axis() {
        assert_eq!(wheel_axes(true, false), Axes::X);
        assert_eq!(wheel_axes(false, true), Axes::Y);
        assert_eq!(wheel_axes(false, false), Axes::Both);
    }

    #[test]
    fn a_notch_zooms_by_the_same_step_both_ways() {
        assert!((notch_factor(1.0) - 1.2).abs() < 1e-12);
        assert!((notch_factor(-1.0) * 1.2 - 1.0).abs() < 1e-12);
        assert_eq!(notches(40.0), 1.0);
        assert_eq!(notches(20.0), 0.5);
        assert!((key_zoom(true) - notch_factor(1.0)).abs() < 1e-12);
        assert!((key_zoom(false) * key_zoom(true) - 1.0).abs() < 1e-12);
    }
}
