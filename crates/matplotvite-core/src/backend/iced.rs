//! Iced backend: the same figure in an Iced window.
//!
//! Iced draws the pixels the renderer writes and hands the same gestures to a
//! `Session`, so the window moves the same view the renderer draws. Every frame
//! is drawn in a background task, so the window keeps answering the pointer
//! while a large figure is drawn, and a frame the pointer has outrun is dropped
//! instead of shown. Iced has no file dialog, so Ctrl+S writes
//! `matplotvite-figure.png` in the working directory, with a number when the
//! name is taken.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iced::alignment::{Horizontal, Vertical};
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::mouse::{self, Button, ScrollDelta};
use iced::widget::{button, column, container, mouse_area, row, text, Space, Stack};
use iced::{
    window, Background, Color, Element, Event, Length, Point, Size, Subscription, Task, Theme,
};

use super::save::{self, save_frame, working_dir};
use super::{
    gesture, require_display, test_window_dir, window_size, Axes, Frames, Session, ShowError,
    BAR_HEIGHT,
};

/// Window title shown in the title bar.
const TITLE: &str = "Matplotvite";

/// Height of the title bar the window draws itself, in pixels.
const TITLE_HEIGHT: f32 = 26.0;

/// The rows the window keeps above the figure: its title bar and its bar.
const CHROME_HEIGHT: f32 = TITLE_HEIGHT + BAR_HEIGHT;

/// Width of the title bar's close button, in pixels.
const CLOSE_WIDTH: f32 = 32.0;

/// Width of a border that resizes the window, in pixels.
const GRIP: f32 = 5.0;

/// How long the test hook waits between two gestures, so the window can draw.
const TEST_STEP: Duration = Duration::from_millis(100);

/// The pixels of one frame, as a background job drew them.
type Pixels = (u32, u32, Vec<u8>);

/// An image handle for one frame of the figure.
///
/// The renderer writes raw pixels, so a frame costs no PNG encode here and no
/// PNG decode in the window's renderer.
fn image_handle((width, height, pixels): Pixels) -> iced::widget::image::Handle {
    iced::widget::image::Handle::from_rgba(width, height, pixels)
}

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
    /// The window's id, which the title bar uses to move, resize and maximize
    /// the window. The window reports it when it opens.
    window: Option<window::Id>,
    /// The frames the window wants and the one job that draws them.
    frames: Frames,
}

impl Figure {
    fn new(session: Session, frame: Pixels) -> Self {
        let (width, height) = session.size();
        Self {
            session,
            image: image_handle(frame),
            cursor: (f64::from(width) / 2.0, f64::from(height) / 2.0),
            on_bar: false,
            drag: None,
            modifiers: Modifiers::default(),
            readout: String::new(),
            status: String::new(),
            scale: 1.0,
            size: Size::new(width as f32, height as f32 + CHROME_HEIGHT),
            test: test_window_dir(),
            window: None,
            frames: Frames::default(),
        }
    }

    /// A job drew a frame: show it, then start the newest request.
    ///
    /// One job draws at a time and its frames arrive in order, so the one that
    /// just finished is the freshest picture of the view; the next job takes
    /// the view to where the pointer is now.
    fn drew(&mut self, frame: Option<Pixels>) -> Task<Message> {
        self.frames.done();
        if let Some(frame) = frame {
            self.image = image_handle(frame);
        }
        self.working()
    }

    /// Ask for a frame and start it, unless a job draws one already.
    ///
    /// The job draws off the UI thread, so a pointer that moves many times per
    /// second is never held back by a frame, and a frame that arrives after the
    /// view has moved on is dropped.
    fn redraw(&mut self) -> Task<Message> {
        self.frames.ask();
        self.working()
    }

    /// Start the frame the window wants, unless a job is already drawing one.
    fn working(&mut self) -> Task<Message> {
        if !self.frames.start() {
            return Task::none();
        }
        let job = self.session.job();
        Task::perform(async move { job.render().ok() }, Message::Frame)
    }

    /// Follow the window's new size: the bar keeps its height.
    ///
    /// The figure is drawn at the window's physical pixels, so a high-density
    /// screen shows it sharp instead of stretching a smaller image.
    fn resize(&mut self, size: Size) -> Task<Message> {
        self.size = size;
        // The bar keeps its height on screen, so the figure takes the rows the
        // window has left, in the window's own pixels.
        let pixels = |length: f32| (length * self.scale).round().max(1.0) as u32;
        let width = pixels(size.width);
        let height = pixels(size.height)
            .saturating_sub(pixels(CHROME_HEIGHT))
            .max(1);
        if self.session.resize(width, height) {
            return self.redraw();
        }
        Task::none()
    }

    /// Follow the window's scale factor: the same logical size now covers more
    /// physical pixels, so the figure is drawn again at the new resolution.
    fn rescale(&mut self, scale: f32) -> Task<Message> {
        // One rule for the whole window: a pixel is never smaller than a
        // logical pixel, so the pointer math and the figure agree.
        let scale = scale.max(1.0);
        if (scale - self.scale).abs() < f32::EPSILON {
            return Task::none();
        }
        self.scale = scale;
        self.resize(self.size)
    }

    /// Take the window's id, screen size and scale when the window opens.
    ///
    /// A 1440x900 figure on a 2x screen must not ask for a 2880x1800 window
    /// that no display holds, so the window is cut to the screen first; the
    /// figure is then drawn once, at the size it ends up with.
    fn opened(&mut self, id: window::Id, screen: Option<Size>, scale: f32) -> Task<Message> {
        self.window = Some(id);
        let fitted = screen.and_then(|screen| fit_window(self.size, screen));
        if let Some(size) = fitted {
            self.size = size;
        }
        let rescaled = self.rescale(scale);
        // The scale may be the one the figure already had, so the new size is
        // applied here; a second call with the same size asks for no frame.
        let drawn = self.resize(self.size);
        let mut task = Task::batch([rescaled, drawn]);
        if let Some(size) = fitted {
            task = Task::batch([task, window::resize(id, size)]);
        }
        task
    }

    /// Reset every panel to autoscale.
    fn home(&mut self) -> Task<Message> {
        if self.session.reset() {
            return self.redraw();
        }
        Task::none()
    }

    /// Follow the window pointer: the bar takes the top, the figure the rest.
    ///
    /// Returns true when the view moved, so the caller draws it again.
    fn follow(&mut self, position: Point) -> bool {
        let y = (f64::from(position.y) - f64::from(CHROME_HEIGHT)) * f64::from(self.scale);
        self.on_bar = y < 0.0;
        if self.on_bar {
            // The bar holds no data, and a drag pauses while the pointer is on
            // it: `drag.last` stays on the figure, so coming back moves the
            // view by the pointer's net motion and never jumps.
            self.readout.clear();
            return false;
        }
        self.moved(f64::from(position.x) * f64::from(self.scale), y)
    }

    /// Track a figure pixel, and pan while a drag is held. Returns true when
    /// the drag moved the view.
    fn moved(&mut self, x: f64, y: f64) -> bool {
        self.cursor = (x, y);
        // The bar reads the data in the frame on screen, so the pan below maps
        // through the axes boxes it measured: one layout pass per move, not two.
        self.readout = gesture::readout(&mut self.session, x, y);
        let Some(drag) = self.drag.as_mut() else {
            return false;
        };
        let (dx, dy) = (x - drag.last.0, y - drag.last.1);
        drag.last = (x, y);
        // Across a panel gap the drag keeps moving the panel it started on,
        // because the lookup uses the press point.
        self.session.pan(drag.start.0, drag.start.1, dx, dy)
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

    /// Zoom about the pointer, on the axes the modifiers pick. Returns true
    /// when the wheel moved the view.
    fn wheel(&mut self, delta: ScrollDelta) -> bool {
        let notches = match delta {
            ScrollDelta::Lines { y, .. } => f64::from(y),
            ScrollDelta::Pixels { y, .. } => gesture::notches(y),
        };
        if notches == 0.0 {
            return false;
        }
        let (x, y) = self.cursor;
        let axes = gesture::wheel_axes(self.modifiers.shift(), self.modifiers.control());
        self.session
            .zoom_axes(x, y, gesture::notch_factor(notches), axes)
    }

    /// Zoom about the pointer by the same step as one wheel notch. Returns true
    /// when the key moved the view.
    fn zoom(&mut self, inward: bool) -> bool {
        let (x, y) = self.cursor;
        self.session
            .zoom_axes(x, y, gesture::key_zoom(inward), Axes::Both)
    }

    /// Move the view with a key, on the panel under the pointer.
    fn key(&mut self, key: &Key, modifiers: Modifiers) -> Task<Message> {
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
            return if self.session.pan(x, y, dx, dy) {
                self.redraw()
            } else {
                Task::none()
            };
        }
        match key {
            Key::Named(Named::Home) => self.home(),
            Key::Character(typed) => match typed.as_str() {
                "s" if modifiers.control() => {
                    self.save();
                    Task::none()
                }
                "+" | "=" if self.zoom(true) => self.redraw(),
                "-" | "_" if self.zoom(false) => self.redraw(),
                _ => Task::none(),
            },
            _ => Task::none(),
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
        let mut task = Task::none();
        match step {
            0 => {
                save_frames(&self.session, &dir, "before");
                // One wheel notch on the left panel zooms both of its axes.
                self.moved(160.0, 150.0);
                if self.wheel(ScrollDelta::Lines { x: 0.0, y: 1.0 }) {
                    task = self.redraw();
                }
                save_frames(&self.session, &dir, "zoom");
            }
            1 => {
                // A 40 px drag on the right panel moves its content.
                self.moved(480.0, 150.0);
                self.press();
                let moved = self.moved(520.0, 150.0);
                self.drag = None;
                save_frames(&self.session, &dir, "pan");
                if moved {
                    task = self.redraw();
                }
            }
            2 => {
                task = self.home();
                save_frames(&self.session, &dir, "home");
            }
            3 => {
                task = self.key(&Key::Named(Named::ArrowRight), Modifiers::default());
                save_frames(&self.session, &dir, "key-pan");
                task = Task::batch([
                    task,
                    self.key(&Key::Character("+".into()), Modifiers::default()),
                ]);
                save_frames(&self.session, &dir, "key-zoom");
            }
            4 => {
                // Ctrl+S writes the figure at its own size.
                task = self.key(&Key::Character("s".into()), Modifiers::CTRL);
            }
            5 => {
                task = self.resize(Size::new(400.0, 300.0));
                save_frames(&self.session, &dir, "resize");
            }
            _ => return iced::exit(),
        }
        // Let the window draw between two steps, so the run is a window run and
        // not just a state run.
        task = Task::batch([
            task,
            Task::perform(async { std::thread::sleep(TEST_STEP) }, move |()| {
                Message::Test(step + 1)
            }),
        ]);
        task
    }

    /// Drag the window by its title bar, as a window manager does.
    fn drag_window(&mut self) -> Task<Message> {
        self.window.map_or_else(Task::none, window::drag)
    }

    /// Maximize the window, or put it back, on a double click of its title.
    fn maximize(&mut self) -> Task<Message> {
        self.window.map_or_else(Task::none, window::toggle_maximize)
    }

    /// Resize the window from one of its borders.
    fn resize_window(&mut self, direction: window::Direction) -> Task<Message> {
        self.window
            .map_or_else(Task::none, |id| window::drag_resize(id, direction))
    }

    /// Save the figure at its own size, at the limits on screen.
    fn save(&mut self) {
        let dir = working_dir();
        self.status = save::report(save_frame(&self.session, &dir)).0;
    }
}

/// What the window sends back to the figure.
#[derive(Clone)]
enum Message {
    Event(Event),
    Home,
    Save,
    /// The title bar's close button, which ends the window.
    Close,
    /// A press on the title bar, which moves the window.
    Drag,
    /// A double click on the title bar, which maximizes the window or puts it
    /// back.
    Maximize,
    /// A press on one of the window's borders, which resizes it.
    Resize(window::Direction),
    /// One step of the headless test hook.
    Test(usize),
    /// The window's id, its screen's size in logical pixels, and the pixels it
    /// draws per logical pixel, read when the window opens.
    Screen(window::Id, Option<Size>, f32),
    /// A job finished the frame it was asked for.
    Frame(Option<Pixels>),
}

fn update(state: &mut Figure, message: Message) -> Task<Message> {
    match message {
        Message::Event(Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })) => {
            state.key(&key, modifiers)
        }
        Message::Event(Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers))) => {
            state.modifiers = modifiers;
            Task::none()
        }
        Message::Event(Event::Mouse(mouse::Event::CursorMoved { position })) => {
            if state.follow(position) {
                state.redraw()
            } else {
                Task::none()
            }
        }
        Message::Event(Event::Mouse(mouse::Event::ButtonPressed(Button::Left))) => {
            state.press();
            Task::none()
        }
        Message::Event(Event::Mouse(mouse::Event::ButtonReleased(Button::Left))) => {
            state.drag = None;
            Task::none()
        }
        Message::Event(Event::Mouse(mouse::Event::WheelScrolled { delta })) => {
            if state.wheel(delta) {
                state.redraw()
            } else {
                Task::none()
            }
        }
        Message::Event(Event::Window(window::Event::Resized(size))) => state.resize(size),
        Message::Event(Event::Window(window::Event::Rescaled(scale))) => state.rescale(scale),
        Message::Home => state.home(),
        Message::Save => {
            state.save();
            Task::none()
        }
        Message::Close => iced::exit(),
        Message::Drag => state.drag_window(),
        Message::Maximize => state.maximize(),
        Message::Resize(direction) => state.resize_window(direction),
        Message::Test(step) => state.test_step(step),
        Message::Screen(id, screen, scale) => state.opened(id, screen, scale),
        Message::Frame(frame) => state.drew(frame),
        Message::Event(_) => Task::none(),
    }
}

/// One small button of the bar.
fn bar_button(label: &'static str, message: Message) -> Element<'static, Message> {
    button(text(label).size(12))
        .padding([1, 6])
        .on_press(message)
        .into()
}

/// The close button's look: it shows nothing until the pointer is on it, then
/// the red of a window's own close button.
fn close_style(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = button::Style {
        text_color: theme.extended_palette().background.weak.text,
        ..button::Style::default()
    };
    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        style.background = Some(Background::Color(Color::from_rgb(0.78, 0.16, 0.16)));
        style.text_color = Color::WHITE;
    }
    style
}

/// The window's own decorations: the title, which moves the window, and the
/// close button at the right edge.
fn title_bar() -> Element<'static, Message> {
    let handle = mouse_area(
        container(text(TITLE).size(11))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([0, 8])
            .align_y(Vertical::Center),
    )
    .on_press(Message::Drag)
    .on_double_click(Message::Maximize)
    .interaction(mouse::Interaction::Grab);
    let close = button(text("\u{2715}").size(12))
        .width(Length::Fixed(CLOSE_WIDTH))
        .height(Length::Fill)
        .padding(0)
        .style(close_style)
        .on_press(Message::Close);
    container(
        row![handle, close]
            .spacing(0)
            .height(Length::Fixed(TITLE_HEIGHT)),
    )
    .style(|theme: &Theme| container::Style {
        background: Some(theme.extended_palette().background.weak.color.into()),
        ..container::Style::default()
    })
    .into()
}

/// One border of the window: a press on it resizes the window, which a window
/// without platform decorations cannot do otherwise.
fn grip(direction: window::Direction) -> Element<'static, Message> {
    use window::Direction;
    let corner = GRIP * 2.0;
    let (width, height, x, y, interaction) = match direction {
        Direction::North => (
            Length::Fill,
            Length::Fixed(GRIP),
            Horizontal::Left,
            Vertical::Top,
            mouse::Interaction::ResizingVertically,
        ),
        Direction::South => (
            Length::Fill,
            Length::Fixed(GRIP),
            Horizontal::Left,
            Vertical::Bottom,
            mouse::Interaction::ResizingVertically,
        ),
        Direction::West => (
            Length::Fixed(GRIP),
            Length::Fill,
            Horizontal::Left,
            Vertical::Top,
            mouse::Interaction::ResizingHorizontally,
        ),
        Direction::East => (
            Length::Fixed(GRIP),
            Length::Fill,
            Horizontal::Right,
            Vertical::Top,
            mouse::Interaction::ResizingHorizontally,
        ),
        Direction::NorthWest => (
            Length::Fixed(corner),
            Length::Fixed(corner),
            Horizontal::Left,
            Vertical::Top,
            mouse::Interaction::ResizingDiagonallyUp,
        ),
        Direction::NorthEast => (
            Length::Fixed(corner),
            Length::Fixed(corner),
            Horizontal::Right,
            Vertical::Top,
            mouse::Interaction::ResizingDiagonallyDown,
        ),
        Direction::SouthWest => (
            Length::Fixed(corner),
            Length::Fixed(corner),
            Horizontal::Left,
            Vertical::Bottom,
            mouse::Interaction::ResizingDiagonallyDown,
        ),
        Direction::SouthEast => (
            Length::Fixed(corner),
            Length::Fixed(corner),
            Horizontal::Right,
            Vertical::Bottom,
            mouse::Interaction::ResizingDiagonallyUp,
        ),
    };
    let area = mouse_area(Space::new().width(width).height(height))
        .on_press(Message::Resize(direction))
        .interaction(interaction);
    container(area)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(x)
        .align_y(y)
        .into()
}

fn view(state: &Figure) -> Element<'_, Message> {
    let bar = row![
        bar_button("Home", Message::Home),
        bar_button("Save", Message::Save),
        text(&state.readout).size(11),
        text(&state.status).size(11),
    ]
    .width(Length::Fill)
    .spacing(6)
    .padding(2)
    .height(Length::Fixed(BAR_HEIGHT));
    // The title bar takes the top and the bar follows it, so the figure starts
    // under both and its pixels map one to one, with no offset in the renderer.
    let content = column![
        title_bar(),
        bar,
        iced::widget::image(state.image.clone())
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .spacing(0);
    // The window draws its own decorations, so its borders resize it.
    let mut window = Stack::with_children([content.into()]);
    for direction in [
        window::Direction::North,
        window::Direction::South,
        window::Direction::West,
        window::Direction::East,
        window::Direction::NorthWest,
        window::Direction::NorthEast,
        window::Direction::SouthWest,
        window::Direction::SouthEast,
    ] {
        window = window.push(grip(direction));
    }
    window.into()
}

fn subscription(_state: &Figure) -> Subscription<Message> {
    iced::event::listen().map(Message::Event)
}

/// Show an interactive session in an Iced window, and block until it closes.
///
/// The window starts at the figure's size plus its title bar and bar, capped
/// to fit a typical screen, and is then capped again to the screen it opened
/// on, in that screen's own pixels. A resize lays the figure out again at the
/// window's size, so the image is never stretched.
pub(super) fn show_session(mut session: Session) -> Result<(), ShowError> {
    require_display()?;
    let (width, height) = session.size();
    let (width, height) = window_size(width, height);
    // The figure fills the area above the bar.
    session.resize(width, height);
    // Draw the first frame before the window exists, so a render error is
    // reported instead of an empty window.
    let frame = session
        .frame_rgba()
        .map_err(|error| ShowError::Window(error.into_message()))?;
    let slot = Arc::new(Mutex::new(Some(Figure::new(session, frame))));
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
            size: Size::new(width as f32, height as f32 + CHROME_HEIGHT),
            // The view draws the decorations, so the title bar and its close
            // button look the same on every platform, including a session that
            // draws no title bar of its own.
            decorations: false,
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
        let first = match session.frame_rgba() {
            Ok(frame) => frame,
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
        // The window grows by its title bar and bar, so 300 px keeps 252 px.
        assert_eq!(
            &read("resize.png")[16..24],
            &[0, 0, 1, 144, 0, 0, 0, 252],
            "a resize must draw a 400x252 figure"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A window bigger than its screen is cut down to the screen, so a figure
    /// on a high-density screen still opens inside the display.
    #[test]
    fn a_window_bigger_than_its_screen_is_clamped() {
        // 1440x900 plus the bar, on a screen that shows 960x540 logical pixels.
        let asked = Size::new(1440.0, 900.0 + CHROME_HEIGHT);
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
        assert_eq!(fit_window(asked, Size::new(1440.0, 948.0)), None);
        assert_eq!(fit_window(asked, Size::new(1920.0, 1080.0)), None);
    }

    /// A high-density screen draws the figure at its own pixels, so the window
    /// never stretches a smaller image.
    #[test]
    fn a_high_density_screen_draws_the_figure_at_its_own_pixels() {
        let mut figure = figure(std::env::temp_dir());
        let _ = figure.resize(Size::new(640.0, 300.0 + CHROME_HEIGHT));
        assert_eq!(figure.session.size(), (640, 300));
        let _ = figure.rescale(2.0);
        assert_eq!(figure.session.size(), (1280, 600));
        // The pointer is logical and the figure is physical, so the pointer
        // lands on the pixel it points at.
        figure.follow(Point::new(320.0, CHROME_HEIGHT + 150.0));
        assert_eq!(figure.cursor, (640.0, 300.0));
        let _ = figure.rescale(1.0);
        assert_eq!(figure.session.size(), (640, 300));
        figure.follow(Point::new(320.0, CHROME_HEIGHT + 150.0));
        assert_eq!(figure.cursor, (320.0, 150.0));
    }

    /// A move asks for a frame in the background, so the UI thread draws
    /// nothing and the pointer is never held back by a frame.
    #[test]
    fn a_move_asks_for_a_background_frame() {
        let mut figure = figure(std::env::temp_dir());
        let first = figure.image.id();
        figure.moved(480.0, 150.0);
        figure.press();
        assert!(figure.moved(520.0, 150.0), "the drag must pan");
        let _ = figure.redraw();
        assert_eq!(
            figure.image.id(),
            first,
            "the move must not draw on the UI thread"
        );
        assert!(figure.frames.drawing());
        // The job finishes, so the frame is shown and nothing is left to draw.
        let frame = figure.session.job().render().expect("a frame");
        let _ = figure.drew(Some(frame));
        assert_ne!(figure.image.id(), first, "the finished frame is shown");
        assert!(!figure.frames.drawing());
        assert!(!figure.frames.waiting(), "no frame is left waiting");
    }

    /// A frame the pointer outruns is replaced, never queued, so a fast drag
    /// leaves one frame of work behind it.
    #[test]
    fn a_frame_the_pointer_outruns_is_replaced() {
        let mut figure = figure(std::env::temp_dir());
        figure.moved(480.0, 150.0);
        figure.press();
        figure.moved(520.0, 150.0);
        let _ = figure.redraw();
        // The pointer keeps moving while the job draws.
        assert!(figure.moved(560.0, 150.0), "the drag must pan again");
        let _ = figure.redraw();
        assert!(figure.frames.drawing());
        assert!(figure.frames.waiting(), "one request waits, not a queue");
        // The finished frame is shown, and the newest request starts.
        let frame = figure.session.job().render().expect("a frame");
        let _ = figure.drew(Some(frame));
        assert!(figure.frames.drawing());
        assert!(!figure.frames.waiting(), "no backlog is left");
    }

    /// Home and a resize are not gestures, but they still draw the frame the
    /// gesture left behind, so each asks for a new one.
    #[test]
    fn home_and_a_resize_ask_for_a_new_frame() {
        let mut figure = figure(std::env::temp_dir());
        figure.moved(480.0, 150.0);
        figure.press();
        figure.moved(520.0, 150.0);
        let _ = figure.redraw();
        assert!(figure.frames.drawing());
        let _ = figure.home();
        assert!(
            figure.frames.waiting(),
            "Home asks for a new frame, so the screen follows the reset"
        );
        // The job that draws now finishes, and the reset frame starts.
        let frame = figure.session.job().render().expect("a frame");
        let _ = figure.drew(Some(frame));
        assert!(figure.frames.drawing());
        let _ = figure.resize(Size::new(500.0, 400.0 + CHROME_HEIGHT));
        assert_eq!(figure.session.size(), (500, 400));
        assert!(
            figure.frames.waiting(),
            "a resize asks for a frame at the new size"
        );
    }

    /// The bar follows the pointer while a drag is held: it reads the frame on
    /// screen, before the pan, so a move lays the figure out once.
    #[test]
    fn a_drag_reads_the_data_under_the_pointer() {
        let mut figure = figure(std::env::temp_dir());
        figure.moved(480.0, 150.0);
        let pressed = figure.readout.clone();
        assert!(!pressed.is_empty(), "the pointer is over the figure");
        figure.press();
        assert!(figure.moved(520.0, 150.0), "the drag must pan");
        assert_ne!(
            figure.readout, pressed,
            "the bar must follow the pointer, not the press point"
        );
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
        let on_figure = |x: f32, y: f32| Point::new(x, y + CHROME_HEIGHT);
        figure.follow(on_figure(480.0, 150.0));
        figure.press();
        figure.follow(on_figure(520.0, 150.0));
        let panned = frame(&figure);
        assert_ne!(before, panned, "the drag must pan");
        // Go up onto the bar, then come back to the same figure pixel.
        figure.follow(Point::new(520.0, CHROME_HEIGHT / 2.0));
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
