//! GPUI window backend: the rendered figure in a native window.
//!
//! The renderer stays the source of truth: the window displays the same PNG
//! bytes `savefig` writes, and a session draws a new frame in place.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use super::save::{self, save_frame, working_dir, write_frame, SAVE_NAME};
use super::{
    gesture, require_display, test_window_dir, window_size, Axes, Session, ShowError, BAR_HEIGHT,
};
use gpui::{
    div, img, point, px, rgb, size, App, AppContext, Bounds, Context, Entity, FocusHandle, Image,
    ImageFormat, InteractiveElement, IntoElement, KeyDownEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, PlatformInput, Point,
    QuitMode, Render, ScrollDelta, ScrollEvent, ScrollSource, Styled, TouchPhase, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions,
};

/// Window title shown by the platform.
const TITLE: &str = "Matplotvite";

/// The figure size the test hook resizes the window to, so a test can check
/// that the figure is drawn again at the window's own size.
const TEST_RESIZE: (u32, u32) = (400, 300);

/// Frames the test hook waits for the platform to report the new window size.
const TEST_RESIZE_FRAMES: u32 = 60;

/// Padding inside the bar, and the height a button draws at. The Iced bar uses
/// the same numbers, so the two bars fit the same buttons in 22 px.
const BAR_PADDING: f32 = 2.0;
const BUTTON_HEIGHT: f32 = 18.0;
/// Gap after a button, which belongs to no button.
const BUTTON_GAP: f32 = 6.0;
/// The bar's buttons, left to right, with the width each one draws.
const BUTTONS: [(&str, f32); 2] = [("Home", 48.0), ("Save", 42.0)];

/// The left edge of button `index` inside the bar.
fn button_left(index: usize) -> f32 {
    BUTTONS
        .iter()
        .take(index)
        .fold(BAR_PADDING, |left, (_, width)| left + width + BUTTON_GAP)
}

/// Whether a window position is on the bar rather than on the figure.
fn on_bar(y: f64) -> bool {
    y < f64::from(BAR_HEIGHT)
}

/// A window position in window pixels, bar included.
fn window_point(position: Point<Pixels>) -> (f64, f64) {
    (f32::from(position.x) as f64, f32::from(position.y) as f64)
}

/// The bar's buttons, from left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToolbarButton {
    Home,
    Save,
}

/// The bar button at a window position, or `None` for the bar itself.
///
/// The buttons sit at fixed places, so a test can click one without a layout
/// pass, and a press on the bar never reaches the figure.
fn bar_button(x: f64, y: f64) -> Option<ToolbarButton> {
    let (top, bottom) = (BAR_PADDING as f64, (BAR_PADDING + BUTTON_HEIGHT) as f64);
    if !(top..bottom).contains(&y) {
        return None;
    }
    (0..BUTTONS.len()).find_map(|index| {
        let left = f64::from(button_left(index));
        let inside = (left..left + f64::from(BUTTONS.get(index)?.1)).contains(&x);
        // The first button is Home and the second runs Save.
        inside.then_some(if index == 0 {
            ToolbarButton::Home
        } else {
            ToolbarButton::Save
        })
    })
}

/// One bar button, drawn at the place [`bar_button`] tests for.
fn button(index: usize) -> impl IntoElement {
    let (label, width) = BUTTONS.get(index).copied().unwrap_or_default();
    div()
        .absolute()
        .left(px(button_left(index)))
        .top(px(BAR_PADDING))
        .w(px(width))
        .h(px(BUTTON_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .rounded_sm()
        // The same blue the Iced bar paints its buttons.
        .bg(rgb(0x5865f2))
        .text_color(rgb(0xffffff))
        .text_xs()
        .child(label.to_string())
}

/// What the last save did: one line over the figure, red when it failed.
#[derive(Clone)]
struct Status {
    text: String,
    failed: bool,
}

/// A drag in progress, in figure pixels.
#[derive(Clone, Copy)]
struct Drag {
    /// Where the button went down, so the panel is chosen at the press point.
    start: (f64, f64),
    /// The previous pointer position, for the next step's delta.
    last: (f64, f64),
}

/// The interactive view: the figure, drawn again whenever a gesture changes
/// the limits or the window changes its size.
///
/// The bar takes the top of the window and the figure fills the rest, so a
/// window position maps to a figure pixel minus the bar. The point under the
/// cursor stays put through the panel layout the session measured. A keyboard
/// gesture uses the last pointer position, so a key and the wheel move the
/// same panel.
struct SessionView {
    image: Arc<Image>,
    session: Session,
    /// The last pointer position in figure pixels.
    cursor: (f64, f64),
    focus: FocusHandle,
    drag: Option<Drag>,
    /// The text of the cursor readout, empty when no data sits under the
    /// pointer. The window only repaints when this text changes.
    readout: String,
    /// The last save's path or error, cleared by the next gesture.
    status: Option<Status>,
}

impl SessionView {
    /// A window position in figure pixels; the bar takes the top of the window.
    fn point(&self, position: Point<Pixels>) -> (f64, f64) {
        let (x, y) = window_point(position);
        (x, y - f64::from(BAR_HEIGHT))
    }

    /// Follow the window when it is resized.
    ///
    /// The figure is drawn again at the window's size minus the bar, so the
    /// image is never stretched and the pointer keeps mapping to the same data
    /// point.
    fn fit(&mut self, window: &mut Window) {
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width).round();
        let height = (f32::from(viewport.height) - BAR_HEIGHT).round();
        // A window reports a zero size while it is minimised.
        if width < 1.0 || height < 1.0 {
            return;
        }
        if !self.session.resize(width as u32, height as u32) {
            return;
        }
        // Keep the pointer and the drag inside the figure, so a key still finds
        // a panel and a drag held through the resize does not jump.
        let keep = |(x, y): (f64, f64)| (x.min(width as f64), y.min(height as f64));
        self.cursor = keep(self.cursor);
        if let Some(drag) = self.drag.as_mut() {
            drag.last = keep(drag.last);
        }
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
        // The view moved, so the save report is out of date.
        self.status = None;
        cx.notify();
    }

    /// Ctrl+S: ask where to save, then write the figure there.
    ///
    /// The dialog suggests `matplotvite-figure.png` in the working directory,
    /// and the name's extension picks the format: `png`, `svg`, `pdf`, `webp`
    /// or `eps`. A desktop with no file dialog, and the headless test hook,
    /// write that default name instead, so the key always saves and never
    /// overwrites an earlier save. The window then shows the path it wrote.
    fn save(&mut self, cx: &mut Context<Self>) {
        let dir = working_dir();
        // A headless test cannot answer a dialog, so it takes the default name.
        if test_window_dir().is_some() {
            let outcome = save_frame(&self.session, &dir);
            self.write(outcome, cx);
            return;
        }
        let picked = cx.prompt_for_new_path(&dir, Some(SAVE_NAME));
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            let Some(view) = this.upgrade() else {
                return;
            };
            view.update(cx, |view, cx| match picked {
                Ok(Ok(Some(path))) => {
                    let outcome = write_frame(&view.session, &path);
                    view.write(outcome, cx);
                }
                Ok(Ok(None)) => view.show("Save cancelled", false, cx),
                // No file dialog on this desktop, or the answer was lost: write
                // the free default name, so the key still saves.
                _ => {
                    let outcome = save_frame(&view.session, &dir);
                    view.write(outcome, cx);
                }
            });
        })
        .detach();
    }

    /// Report the outcome of a save over the figure.
    fn write(&mut self, outcome: Result<PathBuf, String>, cx: &mut Context<Self>) {
        let (text, failed) = save::report(outcome);
        self.show(text, failed, cx);
    }

    /// Show one line over the figure until the next gesture.
    fn show(&mut self, text: impl Into<String>, failed: bool, cx: &mut Context<Self>) {
        self.status = Some(Status {
            text: text.into(),
            failed,
        });
        cx.notify();
    }

    /// The bar at the top: the buttons, the readout and the last report.
    ///
    /// It sits above the figure, so it covers no figure pixel, and it takes the
    /// Iced bar's colours and button sizes, so both windows look alike.
    fn bar(&self) -> impl IntoElement {
        let report = self.status.as_ref();
        div()
            .relative()
            .w_full()
            .h(px(BAR_HEIGHT))
            .bg(rgb(0xffffff))
            .child(button(0))
            .child(button(1))
            .child(
                div()
                    .absolute()
                    .left(px(button_left(BUTTONS.len())))
                    .top(px(BAR_PADDING))
                    .h(px(BUTTON_HEIGHT))
                    .flex()
                    .items_center()
                    .gap(px(BUTTON_GAP))
                    .text_xs()
                    .child(div().text_color(rgb(0x4b5563)).child(self.readout.clone()))
                    .child(
                        div()
                            .text_color(if report.is_some_and(|status| status.failed) {
                                rgb(0xb91c1c)
                            } else {
                                rgb(0x4b5563)
                            })
                            .child(report.map(|status| status.text.clone()).unwrap_or_default()),
                    ),
            )
    }

    /// Run a bar button.
    fn press(&mut self, button: ToolbarButton, cx: &mut Context<Self>) {
        match button {
            ToolbarButton::Home => {
                if self.session.reset() {
                    self.refresh(cx);
                }
            }
            ToolbarButton::Save => self.save(cx),
        }
    }

    /// Pan or zoom with a key, about the panel under the pointer.
    ///
    /// The arrows move the view in their own direction, so Right shows the
    /// data to the right. Plus and minus zoom about the pointer by the same
    /// step as one wheel notch.
    fn key_gesture(&mut self, key: &str, cx: &mut Context<Self>) {
        let (x, y) = self.cursor;
        let (width, height) = self.session.size();
        if let Some((dx, dy)) = gesture::key_pan(key, width, height) {
            if self.session.pan(x, y, dx, dy) {
                self.refresh(cx);
            }
            return;
        }
        let inward = match key {
            "+" | "=" | "add" => true,
            "-" | "_" | "subtract" => false,
            _ => return,
        };
        if self
            .session
            .zoom_axes(x, y, gesture::key_zoom(inward), Axes::Both)
        {
            self.refresh(cx);
        }
    }
}

impl Render for SessionView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.fit(window);
        div()
            .size_full()
            .flex()
            .flex_col()
            // Opaque, so a frame that has not drawn its image yet never shows
            // the desktop through it.
            .bg(rgb(0xffffff))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                let keystroke = &event.keystroke;
                if keystroke.key.eq_ignore_ascii_case("home") {
                    if this.session.reset() {
                        this.refresh(cx);
                    }
                } else if keystroke.key.eq_ignore_ascii_case("s")
                    && keystroke.modifiers.secondary(cx)
                {
                    // Ctrl+S saves on Linux and Windows, Cmd+S on macOS.
                    this.save(cx);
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
                    let (window_x, window_y) = window_point(event.position);
                    // The bar takes the click, so a press on it never moves the
                    // figure and starts no drag.
                    if on_bar(window_y) {
                        if let Some(button) = bar_button(window_x, window_y) {
                            this.press(button, cx);
                        }
                        return;
                    }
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
                // The bar holds no data, and a drag pauses while the pointer is
                // on it: `drag.last` stays on the figure, so coming back moves
                // the view by the pointer's net motion and never jumps.
                if on_bar(f32::from(event.position.y) as f64) {
                    if !this.readout.is_empty() {
                        this.readout.clear();
                        cx.notify();
                    }
                    return;
                }
                let (x, y) = this.point(event.position);
                this.cursor = (x, y);
                // The readout shows the data under the pointer. Only a changed
                // text repaints the window, so a pointer that stays inside one
                // value does not redraw.
                let text = gesture::readout(&mut this.session, x, y);
                if text != this.readout {
                    this.readout = text;
                    cx.notify();
                }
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
                // others; the shared step counts 40 px as one notch.
                let notches = gesture::notches(f32::from(event.delta.pixel_delta(px(40.0)).y));
                if notches == 0.0 {
                    return;
                }
                // A wheel on the bar zooms about the figure point below it.
                if !on_bar(f32::from(event.position.y) as f64) {
                    this.cursor = this.point(event.position);
                }
                let (x, y) = this.cursor;
                let axes = gesture::wheel_axes(event.modifiers.shift, event.modifiers.control);
                if this
                    .session
                    .zoom_axes(x, y, gesture::notch_factor(notches), axes)
                {
                    this.refresh(cx);
                }
            }))
            .child(self.bar())
            .child(img(self.image.clone()).flex_1().w_full())
    }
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

/// Press the left button at `at`; `clicks` counts a double-click.
fn press(window: &mut Window, cx: &mut App, at: Point<Pixels>, clicks: usize) {
    window.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: clicks,
            first_mouse: false,
        }),
        cx,
    );
}

/// Move the pointer with the left button held.
fn move_held(window: &mut Window, cx: &mut App, at: Point<Pixels>) {
    window.dispatch_event(
        PlatformInput::MouseMove(MouseMoveEvent {
            position: at,
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::none(),
        }),
        cx,
    );
}

/// Release the left button at `at`.
fn release(window: &mut Window, cx: &mut App, at: Point<Pixels>) {
    window.dispatch_event(
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: 1,
        }),
        cx,
    );
}

/// Drag with the left button from `from` to `to`.
fn drag(window: &mut Window, cx: &mut App, from: Point<Pixels>, to: Point<Pixels>) {
    press(window, cx, from, 1);
    move_held(window, cx, to);
    release(window, cx, to);
}

/// Click a bar button by its index, as a pointer would.
fn click_bar(window: &mut Window, cx: &mut App, index: usize) {
    let (_, width) = BUTTONS.get(index).copied().unwrap_or_default();
    let at = point(
        px(button_left(index) + width / 2.0),
        px(BAR_PADDING + BUTTON_HEIGHT / 2.0),
    );
    press(window, cx, at, 1);
    release(window, cx, at);
}

/// A wheel notch for the test hook at `position`, with the given modifiers.
fn scroll(position: Point<Pixels>, notches: f32, modifiers: Modifiers) -> PlatformInput {
    PlatformInput::Scroll(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.0), px(40.0 * notches))),
        modifiers,
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    })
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

/// A key press with Ctrl held, for Ctrl+S.
fn ctrl_key(key: &str) -> PlatformInput {
    key_down(
        key,
        Modifiers {
            control: true,
            ..Modifiers::default()
        },
    )
}

/// The frame the view shows now, as the bytes of its PNG.
fn frame(view: &Entity<SessionView>, cx: &mut App) -> Vec<u8> {
    view.read(cx).image.bytes.clone()
}

/// Write `name.png` beside the frames the test reads.
fn write_png(dir: &Path, name: &str, bytes: &[u8]) {
    let _ = std::fs::write(dir.join(format!("{name}.png")), bytes);
}

/// The rest of the test, once the frame is drawn at the new window size.
type AfterResize = fn(Entity<SessionView>, &mut Window, &mut App, PathBuf);

/// Wait until the view holds the frame drawn at the window's new size, then
/// hand over to `next`.
///
/// The platform reports a resize on a later event, so the number of frames is
/// not fixed. Each frame checks the size the view drew at and asks for one more
/// frame instead.
fn wait_for_resize(
    view: Entity<SessionView>,
    window: &mut Window,
    cx: &mut App,
    dir: PathBuf,
    frames_left: u32,
    next: AfterResize,
) {
    // A next-frame callback runs after a frame, so this is the size of the frame
    // the view shows now.
    let drew = view.read(cx).session.size();
    if drew == TEST_RESIZE {
        next(view, window, cx, dir);
        return;
    }
    if frames_left == 0 {
        // The size check in the test reports the failure; the frames are still
        // written so it can say which one is wrong.
        let (want_width, want_height) = TEST_RESIZE;
        eprintln!("the figure stayed at {drew:?}, not {want_width}x{want_height}");
        next(view, window, cx, dir);
        return;
    }
    window.on_next_frame(move |window, cx| {
        wait_for_resize(view, window, cx, dir, frames_left - 1, next)
    });
}

/// Check a drag that is still held when the window shrank, then save and close.
///
/// The press point stays inside the right panel after the resize, so the drag
/// still pans. The pointer was at 450 px, past the new 400 px edge, and the view
/// clamps it there. A move back to 400 px is then a zero-length move and must
/// not draw a new frame; without the clamp it would pan by the 50 px gap. A
/// further step, this time inside the window, must pan again.
fn after_resize(view: Entity<SessionView>, window: &mut Window, cx: &mut App, dir: PathBuf) {
    // The frame drawn at the new size, before the drag moves again.
    write_png(&dir, "resize", &frame(&view, cx));

    move_held(window, cx, point(px(400.0), px(150.0)));
    write_png(&dir, "drag-hold", &frame(&view, cx));

    // A real step still pans, so the equality above is the clamp and not a drag
    // that stopped working. The step stays inside the 400 px window.
    let step = point(px(380.0), px(150.0));
    move_held(window, cx, step);
    write_png(&dir, "drag-step", &frame(&view, cx));
    release(window, cx, step);

    // Home returns every panel to autoscale, so the save writes the frame the
    // window opened with, at the figure's own size.
    window.dispatch_event(key_down("home", Modifiers::none()), cx);
    window.dispatch_event(ctrl_key("s"), cx);
    cx.quit();
}

/// Play the test gestures on a window and record what each one drew.
///
/// The wheel step must change the frame, the drag must change it again, Ctrl+S
/// must write the panned frame to the working directory, and the double-click
/// must restore the panel under the pointer, because it returns that panel to
/// autoscale. Home then restores every panel, so its frame equals the first
/// one. Shift and Ctrl with the wheel must zoom one axis each, so their frames
/// differ. Right pans, plus zooms, minus zooms out, and Left, Up and Down pan in
/// their own directions, with no wheel. A drag held through a resize must not
/// jump, and Home must reset every panel before the last save.
fn drive_test_gestures(view: Entity<SessionView>, window: &mut Window, cx: &mut App, dir: &Path) {
    let viewport = window.viewport_size();
    let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
    // Two panels side by side: the wheel and the keys use the left one, the
    // drag uses the right one, so Home has to restore both.
    let left = point(px(width / 4.0), px(height / 2.0));
    let right = point(px(width * 3.0 / 4.0), px(height / 2.0));
    let before = frame(&view, cx);

    // One wheel notch on the left panel zooms both of its axes.
    window.dispatch_event(scroll(left, 1.0, Modifiers::none()), cx);
    let zoomed = frame(&view, cx);

    // The Home button on the bar restores the view.
    click_bar(window, cx, 0);
    let button_home = frame(&view, cx);
    window.dispatch_event(scroll(left, 1.0, Modifiers::none()), cx);

    // A 40 px drag on the right panel moves its content with the pointer.
    drag(
        window,
        cx,
        point(right.x - px(20.0), right.y),
        point(right.x + px(20.0), right.y),
    );
    let panned = frame(&view, cx);

    // Ctrl+S saves the figure at its own size with these limits.
    window.dispatch_event(ctrl_key("s"), cx);

    // A double-click on the left panel resets only that panel to autoscale.
    press(window, cx, left, 2);
    let reset = frame(&view, cx);

    // Home restores every panel, so the frame returns to autoscale.
    window.dispatch_event(key_down("home", Modifiers::none()), cx);
    let home = frame(&view, cx);

    // Shift limits the wheel to the x axis and Ctrl to the y axis, so the two
    // modifiers must draw two different frames.
    window.dispatch_event(
        scroll(
            left,
            1.0,
            Modifiers {
                shift: true,
                ..Modifiers::default()
            },
        ),
        cx,
    );
    let shift_zoomed = frame(&view, cx);
    window.dispatch_event(key_down("home", Modifiers::none()), cx);
    window.dispatch_event(
        scroll(
            left,
            1.0,
            Modifiers {
                control: true,
                ..Modifiers::default()
            },
        ),
        cx,
    );
    let ctrl_zoomed = frame(&view, cx);

    // The keyboard moves the view without a wheel: Right pans, plus zooms,
    // minus zooms out, and Left, Up and Down pan in their own directions.
    window.dispatch_event(key_down("home", Modifiers::none()), cx);
    window.dispatch_event(key_down("right", Modifiers::none()), cx);
    let key_panned = frame(&view, cx);
    window.dispatch_event(key_down("+", Modifiers::none()), cx);
    let key_zoomed = frame(&view, cx);
    window.dispatch_event(key_down("-", Modifiers::none()), cx);
    let key_unzoomed = frame(&view, cx);
    window.dispatch_event(key_down("left", Modifiers::none()), cx);
    let key_left = frame(&view, cx);
    window.dispatch_event(key_down("up", Modifiers::none()), cx);
    let key_up = frame(&view, cx);
    window.dispatch_event(key_down("down", Modifiers::none()), cx);
    let key_downed = frame(&view, cx);

    for (name, bytes) in [
        ("before", &before),
        ("button-home", &button_home),
        ("zoom", &zoomed),
        ("pan", &panned),
        ("reset", &reset),
        ("home", &home),
        ("shift-zoom", &shift_zoomed),
        ("ctrl-zoom", &ctrl_zoomed),
        ("key-pan", &key_panned),
        ("key-zoom", &key_zoomed),
        ("key-unzoom", &key_unzoomed),
        ("key-left", &key_left),
        ("key-up", &key_up),
        ("key-down", &key_downed),
    ] {
        write_png(dir, name, bytes);
    }

    // Start a drag inside the right panel's axes box and hold it through the
    // resize. The press point stays inside that box after the shrink; the
    // pointer does not, so the view clamps it to the new edge. The pointer must
    // stay inside the window, because the platform drops a move that is not.
    press(window, cx, point(px(300.0), px(150.0)), 1);
    move_held(window, cx, point(px(450.0), px(150.0)));

    // The figure follows the window, so the window is the new figure size plus
    // the bar above it, and the next frames are drawn at the new size.
    let (width, height) = TEST_RESIZE;
    window.resize(size(px(width as f32), px(height as f32 + BAR_HEIGHT)));
    wait_for_resize(
        view,
        window,
        cx,
        dir.to_path_buf(),
        TEST_RESIZE_FRAMES,
        after_resize,
    );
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
                // Ask the window manager for a title bar and borders. A
                // compositor that draws decorations on the client side falls
                // back to the bar inside the window, which can move and close
                // it.
                window_decorations: Some(WindowDecorations::Server),
                window_background: WindowBackgroundAppearance::Opaque,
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
/// The window starts at the figure's size plus the bar, capped to fit a typical
/// screen, and blocks until it closes. The figure is drawn at the window's size
/// minus the bar, so a resize lays it out again instead of stretching it. The wheel zooms about
/// the pointer and the figure is drawn again inside the running window; the
/// arrow keys pan and plus and minus zoom. Ctrl+S (Cmd+S on macOS) asks where
/// to save; the name's extension picks the format, and the figure is written at
/// its own size, at the current limits. The window shows the saved path, and a
/// desktop without a file dialog saves `matplotvite-figure.png` in the working
/// directory instead.
pub(super) fn show_session(mut session: Session) -> Result<(), ShowError> {
    require_display()?;
    let (width, height) = session.size();
    let (window_width, window_height) = window_size(width, height);
    // The figure follows the window, so the first frame is drawn at the window's
    // size minus the bar. It is drawn before the window exists so a render error
    // is reported instead of an empty window.
    session.resize(window_width, window_height);
    let (cursor_x, cursor_y) = session.size();
    // A keyboard gesture starts at the centre, before the pointer moves.
    let cursor = (cursor_x as f64 / 2.0, cursor_y as f64 / 2.0);
    let png = session
        .frame()
        .map_err(|error| ShowError::Window(error.into_message()))?;
    run_window(
        window_width as f32,
        window_height as f32 + BAR_HEIGHT,
        move |window, cx| {
            let view = cx.new(|cx| SessionView {
                image: Arc::new(Image::from_bytes(ImageFormat::Png, png)),
                session,
                cursor,
                focus: cx.focus_handle(),
                drag: None,
                readout: String::new(),
                status: None,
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
        },
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_bar_buttons_have_hit_boxes() {
        use super::bar_button;
        use super::ToolbarButton::*;
        // The bar pads 2 px, and the buttons are 48 and 42 px wide with a 6 px
        // gap, as the Iced bar lays them out.
        assert_eq!(bar_button(10.0, 11.0), Some(Home));
        assert_eq!(bar_button(70.0, 11.0), Some(Save));
        // The figure below the bar, the padding around the buttons, the gap
        // between them and the empty rest of the bar belong to no button.
        assert_eq!(bar_button(10.0, 40.0), None);
        assert_eq!(bar_button(10.0, 1.0), None);
        assert_eq!(bar_button(10.0, 21.0), None);
        assert_eq!(bar_button(52.0, 11.0), None);
        assert_eq!(bar_button(400.0, 11.0), None);
    }

    #[test]
    fn the_bar_takes_the_top_of_the_window() {
        use super::{on_bar, BAR_HEIGHT};
        // The bar covers the first 22 px, and the figure starts under it, so a
        // window position maps to the figure pixel 22 px above it.
        assert!(on_bar(0.0));
        assert!(on_bar(f64::from(BAR_HEIGHT) - 1.0));
        assert!(!on_bar(f64::from(BAR_HEIGHT)));
    }
}
