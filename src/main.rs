//! Litepen: lightweight screen annotation overlay.
//! Keys: 1-5 colour, [ / ] width, Z undo, C clear, Esc quit.

use std::{num::NonZeroU32, rc::Rc};

use global_hotkey::{
    hotkey::{Code, HotKey, Modifiers},
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
};
use softbuffer::{Context, Surface};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    Icon, TrayIconBuilder,
};
use tiny_skia::{Color, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke as SkStroke, Transform};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalPosition,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId, WindowLevel},
};

const COLORS: [(u8, u8, u8); 5] = [
    (230, 40, 40),
    (40, 120, 240),
    (40, 190, 80),
    (250, 200, 20),
    (20, 20, 20),
];

struct Stroke {
    points: Vec<(f32, f32)>,
    color: (u8, u8, u8),
    width: f32,
}

enum UserEvent {
    Toggle,
    Quit,
}

struct App {
    drawing: bool,
    window: Option<Rc<Window>>,
    surface: Option<Surface<Rc<Window>, Rc<Window>>>,
    context: Option<Context<Rc<Window>>>,
    strokes: Vec<Stroke>,
    current: Option<Stroke>,
    color: usize,
    width: f32,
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
            color: 0,
            width: 4.0,
            cursor: PhysicalPosition::new(0.0, 0.0),
        }
    }

    fn redraw(&mut self) {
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
}

fn draw_stroke(pixmap: &mut Pixmap, s: &Stroke) {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(s.color.0, s.color.1, s.color.2, 255));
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
                if let Some(s) = &mut self.current {
                    s.points.push((position.x as f32, position.y as f32));
                    self.request_redraw();
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => match state {
                ElementState::Pressed => {
                    self.current = Some(Stroke {
                        points: vec![(self.cursor.x as f32, self.cursor.y as f32)],
                        color: COLORS[self.color],
                        width: self.width,
                    });
                    self.request_redraw();
                }
                ElementState::Released => {
                    if let Some(s) = self.current.take() {
                        self.strokes.push(s);
                    }
                }
            },
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key.as_ref() {
                    Key::Named(NamedKey::Escape) => el.exit(),
                    Key::Character(c) => match c {
                        "1" | "2" | "3" | "4" | "5" => self.color = c.parse::<usize>().unwrap() - 1,
                        "[" => self.width = (self.width - 1.0).max(1.0),
                        "]" => self.width = (self.width + 1.0).min(60.0),
                        "z" | "Z" => {
                            self.strokes.pop();
                            self.request_redraw();
                        }
                        "c" | "C" => {
                            self.strokes.clear();
                            self.request_redraw();
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            _ => {}
        }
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
    // 16x16 solid red dot-ish square icon; replace with real artwork later.
    let rgba: Vec<u8> = (0..16 * 16).flat_map(|_| [230u8, 40, 40, 255]).collect();
    let _tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Litepen")
        .with_icon(Icon::from_rgba(rgba, 16, 16).unwrap())
        .build()
        .unwrap();

    el.run_app(&mut App::new()).unwrap();
}
