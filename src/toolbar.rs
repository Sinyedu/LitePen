//! In-overlay toolbar: layout, hit testing and drawing. Icons are plain shapes (no fonts).

use tiny_skia::{
    Color, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

use crate::{App, COLORS};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Pen,
    Highlighter,
    Eraser,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item {
    Tool(Tool),
    Color(usize),
    Width(f32),
    Undo,
    Clear,
    PassThrough,
    Quit,
}

const WIDTHS: [f32; 3] = [3.0, 6.0, 12.0];

/// Button groups, laid out left to right with a larger gap between groups.
fn groups() -> Vec<Vec<Item>> {
    vec![
        vec![
            Item::Tool(Tool::Pen),
            Item::Tool(Tool::Highlighter),
            Item::Tool(Tool::Eraser),
        ],
        (0..COLORS.len()).map(Item::Color).collect(),
        WIDTHS.iter().map(|&w| Item::Width(w)).collect(),
        vec![Item::Undo, Item::Clear],
        vec![Item::PassThrough, Item::Quit],
    ]
}

const BTN: f32 = 32.0;
const GAP: f32 = 6.0;
const GROUP_GAP: f32 = 14.0;
const PAD: f32 = 8.0;
const TOP: f32 = 12.0;

struct Layout {
    bar: Rect,
    buttons: Vec<(Rect, Item)>,
}

fn layout(win_w: f32, s: f32) -> Layout {
    let groups = groups();
    let count: usize = groups.iter().map(Vec::len).sum();
    let inner = count as f32 * BTN
        + (count - groups.len()) as f32 * GAP
        + (groups.len() - 1) as f32 * GROUP_GAP;
    let (w, h) = ((inner + 2.0 * PAD) * s, (BTN + 2.0 * PAD) * s);
    let x0 = ((win_w - w) / 2.0).max(0.0);
    let bar = Rect::from_xywh(x0, TOP * s, w, h).unwrap();

    let mut buttons = Vec::with_capacity(count);
    let mut x = x0 + PAD * s;
    for (gi, g) in groups.iter().enumerate() {
        if gi > 0 {
            x += (GROUP_GAP - GAP) * s;
        }
        for &item in g {
            buttons.push((Rect::from_xywh(x, bar.top() + PAD * s, BTN * s, BTN * s).unwrap(), item));
            x += (BTN + GAP) * s;
        }
    }
    Layout { bar, buttons }
}

/// The button under (x, y), if any.
pub fn hit(win_w: f32, s: f32, x: f32, y: f32) -> Option<Item> {
    layout(win_w, s)
        .buttons
        .into_iter()
        .find(|(r, _)| contains(r, x, y))
        .map(|(_, i)| i)
}

fn contains(r: &Rect, x: f32, y: f32) -> bool {
    x >= r.left() && x < r.right() && y >= r.top() && y < r.bottom()
}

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

fn line(pm: &mut Pixmap, a: (f32, f32), b: (f32, f32), w: f32, c: (u8, u8, u8), alpha: u8) {
    let mut pb = PathBuilder::new();
    pb.move_to(a.0, a.1);
    pb.line_to(b.0, b.1);
    if let Some(path) = pb.finish() {
        let st = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        pm.stroke_path(&path, &paint(c, alpha), &st, Transform::identity(), None);
    }
}

fn dot(pm: &mut Pixmap, c: (f32, f32), r: f32, col: (u8, u8, u8)) {
    if let Some(path) = PathBuilder::from_circle(c.0, c.1, r) {
        pm.fill_path(&path, &paint(col, 255), tiny_skia::FillRule::Winding, Transform::identity(), None);
    }
}

fn ring(pm: &mut Pixmap, c: (f32, f32), r: f32, w: f32, col: (u8, u8, u8)) {
    if let Some(path) = PathBuilder::from_circle(c.0, c.1, r) {
        let st = Stroke { width: w, ..Default::default() };
        pm.stroke_path(&path, &paint(col, 255), &st, Transform::identity(), None);
    }
}

fn is_active(app: &App, item: Item) -> bool {
    match item {
        Item::Tool(t) => app.tool == t,
        Item::Color(i) => app.color == i && app.tool != Tool::Eraser,
        Item::Width(w) => (app.width - w).abs() < 0.5,
        _ => false,
    }
}

pub fn draw(pm: &mut Pixmap, app: &App, s: f32) {
    let l = layout(pm.width() as f32, s);
    let fg = (235, 235, 240);

    if let Some(p) = rrect(l.bar, 12.0 * s) {
        pm.fill_path(&p, &paint((30, 30, 36), 235), tiny_skia::FillRule::Winding, Transform::identity(), None);
    }

    for (r, item) in &l.buttons {
        let (cx, cy) = (r.left() + r.width() / 2.0, r.top() + r.height() / 2.0);
        if is_active(app, *item) {
            if let Some(p) = rrect(*r, 8.0 * s) {
                pm.fill_path(&p, &paint((255, 255, 255), 60), tiny_skia::FillRule::Winding, Transform::identity(), None);
                let st = Stroke { width: 1.5 * s, ..Default::default() };
                pm.stroke_path(&p, &paint((255, 255, 255), 200), &st, Transform::identity(), None);
            }
        }
        let d = 8.0 * s;
        match *item {
            Item::Tool(Tool::Pen) => line(pm, (cx - d, cy + d), (cx + d, cy - d), 3.0 * s, fg, 255),
            Item::Tool(Tool::Highlighter) => {
                line(pm, (cx - d, cy + d), (cx + d, cy - d), 9.0 * s, (250, 200, 20), 190)
            }
            Item::Tool(Tool::Eraser) => {
                if let Some(p) = rrect(Rect::from_xywh(cx - d, cy - d * 0.6, 2.0 * d, 1.2 * d).unwrap(), 3.0 * s) {
                    let st = Stroke { width: 2.0 * s, ..Default::default() };
                    pm.stroke_path(&p, &paint(fg, 255), &st, Transform::identity(), None);
                }
            }
            Item::Color(i) => {
                dot(pm, (cx, cy), 10.0 * s, COLORS[i]);
                ring(pm, (cx, cy), 10.0 * s, 1.0 * s, (255, 255, 255));
            }
            Item::Width(w) => dot(pm, (cx, cy), (w.sqrt() * 2.0).max(2.0) * s, fg),
            Item::Undo => {
                line(pm, (cx - d, cy), (cx + d * 0.4, cy), 2.5 * s, fg, 255);
                line(pm, (cx - d, cy), (cx - d * 0.3, cy - d * 0.7), 2.5 * s, fg, 255);
                line(pm, (cx - d, cy), (cx - d * 0.3, cy + d * 0.7), 2.5 * s, fg, 255);
            }
            Item::Clear => {
                line(pm, (cx - d * 0.8, cy - d * 0.8), (cx + d * 0.8, cy + d * 0.8), 2.5 * s, fg, 255);
                line(pm, (cx - d * 0.8, cy + d * 0.8), (cx + d * 0.8, cy - d * 0.8), 2.5 * s, fg, 255);
            }
            Item::PassThrough => {
                // Mouse-pointer arrow outline.
                let mut pb = PathBuilder::new();
                pb.move_to(cx - d * 0.6, cy - d);
                pb.line_to(cx - d * 0.6, cy + d * 0.8);
                pb.line_to(cx - d * 0.1, cy + d * 0.3);
                pb.line_to(cx + d * 0.8, cy + d * 0.3);
                pb.close();
                if let Some(p) = pb.finish() {
                    pm.fill_path(&p, &paint(fg, 255), tiny_skia::FillRule::Winding, Transform::identity(), None);
                }
            }
            Item::Quit => {
                ring(pm, (cx, cy), d, 2.5 * s, (240, 90, 90));
                line(pm, (cx, cy - d * 1.3), (cx, cy - d * 0.2), 2.5 * s, (240, 90, 90), 255);
            }
        }
    }
}
