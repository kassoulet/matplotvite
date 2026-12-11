//! Headless test for the real window: each gesture must move or restore the image.
//!
//! The window opens through the GPUI backend, so the test needs a display. CI
//! runs it under Xvfb; a machine without one skips it. The backend's test hook
//! (`MATPLOTVITE_TEST_WINDOW`) sends a wheel step, a drag, Ctrl+S, a
//! double-click, Home, Shift and Ctrl wheel steps, the arrow keys and plus and
//! minus, resizes the window with a drag still held, presses Ctrl+S again, saves
//! the frame after each step and closes the window, so `show` returns on its own.

#![cfg(feature = "gpui")]

use matplotvite_core::backend::{show_figure, Session};
use matplotvite_core::color::Color;
use matplotvite_core::fonts::SANS_FAMILY;
use matplotvite_core::model::{AxisSpec, DrawStyle, LineStyle, Panel, RenderOptions, Series};

fn panel(pos: usize) -> Panel {
    Panel {
        pos,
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

/// The pixel size from a PNG header, so a resize can be checked.
fn png_size(bytes: &[u8]) -> (u32, u32) {
    assert_eq!(
        &bytes[12..16],
        &b"IHDR"[..],
        "a PNG starts with an IHDR chunk"
    );
    (
        u32::from_be_bytes(bytes[16..20].try_into().expect("four width bytes")),
        u32::from_be_bytes(bytes[20..24].try_into().expect("four height bytes")),
    )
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
    // Two panels side by side, so Home has to restore more than one: the
    // wheel and the keys use the left panel, the drag uses the right one.
    show_figure(|| Session::new((640, 300), (1, 2), vec![panel(0), panel(1)], options))
        .expect("open the window");
    std::env::set_current_dir(&previous).expect("leave the output directory");

    let read = |name: &str| {
        std::fs::read(dir.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
    };
    let before = read("before.png");
    let tool_zoomed = read("toolbar-zoom.png");
    let tool_home = read("toolbar-home.png");
    let zoomed = read("zoom.png");
    let panned = read("pan.png");
    let reset = read("reset.png");
    let home = read("home.png");
    let shift_zoomed = read("shift-zoom.png");
    let ctrl_zoomed = read("ctrl-zoom.png");
    let key_panned = read("key-pan.png");
    let key_zoomed = read("key-zoom.png");
    let key_unzoomed = read("key-unzoom.png");
    let key_left = read("key-left.png");
    let key_up = read("key-up.png");
    let key_downed = read("key-down.png");
    let resized = read("resize.png");
    let drag_hold = read("drag-hold.png");
    let drag_step = read("drag-step.png");
    for (name, bytes) in [
        ("before", &before),
        ("toolbar-zoom", &tool_zoomed),
        ("toolbar-home", &tool_home),
        ("zoom", &zoomed),
        ("pan", &panned),
        ("reset", &reset),
        ("home", &home),
        ("shift-zoom", &shift_zoomed),
        ("ctrl-zoom", &ctrl_zoomed),
        ("key-pan", &key_panned),
        ("key-zoom", &key_zoomed),
        ("key-unzoom", &key_unzoomed),
        ("key-left", &key_left),
        ("key-up", &key_up),
        ("key-down", &key_downed),
        ("resize", &resized),
        ("drag-hold", &drag_hold),
        ("drag-step", &drag_step),
    ] {
        assert!(bytes.starts_with(b"\x89PNG"), "{name} is a PNG");
    }
    assert_eq!(
        png_size(&before),
        (640, 300),
        "the figure starts at its size"
    );
    assert_ne!(
        tool_zoomed, before,
        "the Zoom button must turn a drag into a zoom to the box"
    );
    assert_eq!(
        tool_home, before,
        "the Home button must restore every panel"
    );
    assert_ne!(
        before, zoomed,
        "a wheel step must draw the figure again at new limits"
    );
    assert_ne!(
        zoomed, panned,
        "a drag must draw the figure again at shifted limits"
    );
    assert_ne!(
        reset, before,
        "a double-click must restore only the panel under the pointer"
    );
    assert_eq!(
        home, before,
        "Home must restore every panel after a zoom and a pan"
    );
    assert_ne!(
        shift_zoomed, before,
        "Shift and the wheel must zoom the left panel's x axis"
    );
    assert_ne!(
        ctrl_zoomed, before,
        "Ctrl and the wheel must zoom the left panel's y axis"
    );
    assert_ne!(
        ctrl_zoomed, shift_zoomed,
        "each modifier must move a different axis"
    );
    assert_ne!(home, key_panned, "an arrow key must pan the view");
    assert_ne!(key_panned, key_zoomed, "the plus key must zoom the view");
    assert_ne!(key_zoomed, key_unzoomed, "the minus key must zoom out");
    assert_ne!(key_unzoomed, key_left, "the left key must pan the view");
    assert_ne!(key_left, key_up, "the up key must pan the view");
    assert_ne!(key_up, key_downed, "the down key must pan the view");
    assert_eq!(
        png_size(&resized),
        (400, 300),
        "a resize must draw the figure at the window's new size"
    );
    // The pointer was held past the new right edge, so the view clamps it
    // there: moving back to that edge is a zero-length move and draws nothing.
    assert_eq!(
        drag_hold, resized,
        "a drag held through a resize must not jump"
    );
    assert_ne!(
        drag_step, resized,
        "the held drag must still pan after the resize"
    );
    let saved = read("matplotvite-figure.png");
    assert_eq!(
        saved, panned,
        "Ctrl+S must save the frame at the current limits"
    );
    // The hook presses Ctrl+S a second time, after the window shrank and Home
    // reset every panel, so the save must write the whole figure at autoscale.
    let saved_after_resize = read("matplotvite-figure-1.png");
    assert_eq!(
        png_size(&saved_after_resize),
        (640, 300),
        "Ctrl+S must save the figure at its own size, not the window's"
    );
    assert_eq!(
        saved_after_resize, before,
        "the saved figure must show the limits on screen"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
