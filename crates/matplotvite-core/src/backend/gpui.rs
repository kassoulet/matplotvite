//! GPUI window backend: the rendered figure in a native window.
//!
//! The renderer stays the source of truth: the window displays the same PNG
//! bytes `savefig` writes, and a session draws a new frame in place.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use super::{Axes, Session, ShowError};
use gpui::{
    div, img, point, px, size, App, AppContext, Bounds, Context, Entity, FocusHandle, Image,
    ImageFormat, InteractiveElement, IntoElement, KeyDownEvent, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, PlatformInput, Point,
    QuitMode, Render, ScrollDelta, ScrollEvent, ScrollSource, Styled, TouchPhase, Window,
    WindowBounds, WindowOptions,
};

/// Window title shown by the platform.
const TITLE: &str = "Matplotvite";

/// A drag in progress, in figure pixels.
struct Drag {
    /// Where the button went down, so the panel is chosen at the press point.
    start: (f64, f64),
    /// The previous pointer position, for the next step's delta.
    last: (f64, f64),
}

/// The interactive view: the figure, drawn again whenever a gesture changes
/// the limits.
///
/// The pointer maps to figure pixels through `scale`, then to data through the
/// panel layout the session measured, so the point under the cursor stays put.
struct SessionView {
    image: Arc<Image>,
    session: Session,
    /// Figure pixels per window pixel.
    scale: f64,
    focus: FocusHandle,
    drag: Option<Drag>,
}

impl SessionView {
    /// A window position in figure pixels.
    fn point(&self, position: Point<Pixels>) -> (f64, f64) {
        (
            f32::from(position.x) as f64 * self.scale,
            f32::from(position.y) as f64 * self.scale,
        )
    }

    /// Draw the figure again at its current limits and swap the image.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Ok(png) = self.session.frame() else {
            return;
        };
        self.image = Arc::new(Image::from_bytes(ImageFormat::Png, png));
        cx.notify();
    }
}

impl Render for SessionView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                if event.keystroke.key.eq_ignore_ascii_case("home") && this.session.reset() {
                    this.refresh(cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                    let (x, y) = this.point(event.position);
                    // A double-click is also a mouse-down; reset instead of
                    // starting a drag.
                    if event.click_count >= 2 {
                        this.drag = None;
                        if this.session.reset_at(x, y) {
                            this.refresh(cx);
                        }
                        return;
                    }
                    this.drag = Some(Drag {
                        start: (x, y),
                        last: (x, y),
                    });
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
                let (x, y) = this.point(event.position);
                let Some(drag) = this.drag.as_mut() else {
                    return;
                };
                let (dx, dy) = (x - drag.last.0, y - drag.last.1);
                drag.last = (x, y);
                let (start_x, start_y) = drag.start;
                // Moving across a panel gap keeps moving the panel the drag
                // started on, because the lookup uses the press point.
                if this.session.pan(start_x, start_y, dx, dy) {
                    this.refresh(cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseUpEvent, _window, _cx| {
                    this.drag = None;
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
                // A wheel notch arrives as lines on some platforms and pixels on
                // others; 40 px of travel is one notch either way.
                let delta = f32::from(event.delta.pixel_delta(px(40.0)).y) / 40.0;
                if delta == 0.0 {
                    return;
                }
                let factor = 1.2f64.powf(delta as f64);
                let (x, y) = this.point(event.position);
                let axes = if event.modifiers.shift {
                    Axes::X
                } else if event.modifiers.control {
                    Axes::Y
                } else {
                    Axes::Both
                };
                if this.session.zoom_axes(x, y, factor, axes) {
                    this.refresh(cx);
                }
            }))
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

/// Test hook: when `MATPLOTVITE_TEST_WINDOW` names a directory, the window saves
/// its first frame, sends one wheel step at its centre, saves the frame after
/// it, writes `result.txt` and closes, so a headless test can compare the two
/// images.
fn test_window_dir() -> Option<PathBuf> {
    std::env::var_os("MATPLOTVITE_TEST_WINDOW").map(PathBuf::from)
}

/// Fail fast when no display server can open a window (a headless server or
/// CI job) instead of waiting for a window that can never open.
fn require_display() -> Result<(), ShowError> {
    if has_display() {
        Ok(())
    } else {
        Err(ShowError::Window(
            "no display server; set DISPLAY or WAYLAND_DISPLAY to open a figure window".to_string(),
        ))
    }
}

/// Window size for a figure, capped so a large figure still fits on screen.
fn window_size(width: u32, height: u32) -> (f32, f32) {
    (width.clamp(1, 1440) as f32, height.clamp(1, 900) as f32)
}

/// Open one window and block until it closes.
fn run_window<V: Render + 'static>(
    width: f32,
    height: f32,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Result<(), ShowError> {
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
                build(window, cx)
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

/// Show an interactive session in a window.
///
/// The window starts at the figure's size, capped to fit a typical screen, and
/// blocks until it closes. The wheel zooms about the pointer and the figure is
/// drawn again inside the running window.
pub(super) fn show_session(session: Session) -> Result<(), ShowError> {
    require_display()?;
    let (width, height) = session.size();
    // Draw the first frame before the window exists so a render error is
    // reported instead of an empty window.
    let png = session
        .frame()
        .map_err(|error| ShowError::Window(error.into_message()))?;
    let (window_width, window_height) = window_size(width, height);
    let scale = width as f64 / window_width as f64;
    run_window(window_width, window_height, move |window, cx| {
        let view = cx.new(|cx| SessionView {
            image: Arc::new(Image::from_bytes(ImageFormat::Png, png)),
            session,
            scale,
            focus: cx.focus_handle(),
            drag: None,
        });
        // Home resets the view, so the window needs the keyboard.
        let focus = view.read(cx).focus.clone();
        focus.focus(window, cx);
        if let Some(dir) = test_window_dir() {
            let view = view.clone();
            // Two frames: the first draws the scene so the scroll can hit the
            // figure, the second sends the wheel step and closes the window.
            window.on_next_frame(move |window, _cx| {
                window.on_next_frame(move |window, cx| {
                    let before = view.read(cx).image.bytes.clone();
                    window.dispatch_event(
                        PlatformInput::Scroll(ScrollEvent {
                            position: window.viewport_size().center(),
                            // 40 px is one wheel notch in the scroll handler.
                            delta: ScrollDelta::Pixels(point(px(0.0), px(40.0))),
                            modifiers: Modifiers::none(),
                            touch_phase: TouchPhase::Moved,
                            source: ScrollSource::Pointer,
                        }),
                        cx,
                    );
                    let after = view.read(cx).image.bytes.clone();
                    let _ = std::fs::write(dir.join("before.png"), &before);
                    let _ = std::fs::write(dir.join("after.png"), &after);
                    let verdict = if before == after { "same" } else { "changed" };
                    let _ = std::fs::write(dir.join("result.txt"), verdict);
                    cx.quit();
                });
            });
        }
        view
    })
}
