#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Litepen: lightweight screen annotation overlay.
//! Keys: P pen, H highlighter, E eraser, 1-5 color, - / + (or [ / ]) size, , / . polygon sides,
//! S snapshot, Z undo, C clear, Esc quit.
//! Global hotkey Ctrl+Alt+D toggles drawing / click-through.

mod capture;
mod layered;
mod shapes;
mod text;
mod toolbar;

use std::{
    cell::OnceCell,
    rc::Rc,
    time::{Duration, Instant},
};

use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use layered::Layered;
use shapes::{Kind, Stroke};
use tiny_skia::{Color, PixmapMut};
use toolbar::{Dock, Drag, Hsv, Item, MAX_WIDTH, MIN_WIDTH, Popup, TOOL_COUNT, Tool, View};
use tray_icon::{
    Icon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem},
};
use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalPosition, PhysicalSize},
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    platform::windows::WindowAttributesExtWindows,
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Window, WindowId, WindowLevel},
};

pub const COLORS: [(u8, u8, u8); 5] = [
    (230, 40, 40),
    (40, 120, 240),
    (40, 190, 80),
    (250, 200, 20),
    (20, 20, 20),
];
pub const COLOR_NAMES: [&str; 5] = ["Red", "Blue", "Green", "Yellow", "Black"];

const HIGHLIGHT_ALPHA: u8 = 100;
const HIGHLIGHT_WIDTH_MULT: f32 = 3.0;
const TOAST_DURATION: Duration = Duration::from_millis(3500);
const SIDES: std::ops::RangeInclusive<u8> = 3..=12;
/// Nearly invisible (1/255) fill that makes the whole screen catch the mouse while drawing.
/// Fully transparent pixels would let clicks fall through to the apps below.
fn input_catcher() -> Color {
    Color::from_rgba8(0, 0, 0, 1)
}

enum UserEvent {
    Toggle,
    Quit,
}

pub struct App {
    pub drawing: bool,
    // The owned UI window must be dropped before its annotation-window owner.
    ui_layered: Option<Layered>,
    ui_window: Option<Rc<Window>>,
    layered: Option<Layered>,
    window: Option<Rc<Window>>,
    strokes: Vec<Stroke>,
    current: Option<Stroke>,
    pub tool: Tool,
    pub color: (u8, u8, u8),
    pub hsv: Hsv,
    pub popup: Option<Popup>,
    drag: Option<Drag>,
    /// Stroke width per tool (for the eraser: its radius).
    widths: [f32; TOOL_COUNT],
    pub fill: bool,
    pub sides: u8,
    pub dock: Dock,
    erasing: bool,
    cursor: PhysicalPosition<f64>,
    pub hover: Option<Item>,
    hide_ui: bool,
    toast: Option<(String, Instant)>,
    font: OnceCell<Option<fontdue::Font>>,
}

impl App {
    fn new() -> Self {
        let mut widths = [4.0; TOOL_COUNT];
        widths[Tool::Highlighter as usize] = 6.0;
        widths[Tool::Eraser as usize] = 10.0;
        Self {
            drawing: true,
            ui_layered: None,
            ui_window: None,
            layered: None,
            window: None,
            strokes: Vec::new(),
            current: None,
            tool: Tool::Pen,
            color: COLORS[0],
            hsv: toolbar::rgb_to_hsv(COLORS[0]),
            popup: None,
            drag: None,
            widths,
            fill: false,
            sides: 6,
            dock: Dock::Left,
            erasing: false,
            cursor: PhysicalPosition::new(0.0, 0.0),
            hover: None,
            hide_ui: false,
            toast: None,
            font: OnceCell::new(),
        }
    }

    /// Register the optional shortcut, retaining toolbar and tray control on failure.
    fn register_hotkey(&mut self) -> Option<GlobalHotKeyManager> {
        let hotkey = GlobalHotKeyManager::new().and_then(|manager| {
            manager.register(HotKey::new(
                Some(Modifiers::CONTROL | Modifiers::ALT),
                Code::KeyD,
            ))?;
            Ok(manager)
        });
        // Retain a successful manager for the event loop lifetime. Registration failure is
        // nonfatal: both the toolbar and tray still offer the toggle action.
        match hotkey {
            Ok(manager) => Some(manager),
            Err(e) => {
                eprintln!("Global hotkey unavailable: {e}");
                self.toast = Some((
                    "Ctrl+Alt+D unavailable. Use the toolbar or tray to toggle.".into(),
                    Instant::now() + TOAST_DURATION,
                ));
                None
            }
        }
    }

    /// Tooltip font, loaded on first use.
    pub fn font(&self) -> Option<&fontdue::Font> {
        self.font.get_or_init(text::load).as_ref()
    }

    /// The current tool's width.
    pub fn width(&self) -> f32 {
        self.widths[self.tool as usize]
    }

    /// Width and alpha a new stroke with the current tool would get.
    pub fn stroke_style(&self) -> (f32, u8) {
        if self.tool == Tool::Highlighter {
            (self.width() * HIGHLIGHT_WIDTH_MULT, HIGHLIGHT_ALPHA)
        } else {
            (self.width(), 255)
        }
    }

    fn set_width(&mut self, w: f32) {
        self.widths[self.tool as usize] = w.clamp(MIN_WIDTH, MAX_WIDTH);
    }

    fn scale(&self) -> f32 {
        self.window
            .as_ref()
            .map_or(1.0, |w| w.scale_factor() as f32)
    }

    fn view(&self) -> View {
        let size = self
            .window
            .as_ref()
            .map(|w| w.inner_size())
            .unwrap_or_default();
        View {
            w: size.width as f32,
            h: size.height as f32,
            s: self.scale(),
            dock: self.dock,
        }
    }

    fn render(&self, pm: &mut PixmapMut) {
        pm.fill(Color::TRANSPARENT);
        if self.drawing {
            pm.fill(input_catcher());
        }
        for s in self.strokes.iter().chain(self.current.iter()) {
            shapes::draw(pm, s);
        }
    }

    fn render_ui(&self, pm: &mut PixmapMut) {
        pm.fill(Color::TRANSPARENT);
        if !self.hide_ui {
            let v = View {
                w: pm.width() as f32,
                h: pm.height() as f32,
                ..self.view()
            };
            toolbar::draw(pm, self, v);
            if let Some((msg, _)) = &self.toast {
                toolbar::draw_toast(pm, self, msg, v.s);
            }
        }
    }

    fn redraw(&mut self) {
        let Some(window) = self.window.clone() else {
            return;
        };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        // Taken out of `self` so `render` can borrow the rest of the app immutably.
        let Some(mut layered) = self.layered.take() else {
            return;
        };
        if let Some(buf) = layered.buffer(size.width, size.height) {
            if let Some(mut pm) = PixmapMut::from_bytes(buf, size.width, size.height) {
                self.render(&mut pm);
            }
        }
        layered.present();
        self.layered = Some(layered);
        if let Some(mut ui) = self.ui_layered.take() {
            if let Some(buf) = ui.buffer(size.width, size.height)
                && let Some(mut pm) = PixmapMut::from_bytes(buf, size.width, size.height)
            {
                self.render_ui(&mut pm);
                ui.present();
            }
            self.ui_layered = Some(ui);
        }
    }

    fn request_redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Switch annotation input while the separate toolbar remains interactive.
    fn set_drawing(&mut self, on: bool) {
        if let Some(layered) = &self.layered
            && let Err(e) = layered.set_click_through(!on)
        {
            self.toast = Some((
                format!("Could not switch mouse input: {e}"),
                Instant::now() + TOAST_DURATION,
            ));
            self.request_redraw();
            return;
        }
        self.drawing = on;
        self.current = None;
        self.erasing = false;
        self.drag = None;
        self.popup = None;
        if on {
            if let Some(w) = &self.ui_window {
                w.focus_window();
            }
        }
        self.request_redraw();
    }

    fn set_color(&mut self, rgb: (u8, u8, u8)) {
        self.color = rgb;
        if self.tool == Tool::Eraser {
            self.tool = Tool::Pen;
        }
    }

    fn change_sides(&mut self, delta: i8) {
        self.sides = self
            .sides
            .saturating_add_signed(delta)
            .clamp(*SIDES.start(), *SIDES.end());
        self.request_redraw();
    }

    fn activate(&mut self, el: &ActiveEventLoop, item: Item) {
        // Choosing anything that affects drawing means you want to draw again.
        if !self.drawing
            && matches!(
                item,
                Item::Tool(_) | Item::Fill | Item::Color(_) | Item::Picker | Item::Size
            )
        {
            self.set_drawing(true);
        }
        let toggled = |cur: Option<Popup>, p| if cur == Some(p) { None } else { Some(p) };
        match item {
            Item::Tool(t) => self.tool = t,
            Item::Fill => self.fill = !self.fill,
            Item::Color(i) => {
                self.set_color(COLORS[i]);
                self.hsv = toolbar::rgb_to_hsv(COLORS[i]);
            }
            Item::Picker => self.popup = toggled(self.popup, Popup::Color),
            Item::Size => self.popup = toggled(self.popup, Popup::Size),
            Item::Snapshot => self.snapshot(),
            Item::Undo => {
                self.strokes.pop();
            }
            Item::Clear => self.strokes.clear(),
            Item::Dock => self.dock = self.dock.next(),
            Item::PassThrough => self.set_drawing(!self.drawing),
            Item::Quit => el.exit(),
        }
        if !matches!(item, Item::Picker | Item::Size) {
            self.popup = None;
        }
        self.request_redraw();
    }

    /// Hide the UI, grab the screen, save it, then show a toast with the result.
    fn snapshot(&mut self) {
        let Some(window) = self.window.clone() else {
            return;
        };
        self.hide_ui = true;
        self.redraw();
        std::thread::sleep(Duration::from_millis(150)); // let the compositor show the cleaned frame
        let pos = window.inner_position().unwrap_or_default();
        let size = window.inner_size();
        let msg = match capture::save_snapshot(pos.x, pos.y, size.width, size.height) {
            Ok(path) => format!("Saved {}", path.display()),
            Err(e) => format!("Snapshot failed: {e}"),
        };
        self.hide_ui = false;
        self.toast = Some((msg, Instant::now() + TOAST_DURATION));
    }

    fn erase_at(&mut self, x: f32, y: f32) {
        let radius = self.widths[Tool::Eraser as usize];
        let before = self.strokes.len();
        self.strokes
            .retain(|s| !shapes::hit(s, x, y, radius + s.width / 2.0));
        if self.strokes.len() != before {
            self.request_redraw();
        }
    }

    fn begin_stroke(&mut self, x: f32, y: f32) {
        let kind = match self.tool {
            Tool::Pen | Tool::Highlighter => Kind::Free,
            Tool::Line => Kind::Line,
            Tool::Arrow => Kind::Arrow,
            Tool::Rect => Kind::Rect,
            Tool::Ellipse => Kind::Ellipse,
            Tool::Polygon => Kind::Polygon(self.sides),
            Tool::Eraser => return,
        };
        let (width, alpha) = self.stroke_style();
        self.current = Some(Stroke {
            kind,
            points: vec![(x, y)],
            color: self.color,
            alpha,
            width,
            fill: self.fill,
        });
        self.request_redraw();
    }

    fn apply_drag(&mut self, d: Drag, x: f32, y: f32) {
        let v = self.view();
        match d {
            Drag::Sv | Drag::Hue => {
                self.hsv = toolbar::drag_color(d, v, x, y, self.hsv);
                self.set_color(toolbar::hsv_to_rgb(self.hsv));
            }
            Drag::Size => self.set_width(toolbar::drag_size(v, x)),
        }
        self.request_redraw();
    }

    fn on_press(&mut self, el: &ActiveEventLoop) {
        let (x, y) = (self.cursor.x as f32, self.cursor.y as f32);
        let v = self.view();
        self.hover = None;
        if let Some(item) = toolbar::hit(v, x, y) {
            self.activate(el, item);
        } else if let Some(d) = self.popup.and_then(|p| toolbar::popup_hit(v, p, x, y)) {
            self.drag = Some(d);
            self.apply_drag(d, x, y);
        } else if toolbar::over_ui(v, self.popup, x, y) || !self.drawing {
            // Bar/popup padding, or input queued before switching modes.
        } else {
            self.popup = None;
            if self.tool == Tool::Eraser {
                self.erasing = true;
                self.erase_at(x, y);
            } else {
                self.begin_stroke(x, y);
            }
            self.request_redraw();
        }
    }

    fn on_release(&mut self) {
        self.drag = None;
        self.erasing = false;
        if let Some(s) = self.current.take() {
            if !s.is_degenerate() {
                self.strokes.push(s);
            }
            self.request_redraw();
        }
    }

    fn on_move(&mut self, position: PhysicalPosition<f64>) {
        self.cursor = position;
        let (x, y) = (position.x as f32, position.y as f32);
        if let Some(d) = self.drag {
            self.apply_drag(d, x, y);
        } else if self.erasing {
            self.erase_at(x, y);
        } else if let Some(s) = &mut self.current {
            s.drag_to((x, y));
            self.request_redraw();
        } else {
            let hover = toolbar::hit(self.view(), x, y);
            if hover != self.hover {
                self.hover = hover;
                self.request_redraw();
            }
        }
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn user_event(&mut self, el: &ActiveEventLoop, e: UserEvent) {
        match e {
            UserEvent::Toggle => self.set_drawing(!self.drawing),
            UserEvent::Quit => el.exit(),
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        match &self.toast {
            Some((_, deadline)) if Instant::now() >= *deadline => {
                self.toast = None;
                self.request_redraw();
                el.set_control_flow(ControlFlow::Wait);
            }
            Some((_, deadline)) => el.set_control_flow(ControlFlow::WaitUntil(*deadline)),
            None => el.set_control_flow(ControlFlow::Wait),
        }
    }

    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes()
            .with_title("Litepen")
            .with_window_icon(window_icon())
            .with_decorations(false)
            .with_window_level(WindowLevel::AlwaysOnTop);
        // Exactly the work area, with no resize border: a maximized window keeps an invisible
        // frame, which makes its client area differ from the window rectangle.
        attrs = match layered::work_area() {
            Some((x, y, w, h)) => attrs
                .with_resizable(false)
                .with_position(PhysicalPosition::new(x, y))
                .with_inner_size(PhysicalSize::new(w, h)),
            None => attrs.with_maximized(true),
        };
        let window = Rc::new(el.create_window(attrs).unwrap());
        if let Ok(RawWindowHandle::Win32(h)) = window.window_handle().map(|h| h.as_raw()) {
            self.layered = Some(Layered::new(h.hwnd.get()));
            // An owned window always stays above its owner. Transparent pixels outside the
            // controls pass input to the annotation window (or the apps below it).
            let ui_attrs = Window::default_attributes()
                .with_title("Litepen toolbar")
                .with_decorations(false)
                .with_resizable(false)
                .with_skip_taskbar(true)
                .with_owner_window(h.hwnd.get())
                .with_position(window.inner_position().unwrap_or_default())
                .with_inner_size(window.inner_size());
            let ui = Rc::new(el.create_window(ui_attrs).unwrap());
            if let Ok(RawWindowHandle::Win32(h)) = ui.window_handle().map(|h| h.as_raw()) {
                self.ui_layered = Some(Layered::new(h.hwnd.get()));
            }
            self.ui_window = Some(ui);
        }
        self.window = Some(window);
        self.request_redraw();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::Resized(size) => {
                if self.window.as_ref().is_some_and(|w| w.id() == id)
                    && let Some(ui) = &self.ui_window
                {
                    let _ = ui.request_inner_size(size);
                }
                self.request_redraw();
            }
            WindowEvent::Moved(position) => {
                if self.window.as_ref().is_some_and(|w| w.id() == id)
                    && let Some(ui) = &self.ui_window
                {
                    ui.set_outer_position(position);
                }
            }
            WindowEvent::CursorMoved { position, .. } => self.on_move(position),
            WindowEvent::CursorLeft { .. } if self.hover.take().is_some() => self.request_redraw(),
            WindowEvent::MouseWheel { delta, .. } if self.tool == Tool::Polygon => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if dy != 0.0 {
                    self.change_sides(if dy > 0.0 { 1 } else { -1 });
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => self.on_press(el),
                ElementState::Released => self.on_release(),
            },
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key.as_ref() {
                    Key::Named(NamedKey::Escape) => el.exit(),
                    Key::Character(c) => {
                        let item = match c {
                            "1" | "2" | "3" | "4" | "5" => {
                                Some(Item::Color(c.parse::<usize>().unwrap() - 1))
                            }
                            "p" | "P" => Some(Item::Tool(Tool::Pen)),
                            "h" | "H" => Some(Item::Tool(Tool::Highlighter)),
                            "e" | "E" => Some(Item::Tool(Tool::Eraser)),
                            "s" | "S" => Some(Item::Snapshot),
                            "z" | "Z" => Some(Item::Undo),
                            "c" | "C" => Some(Item::Clear),
                            // + and - are single keys on most layouts (and the numpad);
                            // = is + without Shift on US keyboards.
                            "[" | "-" => {
                                self.set_width(self.width() - 1.0);
                                self.request_redraw();
                                None
                            }
                            "]" | "+" | "=" => {
                                self.set_width(self.width() + 1.0);
                                self.request_redraw();
                                None
                            }
                            "," => {
                                self.change_sides(-1);
                                None
                            }
                            "." => {
                                self.change_sides(1);
                                None
                            }
                            _ => None,
                        };
                        if let Some(item) = item {
                            self.activate(el, item);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// The logo cropped to its pen-and-stroke emblem (the wordmark is unreadable at icon sizes),
/// scaled to `size` x `size` straight-alpha RGBA. `None` when the logo wasn't present at build.
#[cfg(has_logo)]
fn logo_rgba(size: u32) -> Option<Vec<u8>> {
    use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
    let logo = Pixmap::decode_png(include_bytes!("../assets/logo/Litepen.png")).ok()?;
    let (w, h) = (logo.width(), logo.height());
    // The emblem sits above the wordmark (which starts ~66% down); ignore faint edge speckle.
    let rows = (h as f32 * 0.65) as u32;
    let (mut x0, mut y0, mut x1, mut y1) = (w, rows, 0, 0);
    for y in 0..rows {
        for x in 0..w {
            if logo.pixel(x, y)?.alpha() > 100 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let side = (x1 - x0).max(y1 - y0) as f32;
    let k = size as f32 / side;
    // Centre the emblem inside the square icon.
    let off = (
        (side - (x1 - x0) as f32) / 2.0,
        (side - (y1 - y0) as f32) / 2.0,
    );
    // Cut out just the emblem first, so nothing outside it (the wordmark) can land in the square.
    let emblem = logo.clone_rect(tiny_skia::IntRect::from_xywh(
        x0 as i32,
        y0 as i32,
        x1 - x0 + 1,
        y1 - y0 + 1,
    )?)?;
    let mut out = Pixmap::new(size, size)?;
    out.draw_pixmap(
        0,
        0,
        emblem.as_ref(),
        &PixmapPaint {
            quality: FilterQuality::Bicubic,
            ..Default::default()
        },
        Transform::from_scale(k, k).post_translate(off.0 * k, off.1 * k),
        None,
    );
    // tiny-skia stores premultiplied pixels; icon APIs want straight RGBA.
    Some(
        out.pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect(),
    )
}

#[cfg(not(has_logo))]
fn logo_rgba(_size: u32) -> Option<Vec<u8>> {
    None
}

fn window_icon() -> Option<winit::window::Icon> {
    winit::window::Icon::from_rgba(logo_rgba(64)?, 64, 64).ok()
}

fn tray_icon() -> Icon {
    match logo_rgba(32) {
        Some(rgba) => Icon::from_rgba(rgba, 32, 32).unwrap(),
        None => Icon::from_rgba(
            (0..16 * 16).flat_map(|_| [230u8, 40, 40, 255]).collect(),
            16,
            16,
        )
        .unwrap(),
    }
}

fn main() {
    let el = EventLoop::<UserEvent>::with_user_event().build().unwrap();
    el.set_control_flow(ControlFlow::Wait);

    let proxy: EventLoopProxy<UserEvent> = el.create_proxy();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state == HotKeyState::Pressed {
            let _ = proxy.send_event(UserEvent::Toggle);
        }
    }));
    let mut app = App::new();
    let _manager = app.register_hotkey();
    let toggle_label = if _manager.is_some() {
        "Toggle draw / click-through (Ctrl+Alt+D)"
    } else {
        "Toggle draw / click-through (hotkey unavailable)"
    };
    let toggle_item = MenuItem::new(toggle_label, true, None);
    let quit_item = MenuItem::new("Quit Litepen", true, None);
    let menu = Menu::new();
    menu.append_items(&[&toggle_item, &quit_item]).unwrap();
    let (toggle_id, quit_id) = (toggle_item.id().clone(), quit_item.id().clone());
    let proxy = el.create_proxy();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        let ev = if e.id == toggle_id {
            UserEvent::Toggle
        } else if e.id == quit_id {
            UserEvent::Quit
        } else {
            return;
        };
        let _ = proxy.send_event(ev);
    })));
    let _tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Litepen")
        .with_icon(tray_icon())
        .build()
        .unwrap();

    el.run_app(&mut app).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Pixmap;

    #[test]
    fn hotkey_conflict_keeps_toolbar_fallback_available() {
        let blocker = GlobalHotKeyManager::new().unwrap();
        match blocker.register(HotKey::new(
            Some(Modifiers::CONTROL | Modifiers::ALT),
            Code::KeyD,
        )) {
            Ok(()) | Err(global_hotkey::Error::AlreadyRegistered(_)) => {}
            Err(e) => panic!("could not arrange hotkey conflict: {e}"),
        }
        let mut app = App::new();
        assert!(app.register_hotkey().is_none());
        assert!(
            app.toast
                .as_ref()
                .unwrap()
                .0
                .contains("Use the toolbar or tray")
        );
        app.set_drawing(false);
        assert!(!app.drawing);
        app.set_drawing(true);
        assert!(app.drawing);
    }

    /// Renders every shape plus the toolbar, a popup and a tooltip. Set LITEPEN_RENDER_OUT to a
    /// directory to also save frames (and the icons) as PNGs for eyeballing.
    #[test]
    fn renders_full_frames() {
        let mut app = App::new();
        let mk = |kind, pts: &[(f32, f32)], color| Stroke {
            kind,
            points: pts.to_vec(),
            color,
            alpha: 255,
            width: 5.0,
            fill: false,
        };
        app.strokes = vec![
            mk(
                Kind::Free,
                &[(300., 300.), (380., 380.), (460., 320.), (540., 400.)],
                COLORS[0],
            ),
            mk(Kind::Line, &[(300., 450.), (600., 520.)], COLORS[1]),
            mk(Kind::Arrow, &[(300., 600.), (600., 560.)], COLORS[2]),
            mk(Kind::Rect, &[(700., 300.), (900., 420.)], COLORS[3]),
            mk(
                Kind::Ellipse,
                &[(700., 480.), (900., 600.)],
                (255, 105, 180),
            ),
            mk(Kind::Polygon(8), &[(1100., 400.), (1200., 400.)], COLORS[1]),
        ];
        app.strokes[3].fill = true;
        app.hover = Some(Item::Size);
        let frames = [
            ("left_size", Dock::Left, Some(Popup::Size), true),
            ("top_color", Dock::Top, Some(Popup::Color), true),
            ("right_passthrough", Dock::Right, None, false),
        ];
        for (name, dock, popup, drawing) in frames {
            app.dock = dock;
            app.popup = popup;
            app.drawing = drawing;
            app.hsv = (320.0, 0.6, 1.0);
            app.color = toolbar::hsv_to_rgb(app.hsv);
            let mut pm = Pixmap::new(1920, 1080).unwrap();
            app.render(&mut pm.as_mut());
            let mut ui = Pixmap::new(1920, 1080).unwrap();
            app.render_ui(&mut ui.as_mut());
            // Controls and annotations must remain on separate native surfaces.
            assert_eq!(ui.pixel(380, 380).unwrap().alpha(), 0, "{name}");
            assert!(
                pm.pixel(380, 380).unwrap().alpha() > 0,
                "annotation missing: {name}"
            );
            assert!(
                ui.pixels().iter().any(|p| p.alpha() > 0),
                "toolbar missing: {name}"
            );
            pm.draw_pixmap(
                0,
                0,
                ui.as_ref(),
                &Default::default(),
                tiny_skia::Transform::identity(),
                None,
            );
            // Click-through mode must not paint the input catcher over empty space.
            let corner_alpha = pm.pixel(1800, 1000).unwrap().alpha();
            assert_eq!(corner_alpha, if drawing { 1 } else { 0 }, "{name}");
            if let Some(dir) = std::env::var_os("LITEPEN_RENDER_OUT") {
                pm.save_png(std::path::Path::new(&dir).join(format!("{name}.png")))
                    .unwrap();
            }
        }
    }

    #[test]
    #[cfg(has_logo)]
    fn logo_icons_are_visible() {
        for size in [32u32, 64] {
            let rgba = logo_rgba(size).expect("logo decodes");
            let visible = rgba.chunks(4).filter(|p| p[3] > 128).count();
            assert!(
                visible > (size * size / 5) as usize,
                "{size}px icon is mostly empty: {visible}"
            );
            if let Some(dir) = std::env::var_os("LITEPEN_RENDER_OUT") {
                let mut bg = Pixmap::new(size, size).unwrap();
                bg.fill(Color::from_rgba8(120, 120, 130, 255));
                let mut ic = Pixmap::new(size, size).unwrap();
                for (d, p) in ic.pixels_mut().iter_mut().zip(rgba.chunks(4)) {
                    *d = tiny_skia::ColorU8::from_rgba(p[0], p[1], p[2], p[3]).premultiply();
                }
                bg.draw_pixmap(
                    0,
                    0,
                    ic.as_ref(),
                    &Default::default(),
                    tiny_skia::Transform::identity(),
                    None,
                );
                bg.save_png(std::path::Path::new(&dir).join(format!("icon{size}.png")))
                    .unwrap();
            }
        }
    }
}
