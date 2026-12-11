//! Window backend behind `show`.
//!
//! `show` keeps the figure in a session and hands it to the Iced window
//! backend. It stays behind the `iced` feature, so the default build links no
//! GUI toolkit.

use std::fmt;

#[cfg(feature = "iced")]
mod gesture;
#[cfg(feature = "iced")]
mod iced;
#[cfg(feature = "iced")]
mod save;
mod session;

pub use session::{Axes, FrameJob, Frames, Session};

/// A figure window wider or taller than this is capped, so a large figure
/// still fits on a typical screen.
#[cfg(feature = "iced")]
const MAX_WINDOW: (u32, u32) = (1440, 900);

/// Whether a display server is reachable. Linux can run without one; macOS and
/// Windows always have a window session.
#[cfg(feature = "iced")]
fn has_display() -> bool {
    !cfg!(target_os = "linux")
        || std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var_os("DISPLAY").is_some()
}

/// Fail fast when no display server can open a window (a headless server or CI
/// job), instead of waiting for a window that can never open.
#[cfg(feature = "iced")]
pub(super) fn require_display() -> Result<(), ShowError> {
    if has_display() {
        Ok(())
    } else {
        Err(ShowError::Window(
            "no display server; set DISPLAY or WAYLAND_DISPLAY to open a figure window".to_string(),
        ))
    }
}

/// Height of the button bar at the top of the window, in pixels.
#[cfg(feature = "iced")]
pub(super) const BAR_HEIGHT: f32 = 22.0;

/// Test hook: when `MATPLOTVITE_TEST_WINDOW` names a directory, the window
/// plays a script of gestures, saves the frame after each one and closes, so a
/// headless test can compare the images.
#[cfg(feature = "iced")]
pub(super) fn test_window_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("MATPLOTVITE_TEST_WINDOW").map(std::path::PathBuf::from)
}

/// The window size for a figure: its own pixels, capped to [`MAX_WINDOW`].
#[cfg(feature = "iced")]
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
                "this build has no window backend; rebuild with `--features iced` to use show()",
            ),
            Self::Window(message) => f.write_str(message),
        }
    }
}

/// Whether this build can open a window.
pub fn has_window_backend() -> bool {
    cfg!(feature = "iced")
}

/// Show an interactive session: the window re-renders the figure when the view
/// changes. The session is built only when a backend exists, so a build without
/// one neither copies the panels nor measures the layout.
#[cfg(feature = "iced")]
pub fn show_figure(session: impl FnOnce() -> Session) -> Result<(), ShowError> {
    iced::show_session(session())
}

/// Report that this build has no window backend, without building a session.
#[cfg(not(feature = "iced"))]
pub fn show_figure(_session: impl FnOnce() -> Session) -> Result<(), ShowError> {
    Err(ShowError::NoBackend)
}
