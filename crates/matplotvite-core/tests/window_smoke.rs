//! Headless test for the real window: one wheel step must change the image.
//!
//! The window opens through the GPUI backend, so the test needs a display. CI
//! runs it under Xvfb; a machine without one skips it. The backend's test hook
//! (`MATPLOTVITE_TEST_WINDOW`) saves the frame before and after the wheel step
//! and closes the window, so `show` returns on its own.

#![cfg(feature = "gpui")]

use matplotvite_core::backend::{show_figure, Session};
use matplotvite_core::color::Color;
use matplotvite_core::fonts::SANS_FAMILY;
use matplotvite_core::model::{AxisSpec, DrawStyle, LineStyle, Panel, RenderOptions, Series};

fn panel() -> Panel {
    Panel {
        dpi: 100.0,
        font_family: SANS_FAMILY.to_string(),
        x: AxisSpec {
            label: "x".to_string(),
            symlog_linthresh: 1.0,
            asinh_linear_width: 1.0,
            ..Default::default()
        },
        y: AxisSpec {
            label: "y".to_string(),
            symlog_linthresh: 1.0,
            asinh_linear_width: 1.0,
            ..Default::default()
        },
        series: vec![Series {
            x: vec![0.0, 1.0, 2.0].into(),
            y: vec![0.0, 1.0, 0.0].into(),
            label: "line".to_string(),
            color: Color::parse("#1f77b4"),
            linestyle: LineStyle::Solid,
            linewidth: 1.5,
            markersize: 6.0,
            mew: 1.0,
            drawstyle: DrawStyle::default(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn a_wheel_step_changes_the_window_image() {
    if cfg!(target_os = "linux")
        && std::env::var_os("DISPLAY").is_none()
        && std::env::var_os("WAYLAND_DISPLAY").is_none()
    {
        eprintln!("no display server; skipping the window test");
        return;
    }
    let dir = std::env::temp_dir().join(format!("matplotvite-window-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create the output directory");
    std::env::set_var("MATPLOTVITE_TEST_WINDOW", &dir);

    let options = RenderOptions {
        format: "png".to_string(),
        dpi: 100.0,
        ..Default::default()
    };
    show_figure(|| Session::new((320, 240), (1, 1), vec![panel()], options))
        .expect("open the window");

    let read = |name: &str| {
        std::fs::read(dir.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
    };
    let before = read("before.png");
    let after = read("after.png");
    assert!(before.starts_with(b"\x89PNG"), "the first frame is a PNG");
    assert!(after.starts_with(b"\x89PNG"), "the second frame is a PNG");
    assert_ne!(
        before, after,
        "a wheel step must draw the figure again at new limits"
    );
    let verdict = std::fs::read_to_string(dir.join("result.txt")).expect("result.txt");
    assert_eq!(verdict.trim(), "changed");
    let _ = std::fs::remove_dir_all(&dir);
}
