//! GPUI window backend: the rendered figure in a native window.
//!
//! The renderer stays the source of truth: `show` encodes the figure to PNG
//! once and the window displays those bytes, so what the window shows is the
//! image `savefig` writes.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use super::ShowError;
use gpui::{
    div, img, px, size, App, AppContext, Bounds, Context, Image, ImageFormat, IntoElement,
    ParentElement, QuitMode, Render, Styled, Window, WindowBounds, WindowOptions,
};

/// Window title shown by the platform.
const TITLE: &str = "Matplotvite";

/// The window's root view: the figure image, with a small margin.
struct FigureView {
    image: Arc<Image>,
}

impl Render for FigureView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p(px(8.0))
            .child(img(self.image.clone()).size_full())
    }
}

/// Whether a display server is reachable, so `show` fails fast instead of
/// waiting for a window that can never open (a headless server or CI job).
/// Linux can run without one; macOS and Windows always have a window session.
fn has_display() -> bool {
    !cfg!(target_os = "linux")
        || std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var_os("DISPLAY").is_some()
}

/// Build the app on the platform crate for this target. The `gpui_platform`
/// selector is avoided on purpose: it also depends on the wasm backend, whose
/// `unicode-properties =0.1.3` pin would change the default build.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn application() -> Result<gpui::Application, ShowError> {
    Ok(gpui::Application::with_platform(
        gpui_platform_linux::current_platform(false),
    ))
}

#[cfg(target_os = "macos")]
fn application() -> Result<gpui::Application, ShowError> {
    Ok(gpui::Application::with_platform(Rc::new(
        gpui_platform_macos::MacPlatform::new(false),
    )))
}

#[cfg(target_os = "windows")]
fn application() -> Result<gpui::Application, ShowError> {
    let platform = gpui_platform_windows::WindowsPlatform::new(false).map_err(|error| {
        ShowError::Window(format!("could not start the window platform: {error}"))
    })?;
    Ok(gpui::Application::with_platform(Rc::new(platform)))
}

/// Show `png` in a GPUI window sized to the figure and block until it closes.
pub(super) fn show_png(width: u32, height: u32, png: &[u8]) -> Result<(), ShowError> {
    if !has_display() {
        return Err(ShowError::Window(
            "no display server; set DISPLAY or WAYLAND_DISPLAY to open a figure window".to_string(),
        ));
    }
    let image = Arc::new(Image::from_bytes(ImageFormat::Png, png.to_vec()));
    // Cap the window so a large figure still fits on a typical screen.
    let width = width.clamp(1, 1440) as f32;
    let height = height.clamp(1, 900) as f32;
    // `run` takes a `'static` closure and only returns after the last window
    // closes, so the failure slot is shared instead of borrowed.
    let failure: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let slot = Rc::clone(&failure);
    application()?
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            };
            let opened = cx.open_window(options, move |window, cx| {
                window.set_window_title(TITLE);
                cx.new(|_cx| FigureView {
                    image: image.clone(),
                })
            });
            // Opening a window is a task; record a failure and stop the loop so
            // `show` never waits for a window that does not exist.
            cx.spawn(async move |cx| {
                if let Err(error) = opened.await {
                    *slot.borrow_mut() = Some(error.to_string());
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
    let message = failure.borrow_mut().take();
    match message {
        Some(message) => Err(ShowError::Window(format!(
            "could not open the figure window: {message}"
        ))),
        None => Ok(()),
    }
}
