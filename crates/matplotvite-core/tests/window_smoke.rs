//! Headless test for the real window: each gesture must move or restore the image.
//!
//! The window opens through the GPUI backend, so the test needs a display. CI
//! runs it under Xvfb; a machine without one skips it. The backend's test hook
//! (`MATPLOTVITE_TEST_WINDOW`) sends a wheel step, a drag, Ctrl+S, a
//! double-click, an arrow key and the plus key, saves the frame after each one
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
fn the_window_gestures_change_and_restore_the_image() {
    if cfg!(target_os = "linux")
        && std::env::var_os("DISPLAY").is_none()
        && std::env::var_os("WAYLAND_DISPLAY").is_none()
    {
        eprintln!("no display server; skipping the window test");
        return;
    }
    let dir = std::env::temp_dir().join(format!("matplotvite-window-{}", std::process::id()));
    // A process id can repeat, so start from an empty directory: Ctrl+S picks
    // the next free name, and a leftover save would hide which file is new.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create the output directory");
    std::env::set_var("MATPLOTVITE_TEST_WINDOW", &dir);
    // Ctrl+S saves to the working directory, so point it at the test directory.
    let previous = std::env::current_dir().expect("the working directory");
    std::env::set_current_dir(&dir).expect("enter the output directory");

    let options = RenderOptions {
        format: "png".to_string(),
        dpi: 100.0,
        ..Default::default()
    };
    show_figure(|| Session::new((320, 240), (1, 1), vec![panel()], options))
        .expect("open the window");
    std::env::set_current_dir(&previous).expect("leave the output directory");

    let read = |name: &str| {
        std::fs::read(dir.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
    };
    let before = read("before.png");
    let zoomed = read("zoom.png");
    let panned = read("pan.png");
    let reset = read("reset.png");
    let key_panned = read("key-pan.png");
    let key_zoomed = read("key-zoom.png");
    for (name, bytes) in [
        ("before", &before),
        ("zoom", &zoomed),
        ("pan", &panned),
        ("reset", &reset),
        ("key-pan", &key_panned),
        ("key-zoom", &key_zoomed),
    ] {
        assert!(bytes.starts_with(b"\x89PNG"), "{name} is a PNG");
    }
    assert_ne!(
        before, zoomed,
        "a wheel step must draw the figure again at new limits"
    );
    assert_ne!(
        zoomed, panned,
        "a drag must draw the figure again at shifted limits"
    );
    assert_eq!(
        reset, before,
        "a double-click must restore the autoscaled frame"
    );
    assert_ne!(reset, key_panned, "an arrow key must pan the view");
    assert_ne!(key_panned, key_zoomed, "the plus key must zoom the view");
    let saved = read("matplotvite-figure.png");
    assert_eq!(
        saved, panned,
        "Ctrl+S must save the frame at the current limits"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
