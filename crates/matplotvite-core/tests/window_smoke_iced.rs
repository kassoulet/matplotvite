//! Headless test for the Iced window: each gesture must move or restore the image.
//!
//! The window opens through the Iced backend, so the test needs a display. CI
//! runs it under Xvfb; a machine without one skips it. The backend's test hook
//! (`MATPLOTVITE_TEST_WINDOW`) sends a wheel step, a drag, Home, an arrow key
//! and the plus key, presses Ctrl+S and resizes the window, saves the frame
//! after each step and closes the window, so `show` returns on its own.
//!
//! This target is a plain binary (`harness = false` in `Cargo.toml`), because
//! winit panics when it creates its event loop outside the main thread, and a
//! `#[test]` runs on a thread of its own.

fn main() {
    #[cfg(feature = "iced")]
    iced_window::run();
    #[cfg(not(feature = "iced"))]
    eprintln!("the `iced` feature is off; skipping the Iced window test");
}

#[cfg(feature = "iced")]
mod iced_window {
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

    /// The pixel size from a PNG header, so the figure size can be checked.
    fn png_size(bytes: &[u8]) -> (u32, u32) {
        assert_eq!(
            &bytes[12..16],
            &b"IHDR"[..],
            "a PNG starts with an IHDR chunk"
        );
        (
            u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
            u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]),
        )
    }

    pub fn run() {
        if cfg!(target_os = "linux")
            && std::env::var_os("DISPLAY").is_none()
            && std::env::var_os("WAYLAND_DISPLAY").is_none()
        {
            eprintln!("no display server; skipping the Iced window test");
            return;
        }
        let dir =
            std::env::temp_dir().join(format!("matplotvite-iced-window-{}", std::process::id()));
        // A process id can repeat, so start from an empty directory: Ctrl+S
        // picks the next free name, and a leftover save would hide which file
        // is new.
        let _ = std::fs::remove_dir_all(&dir);
        let Ok(()) = std::fs::create_dir_all(&dir) else {
            panic!("cannot make {}", dir.display());
        };
        std::env::set_var("MATPLOTVITE_TEST_WINDOW", &dir);
        // Ctrl+S saves to the working directory, so point it at the test
        // directory.
        let Ok(previous) = std::env::current_dir() else {
            panic!("cannot read the working directory");
        };
        let Ok(()) = std::env::set_current_dir(&dir) else {
            panic!("cannot enter {}", dir.display());
        };

        let options = RenderOptions {
            format: "png".to_string(),
            dpi: 100.0,
            ..Default::default()
        };
        // Two panels side by side, so Home has to restore more than one: the
        // wheel and the keys use the left panel, the drag uses the right one.
        let opened =
            show_figure(|| Session::new((640, 300), (1, 2), vec![panel(0), panel(1)], options));
        let _ = std::env::set_current_dir(&previous);
        if let Err(error) = opened {
            panic!("open the window: {error}");
        }

        let read = |name: &str| {
            std::fs::read(dir.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
        };
        let before = read("before.png");
        let zoomed = read("zoom.png");
        let panned = read("pan.png");
        let home = read("home.png");
        let key_panned = read("key-pan.png");
        let key_zoomed = read("key-zoom.png");
        let resized = read("resize.png");
        for (name, bytes) in [
            ("before", &before),
            ("zoom", &zoomed),
            ("pan", &panned),
            ("home", &home),
            ("key-pan", &key_panned),
            ("key-zoom", &key_zoomed),
            ("resize", &resized),
        ] {
            assert!(bytes.starts_with(b"\x89PNG"), "{name} is a PNG");
        }
        // The window draws at the screen's pixels, so every frame doubles on a
        // 2x screen. The checks take the scale from the first frame.
        let (width, height) = png_size(&before);
        let scale = width / 640;
        assert_eq!(
            (width, height),
            (640 * scale, 300 * scale),
            "the figure starts at its size, without the bar"
        );
        assert_ne!(
            before, zoomed,
            "a wheel step must draw the figure again at new limits"
        );
        assert_ne!(
            zoomed, panned,
            "a drag must draw the figure again at shifted limits"
        );
        assert_eq!(
            home, before,
            "Home must restore every panel after a zoom and a pan"
        );
        assert_ne!(home, key_panned, "an arrow key must pan the view");
        assert_ne!(key_panned, key_zoomed, "the plus key must zoom the view");
        assert_eq!(
            png_size(&resized),
            (400 * scale, 252 * scale),
            "a resize must draw the figure at the window's new size, under the title bar and bar"
        );
        let saved = read("matplotvite-figure.png");
        assert_eq!(
            png_size(&saved),
            (640 * scale, 300 * scale),
            "Ctrl+S must save the figure at its own size, not the window's"
        );
        assert_eq!(
            saved, key_zoomed,
            "Ctrl+S must save the frame at the current limits"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
