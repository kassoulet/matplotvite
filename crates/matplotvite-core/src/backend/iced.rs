//! Iced backend: the same figure in an Iced window.
//!
//! Iced draws the PNG the renderer writes and hands the same gestures to a
//! `Session`, so the window moves the same view the renderer draws. Iced has no
//! file dialog, so Ctrl+S writes `matplotvite-figure.png` in the working
//! directory, with a number when the name is taken.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::mouse::{self, Button, ScrollDelta};
use iced::widget::{button, column, row, text};
use iced::{window, Element, Event, Length, Point, Size, Subscription, Task};

use super::save::{self, save_frame, working_dir};
use super::{
    gesture, require_display, test_window_dir, window_size, Axes, Session, ShowError, BAR_HEIGHT,
};

/// Window title shown by the platform.
const TITLE: &str = "Matplotvite";

/// How long the test hook waits between two gestures, so the window can draw.
const TEST_STEP: Duration = Duration::from_millis(100);

/// Save the frame the window shows now as `name.png` in `dir`.
fn save_frames(session: &Session, dir: &Path, name: &str) {
    if let Ok(png) = session.frame() {
        let _ = std::fs::write(dir.join(format!("{name}.png")), png);
    }
}

/// The window size to ask for when the figure is bigger than the screen the
/// window sits on, or `None` when it fits.
///
/// Iced reports the monitor in logical pixels, the same unit as the window
/// size, so a window of this size covers the screen's physical pixels once the
/// scale factor is applied.
fn fit_window(size: Size, screen: Size) -> Option<Size> {
    if size.width <= screen.width && size.height <= screen.height {
        return None;
    }
    Some(Size::new(
        size.width.min(screen.width).max(1.0),
        size.height.min(screen.height).max(1.0),
    ))
}

/// Read the window's scale factor and its screen's size when the window opens.
///
/// A window that opens on a high-density screen reports no scale change, so the
/// factor is read here instead of waiting for an event. Both values travel in
/// one message, so the figure is drawn at the screen's pixels before it is
/// first shown, never stretched from a smaller image.
fn screen_task() -> Task<Message> {
    window::latest().then(|id| match id {
        Some(id) => window::scale_factor(id).then(move |scale| {
            window::monitor_size(id).map(move |screen| Message::Screen(id, screen, scale))
        }),
        None => Task::done(Message::Screen(window::Id::unique(), None, 1.0)),
    })
}

/// A drag in progress, in figure pixels.
#[derive(Clone, Copy)]
struct Drag {
    /// Where the button went down, so the panel is chosen at the press point.
    start: (f64, f64),
    /// The previous pointer position, for the next step's delta.
    last: (f64, f64),
}

/// One figure kept open, with the pointer and the last report.
struct Figure {
    session: Session,
    image: iced::widget::image::Handle,
    /// The last pointer position, in figure pixels.
    cursor: (f64, f64),
    /// Whether the pointer is on the bar rather than on the figure.
    on_bar: bool,
    drag: Option<Drag>,
    /// The modifiers held down, which pick the wheel's axis.
    modifiers: Modifiers,
    /// The data under the pointer, as the bar shows it.
    readout: String,
    /// The last save's path or error, as the bar shows it.
    status: String,
    /// Pixels the window draws per logical pixel, so a high-density screen
    /// gets a sharp figure instead of a stretched one.
    scale: f32,
    /// The window's size in logical pixels, as the last resize reported it.
    /// The figure keeps the size the window ends up with, so a clamp can set
    /// it before the window reports the new size.
    size: Size,
    /// The directory of the test hook, when it runs.
    test: Option<PathBuf>,
}

impl Figure {
    fn new(session: Session, png: Vec<u8>) -> Self {
        let (width, height) = session.size();
        Self {
            session,
            image: iced::widget::image::Handle::from_bytes(png),
            cursor: (f64::from(width) / 2.0, f64::from(height) / 2.0),
            on_bar: false,
            drag: None,
            modifiers: Modifiers::default(),
            readout: String::new(),
            status: String::new(),
            scale: 1.0,
            size: Size::new(width as f32, height as f32 + BAR_HEIGHT),
            test: test_window_dir(),
        }
    }

    /// Draw the figure again at its current limits and swap the image.
    fn refresh(&mut self) {
        if let Ok(png) = self.session.frame() {
            self.image = iced::widget::image::Handle::from_bytes(png);
        }
    }

    /// Follow the window's new size: the bar keeps its height.
    ///
    /// The figure is drawn at the window's physical pixels, so a high-density
    /// screen shows it sharp instead of stretching a smaller image.
    fn resize(&mut self, size: Size) {
        self.size = size;
        // The bar keeps its height on screen, so the figure takes the rows the
        // window has left, in the window's own pixels.
        let pixels = |length: f32| (length * self.scale).round().max(1.0) as u32;
        let width = pixels(size.width);
        let height = pixels(size.height)
            .saturating_sub(pixels(BAR_HEIGHT))
            .max(1);
        if self.session.resize(width, height) {
            self.refresh();
        }
    }

    /// Follow the window's scale factor: the same logical size now covers more
    /// physical pixels, so the figure is drawn again at the new resolution.
    fn rescale(&mut self, scale: f32) {
        // One rule for the whole window: a pixel is never smaller than a
        // logical pixel, so the pointer math and the figure agree.
        let scale = scale.max(1.0);
        if (scale - self.scale).abs() < f32::EPSILON {
            return;
        }
        self.scale = scale;
        self.resize(self.size);
    }

    /// Take the window's id, screen size and scale when the window opens.
    ///
    /// A 1440x900 figure on a 2x screen must not ask for a 2880x1800 window
    /// that no display holds, so the window is cut to the screen first; the
    /// figure is then drawn once, at the size it ends up with.
    fn opened(&mut self, id: window::Id, screen: Option<Size>, scale: f32) -> Task<Message> {
        let fitted = screen.and_then(|screen| fit_window(self.size, screen));
        if let Some(size) = fitted {
            self.size = size;
        }
        self.rescale(scale);
        // The scale may be the one the figure already had, so the new size is
        // applied here; a second call with the same size renders nothing.
        self.resize(self.size);
        match fitted {
            Some(size) => window::resize(id, size),
            None => Task::none(),
        }
    }

    /// Reset every panel to autoscale.
    fn home(&mut self) {
        if self.session.reset() {
            self.refresh();
        }
    }

    /// Follow the window pointer: the bar takes the top, the figure the rest.
    fn follow(&mut self, position: Point) {
        let y = (f64::from(position.y) - f64::from(BAR_HEIGHT)) * f64::from(self.scale);
        self.on_bar = y < 0.0;
        if self.on_bar {
            // The bar holds no data, and a drag pauses while the pointer is on
            // it: `drag.last` stays on the figure, so coming back moves the
            // view by the pointer's net motion and never jumps.
            self.readout.clear();
            return;
        }
        self.moved(f64::from(position.x) * f64::from(self.scale), y);
    }

    /// Track a figure pixel, and pan while a drag is held.
    fn moved(&mut self, x: f64, y: f64) {
        self.cursor = (x, y);
        if let Some(mut drag) = self.drag {
            let (dx, dy) = (x - drag.last.0, y - drag.last.1);
            drag.last = (x, y);
            self.drag = Some(drag);
            // Across a panel gap the drag keeps moving the panel it started
            // on, because the lookup uses the press point.
            if self.session.pan(drag.start.0, drag.start.1, dx, dy) {
                self.refresh();
            }
        }
        self.readout = gesture::readout(&mut self.session, x, y);
    }

    /// Start a drag on the figure. A press on the bar does nothing.
    fn press(&mut self) {
        if self.on_bar {
            return;
        }
        let (x, y) = self.cursor;
        self.drag = Some(Drag {
            start: (x, y),
            last: (x, y),
        });
    }

    /// Zoom about the pointer, on the axes the modifiers pick.
    fn wheel(&mut self, delta: ScrollDelta) {
        let notches = match delta {
            ScrollDelta::Lines { y, .. } => f64::from(y),
            ScrollDelta::Pixels { y, .. } => gesture::notches(y),
        };
        if notches == 0.0 {
            return;
        }
        let (x, y) = self.cursor;
        let axes = gesture::wheel_axes(self.modifiers.shift(), self.modifiers.control());
        if self
            .session
            .zoom_axes(x, y, gesture::notch_factor(notches), axes)
        {
            self.refresh();
        }
    }

    /// Zoom about the pointer by the same step as one wheel notch.
    fn zoom(&mut self, inward: bool) {
        let (x, y) = self.cursor;
        if self
            .session
            .zoom_axes(x, y, gesture::key_zoom(inward), Axes::Both)
        {
            self.refresh();
        }
    }

    /// Move the view with a key, on the panel under the pointer.
    fn key(&mut self, key: &Key, modifiers: Modifiers) {
        let name = match key {
            Key::Named(Named::ArrowLeft) => "left",
            Key::Named(Named::ArrowRight) => "right",
            Key::Named(Named::ArrowUp) => "up",
            Key::Named(Named::ArrowDown) => "down",
            _ => "",
        };
        let (x, y) = self.cursor;
        let (width, height) = self.session.size();
        if let Some((dx, dy)) = gesture::key_pan(name, width, height) {
            if self.session.pan(x, y, dx, dy) {
                self.refresh();
            }
            return;
        }
        match key {
            Key::Named(Named::Home) => self.home(),
            Key::Character(typed) => match typed.as_str() {
                "s" if modifiers.control() => self.save(),
                "+" | "=" => self.zoom(true),
                "-" | "_" => self.zoom(false),
                _ => {}
            },
            _ => {}
        }
    }

    /// Play one step of the test hook, then ask for the next one.
    ///
    /// The hook sends the same messages the window sends, saves the frame
    /// after each gesture and closes the window, so a headless test can compare
    /// the images without a pointer of its own.
    fn test_step(&mut self, step: usize) -> Task<Message> {
        let Some(dir) = self.test.clone() else {
            return Task::none();
        };
        match step {
            0 => {
                save_frames(&self.session, &dir, "before");
                // One wheel notch on the left panel zooms both of its axes.
                self.moved(160.0, 150.0);
                self.wheel(ScrollDelta::Lines { x: 0.0, y: 1.0 });
                save_frames(&self.session, &dir, "zoom");
            }
            1 => {
                // A 40 px drag on the right panel moves its content.
                self.moved(480.0, 150.0);
                self.press();
                self.moved(520.0, 150.0);
                self.drag = None;
                save_frames(&self.session, &dir, "pan");
            }
            2 => {
                self.home();
                save_frames(&self.session, &dir, "home");
            }
            3 => {
                self.key(&Key::Named(Named::ArrowRight), Modifiers::default());
                save_frames(&self.session, &dir, "key-pan");
                self.key(&Key::Character("+".into()), Modifiers::default());
                save_frames(&self.session, &dir, "key-zoom");
            }
            4 => {
                // Ctrl+S writes the figure at its own size.
                self.key(&Key::Character("s".into()), Modifiers::CTRL);
            }
            5 => {
                self.resize(Size::new(400.0, 300.0));
                save_frames(&self.session, &dir, "resize");
            }
            _ => return iced::exit(),
        }
        // Let the window draw between two steps, so the run is a window run and
        // not just a state run.
        Task::perform(async { std::thread::sleep(TEST_STEP) }, move |()| {
            Message::Test(step + 1)
        })
    }

    /// Save the figure at its own size, at the limits on screen.
    fn save(&mut self) {
        let dir = working_dir();
        self.status = save::report(save_frame(&self.session, &dir)).0;
    }
}

/// What the window sends back to the figure.
#[derive(Debug, Clone)]
enum Message {
    Event(Event),
    Home,
    Save,
    /// One step of the headless test hook.
    Test(usize),
    /// The window's id, its screen's size in logical pixels, and the pixels it
    /// draws per logical pixel, read when the window opens.
    Screen(window::Id, Option<Size>, f32),
}

fn update(state: &mut Figure, message: Message) -> Task<Message> {
    match message {
        Message::Event(Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })) => {
            state.key(&key, modifiers)
        }
        Message::Event(Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers))) => {
            state.modifiers = modifiers;
        }
        Message::Event(Event::Mouse(mouse::Event::CursorMoved { position })) => {
            state.follow(position);
        }
        Message::Event(Event::Mouse(mouse::Event::ButtonPressed(Button::Left))) => state.press(),
        Message::Event(Event::Mouse(mouse::Event::ButtonReleased(Button::Left))) => {
            state.drag = None;
        }
        Message::Event(Event::Mouse(mouse::Event::WheelScrolled { delta })) => state.wheel(delta),
        Message::Event(Event::Window(window::Event::Resized(size))) => state.resize(size),
        Message::Event(Event::Window(window::Event::Rescaled(scale))) => state.rescale(scale),
        Message::Home => state.home(),
        Message::Save => state.save(),
        Message::Test(step) => return state.test_step(step),
        Message::Screen(id, screen, scale) => return state.opened(id, screen, scale),
        _ => {}
    }
    Task::none()
}

/// One small button of the bar.
fn bar_button(label: &'static str, message: Message) -> Element<'static, Message> {
    button(text(label).size(12))
        .padding([1, 6])
        .on_press(message)
        .into()
}

fn view(state: &Figure) -> Element<'_, Message> {
    let bar = row![
        bar_button("Home", Message::Home),
        bar_button("Save", Message::Save),
        text(&state.readout).size(11),
        text(&state.status).size(11),
    ]
    .spacing(6)
    .padding(2)
    .height(Length::Fixed(BAR_HEIGHT));
    // The bar takes the top, so the figure starts under it and its pixels map
    // one to one, with no offset math in the renderer.
    column![
        bar,
        iced::widget::image(state.image.clone())
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .spacing(0)
    .into()
}

fn subscription(_state: &Figure) -> Subscription<Message> {
    iced::event::listen().map(Message::Event)
}

/// Show an interactive session in an Iced window, and block until it closes.
///
/// The window starts at the figure's size plus the bar, capped to fit a typical
/// screen, and is then capped again to the screen it opened on, in that
/// screen's own pixels. A resize lays the figure out again at the window's
/// size, so the image is never stretched.
pub(super) fn show_session(mut session: Session) -> Result<(), ShowError> {
    require_display()?;
    let (width, height) = session.size();
    let (width, height) = window_size(width, height);
    // The figure fills the area above the bar.
    session.resize(width, height);
    // Draw the first frame before the window exists, so a render error is
    // reported instead of an empty window.
    let png = session
        .frame()
        .map_err(|error| ShowError::Window(error.into_message()))?;
    let slot = Arc::new(Mutex::new(Some(Figure::new(session, png))));
    // Iced boots the application once and the slot holds the figure once, so
    // the take only fails if that contract changes.
    #[allow(clippy::expect_used)]
    let boot = {
        let slot = Arc::clone(&slot);
        move || {
            let figure = slot
                .lock()
                .expect("the figure slot is not poisoned")
                .take()
                .expect("iced boots the application once");
            let mut task = screen_task();
            if figure.test.is_some() {
                // The first frame of the test must be at the scale the window
                // opened with, so the test starts after the screen read.
                task = task.then(|_| Task::done(Message::Test(0)));
            }
            (figure, task)
        }
    };
    iced::application(boot, update, view)
        .title(TITLE)
        .subscription(subscription)
        .window(window::Settings {
            size: Size::new(width as f32, height as f32 + BAR_HEIGHT),
            ..window::Settings::default()
        })
        .run()
        .map_err(|error| ShowError::Window(format!("could not open the figure window: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::SANS_FAMILY;
    use crate::model::{Panel, RenderOptions, Series};

    /// A 640x300 two-panel figure whose hook writes into `dir`.
    fn figure(dir: PathBuf) -> Figure {
        let panel = |pos: usize| Panel {
            pos,
            dpi: 100.0,
            font_family: SANS_FAMILY.to_string(),
            series: vec![Series {
                x: vec![0.0, 1.0, 2.0].into(),
                y: vec![0.0, 1.0, 0.0].into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let options = RenderOptions {
            format: "png".to_string(),
            dpi: 100.0,
            ..RenderOptions::default()
        };
        let session = Session::new((640, 300), (1, 2), vec![panel(0), panel(1)], options);
        let first = match session.frame() {
            Ok(png) => png,
            Err(error) => panic!("the first frame: {}", error.into_message()),
        };
        let mut figure = Figure::new(session, first);
        figure.test = Some(dir);
        figure
    }

    /// The hook's script must move the frame and put it back, so a failure in
    /// the Xvfb test points at the gestures and not at the script.
    #[test]
    fn the_test_hook_moves_and_restores_the_frame() {
        let dir =
            std::env::temp_dir().join(format!("matplotvite-iced-hook-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let Ok(()) = std::fs::create_dir_all(&dir) else {
            panic!("cannot make {}", dir.display());
        };
        let mut figure = figure(dir.clone());
        // Steps 0 to 3 and 5; step 4 is Ctrl+S, which writes to the working
        // directory and so belongs to the window test.
        for step in [0, 1, 2, 3, 5] {
            let _ = figure.test_step(step);
        }
        let read = |name: &str| match std::fs::read(dir.join(name)) {
            Ok(bytes) => bytes,
            Err(error) => panic!("{name}: {error}"),
        };
        let before = read("before.png");
        assert_ne!(before, read("zoom.png"), "the wheel must zoom");
        assert_ne!(read("zoom.png"), read("pan.png"), "the drag must pan");
        assert_eq!(read("home.png"), before, "Home must restore every panel");
        assert_ne!(
            read("home.png"),
            read("key-pan.png"),
            "an arrow key must pan"
        );
        assert_ne!(
            read("key-pan.png"),
            read("key-zoom.png"),
            "the plus key must zoom"
        );
        // The window grows by the bar, so a 300 px window keeps 278 px.
        assert_eq!(
            &read("resize.png")[16..24],
            &[0, 0, 1, 144, 0, 0, 1, 22],
            "a resize must draw a 400x278 figure"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A window bigger than its screen is cut down to the screen, so a figure
    /// on a high-density screen still opens inside the display.
    #[test]
    fn a_window_bigger_than_its_screen_is_clamped() {
        // 1440x900 plus the bar, on a screen that shows 960x540 logical pixels.
        let asked = Size::new(1440.0, 900.0 + BAR_HEIGHT);
        assert_eq!(
            fit_window(asked, Size::new(960.0, 540.0)),
            Some(Size::new(960.0, 540.0))
        );
        // One axis too wide is enough to clamp.
        assert_eq!(
            fit_window(asked, Size::new(1920.0, 540.0)),
            Some(Size::new(1440.0, 540.0))
        );
        // A window that fits is left alone.
        assert_eq!(fit_window(asked, Size::new(1440.0, 922.0)), None);
        assert_eq!(fit_window(asked, Size::new(1920.0, 1080.0)), None);
    }

    /// A high-density screen draws the figure at its own pixels, so the window
    /// never stretches a smaller image.
    #[test]
    fn a_high_density_screen_draws_the_figure_at_its_own_pixels() {
        let mut figure = figure(std::env::temp_dir());
        figure.resize(Size::new(640.0, 300.0 + BAR_HEIGHT));
        assert_eq!(figure.session.size(), (640, 300));
        figure.rescale(2.0);
        assert_eq!(figure.session.size(), (1280, 600));
        // The pointer is logical and the figure is physical, so the pointer
        // lands on the pixel it points at.
        figure.follow(Point::new(320.0, BAR_HEIGHT + 150.0));
        assert_eq!(figure.cursor, (640.0, 300.0));
        figure.rescale(1.0);
        assert_eq!(figure.session.size(), (640, 300));
        figure.follow(Point::new(320.0, BAR_HEIGHT + 150.0));
        assert_eq!(figure.cursor, (320.0, 150.0));
    }

    /// A drag that crosses the bar must not move the view: the bar is not the
    /// figure, so the pointer coming back must not pan by the bar's height.
    #[test]
    fn a_drag_over_the_bar_does_not_jump() {
        let dir = std::env::temp_dir().join(format!("matplotvite-iced-bar-{}", std::process::id()));
        let mut figure = figure(dir);
        let frame = |figure: &Figure| match figure.session.frame() {
            Ok(png) => png,
            Err(error) => panic!("a frame: {}", error.into_message()),
        };
        let before = frame(&figure);
        // Press on the right panel and drag 40 px to the right. The window puts
        // the figure under the bar, so a figure pixel is the bar's height lower.
        let on_figure = |x: f32, y: f32| Point::new(x, y + BAR_HEIGHT);
        figure.follow(on_figure(480.0, 150.0));
        figure.press();
        figure.follow(on_figure(520.0, 150.0));
        let panned = frame(&figure);
        assert_ne!(before, panned, "the drag must pan");
        // Go up onto the bar, then come back to the same figure pixel.
        figure.follow(Point::new(520.0, BAR_HEIGHT / 2.0));
        assert!(figure.on_bar, "a pointer on the bar is not on the figure");
        figure.follow(on_figure(520.0, 150.0));
        assert!(!figure.on_bar, "the pointer is back on the figure");
        assert_eq!(
            frame(&figure),
            panned,
            "coming back from the bar must not jump"
        );
        // The drag is still held, so the next move pans from the same point.
        figure.follow(on_figure(540.0, 150.0));
        assert_ne!(
            frame(&figure),
            panned,
            "the drag must still pan after the bar"
        );
    }
}
