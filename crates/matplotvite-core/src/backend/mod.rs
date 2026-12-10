//! Window backend behind `show`.
//!
//! `show` keeps the figure in a session and hands it to a window backend.
//! Only the GPUI backend exists, and it stays behind the `gpui` feature so the
//! default build links no GUI toolkit.

use std::fmt;

#[cfg(feature = "gpui")]
mod gpui;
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
                "this build has no window backend; rebuild with `--features gpui` to use show()",
            ),
            Self::Window(message) => f.write_str(message),
        }
    }
}

/// Whether this build can open a window.
pub fn has_window_backend() -> bool {
    cfg!(feature = "gpui")
}

/// Show an interactive session: the window re-renders the figure when the view
/// changes. The session is built only when a backend exists, so a build without
/// one neither copies the panels nor measures the layout.
#[cfg(feature = "gpui")]
pub fn show_figure(session: impl FnOnce() -> Session) -> Result<(), ShowError> {
    gpui::show_session(session())
}

/// Report that this build has no window backend, without building a session.
#[cfg(not(feature = "gpui"))]
pub fn show_figure(_session: impl FnOnce() -> Session) -> Result<(), ShowError> {
    Err(ShowError::NoBackend)
}
