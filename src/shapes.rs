//! Drawn objects: freehand strokes and shapes. Owns geometry, rendering and eraser hit-testing.

use std::f32::consts::TAU;

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, PixmapMut, Stroke as SkStroke,
    Transform,
};

pub type Pt = (f32, f32);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Free,
    Line,
    Arrow,
    Rect,
    Ellipse,
    /// Regular polygon with this many sides, centred on the drag start.
    Polygon(u8),
}

pub struct Stroke {
    pub kind: Kind,
    /// Freehand: every sampled point. Shapes: `[start, end]`.
    pub points: Vec<Pt>,
    pub color: (u8, u8, u8),
    pub alpha: u8,
    pub width: f32,
    /// Fill closed shapes (rectangle, ellipse, polygon).
    pub fill: bool,
}

impl Stroke {
    pub fn drag_to(&mut self, p: Pt) {
        if self.kind != Kind::Free {
            self.points.truncate(1);
        }
        self.points.push(p);
    }

    /// A shape that was clicked but never dragged has no size and is discarded.
    pub fn is_degenerate(&self) -> bool {
        self.kind != Kind::Free && (self.points.len() < 2 || self.points[0] == self.points[1])
    }

    /// The outline as polylines, and whether each is a closed loop.
    fn subpaths(&self) -> (Vec<Vec<Pt>>, bool) {
        let a = self.points[0];
        let b = *self.points.get(1).unwrap_or(&a);
        match self.kind {
            Kind::Free => (vec![self.points.clone()], false),
            Kind::Line => (vec![vec![a, b]], false),
            Kind::Arrow => {
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len = (dx * dx + dy * dy).sqrt();
                let head = (self.width * 4.0).max(14.0).min(len);
                let ang = dy.atan2(dx);
                let wing = |d: f32| (b.0 - head * (ang + d).cos(), b.1 - head * (ang + d).sin());
                (vec![vec![a, b], vec![wing(0.5), b, wing(-0.5)]], false)
            }
            Kind::Rect => (vec![vec![a, (b.0, a.1), b, (a.0, b.1)]], true),
            Kind::Ellipse => {
                let (cx, cy) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                let (rx, ry) = ((b.0 - a.0).abs() / 2.0, (b.1 - a.1).abs() / 2.0);
                let n = (rx.max(ry) * 0.5).clamp(32.0, 256.0) as usize;
                let pts = (0..n)
                    .map(|k| {
                        let t = TAU * k as f32 / n as f32;
                        (cx + rx * t.cos(), cy + ry * t.sin())
                    })
                    .collect();
                (vec![pts], true)
            }
            Kind::Polygon(n) => {
                let r = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
                let a0 = (b.1 - a.1).atan2(b.0 - a.0);
                let pts = (0..n)
                    .map(|k| {
                        let t = a0 + TAU * k as f32 / n as f32;
                        (a.0 + r * t.cos(), a.1 + r * t.sin())
                    })
                    .collect();
                (vec![pts], true)
            }
        }
    }
}

pub fn draw(pm: &mut PixmapMut, s: &Stroke) {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(s.color.0, s.color.1, s.color.2, s.alpha));
    paint.anti_alias = true;
    let st = SkStroke {
        width: s.width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    let (subs, closed) = s.subpaths();
    for pts in subs {
        let mut pb = PathBuilder::new();
        pb.move_to(pts[0].0, pts[0].1);
        if pts.len() == 1 {
            pb.line_to(pts[0].0 + 0.01, pts[0].1); // dot
        }
        for p in &pts[1..] {
            pb.line_to(p.0, p.1);
        }
        if closed {
            pb.close();
        }
        if let Some(path) = pb.finish() {
            if closed && s.fill {
                pm.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
            pm.stroke_path(&path, &paint, &st, Transform::identity(), None);
        }
    }
}

fn dist_sq(p: Pt, a: Pt, b: Pt) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len_sq = dx * dx + dy * dy;
    let t = if len_sq == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len_sq).clamp(0.0, 1.0)
    };
    let (ex, ey) = (a.0 + t * dx - p.0, a.1 + t * dy - p.1);
    ex * ex + ey * ey
}

/// True if (x, y) is within `r` of the stroke's outline.
pub fn hit(s: &Stroke, x: f32, y: f32, r: f32) -> bool {
    let p = (x, y);
    let (subs, closed) = s.subpaths();
    subs.iter().any(|pts| {
        if pts.len() == 1 {
            return dist_sq(p, pts[0], pts[0]) <= r * r;
        }
        let closing = closed.then(|| (pts[pts.len() - 1], pts[0]));
        pts.windows(2)
            .map(|w| (w[0], w[1]))
            .chain(closing)
            .any(|(a, b)| dist_sq(p, a, b) <= r * r)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(kind: Kind, pts: &[Pt]) -> Stroke {
        Stroke {
            kind,
            points: pts.to_vec(),
            color: (0, 0, 0),
            alpha: 255,
            width: 4.0,
            fill: false,
        }
    }

    #[test]
    fn rect_outline_hit_but_not_interior() {
        let s = stroke(Kind::Rect, &[(0.0, 0.0), (100.0, 100.0)]);
        assert!(hit(&s, 50.0, 1.0, 5.0)); // near top edge
        assert!(hit(&s, 1.0, 50.0, 5.0)); // closing edge (left side)
        assert!(!hit(&s, 50.0, 50.0, 5.0)); // centre
    }

    #[test]
    fn click_without_drag_is_degenerate() {
        assert!(stroke(Kind::Ellipse, &[(5.0, 5.0)]).is_degenerate());
        assert!(stroke(Kind::Line, &[(5.0, 5.0), (5.0, 5.0)]).is_degenerate());
        assert!(!stroke(Kind::Free, &[(5.0, 5.0)]).is_degenerate());
    }

    #[test]
    fn polygon_has_requested_sides() {
        let s = stroke(Kind::Polygon(8), &[(0.0, 0.0), (10.0, 0.0)]);
        assert_eq!(s.subpaths().0[0].len(), 8);
    }
}
