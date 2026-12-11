//! Where the window saves the figure.
//!
//! A save writes the figure at its own size, at the limits on screen, as a PNG
//! named `matplotvite-figure.png`, or the first free `-N` name.

use std::path::{Path, PathBuf};

use super::Session;

/// The name a save writes.
pub(super) const SAVE_NAME: &str = "matplotvite-figure.png";

/// Save to `dir` as `matplotvite-figure.png`, or the first free `-N` name.
///
/// The window has no file dialog, so this is its only save: the key still
/// saves, and a taken name never hides an earlier save.
pub(super) fn save_frame(session: &Session, dir: &Path) -> Result<PathBuf, String> {
    let path = free_save_path(dir);
    let bytes = session
        .saved_frame_as("png")
        .map_err(|error| error.into_message())?;
    std::fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path)
}

/// `matplotvite-figure.png` in `dir`, or the first free `-N` name.
pub(super) fn free_save_path(dir: &Path) -> PathBuf {
    let mut path = dir.join(SAVE_NAME);
    let mut number = 1;
    while path.exists() {
        path = dir.join(format!("matplotvite-figure-{number}.png"));
        number += 1;
    }
    path
}

/// The directory a save starts in.
pub(super) fn working_dir() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// The one line a window shows after a save, and whether it failed.
pub(super) fn report(outcome: Result<PathBuf, String>) -> (String, bool) {
    match outcome {
        Ok(path) => (format!("Saved {}", path.display()), false),
        Err(error) => (format!("Could not save: {error}"), true),
    }
}
