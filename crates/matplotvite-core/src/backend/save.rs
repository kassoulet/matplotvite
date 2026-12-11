//! Where the window backends save the figure.
//!
//! A save writes the figure at its own size, at the limits on screen, and the
//! name's extension picks the format. A name without a known one gets `.png`,
//! so the bytes always match the name.

use std::path::{Path, PathBuf};

use super::Session;

/// The name a save without a file dialog writes, and the name the GPUI dialog
/// suggests.
pub(super) const SAVE_NAME: &str = "matplotvite-figure.png";

/// Write the figure to `path` and return the path it wrote.
///
/// The window follows its size, so saving the window's frame would cut a zoomed
/// detail down with it. The save writes the figure at its own size, at the
/// limits on screen, and the extension picks the format.
pub(super) fn write_frame(session: &Session, path: &Path) -> Result<PathBuf, String> {
    let (path, format) = save_target(path);
    let bytes = session
        .saved_frame_as(format)
        .map_err(|error| error.into_message())?;
    std::fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path)
}

/// The formats a save can write, named by their extension.
const FORMATS: [&str; 5] = ["png", "svg", "pdf", "webp", "eps"];

/// The path a save writes and the format it writes there.
///
/// A known extension picks its format. Any other name gets `.png` appended, so
/// the bytes always match the name and a typo never writes a PNG called `.jpg`.
pub(super) fn save_target(path: &Path) -> (PathBuf, &'static str) {
    let picked = path
        .extension()
        .and_then(|extension| extension.to_str())
        .and_then(|extension| {
            FORMATS
                .iter()
                .copied()
                .find(|format| extension.eq_ignore_ascii_case(format))
        });
    match picked {
        Some(format) => (path.to_path_buf(), format),
        None => {
            let mut name = path.as_os_str().to_owned();
            name.push(".png");
            (PathBuf::from(name), "png")
        }
    }
}

/// Save to `dir` as `matplotvite-figure.png`, or the first free `-N` name.
///
/// This is the fallback for a desktop with no file dialog, and the only save
/// the Iced backend has, so the key still saves and a taken name never hides an
/// earlier save.
pub(super) fn save_frame(session: &Session, dir: &Path) -> Result<PathBuf, String> {
    write_frame(session, &free_save_path(dir))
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

#[cfg(test)]
mod tests {
    use super::save_target;
    use std::path::{Path, PathBuf};

    #[test]
    fn the_save_name_picks_the_format() {
        // A known extension picks its format and keeps the name as typed.
        for (name, format) in [
            ("figure.png", "png"),
            ("figure.svg", "svg"),
            ("figure.PDF", "pdf"),
            ("figure.webp", "webp"),
            ("figure.eps", "eps"),
        ] {
            let (path, picked) = save_target(Path::new(name));
            assert_eq!(path, PathBuf::from(name));
            assert_eq!(picked, format);
        }
        // A missing or unknown extension gets `.png`, so the bytes always
        // match the name.
        for name in ["figure", "figure.jpg", "a.b/figure"] {
            let (path, picked) = save_target(Path::new(name));
            assert_eq!(path, PathBuf::from(format!("{name}.png")));
            assert_eq!(picked, "png");
        }
    }
}
