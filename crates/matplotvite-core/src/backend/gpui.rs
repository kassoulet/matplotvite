//! GPUI window backend: the rendered figure in a native window.
//!
//! The renderer stays the source of truth: the window displays the same PNG
//! bytes `savefig` writes, and a session draws a new frame in place.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use super::{Axes, Session, ShowError};
use gpui::{
    div, img, point, px, size, App, AppContext, Bounds, Context, Entity, FocusHandle, Image,
    ImageFormat, InteractiveElement, IntoElement, KeyDownEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, PlatformInput, Point,
    QuitMode, Render, ScrollDelta, ScrollEvent, ScrollSource, Styled, TouchPhase, Window,
    WindowBounds, WindowOptions,
};

/// Window title shown by the platform.
const TITLE: &str = "Matplotvite";

/// The size the test hook resizes the window to, so a test can check that the
/// figure is drawn again at the window's own size.
const TEST_RESIZE: (u32, u32) = (400, 300);

/// Frames the test hook waits for the platform to report the new window size.
const TEST_RESIZE_FRAMES: u32 = 60;

/// A drag in progress, in figure pixels.
struct Drag {
    /// Where the button went down, so the panel is chosen at the press point.
    start: (f64, f64),
    /// The previous pointer position, for the next step's delta.
    last: (f64, f64),
}

/// The interactive view: the figure, drawn again whenever a gesture changes
/// the limits or the window changes its size.
///
/// The figure is drawn at the window's own size, so a window position is also
/// a figure pixel. The point under the cursor stays put through the panel
/// layout the session measured. A keyboard gesture uses the last pointer
/// position, so a key and the wheel move the same panel.
struct SessionView {
    image: Arc<Image>,
    session: Session,
    /// The last pointer position in figure pixels.
    cursor: (f64, f64),
    focus: FocusHandle,
    drag: Option<Drag>,
}

impl SessionView {
    /// A window position in figure pixels; the figure has the window's size.
    fn point(&self, position: Point<Pixels>) -> (f64, f64) {
        (f32::from(position.x) as f64, f32::from(position.y) as f64)
    }

    /// Follow the window when it is resized.
    ///
    /// The figure is drawn again at the window's own size, so the image is
    /// never stretched and the pointer keeps mapping to the same data point.
    fn fit(&mut self, window: &mut Window) {
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width).round();
        let height = f32::from(viewport.height).round();
        // A window reports a zero size while it is minimised.
        if width < 1.0 || height < 1.0 {
            return;
        }
        if !self.session.resize(width as u32, height as u32) {
            return;
        }
        // Keep the pointer inside the figure, so a key still finds a panel.
        self.cursor = (
            self.cursor.0.min(width as f64),
            self.cursor.1.min(height as f64),
        );
        // Keep the last frame when the new size cannot be drawn.
        if let Ok(png) = self.session.frame() {
            self.image = Arc::new(Image::from_bytes(ImageFormat::Png, png));
        }
    }

    /// Draw the figure again at its current limits and swap the image.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Ok(png) = self.session.frame() else {
            return;
        };
        self.image = Arc::new(Image::from_bytes(ImageFormat::Png, png));
        cx.notify();
    }

    /// Pan or zoom with a key, about the panel under the pointer.
    ///
    /// The arrows move the view in their own direction, so Right shows the
    /// data to the right. One press moves a tenth of the figure. Plus and
    /// minus zoom about the pointer by the same step as one wheel notch.
    fn key_gesture(&mut self, key: &str, cx: &mut Context<Self>) {
        let (x, y) = self.cursor;
        let zoom = match key {
            "+" | "=" | "add" => Some(1.2),
            "-" | "_" | "subtract" => Some(1.0 / 1.2),
            _ => None,
        };
        if let Some(factor) = zoom {
            if self.session.zoom_axes(x, y, factor, Axes::Both) {
                self.refresh(cx);
            }
            return;
        }
        let (width, height) = self.session.size();
        let (step_x, step_y) = (width as f64 * 0.1, height as f64 * 0.1);
        let (dx, dy) = match key {
            // The view moves with the arrow, not the content.
            "right" => (-step_x, 0.0),
            "left" => (step_x, 0.0),
            "up" => (0.0, -step_y),
            "down" => (0.0, step_y),
            _ => return,
        };
        if self.session.pan(x, y, dx, dy) {
            self.refresh(cx);
        }
    }
}

/// Save the figure at its own size and the session's current limits, and return
/// the path.
///
/// The window follows its size, so saving the window's frame would cut a zoomed
/// detail down with it. The figure keeps its detail. The window has no file
/// dialog, so the frame goes to the working directory as
/// `matplotvite-figure.png`; a taken name gets a number instead, so an earlier
/// save is never overwritten.
fn save_frame(session: &Session, dir: &Path) -> Result<PathBuf, String> {
    let png = session
        .saved_frame()
        .map_err(|error| error.into_message())?;
    let path = free_save_path(dir);
    std::fs::write(&path, png).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path)
}

/// `matplotvite-figure.png` in `dir`, or the first free `-N` name.
fn free_save_path(dir: &Path) -> PathBuf {
    let mut path = dir.join("matplotvite-figure.png");
    let mut number = 1;
    while path.exists() {
        path = dir.join(format!("matplotvite-figure-{number}.png"));
        number += 1;
    }
    path
}

impl Render for SessionView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.fit(window);
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let keystroke = &event.keystroke;
                if keystroke.key.eq_ignore_ascii_case("home") {
                    if this.session.reset() {
                        this.refresh(cx);
                    }
                } else if keystroke.key.eq_ignore_ascii_case("s")
                    && keystroke.modifiers.secondary(cx)
                {
                    // Ctrl+S saves on Linux and Windows, Cmd+S on macOS.
                    let dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                    match save_frame(&this.session, &dir) {
                        Ok(path) => {
                            window.set_window_title(&format!("{TITLE} — saved {}", path.display()));
                        }
                        Err(error) => {
                            window.set_window_title(&format!("{TITLE} — could not save: {error}"));
                        }
                    }
                } else if !keystroke.modifiers.control
                    && !keystroke.modifiers.platform
                    && !keystroke.modifiers.alt
                {
                    // Plain arrows and plus/minus leave shortcuts to their owners.
                    this.key_gesture(&keystroke.key, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                    let (x, y) = this.point(event.position);
                    this.cursor = (x, y);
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
                this.cursor = (x, y);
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
                this.cursor = (x, y);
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
/// the frame after each gesture (a wheel step, a drag, a double-click, Home, an
/// arrow key and the plus key), resizes itself, presses Ctrl+S again and closes,
/// so a headless test can compare the images.
fn test_window_dir() -> Option<PathBuf> {
    std::env::var_os("MATPLOTVITE_TEST_WINDOW").map(PathBuf::from)
}

/// A key press for the test hook: the key name and its modifiers.
fn key_down(key: &str, modifiers: Modifiers) -> PlatformInput {
    PlatformInput::KeyDown(KeyDownEvent {
        keystroke: Keystroke {
            modifiers,
            key: key.to_string(),
            key_char: Some(key.to_string()),
        },
        is_held: false,
        prefer_character_input: false,
    })
}

/// The frame the view shows now, as the bytes of its PNG.
fn frame(view: &Entity<SessionView>, cx: &mut App) -> Vec<u8> {
    view.read(cx).image.bytes.clone()
}

/// Save the current frame as `name.png` and close the window.
fn save_and_quit(view: &Entity<SessionView>, cx: &mut App, dir: &Path, name: &str) {
    let png = frame(view, cx);
    let _ = std::fs::write(dir.join(format!("{name}.png")), png);
    cx.quit();
}

/// Wait until the window reports the new size, then save the frame it draws at
/// that size and close the window.
///
/// The platform reports a resize on a later event, and the figure is drawn
/// again on the frame after that, so a fixed number of frames would be a
/// guess. Each frame checks the viewport and asks for one more frame instead.
fn wait_for_resize(
    view: Entity<SessionView>,
    window: &mut Window,
    cx: &mut App,
    dir: PathBuf,
    frames_left: u32,
) {
    let viewport = window.viewport_size();
    let now = (
        f32::from(viewport.width).round() as u32,
        f32::from(viewport.height).round() as u32,
    );
    let (want_width, want_height) = TEST_RESIZE;
    if now == (want_width, want_height) {
        // The next render lays the figure out at this size, so save after it.
        window.on_next_frame(move |window, cx| {
            // The save writes the figure's own size, not the window's.
            window.dispatch_event(
                key_down(
                    "s",
                    Modifiers {
                        control: true,
                        ..Modifiers::default()
                    },
                ),
                cx,
            );
            save_and_quit(&view, cx, &dir, "resize");
        });
        return;
    }
    if frames_left == 0 {
        eprintln!(
            "the window stayed at {:?}, not {want_width}x{want_height}",
            now
        );
        save_and_quit(&view, cx, &dir, "resize");
        return;
    }
    window.on_next_frame(move |window, cx| wait_for_resize(view, window, cx, dir, frames_left - 1));
}

/// Play the test gestures on a window and record what each one drew.
///
/// The wheel step must change the frame, the drag must change it again, Ctrl+S
/// must write the panned frame to the working directory, and the double-click
/// must restore the panel under the pointer, because it returns that panel to
/// autoscale. Home then restores every panel, so its frame equals the first
/// one. An arrow key must pan and the plus key must zoom, with no wheel. The
/// last frame must be drawn at the window's new size after a resize.
fn drive_test_gestures(view: Entity<SessionView>, window: &mut Window, cx: &mut App, dir: &Path) {
    let viewport = window.viewport_size();
    let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
    // Two panels side by side: the wheel and the keys use the left one, the
    // drag uses the right one, so Home has to restore both.
    let left = point(px(width / 4.0), px(height / 2.0));
    let right = point(px(width * 3.0 / 4.0), px(height / 2.0));
    let before = frame(&view, cx);

    // One wheel notch on the left panel zooms both of its axes.
    window.dispatch_event(
        PlatformInput::Scroll(ScrollEvent {
            position: left,
            delta: ScrollDelta::Pixels(point(px(0.0), px(40.0))),
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        }),
        cx,
    );
    let zoomed = frame(&view, cx);

    // A 40 px drag on the right panel moves its content with the pointer.
    let start = point(right.x - px(20.0), right.y);
    let end = point(right.x + px(20.0), right.y);
    window.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: start,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        }),
        cx,
    );
    window.dispatch_event(
        PlatformInput::MouseMove(MouseMoveEvent {
            position: end,
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::none(),
        }),
        cx,
    );
    window.dispatch_event(
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: end,
            modifiers: Modifiers::none(),
            click_count: 1,
        }),
        cx,
    );
    let panned = frame(&view, cx);

    // Ctrl+S saves the figure at its own size with these limits.
    window.dispatch_event(
        key_down(
            "s",
            Modifiers {
                control: true,
                ..Modifiers::default()
            },
        ),
        cx,
    );

    // A double-click on the left panel resets only that panel to autoscale.
    window.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: left,
            modifiers: Modifiers::none(),
            click_count: 2,
            first_mouse: false,
        }),
        cx,
    );
    let reset = frame(&view, cx);

    // Home restores every panel, so the frame returns to autoscale.
    window.dispatch_event(key_down("home", Modifiers::none()), cx);
    let home = frame(&view, cx);

    // The keyboard moves the view without a wheel: Right pans, plus zooms.
    window.dispatch_event(key_down("right", Modifiers::none()), cx);
    let key_panned = frame(&view, cx);
    window.dispatch_event(key_down("+", Modifiers::none()), cx);
    let key_zoomed = frame(&view, cx);

    for (name, bytes) in [
        ("before", &before),
        ("zoom", &zoomed),
        ("pan", &panned),
        ("reset", &reset),
        ("home", &home),
        ("key-pan", &key_panned),
        ("key-zoom", &key_zoomed),
    ] {
        let _ = std::fs::write(dir.join(format!("{name}.png")), bytes);
    }

    // The figure follows the window: the last frame is drawn at the new size.
    let (width, height) = TEST_RESIZE;
    window.resize(size(px(width as f32), px(height as f32)));
    wait_for_resize(view, window, cx, dir.to_path_buf(), TEST_RESIZE_FRAMES);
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
/// blocks until it closes. The figure is drawn at the window's size, so a
/// resize lays it out again instead of stretching it. The wheel zooms about
/// the pointer and the figure is drawn again inside the running window; the
/// arrow keys pan and plus and minus zoom. Ctrl+S (Cmd+S on macOS) saves the
/// figure at its own size, at the current limits, to the working directory.
pub(super) fn show_session(mut session: Session) -> Result<(), ShowError> {
    require_display()?;
    let (width, height) = session.size();
    let (window_width, window_height) = window_size(width, height);
    // The figure follows the window, so the first frame is drawn at the window's
    // size. It is drawn before the window exists so a render error is reported
    // instead of an empty window.
    session.resize(window_width as u32, window_height as u32);
    let (cursor_x, cursor_y) = session.size();
    // A keyboard gesture starts at the centre, before the pointer moves.
    let cursor = (cursor_x as f64 / 2.0, cursor_y as f64 / 2.0);
    let png = session
        .frame()
        .map_err(|error| ShowError::Window(error.into_message()))?;
    run_window(window_width, window_height, move |window, cx| {
        let view = cx.new(|cx| SessionView {
            image: Arc::new(Image::from_bytes(ImageFormat::Png, png)),
            session,
            cursor,
            focus: cx.focus_handle(),
            drag: None,
        });
        // Home resets the view, so the window needs the keyboard.
        let focus = view.read(cx).focus.clone();
        focus.focus(window, cx);
        if let Some(dir) = test_window_dir() {
            let view = view.clone();
            // Two frames: the first draws the scene so the gestures can hit the
            // figure, the second plays them and closes the window. The test
            // hook closes the window itself, after the resize has been drawn.
            window.on_next_frame(move |window, _cx| {
                window.on_next_frame(move |window, cx| {
                    drive_test_gestures(view, window, cx, &dir);
                });
            });
        }
        view
    })
}
