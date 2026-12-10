//! Window backend behind `show`.
//!
//! `show` renders a figure to PNG and hands the bytes to a window backend.
//! Only the GPUI backend exists, and it stays behind the `gpui` feature so the
//! default build links no GUI toolkit.

use std::fmt;

#[cfg(feature = "gpui")]
mod gpui;
mod session;

pub use session::Session;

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

/// Show a rendered figure of `width` by `height` pixels in a window.
#[cfg(feature = "gpui")]
pub fn show_png(width: u32, height: u32, png: &[u8]) -> Result<(), ShowError> {
    gpui::show_png(width, height, png)
}

/// Report that this build has no window backend.
#[cfg(not(feature = "gpui"))]
pub fn show_png(_width: u32, _height: u32, _png: &[u8]) -> Result<(), ShowError> {
    Err(ShowError::NoBackend)
}

/// Show an interactive session: the window re-renders the figure when the view
/// changes. Without the `gpui` feature the session is dropped and nothing opens.
#[cfg(feature = "gpui")]
pub fn show_figure(session: Session) -> Result<(), ShowError> {
    gpui::show_session(session)
}

/// Report that this build has no window backend.
#[cfg(not(feature = "gpui"))]
pub fn show_figure(_session: Session) -> Result<(), ShowError> {
    Err(ShowError::NoBackend)
}
