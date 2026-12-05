//! Litepen: lightweight screen annotation overlay.
//! Keys: P pen, H highlighter, E eraser, 1-5 colour, [ / ] width, Z undo, C clear, Esc quit.
//! Global hotkey Ctrl+Alt+D toggles draw mode / click-through.

mod toolbar;

use std::{num::NonZeroU32, rc::Rc};

use global_hotkey::{
    hotkey::{Code, HotKey, Modifiers},
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
};
use softbuffer::{Context, Surface};
use tiny_skia::{Color, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke as SkStroke, Transform};
use toolbar::{Item, Tool};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    Icon, TrayIconBuilder,
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalPosition,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId, WindowLevel},
};

pub const COLORS: [(u8, u8, u8); 5] = [
    (230, 40, 40),
    (40, 120, 240),
    (40, 190, 80),
    (250, 200, 20),
    (20, 20, 20),
];

const HIGHLIGHT_ALPHA: u8 = 100;
const HIGHLIGHT_WIDTH_MULT: f32 = 3.0;
const ERASER_RADIUS: f32 = 10.0;

struct Stroke {
    points: Vec<(f32, f32)>,
    color: (u8, u8, u8),
    alpha: u8,
    width: f32,
}

enum UserEvent {
    Toggle,
    Quit,
}

pub struct App {
    drawing: bool,
    window: Option<Rc<Window>>,
    surface: Option<Surface<Rc<Window>, Rc<Window>>>,
    context: Option<Context<Rc<Window>>>,
    strokes: Vec<Stroke>,
    current: Option<Stroke>,
    pub tool: Tool,
    pub color: usize,
    pub width: f32,
    erasing: bool,
    cursor: PhysicalPosition<f64>,
}

impl App {
    fn new() -> Self {
        Self {
            drawing: true,
            window: None,
            surface: None,
            context: None,
            strokes: Vec::new(),
            current: None,
            tool: Tool::Pen,
            color: 0,
            width: 6.0,
            erasing: false,
            cursor: PhysicalPosition::new(0.0, 0.0),
        }
    }

    fn scale(&self) -> f32 {
        self.window.as_ref().map_or(1.0, |w| w.scale_factor() as f32)
    }

    fn window_width(&self) -> f32 {
        self.window.as_ref().map_or(0.0, |w| w.inner_size().width as f32)
    }

    fn redraw(&mut self) {
        let scale = self.scale();
        let (Some(window), Some(surface)) = (&self.window, &mut self.surface) else {
            return;
        };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        surface.resize(w, h).unwrap();
        let Some(mut pixmap) = Pixmap::new(w.get(), h.get()) else {
            return;
        };
        for s in self.strokes.iter().chain(self.current.iter()) {
            draw_stroke(&mut pixmap, s);
        }
        toolbar::draw(&mut pixmap, self, scale);
        let Some(window) = &self.window else { return };
        let Some(surface) = &mut self.surface else { return };
        let mut buf = surface.buffer_mut().unwrap();
        for (dst, px) in buf.iter_mut().zip(pixmap.pixels()) {
            // tiny-skia is premultiplied RGBA; softbuffer wants premultiplied ARGB.
            *dst = (px.alpha() as u32) << 24
                | (px.red() as u32) << 16
                | (px.green() as u32) << 8
                | px.blue() as u32;
        }
        window.pre_present_notify();
        buf.present().unwrap();
    }

    fn toggle_mode(&mut self) {
        self.drawing = !self.drawing;
        self.current = None;
        self.erasing = false;
        if let Some(w) = &self.window {
            let _ = w.set_cursor_hittest(self.drawing);
            if self.drawing {
                w.focus_window();
            }
        }
    }

    fn request_redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn activate(&mut self, el: &ActiveEventLoop, item: Item) {
        match item {
            Item::Tool(t) => self.tool = t,
            Item::Color(i) => {
                self.color = i;
                if self.tool == Tool::Eraser {
                    self.tool = Tool::Pen;
                }
            }
            Item::Width(w) => self.width = w,
            Item::Undo => {
                self.strokes.pop();
            }
            Item::Clear => self.strokes.clear(),
            Item::PassThrough => self.toggle_mode(),
            Item::Quit => el.exit(),
        }
        self.request_redraw();
    }

    fn erase_at(&mut self, x: f32, y: f32) {
        let before = self.strokes.len();
        self.strokes
            .retain(|s| !stroke_hit(s, x, y, ERASER_RADIUS + s.width / 2.0));
        if self.strokes.len() != before {
            self.request_redraw();
        }
    }
}

/// True if (x, y) is within `r` of any segment of the stroke.
fn stroke_hit(s: &Stroke, x: f32, y: f32, r: f32) -> bool {
    let dist_sq = |a: (f32, f32), b: (f32, f32)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len_sq = dx * dx + dy * dy;
        let t = if len_sq == 0.0 {
            0.0
        } else {
            (((x - a.0) * dx + (y - a.1) * dy) / len_sq).clamp(0.0, 1.0)
        };
        let (px, py) = (a.0 + t * dx - x, a.1 + t * dy - y);
        px * px + py * py
    };
    match s.points.as_slice() {
        [] => false,
        [p] => dist_sq(*p, *p) <= r * r,
        pts => pts.windows(2).any(|w| dist_sq(w[0], w[1]) <= r * r),
    }
}

fn draw_stroke(pixmap: &mut Pixmap, s: &Stroke) {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(s.color.0, s.color.1, s.color.2, s.alpha));
    paint.anti_alias = true;
    let stroke = SkStroke {
        width: s.width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    let Some(&(x0, y0)) = s.points.first() else {
        return;
    };
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    if s.points.len() == 1 {
        pb.line_to(x0 + 0.01, y0); // dot
    }
    for &(x, y) in &s.points[1..] {
        pb.line_to(x, y);
    }
    if let Some(path) = pb.finish() {
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn user_event(&mut self, el: &ActiveEventLoop, e: UserEvent) {
        match e {
            UserEvent::Toggle => self.toggle_mode(),
            UserEvent::Quit => el.exit(),
        }
    }

    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Litepen")
            .with_decorations(false)
            .with_transparent(true)
            .with_maximized(true)
            .with_window_level(WindowLevel::AlwaysOnTop);
        let window = Rc::new(el.create_window(attrs).unwrap());
        let context = Context::new(window.clone()).unwrap();
        self.surface = Some(Surface::new(&context, window.clone()).unwrap());
        self.context = Some(context);
        self.window = Some(window);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::Resized(_) => self.request_redraw(),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = position;
                let (x, y) = (position.x as f32, position.y as f32);
                if self.erasing {
                    self.erase_at(x, y);
                } else if let Some(s) = &mut self.current {
                    s.points.push((x, y));
                    self.request_redraw();
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => match state {
                ElementState::Pressed => {
                    let (x, y) = (self.cursor.x as f32, self.cursor.y as f32);
                    if let Some(item) = toolbar::hit(self.window_width(), self.scale(), x, y) {
                        self.activate(el, item);
                    } else if self.tool == Tool::Eraser {
                        self.erasing = true;
                        self.erase_at(x, y);
                    } else {
                        let highlight = self.tool == Tool::Highlighter;
                        self.current = Some(Stroke {
                            points: vec![(x, y)],
                            color: COLORS[self.color],
                            alpha: if highlight { HIGHLIGHT_ALPHA } else { 255 },
                            width: if highlight {
                                self.width * HIGHLIGHT_WIDTH_MULT
                            } else {
                                self.width
                            },
                        });
                        self.request_redraw();
                    }
                }
                ElementState::Released => {
                    self.erasing = false;
                    if let Some(s) = self.current.take() {
                        self.strokes.push(s);
                    }
                }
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
                            "z" | "Z" => Some(Item::Undo),
                            "c" | "C" => Some(Item::Clear),
                            "[" => Some(Item::Width((self.width - 1.0).max(1.0))),
                            "]" => Some(Item::Width((self.width + 1.0).min(60.0))),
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

/// Decode the embedded logo and downscale it to a tray-sized icon.
fn tray_icon_from_logo() -> Icon {
    const SIZE: u32 = 32;
    let logo = Pixmap::decode_png(include_bytes!("../assets/logo/Litepen.png")).unwrap();
    let mut out = Pixmap::new(SIZE, SIZE).unwrap();
    let k = SIZE as f32 / logo.width() as f32;
    out.draw_pixmap(
        0,
        0,
        logo.as_ref(),
        &tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bicubic, ..Default::default() },
        Transform::from_scale(k, k),
        None,
    );
    // tiny-skia stores premultiplied pixels; the tray API wants straight RGBA.
    let rgba: Vec<u8> = out
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    Icon::from_rgba(rgba, SIZE, SIZE).unwrap()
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
    let manager = GlobalHotKeyManager::new().unwrap();
    manager
        .register(HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyD))
        .expect("Ctrl+Alt+D is already taken by another app");

    let toggle_item = MenuItem::new("Toggle draw / click-through (Ctrl+Alt+D)", true, None);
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
        .with_icon(tray_icon_from_logo())
        .build()
        .unwrap();

    el.run_app(&mut App::new()).unwrap();
}
