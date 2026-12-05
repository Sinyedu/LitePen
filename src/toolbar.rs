//! In-overlay toolbar: layout (dockable top/left/right), hit testing, drawing, tooltips and the
//! colour / size popups. Icons are plain shapes; only tooltips use text.

use std::f32::consts::TAU;

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Rect, Stroke,
    Transform,
};

use crate::{App, COLOR_NAMES, COLORS, text};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Pen,
    Highlighter,
    Eraser,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Polygon,
}

pub const TOOL_COUNT: usize = 8;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item {
    Tool(Tool),
    Fill,
    Color(usize),
    Picker,
    Size,
    Snapshot,
    Undo,
    Clear,
    Dock,
    PassThrough,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Popup {
    Color,
    Size,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Drag {
    Sv,
    Hue,
    Size,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dock {
    Top,
    Left,
    Right,
}

impl Dock {
    pub fn next(self) -> Self {
        match self {
            Dock::Top => Dock::Left,
            Dock::Left => Dock::Right,
            Dock::Right => Dock::Top,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Dock::Top => "top",
            Dock::Left => "left",
            Dock::Right => "right",
        }
    }
}

/// Window size in physical pixels, DPI scale and dock side: everything layout depends on.
#[derive(Clone, Copy)]
pub struct View {
    pub w: f32,
    pub h: f32,
    pub s: f32,
    pub dock: Dock,
}

pub type Hsv = (f32, f32, f32);

pub const MIN_WIDTH: f32 = 1.0;
pub const MAX_WIDTH: f32 = 40.0;

/// Button groups, with a slightly larger gap between groups.
fn groups() -> Vec<Vec<Item>> {
    vec![
        vec![
            Item::Tool(Tool::Pen),
            Item::Tool(Tool::Highlighter),
            Item::Tool(Tool::Eraser),
        ],
        vec![
            Item::Tool(Tool::Line),
            Item::Tool(Tool::Arrow),
            Item::Tool(Tool::Rect),
            Item::Tool(Tool::Ellipse),
            Item::Tool(Tool::Polygon),
            Item::Fill,
        ],
        (0..COLORS.len())
            .map(Item::Color)
            .chain([Item::Picker, Item::Size])
            .collect(),
        vec![Item::Snapshot, Item::Undo, Item::Clear],
        vec![Item::Dock, Item::PassThrough, Item::Quit],
    ]
}

const BTN: f32 = 30.0;
const GAP: f32 = 2.0;
const GROUP_GAP: f32 = 10.0;
const PAD: f32 = 6.0;
const MARGIN: f32 = 8.0;
const SV: f32 = 180.0;
const HUE_W: f32 = 22.0;
const PP: f32 = 10.0; // popup padding
const SIZE_W: f32 = 200.0;
const SIZE_TRACK: f32 = 22.0;
const SIZE_PREVIEW: f32 = 48.0;

struct Layout {
    bar: Rect,
    buttons: Vec<(Rect, Item)>,
    /// Effective UI scale: the DPI scale, shrunk if the bar wouldn't fit along its edge.
    k: f32,
}

impl Layout {
    fn rect_of(&self, item: Item) -> Option<Rect> {
        self.buttons
            .iter()
            .find(|(_, i)| *i == item)
            .map(|(r, _)| *r)
    }
}

fn layout(v: View) -> Layout {
    let groups = groups();
    let count: usize = groups.iter().map(Vec::len).sum();
    let len = count as f32 * BTN
        + (count - groups.len()) as f32 * GAP
        + (groups.len() - 1) as f32 * GROUP_GAP
        + 2.0 * PAD;
    let thick = BTN + 2.0 * PAD;
    let horizontal = v.dock == Dock::Top;
    let axis = if horizontal { v.w } else { v.h };
    let k = v.s.min((axis - 2.0 * MARGIN * v.s) / len).max(0.2);
    let (len_px, thick_px, m) = (len * k, thick * k, MARGIN * k);
    let along = |total: f32| ((total - len_px) / 2.0).max(0.0);
    let bar = match v.dock {
        Dock::Top => Rect::from_xywh(along(v.w), m, len_px, thick_px),
        Dock::Left => Rect::from_xywh(m, along(v.h), thick_px, len_px),
        Dock::Right => Rect::from_xywh(v.w - m - thick_px, along(v.h), thick_px, len_px),
    }
    .unwrap();

    let mut buttons = Vec::with_capacity(count);
    let mut pos = if horizontal { bar.left() } else { bar.top() } + PAD * k;
    for (gi, g) in groups.iter().enumerate() {
        if gi > 0 {
            pos += (GROUP_GAP - GAP) * k;
        }
        for &item in g {
            let r = if horizontal {
                Rect::from_xywh(pos, bar.top() + PAD * k, BTN * k, BTN * k)
            } else {
                Rect::from_xywh(bar.left() + PAD * k, pos, BTN * k, BTN * k)
            };
            buttons.push((r.unwrap(), item));
            pos += (BTN + GAP) * k;
        }
    }
    Layout { bar, buttons, k }
}

struct PopupGeom {
    panel: Rect,
    /// Colour: the saturation/value square. Size: the slider track.
    a: Rect,
    /// Colour: the hue strip. Size: the preview area.
    b: Rect,
}

fn popup_geom(l: &Layout, v: View, popup: Popup) -> PopupGeom {
    let k = l.k;
    let anchor_item = match popup {
        Popup::Color => Item::Picker,
        Popup::Size => Item::Size,
    };
    let anchor = l.rect_of(anchor_item).unwrap_or(l.bar);
    let (pw, ph) = match popup {
        Popup::Color => ((PP * 3.0 + SV + HUE_W) * k, (PP * 2.0 + SV) * k),
        Popup::Size => (
            (PP * 2.0 + SIZE_W) * k,
            (PP * 3.0 + SIZE_TRACK + SIZE_PREVIEW) * k,
        ),
    };
    let (x, y) = match v.dock {
        Dock::Top => (anchor.left(), l.bar.bottom() + 6.0 * k),
        Dock::Left => (l.bar.right() + 6.0 * k, anchor.top()),
        Dock::Right => (l.bar.left() - 6.0 * k - pw, anchor.top()),
    };
    let (x, y) = (x.min(v.w - pw).max(0.0), y.min(v.h - ph).max(0.0));
    let panel = Rect::from_xywh(x, y, pw, ph).unwrap();
    let (a, b) = match popup {
        Popup::Color => {
            let sv = Rect::from_xywh(x + PP * k, y + PP * k, SV * k, SV * k).unwrap();
            let hue = Rect::from_xywh(sv.right() + PP * k, sv.top(), HUE_W * k, SV * k).unwrap();
            (sv, hue)
        }
        Popup::Size => {
            let track =
                Rect::from_xywh(x + PP * k, y + PP * k, SIZE_W * k, SIZE_TRACK * k).unwrap();
            let prev = Rect::from_xywh(
                track.left(),
                track.bottom() + PP * k,
                SIZE_W * k,
                SIZE_PREVIEW * k,
            )
            .unwrap();
            (track, prev)
        }
    };
    PopupGeom { panel, a, b }
}

fn contains(r: &Rect, x: f32, y: f32) -> bool {
    x >= r.left() && x < r.right() && y >= r.top() && y < r.bottom()
}

/// The button under (x, y), if any.
pub fn hit(v: View, x: f32, y: f32) -> Option<Item> {
    layout(v)
        .buttons
        .into_iter()
        .find(|(r, _)| contains(r, x, y))
        .map(|(_, i)| i)
}

/// True if (x, y) is on the bar (padding included) or on the open popup.
pub fn over_ui(v: View, popup: Option<Popup>, x: f32, y: f32) -> bool {
    let l = layout(v);
    contains(&l.bar, x, y) || popup.is_some_and(|p| contains(&popup_geom(&l, v, p).panel, x, y))
}

pub fn popup_hit(v: View, popup: Popup, x: f32, y: f32) -> Option<Drag> {
    let g = popup_geom(&layout(v), v, popup);
    match popup {
        Popup::Color if contains(&g.a, x, y) => Some(Drag::Sv),
        Popup::Color if contains(&g.b, x, y) => Some(Drag::Hue),
        Popup::Size if contains(&g.a, x, y) => Some(Drag::Size),
        _ => None,
    }
}

/// New colour from a pointer position while dragging in the colour popup (clamped to the control).
pub fn drag_color(drag: Drag, v: View, x: f32, y: f32, mut hsv: Hsv) -> Hsv {
    let g = popup_geom(&layout(v), v, Popup::Color);
    match drag {
        Drag::Sv => {
            hsv.1 = ((x - g.a.left()) / g.a.width()).clamp(0.0, 1.0);
            hsv.2 = 1.0 - ((y - g.a.top()) / g.a.height()).clamp(0.0, 1.0);
        }
        Drag::Hue => hsv.0 = ((y - g.b.top()) / g.b.height()).clamp(0.0, 1.0) * 360.0,
        Drag::Size => {}
    }
    hsv
}

/// New stroke width from a pointer position while dragging the size slider.
pub fn drag_size(v: View, x: f32) -> f32 {
    let g = popup_geom(&layout(v), v, Popup::Size);
    let t = ((x - g.a.left()) / g.a.width()).clamp(0.0, 1.0);
    (MIN_WIDTH + t * (MAX_WIDTH - MIN_WIDTH)).round()
}

pub fn hsv_to_rgb((h, s, v): Hsv) -> (u8, u8, u8) {
    let c = v * s;
    let hp = (h / 60.0).rem_euclid(6.0);
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let q = |f: f32| ((f + m) * 255.0).round() as u8;
    (q(r), q(g), q(b))
}

pub fn rgb_to_hsv((r, g, b): (u8, u8, u8)) -> Hsv {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if max == 0.0 { 0.0 } else { d / max }, max)
}

// ---------- drawing ----------

type Pm<'a, 'b> = &'a mut PixmapMut<'b>;

fn rrect(r: Rect, rad: f32) -> Option<Path> {
    let (l, t, rt, b) = (r.left(), r.top(), r.right(), r.bottom());
    let mut pb = PathBuilder::new();
    pb.move_to(l + rad, t);
    pb.line_to(rt - rad, t);
    pb.quad_to(rt, t, rt, t + rad);
    pb.line_to(rt, b - rad);
    pb.quad_to(rt, b, rt - rad, b);
    pb.line_to(l + rad, b);
    pb.quad_to(l, b, l, b - rad);
    pb.line_to(l, t + rad);
    pb.quad_to(l, t, l + rad, t);
    pb.close();
    pb.finish()
}

fn paint(c: (u8, u8, u8), a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba8(c.0, c.1, c.2, a));
    p.anti_alias = true;
    p
}

fn fill(pm: Pm, path: &Path, c: (u8, u8, u8), a: u8) {
    pm.fill_path(
        path,
        &paint(c, a),
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}

fn outline(pm: Pm, path: &Path, w: f32, c: (u8, u8, u8), a: u8) {
    let st = Stroke {
        width: w,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    pm.stroke_path(path, &paint(c, a), &st, Transform::identity(), None);
}

fn poly(pm: Pm, pts: &[(f32, f32)], closed: bool, w: f32, c: (u8, u8, u8), a: u8) {
    let mut pb = PathBuilder::new();
    pb.move_to(pts[0].0, pts[0].1);
    for p in &pts[1..] {
        pb.line_to(p.0, p.1);
    }
    if closed {
        pb.close();
    }
    if let Some(path) = pb.finish() {
        outline(pm, &path, w, c, a);
    }
}

fn dot(pm: Pm, (x, y): (f32, f32), r: f32, c: (u8, u8, u8)) {
    if let Some(p) = PathBuilder::from_circle(x, y, r) {
        fill(pm, &p, c, 255);
    }
}

fn ring(pm: Pm, (x, y): (f32, f32), r: f32, w: f32, c: (u8, u8, u8)) {
    if let Some(p) = PathBuilder::from_circle(x, y, r) {
        outline(pm, &p, w, c, 255);
    }
}

fn arc(cx: f32, cy: f32, r: f32, from_deg: f32, to_deg: f32) -> Vec<(f32, f32)> {
    (0..=16)
        .map(|k| {
            let t = (from_deg + (to_deg - from_deg) * k as f32 / 16.0).to_radians();
            (cx + r * t.cos(), cy + r * t.sin())
        })
        .collect()
}

fn is_active(app: &App, item: Item) -> bool {
    match item {
        Item::Tool(t) => app.tool == t,
        Item::Fill => app.fill,
        Item::Color(i) => app.color == COLORS[i] && app.tool != Tool::Eraser,
        Item::Picker => app.popup == Some(Popup::Color) || !COLORS.contains(&app.color),
        Item::Size => app.popup == Some(Popup::Size),
        Item::PassThrough => !app.drawing,
        _ => false,
    }
}

fn draw_icon(pm: Pm, app: &App, item: Item, c: (f32, f32), k: f32) {
    let (cx, cy) = c;
    let d = 8.0 * k;
    let fg = (235, 235, 240);
    let w = 2.2 * k;
    match item {
        Item::Tool(Tool::Pen) => poly(
            pm,
            &[
                (cx - d, cy + d * 0.3),
                (cx - d * 0.5, cy - d * 0.7),
                (cx, cy + d * 0.5),
                (cx + d * 0.5, cy - d * 0.6),
                (cx + d, cy + d * 0.1),
            ],
            false,
            w,
            fg,
            255,
        ),
        Item::Tool(Tool::Highlighter) => poly(
            pm,
            &[(cx - d, cy + d), (cx + d, cy - d)],
            false,
            9.0 * k,
            (250, 200, 20),
            190,
        ),
        Item::Tool(Tool::Eraser) => {
            poly(
                pm,
                &[
                    (cx - d, cy + d * 0.3),
                    (cx - d * 0.2, cy - d * 0.8),
                    (cx + d, cy - d * 0.1),
                    (cx + d * 0.2, cy + d * 0.9),
                ],
                true,
                w,
                fg,
                255,
            );
            poly(
                pm,
                &[(cx - d * 0.3, cy + d * 0.5), (cx + d * 0.5, cy - d * 0.3)],
                false,
                w,
                fg,
                255,
            );
        }
        Item::Tool(Tool::Line) => {
            poly(pm, &[(cx - d, cy + d), (cx + d, cy - d)], false, w, fg, 255)
        }
        Item::Tool(Tool::Arrow) => {
            poly(pm, &[(cx - d, cy + d), (cx + d, cy - d)], false, w, fg, 255);
            poly(
                pm,
                &[
                    (cx + d * 0.1, cy - d),
                    (cx + d, cy - d),
                    (cx + d, cy - d * 0.1),
                ],
                false,
                w,
                fg,
                255,
            );
        }
        Item::Tool(Tool::Rect) => poly(
            pm,
            &[
                (cx - d, cy - d * 0.7),
                (cx + d, cy - d * 0.7),
                (cx + d, cy + d * 0.7),
                (cx - d, cy + d * 0.7),
            ],
            true,
            w,
            fg,
            255,
        ),
        Item::Tool(Tool::Ellipse) => {
            if let Some(p) = Rect::from_xywh(cx - d, cy - d * 0.75, 2.0 * d, 1.5 * d)
                .and_then(PathBuilder::from_oval)
            {
                outline(pm, &p, w, fg, 255);
            }
        }
        Item::Tool(Tool::Polygon) => {
            let n = app.sides as usize;
            let pts: Vec<_> = (0..n)
                .map(|i| {
                    let t = TAU * i as f32 / n as f32 - TAU / 4.0;
                    (cx + d * 1.15 * t.cos(), cy + d * 1.15 * t.sin())
                })
                .collect();
            poly(pm, &pts, true, w, fg, 255);
        }
        Item::Fill => {
            if let Some(p) = Rect::from_xywh(cx - d * 0.8, cy - d * 0.8, d * 1.6, d * 1.6)
                .map(PathBuilder::from_rect)
            {
                fill(pm, &p, fg, 255);
            }
        }
        Item::Color(i) => {
            dot(pm, c, 9.0 * k, COLORS[i]);
            ring(pm, c, 9.0 * k, 1.0 * k, (255, 255, 255));
        }
        Item::Picker => {
            for i in 0..12 {
                let t = TAU * i as f32 / 12.0;
                let rgb = hsv_to_rgb((i as f32 * 30.0, 1.0, 1.0));
                dot(
                    pm,
                    (cx + 8.5 * k * t.cos(), cy + 8.5 * k * t.sin()),
                    2.4 * k,
                    rgb,
                );
            }
            dot(pm, c, 5.0 * k, app.color);
            ring(pm, c, 5.0 * k, 1.0 * k, (255, 255, 255));
        }
        Item::Size => {
            // Slider track with a knob sized by the current width.
            poly(
                pm,
                &[(cx - d, cy), (cx + d, cy)],
                false,
                1.6 * k,
                (150, 150, 160),
                255,
            );
            dot(pm, c, (app.width() * 0.5).clamp(2.5, 8.0) * k, fg);
        }
        Item::Snapshot => {
            poly(
                pm,
                &[
                    (cx - d, cy - d * 0.55),
                    (cx + d, cy - d * 0.55),
                    (cx + d, cy + d * 0.8),
                    (cx - d, cy + d * 0.8),
                ],
                true,
                w,
                fg,
                255,
            );
            poly(
                pm,
                &[
                    (cx - d * 0.45, cy - d * 0.55),
                    (cx - d * 0.25, cy - d * 0.95),
                    (cx + d * 0.25, cy - d * 0.95),
                    (cx + d * 0.45, cy - d * 0.55),
                ],
                false,
                w,
                fg,
                255,
            );
            ring(pm, (cx, cy + d * 0.1), d * 0.42, w, fg);
        }
        Item::Undo => {
            poly(
                pm,
                &[(cx - d, cy), (cx + d * 0.4, cy)],
                false,
                2.5 * k,
                fg,
                255,
            );
            poly(
                pm,
                &[
                    (cx - d * 0.3, cy - d * 0.7),
                    (cx - d, cy),
                    (cx - d * 0.3, cy + d * 0.7),
                ],
                false,
                2.5 * k,
                fg,
                255,
            );
        }
        Item::Clear => {
            poly(
                pm,
                &[(cx - d, cy - d * 0.5), (cx + d, cy - d * 0.5)],
                false,
                w,
                fg,
                255,
            );
            poly(
                pm,
                &[
                    (cx - d * 0.35, cy - d * 0.5),
                    (cx - d * 0.35, cy - d * 0.95),
                    (cx + d * 0.35, cy - d * 0.95),
                    (cx + d * 0.35, cy - d * 0.5),
                ],
                false,
                w,
                fg,
                255,
            );
            poly(
                pm,
                &[
                    (cx - d * 0.7, cy - d * 0.5),
                    (cx - d * 0.5, cy + d),
                    (cx + d * 0.5, cy + d),
                    (cx + d * 0.7, cy - d * 0.5),
                ],
                true,
                w,
                fg,
                255,
            );
        }
        Item::Dock => {
            // A screen with a filled strip on the side the bar is docked to.
            let (sx, sy, sw, sh) = (cx - d, cy - d * 0.75, 2.0 * d, 1.5 * d);
            poly(
                pm,
                &[(sx, sy), (sx + sw, sy), (sx + sw, sy + sh), (sx, sy + sh)],
                true,
                1.6 * k,
                fg,
                255,
            );
            let strip = match app.dock {
                Dock::Top => Rect::from_xywh(sx, sy, sw, sh * 0.35),
                Dock::Left => Rect::from_xywh(sx, sy, sw * 0.3, sh),
                Dock::Right => Rect::from_xywh(sx + sw * 0.7, sy, sw * 0.3, sh),
            };
            if let Some(p) = strip.map(PathBuilder::from_rect) {
                fill(pm, &p, fg, 255);
            }
        }
        Item::PassThrough => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx - d * 0.6, cy - d);
            pb.line_to(cx - d * 0.6, cy + d * 0.8);
            pb.line_to(cx - d * 0.1, cy + d * 0.3);
            pb.line_to(cx + d * 0.8, cy + d * 0.3);
            pb.close();
            if let Some(p) = pb.finish() {
                fill(pm, &p, fg, 255);
            }
        }
        Item::Quit => {
            let red = (240, 90, 90);
            poly(
                pm,
                &arc(cx, cy + d * 0.1, d, -60.0, 240.0),
                false,
                2.5 * k,
                red,
                255,
            );
            poly(
                pm,
                &[(cx, cy - d * 1.1), (cx, cy - d * 0.1)],
                false,
                2.5 * k,
                red,
                255,
            );
        }
    }
}

fn draw_color_popup(pm: Pm, app: &App, g: &PopupGeom, k: f32) {
    let (w, h) = (pm.width() as i32, pm.height() as i32);
    let hue_deg = app.hsv.0;
    {
        let data = pm.data_mut();
        let mut put = |x: i32, y: i32, (r, g, b): (u8, u8, u8)| {
            if x >= 0 && y >= 0 && x < w && y < h {
                let i = (y * w + x) as usize * 4;
                data[i..i + 4].copy_from_slice(&[r, g, b, 255]);
            }
        };
        let (x0, y0) = (g.a.left() as i32, g.a.top() as i32);
        let (sw, sh) = (g.a.width() as i32, g.a.height() as i32);
        for py in 0..sh {
            for px in 0..sw {
                put(
                    x0 + px,
                    y0 + py,
                    hsv_to_rgb((hue_deg, px as f32 / sw as f32, 1.0 - py as f32 / sh as f32)),
                );
            }
        }
        let (hx0, hw) = (g.b.left() as i32, g.b.width() as i32);
        for py in 0..sh {
            let rgb = hsv_to_rgb((py as f32 / sh as f32 * 360.0, 1.0, 1.0));
            for px in 0..hw {
                put(hx0 + px, y0 + py, rgb);
            }
        }
    }
    let (_, sat, val) = app.hsv;
    let m = (
        g.a.left() + sat * g.a.width(),
        g.a.top() + (1.0 - val) * g.a.height(),
    );
    ring(pm, m, 6.0 * k, 2.5 * k, (20, 20, 20));
    ring(pm, m, 6.0 * k, 1.2 * k, (255, 255, 255));
    let hy = g.b.top() + hue_deg / 360.0 * g.b.height();
    let ends = [(g.b.left() - 2.0 * k, hy), (g.b.right() + 2.0 * k, hy)];
    poly(pm, &ends, false, 3.5 * k, (20, 20, 20), 255);
    poly(pm, &ends, false, 1.8 * k, (255, 255, 255), 255);
}

fn draw_size_popup(pm: Pm, app: &App, g: &PopupGeom, k: f32) {
    let t = (app.width() - MIN_WIDTH) / (MAX_WIDTH - MIN_WIDTH);
    let cy = g.a.top() + g.a.height() / 2.0;
    let knob_x = g.a.left() + 8.0 * k + t * (g.a.width() - 16.0 * k);
    poly(
        pm,
        &[(g.a.left() + 8.0 * k, cy), (g.a.right() - 8.0 * k, cy)],
        false,
        4.0 * k,
        (80, 80, 90),
        255,
    );
    poly(
        pm,
        &[(g.a.left() + 8.0 * k, cy), (knob_x, cy)],
        false,
        4.0 * k,
        (200, 200, 210),
        255,
    );
    dot(pm, (knob_x, cy), 8.0 * k, (245, 245, 250));

    // Live preview of the real stroke (its width is in screen pixels, not UI-scaled).
    let (width, alpha) = app.stroke_style();
    let pcy = g.b.top() + g.b.height() / 2.0;
    if app.tool == Tool::Eraser {
        ring(
            pm,
            (g.b.left() + g.b.width() / 2.0, pcy),
            app.width().min(g.b.height() / 2.0),
            1.5 * k,
            (235, 235, 240),
        );
    } else {
        let w = width.min(g.b.height());
        let pad = w / 2.0 + 2.0 * k;
        poly(
            pm,
            &[(g.b.left() + pad, pcy), (g.b.right() - pad, pcy)],
            false,
            w,
            app.color,
            alpha,
        );
    }
}

pub fn draw(pm: Pm, app: &App, v: View) {
    let l = layout(v);
    let k = l.k;
    if let Some(p) = rrect(l.bar, 10.0 * k) {
        fill(pm, &p, (30, 30, 36), 235);
    }
    for (r, item) in &l.buttons {
        if is_active(app, *item) {
            if let Some(p) = rrect(*r, 7.0 * k) {
                fill(pm, &p, (255, 255, 255), 60);
                outline(pm, &p, 1.5 * k, (255, 255, 255), 200);
            }
        }
        draw_icon(
            pm,
            app,
            *item,
            (r.left() + r.width() / 2.0, r.top() + r.height() / 2.0),
            k,
        );
    }
    if let Some(popup) = app.popup {
        let g = popup_geom(&l, v, popup);
        if let Some(p) = rrect(g.panel, 10.0 * k) {
            fill(pm, &p, (30, 30, 36), 240);
        }
        match popup {
            Popup::Color => draw_color_popup(pm, app, &g, k),
            Popup::Size => draw_size_popup(pm, app, &g, k),
        }
    }
    // A button whose popup is open doesn't also get a tooltip: it would cover the popup.
    let popup_item = app.popup.map(|p| match p {
        Popup::Color => Item::Picker,
        Popup::Size => Item::Size,
    });
    if let Some(item) = app.hover.filter(|i| Some(*i) != popup_item) {
        if let Some(r) = l.rect_of(item) {
            let (cx, cy) = (r.left() + r.width() / 2.0, r.top() + r.height() / 2.0);
            let place = match v.dock {
                Dock::Top => Place::Below(cx, l.bar.bottom() + 6.0 * k),
                Dock::Left => Place::Right(l.bar.right() + 6.0 * k, cy),
                Dock::Right => Place::Left(l.bar.left() - 6.0 * k, cy),
            };
            pill(pm, app, &tooltip_text(app, item), place, k);
        }
    }
}

pub fn draw_toast(pm: Pm, app: &App, msg: &str, s: f32) {
    let (cx, y) = (pm.width() as f32 / 2.0, pm.height() as f32 - 80.0 * s);
    pill(pm, app, msg, Place::Below(cx, y), s);
}

/// Where a label goes relative to its anchor point.
enum Place {
    /// Centred on x, top edge at y.
    Below(f32, f32),
    /// Left edge at x, centred on y.
    Right(f32, f32),
    /// Right edge at x, centred on y.
    Left(f32, f32),
}

/// A rounded label, kept inside the window.
fn pill(pm: Pm, app: &App, msg: &str, place: Place, k: f32) {
    let Some(font) = app.font() else { return };
    let px = 13.0 * k.max(0.8);
    let (ascent, descent) = text::vertical(font, px);
    let (pad_x, pad_y) = (9.0 * k, 5.0 * k);
    let (w, h) = (
        text::measure(font, msg, px) + 2.0 * pad_x,
        ascent - descent + 2.0 * pad_y,
    );
    let (x, y) = match place {
        Place::Below(cx, y) => (cx - w / 2.0, y),
        Place::Right(x, cy) => (x, cy - h / 2.0),
        Place::Left(x, cy) => (x - w, cy - h / 2.0),
    };
    let x = x.min(pm.width() as f32 - w - 4.0 * k).max(4.0 * k);
    let y = y.min(pm.height() as f32 - h - 4.0 * k).max(4.0 * k);
    if let Some(p) = Rect::from_xywh(x, y, w, h).and_then(|r| rrect(r, 6.0 * k)) {
        fill(pm, &p, (18, 18, 22), 245);
    }
    text::draw(
        pm,
        font,
        msg,
        x + pad_x,
        y + pad_y + ascent,
        px,
        (240, 240, 245),
    );
}

pub fn tooltip_text(app: &App, item: Item) -> String {
    match item {
        Item::Tool(Tool::Pen) => "Pen (P)".into(),
        Item::Tool(Tool::Highlighter) => "Highlighter (H)".into(),
        Item::Tool(Tool::Eraser) => "Eraser: click or drag over a drawing to delete it (E)".into(),
        Item::Tool(Tool::Line) => "Straight line".into(),
        Item::Tool(Tool::Arrow) => "Arrow".into(),
        Item::Tool(Tool::Rect) => "Rectangle / square".into(),
        Item::Tool(Tool::Ellipse) => "Ellipse / circle".into(),
        Item::Tool(Tool::Polygon) => format!(
            "Polygon, {} sides: drag from the centre. Scroll or press , . to change sides",
            app.sides
        ),
        Item::Fill => format!("Fill shapes: {}", if app.fill { "on" } else { "off" }),
        Item::Color(i) => format!("{} ({})", COLOR_NAMES[i], i + 1),
        Item::Picker => "Custom colour".into(),
        Item::Size => format!(
            "Size: {} px. Each tool remembers its own size ([ and ] also change it)",
            app.width()
        ),
        Item::Snapshot => "Snapshot: save a PNG of the screen to Pictures\\Litepen (S)".into(),
        Item::Undo => "Undo last drawing (Z)".into(),
        Item::Clear => "Clear all drawings (C)".into(),
        Item::Dock => format!(
            "Move toolbar: now on the {}. Click to switch side",
            app.dock.name()
        ),
        Item::PassThrough if app.drawing => {
            "Use the mouse normally (click-through). Pick any tool to draw again".into()
        }
        Item::PassThrough => "Back to drawing (Ctrl+Alt+D)".into(),
        Item::Quit => "Quit Litepen (Esc)".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(dock: Dock, w: f32, h: f32) -> View {
        View { w, h, s: 1.0, dock }
    }

    #[test]
    fn hsv_round_trips() {
        for rgb in [
            (230, 40, 40),
            (40, 120, 240),
            (255, 255, 255),
            (0, 0, 0),
            (250, 200, 20),
        ] {
            let back = hsv_to_rgb(rgb_to_hsv(rgb));
            for (a, b) in [(rgb.0, back.0), (rgb.1, back.1), (rgb.2, back.2)] {
                assert!((a as i32 - b as i32).abs() <= 1, "{rgb:?} -> {back:?}");
            }
        }
    }

    #[test]
    fn buttons_fit_inside_the_bar_and_the_window_for_every_dock() {
        for dock in [Dock::Top, Dock::Left, Dock::Right] {
            // Includes a short screen where the vertical bar has to shrink to fit.
            for (w, h) in [(1920.0, 1080.0), (1366.0, 600.0)] {
                let v = view(dock, w, h);
                let l = layout(v);
                for (i, (a, _)) in l.buttons.iter().enumerate() {
                    assert!(
                        a.left() >= l.bar.left() && a.right() <= l.bar.right(),
                        "{dock:?}"
                    );
                    assert!(
                        a.top() >= l.bar.top() && a.bottom() <= l.bar.bottom(),
                        "{dock:?}"
                    );
                    assert!(
                        a.right() <= w && a.bottom() <= h,
                        "{dock:?} {w}x{h} off-screen"
                    );
                    for (b, _) in &l.buttons[i + 1..] {
                        assert!(
                            a.right() <= b.left()
                                || b.right() <= a.left()
                                || a.bottom() <= b.top()
                                || b.bottom() <= a.top()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn size_slider_spans_min_to_max() {
        let v = view(Dock::Left, 1920.0, 1080.0);
        let g = popup_geom(&layout(v), v, Popup::Size);
        assert_eq!(drag_size(v, g.a.left() - 50.0), MIN_WIDTH);
        assert_eq!(drag_size(v, g.a.right() + 50.0), MAX_WIDTH);
    }

    #[test]
    fn popups_stay_on_screen() {
        for dock in [Dock::Top, Dock::Left, Dock::Right] {
            let v = view(dock, 1366.0, 600.0);
            let l = layout(v);
            for p in [Popup::Color, Popup::Size] {
                let r = popup_geom(&l, v, p).panel;
                assert!(r.left() >= 0.0 && r.top() >= 0.0 && r.right() <= v.w && r.bottom() <= v.h);
            }
        }
    }
}
