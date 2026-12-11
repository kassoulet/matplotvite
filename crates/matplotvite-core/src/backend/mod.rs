//! Window backend behind `show`.
//!
//! `show` keeps the figure in a session and hands it to a window backend: GPUI
//! or Iced. Both stay behind their own feature, so the default build links no
//! GUI toolkit. A build with both features uses GPUI.

use std::fmt;

#[cfg(any(feature = "gpui", feature = "iced"))]
mod gesture;
#[cfg(feature = "gpui")]
mod gpui;
#[cfg(feature = "iced")]
mod iced;
#[cfg(any(feature = "gpui", feature = "iced"))]
mod save;
mod session;

pub use session::{Axes, Session};

// The platform crates are picked per target in `Cargo.toml`, so there is no
// window backend for any other target.
#[cfg(all(
    feature = "gpui",
    not(any(
        target_os = "linux",
        target_os = "freebsd",
        target_os = "macos",
        target_os = "windows"
    ))
))]
compile_error!("the `gpui` feature opens windows on Linux, FreeBSD, macOS and Windows only");

/// A figure window wider or taller than this is capped, so a large figure
/// still fits on a typical screen.
#[cfg(any(feature = "gpui", feature = "iced"))]
const MAX_WINDOW: (u32, u32) = (1440, 900);

/// Whether a display server is reachable. Linux can run without one; macOS and
/// Windows always have a window session.
#[cfg(any(feature = "gpui", feature = "iced"))]
fn has_display() -> bool {
    !cfg!(target_os = "linux")
        || std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var_os("DISPLAY").is_some()
}

/// Fail fast when no display server can open a window (a headless server or CI
/// job), instead of waiting for a window that can never open.
#[cfg(any(feature = "gpui", feature = "iced"))]
pub(super) fn require_display() -> Result<(), ShowError> {
    if has_display() {
        Ok(())
    } else {
        Err(ShowError::Window(
            "no display server; set DISPLAY or WAYLAND_DISPLAY to open a figure window".to_string(),
        ))
    }
}

/// Height of the button bar at the top of a window, in pixels. Both windows use
/// it, so they look alike.
#[cfg(any(feature = "gpui", feature = "iced"))]
pub(super) const BAR_HEIGHT: f32 = 22.0;

/// Test hook: when `MATPLOTVITE_TEST_WINDOW` names a directory, the window
/// plays a script of gestures, saves the frame after each one and closes, so a
/// headless test can compare the images.
#[cfg(any(feature = "gpui", feature = "iced"))]
pub(super) fn test_window_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("MATPLOTVITE_TEST_WINDOW").map(std::path::PathBuf::from)
}

/// The window size for a figure: its own pixels, capped to [`MAX_WINDOW`].
#[cfg(any(feature = "gpui", feature = "iced"))]
pub(super) fn window_size(width: u32, height: u32) -> (u32, u32) {
    (width.clamp(1, MAX_WINDOW.0), height.clamp(1, MAX_WINDOW.1))
}

/// Why a figure could not be shown in a window.
#[derive(Debug)]
pub enum ShowError {
    /// This build has no window backend.
    NoBackend,
    /// The platform could not open or run the window.
    Window(String),
}

impl fmt::Display for ShowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoBackend => f.write_str(
                "this build has no window backend; rebuild with `--features gpui` or \
                 `--features iced` to use show()",
            ),
            Self::Window(message) => f.write_str(message),
        }
    }
}

/// Whether this build can open a window.
pub fn has_window_backend() -> bool {
    cfg!(any(feature = "gpui", feature = "iced"))
}

/// Show an interactive session: the window re-renders the figure when the view
/// changes. The session is built only when a backend exists, so a build without
/// one neither copies the panels nor measures the layout.
#[cfg(feature = "gpui")]
pub fn show_figure(session: impl FnOnce() -> Session) -> Result<(), ShowError> {
    gpui::show_session(session())
}

/// Show an interactive session in an Iced window, when GPUI is not built in.
#[cfg(all(feature = "iced", not(feature = "gpui")))]
pub fn show_figure(session: impl FnOnce() -> Session) -> Result<(), ShowError> {
    iced::show_session(session())
}

/// Report that this build has no window backend, without building a session.
#[cfg(not(any(feature = "gpui", feature = "iced")))]
pub fn show_figure(_session: impl FnOnce() -> Session) -> Result<(), ShowError> {
    Err(ShowError::NoBackend)
}
