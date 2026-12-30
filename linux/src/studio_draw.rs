//! The small drawings of the settings: yarn, cat parts, tab pictures and speech bubbles. The same shapes as Play.swift.
use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

use crate::effects::curve;
use crate::math::hex_rgba;
use crate::model::Look;
use crate::style::{Power, Style};

pub fn hex(h: &str) -> Color32 {
    let c = hex_rgba(h);
    Color32::from_rgb((c[0] * 255.0).round() as u8, (c[1] * 255.0).round() as u8, (c[2] * 255.0).round() as u8)
}
pub fn shade(a: f32) -> Color32 {
    Color32::from_black_alpha((a * 255.0) as u8)
}

impl Look {
    pub fn accent(self) -> Color32 {
        hex(self.accent_hex())
    }
    /// Behind the cards
    pub fn page(self) -> Color32 {
        hex(if self == Look::Yarn { "EDC5C3" } else { "F1E0B2" })
    }
    pub fn card(self) -> Color32 {
        hex(if self == Look::Yarn { "FBF1E6" } else { "FFFAEC" })
    }
    /// On a card
    pub fn tile(self) -> Color32 {
        hex(if self == Look::Yarn { "FFFFFF" } else { "F7EBC8" })
    }
    /// Quiet text on the page
    pub fn soft(self) -> Color32 {
        hex(if self == Look::Yarn { "7B4349" } else { "6E5A2B" })
    }
    pub fn badge(self) -> Color32 {
        hex(if self == Look::Yarn { "D9566D" } else { "F3CB57" })
    }
    /// On top of the accent
    pub fn ink(self) -> Color32 {
        if self == Look::Yarn { Color32::WHITE } else { Color32::BLACK }
    }
}

/// Draws in the units of the original pictures: `o` is where (0, 0) lands and `z` the size of one unit.
#[derive(Clone, Copy)]
struct Pen<'a> {
    p: &'a Painter,
    o: Pos2,
    z: f32,
    turn: f32,
    alpha: f32,
}

impl Pen<'_> {
    fn at(&self, q: &(f32, f32)) -> Pos2 {
        let (s, c) = self.turn.sin_cos();
        self.o + vec2(q.0 * c - q.1 * s, q.0 * s + q.1 * c) * self.z
    }
    fn fill(&self, pts: &[(f32, f32)], c: Color32) {
        self.p.add(Shape::convex_polygon(pts.iter().map(|q| self.at(q)).collect(), c.gamma_multiply(self.alpha), Stroke::NONE));
    }
    fn line(&self, pts: &[(f32, f32)], c: Color32, w: f32) {
        let c = c.gamma_multiply(self.alpha);
        let l: Vec<Pos2> = pts.iter().map(|q| self.at(q)).collect();
        if c.a() == 255 && l.len() > 1 {
            for e in [l[0], l[l.len() - 1]] {
                self.p.circle_filled(e, w * self.z / 2.0, c);
            }
        }
        self.p.add(Shape::line(l, Stroke::new(w * self.z, c)));
    }
    fn closed(&self, pts: &[(f32, f32)], c: Color32, w: f32) {
        self.p.add(Shape::closed_line(pts.iter().map(|q| self.at(q)).collect(), Stroke::new(w * self.z, c.gamma_multiply(self.alpha))));
    }
    fn oval(&self, x: f32, y: f32, rx: f32, ry: f32, c: Color32, rim: f32) {
        let pts = oval(x, y, rx, ry);
        self.fill(&pts, c);
        if rim > 0.0 {
            self.closed(&pts, shade(0.2), rim);
        }
    }
    fn ring(&self, x: f32, y: f32, r: f32, c: Color32, w: f32) {
        self.closed(&oval(x, y, r, r), c, w);
    }
    fn round_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color32) {
        let rect = Rect::from_min_size(self.at(&(x, y)), vec2(w, h) * self.z);
        self.p.rect_filled(rect, r * self.z, c);
        self.p.rect_stroke(rect, r * self.z, Stroke::new(self.z, shade(0.2)), egui::StrokeKind::Middle);
    }
}

fn oval(x: f32, y: f32, rx: f32, ry: f32) -> Vec<(f32, f32)> {
    (0..32)
        .map(|i| {
            let a = i as f32 / 32.0 * std::f32::consts::TAU;
            (x + a.cos() * rx, y + a.sin() * ry)
        })
        .collect()
}

/// Handles of the "cat parts" sliders, and the tabs. Drawn on a square of 52; `f` is the slider's place, 0 to 1.
#[derive(Clone, Copy, PartialEq)]
pub enum Bit {
    Coat,
    EyeSize,
    PupilSize,
    Body,
    Head,
    Ears,
    Tail,
    Fluff,
    Extras,
    Edge,
    Size,
    Opacity,
    Volume,
}

impl Bit {
    pub fn draw(self, p: &Painter, r: Rect, f: f32, s: &Style) {
        let mut c = Pen { p, o: r.min, z: r.width() / 52.0, turn: 0.0, alpha: 1.0 };
        let (fur, two, dark, eye) = (hex(&s.fur), hex(&s.fur2), hex(&s.pupil), hex(&s.eye));
        let paw = |c: &Pen, z: f32, k: Color32| {
            for (x, y, rx, ry) in [(0.0, 7.0, 13.0, 10.5), (-15.0, -4.0, 4.8, 6.5), (-5.5, -12.0, 4.8, 6.5), (5.5, -12.0, 4.8, 6.5), (15.0, -4.0, 4.8, 6.5)] {
                c.oval(26.0 + x * z, 27.0 + y * z, rx * z, ry * z, k, z);
            }
        };
        match self {
            Bit::EyeSize => {
                let q = 8.0 + 13.0 * f;
                c.oval(26.0, 26.0, q, q, eye, 1.5);
                c.oval(26.0, 26.0, q * 0.6, q * 0.6, dark, 0.0);
                c.oval(28.0 + 3.0 * f, 23.0 - 3.0 * f, 2.0 + 2.0 * f, 2.0 + 2.0 * f, Color32::WHITE, 0.0);
            }
            Bit::PupilSize => {
                c.oval(26.0, 26.0, 20.0, 20.0, eye, 1.5);
                c.oval(26.0, 26.0, 3.0 + 13.0 * f, 16.0, dark, 0.0);
                c.oval(31.0, 19.0, 3.5, 3.5, Color32::WHITE, 0.0);
            }
            Bit::Body => {
                for x in [20.0 - 6.0 * f, 32.0 + 6.0 * f] {
                    c.oval(x, 39.0, 4.5, 4.5, two, 1.0);
                }
                c.round_rect(16.0 - 10.0 * f, 13.0, 20.0 + 20.0 * f, 26.0, 13.0, fur);
            }
            Bit::Head => face_at(p, c.at(&(26.0, 29.0)), (0.62 + 0.5 * f) * c.z, s),
            Bit::Ears => {
                let t = 30.0 - 25.0 * f;
                for x in [14.0, 38.0] {
                    let e = [(x - 9.0, 42.0), (x, t), (x + 9.0, 42.0)];
                    c.closed(&e, shade(0.2), 6.0);
                    c.closed(&e, fur, 4.0);
                    c.fill(&e, fur);
                    c.fill(&[(x - 4.0, 40.0), (x, t + 10.0), (x + 4.0, 40.0)], hex(&s.inner));
                }
            }
            Bit::Tail => {
                let q = curve(&[(10.0, 42.0), (14.0 + 22.0 * f, 46.0), (22.0 + 22.0 * f, 40.0 - 10.0 * f), (18.0 + 18.0 * f, 34.0 - 26.0 * f)]);
                c.line(&q, shade(0.2), 9.5);
                c.line(&q, fur, 8.0);
            }
            Bit::Fluff => {
                let q = curve(&[(13.0, 40.0), (32.0, 43.0), (39.0, 30.0), (32.0, 15.0)]);
                c.line(&q, shade(0.2), 6.5 + 17.0 * f);
                c.line(&q, fur, 5.0 + 17.0 * f);
                c.line(&[(33.0, 18.0), (32.0, 14.0)], two, 3.0 + 14.0 * f);
            }
            Bit::Edge => {
                let q = 13.0 + 4.0 * f;
                c.ring(26.0, 26.0, q, shade(0.22), 2.5 + 8.0 * f);
                c.ring(26.0, 26.0, q, hex(&s.outline), 1.0 + 8.0 * f);
                c.oval(26.0, 26.0, 12.0, 12.0, fur, 0.0);
            }
            Bit::Size => paw(&c, 0.45 + 0.6 * f, fur),
            Bit::Opacity => {
                c.alpha = 0.15 + 0.85 * f;
                paw(&c, 0.95, fur);
            }
            Bit::Volume => {
                c.oval(14.0, 26.0, 4.0 + 3.0 * f, 4.0 + 3.0 * f, dark, 0.0);
                for i in 0..3 {
                    let (x, h) = (23.0 + i as f32 * 7.0, 7.0 + i as f32 * 4.0);
                    let k = if f > i as f32 * 0.33 { dark } else { dark.gamma_multiply(0.15) };
                    c.line(&curve(&[(x, 26.0 - h), (x + 7.0, 26.0), (x, 26.0 + h)]), k, 4.0);
                }
            }
            Bit::Coat => {
                c.round_rect(8.0, 11.0, 36.0, 30.0, 12.0, fur);
                for x in [17.0, 26.0, 35.0] {
                    c.line(&curve(&[(x + 2.0, 13.5), (x - 4.0, 21.0), (x + 1.0, 30.0)]), two, 4.5);
                }
            }
            Bit::Extras => {
                let k = hex(&s.accessory_color);
                for t in [[(26.0, 26.0), (8.0, 15.0), (8.0, 37.0)], [(26.0, 26.0), (44.0, 15.0), (44.0, 37.0)]] {
                    c.closed(&t, shade(0.2), 6.0);
                    c.closed(&t, k, 4.0);
                    c.fill(&t, k);
                }
                c.oval(26.0, 26.0, 6.0, 6.0, k, 0.0);
                c.ring(26.0, 26.0, 6.0, shade(0.35), 1.5);
            }
        }
    }
}

fn face_at(p: &Painter, o: Pos2, z: f32, s: &Style) {
    let c = Pen { p, o, z, turn: 0.0, alpha: 1.0 };
    let e = [(-17.0, -2.0), (-14.0, -23.0), (-3.0, -13.0), (3.0, -13.0), (14.0, -23.0), (17.0, -2.0)];
    let fur = hex(&s.fur);
    c.closed(&e, shade(0.22), 5.0);
    c.ring_oval(18.0, 15.0, shade(0.22), 2.4);
    c.closed(&e, fur, 3.0);
    c.fill(&[e[0], e[1], e[2]], fur);
    c.fill(&[e[3], e[4], e[5]], fur);
    c.fill(&[e[0], e[2], e[3], e[5]], fur);
    c.oval(0.0, 0.0, 18.0, 15.0, fur, 0.0);
    for m in [-7.5, 7.5] {
        c.oval(m, 0.0, 4.5, 4.5, hex(&s.eye), 0.0);
        c.oval(m, 0.0, 2.8, 2.8, hex(&s.pupil), 0.0);
    }
}
impl Pen<'_> {
    fn ring_oval(&self, rx: f32, ry: f32, c: Color32, w: f32) {
        self.closed(&oval(0.0, 0.0, rx, ry), c, w);
    }
}
/// The character's face, seen from the front.
pub fn face(p: &Painter, r: Rect, s: &Style) {
    face_at(p, pos2(r.center().x, r.top() + r.height() * 0.58), r.width() / 44.0, s);
}

pub fn ball(p: &Painter, at: Pos2, r: f32, color: Color32, turn: f32) {
    let c = Pen { p, o: at, z: r / 21.0, turn, alpha: 1.0 };
    c.oval(0.0, 0.0, 21.0, 21.0, color, 1.0);
    for q in [[(-6.0, 19.0), (-14.0, 2.0), (-2.0, -19.5)], [(5.0, 19.0), (-2.0, 2.0), (9.0, -17.5)]] {
        c.line(&curve(&q), shade(0.22), 2.2);
    }
    for q in [[(-17.0, -8.0), (2.0, -18.0), (18.0, -4.0)], [(-19.0, 1.0), (2.0, -11.0), (19.5, 4.0)], [(-16.0, 10.0), (2.0, -2.0), (16.5, 11.0)]] {
        c.line(&curve(&q), Color32::from_white_alpha(140), 2.2);
    }
}

/// A ball of yarn that has rolled to `f` and left a strand behind; `w` makes the strand wobble.
pub fn rope(p: &Painter, r: Rect, f: f32, w: f32) {
    let (rad, accent) = (18.0, Look::Yarn.accent());
    let x = rad + f * (r.width() - 2.0 * rad);
    let y = r.center().y + 7.0;
    let mut d = r.left() + x + 9.0;
    while d < r.right() - 4.0 {
        p.circle_filled(pos2(d, y), 1.6, hex("D9C6B1"));
        d += 9.0;
    }
    let n = ((x / 20.0).round() as usize).max(1);
    let (s, a) = ((x - 4.0) / n as f32, (4.5 + w * 12.0) * (1.0 + (1.0 - f) * 0.5));
    let mut strand = Vec::new();
    for i in 0..n {
        let (x0, up) = (4.0 + s * i as f32, if i % 2 == 0 { a } else { -a });
        strand.extend(curve(&[(x0, 0.0), (x0 + s * 0.5, up), (x0 + s, 0.0)]));
    }
    let l: Vec<Pos2> = strand.iter().map(|q| pos2(r.left() + q.0, y + q.1)).collect();
    p.add(Shape::line(l.clone(), Stroke::new(5.5, accent)));
    p.extend(Shape::dashed_line(&l, Stroke::new(1.8, Color32::from_white_alpha(102)), 3.0, 6.0));
    p.circle_filled(pos2(r.left() + 4.5, y), 4.5, hex("8B6A4A"));
    ball(p, pos2(r.left() + x, r.center().y), rad - 1.0, accent, x / rad);
}

/// The track of a "cat parts" slider, coloured up to `x`.
pub fn wedge(p: &Painter, r: Rect, x: f32, accent: Color32) {
    let y = r.center().y;
    let half = |q: f32| 1.5 + 5.5 * q / r.width().max(1.0);
    let part = |a: f32, b: f32, c: Color32| {
        p.add(Shape::convex_polygon(
            vec![pos2(r.left() + a, y - half(a)), pos2(r.left() + b, y - half(b)), pos2(r.left() + b, y + half(b)), pos2(r.left() + a, y + half(a))],
            c,
            Stroke::NONE,
        ));
    };
    part(0.0, r.width(), hex("E2E0DB"));
    part(0.0, x, accent);
}

/// A speech bubble with a tail.
pub fn bubble(p: &Painter, r: Rect, fill: Color32) {
    let b = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - 6.0));
    let radius = 13.0_f32.min(b.height() / 2.0);
    let tail = |g: f32| vec![pos2(b.left() + b.width() * 0.24 - g, b.bottom() - 3.0), pos2(b.left() + b.width() * 0.42 + g, b.bottom() - 3.0), pos2(b.left() + b.width() * 0.2 - g, r.bottom() + g)];
    p.add(Shape::convex_polygon(tail(1.0), shade(0.14), Stroke::NONE));
    p.rect_stroke(b, radius, Stroke::new(1.0, shade(0.14)), egui::StrokeKind::Outside);
    p.rect_filled(b, radius, fill);
    p.add(Shape::convex_polygon(tail(0.0), fill, Stroke::NONE));
}

/// A sign for each power, on a square of 24.
pub fn power(p: &Painter, r: Rect, k: Power, tint: Color32) {
    let c = Pen { p, o: r.min, z: r.width() / 24.0, turn: 0.0, alpha: 1.0 };
    let star = |x: f32, y: f32, r: f32| {
        for q in [[(x, y - r), (x + r * 0.26, y), (x, y + r), (x - r * 0.26, y)], [(x - r, y), (x, y - r * 0.26), (x + r, y), (x, y + r * 0.26)]] {
            c.fill(&q, tint);
        }
    };
    match k {
        Power::None => {
            c.ring(12.0, 12.0, 8.0, shade(0.35), 1.8);
            c.line(&[(6.8, 17.2), (17.2, 6.8)], shade(0.35), 1.8);
        }
        Power::Lightning => {
            c.fill(&[(14.0, 1.5), (5.0, 13.5), (12.0, 13.5)], tint);
            c.fill(&[(10.0, 22.5), (19.0, 10.5), (12.0, 10.5)], tint);
        }
        Power::Fire => {
            c.oval(12.0, 15.5, 6.8, 6.8, tint, 0.0);
            c.fill(&[(5.4, 14.0), (13.0, 1.5), (18.6, 14.0)], tint);
            c.oval(12.0, 17.5, 3.2, 3.6, Color32::from_white_alpha(170), 0.0);
        }
        Power::Ice => {
            for i in 0..3 {
                let t = Pen { o: c.at(&(12.0, 12.0)), turn: i as f32 * std::f32::consts::FRAC_PI_3, ..c };
                t.line(&[(0.0, -10.0), (0.0, 10.0)], tint, 1.8);
                for e in [-1.0, 1.0] {
                    t.line(&[(-3.0, e * 9.0), (0.0, e * 6.0), (3.0, e * 9.0)], tint, 1.5);
                }
            }
        }
        Power::Quake => {
            c.fill(&[(1.0, 20.0), (9.0, 5.0), (17.0, 20.0)], tint);
            c.fill(&[(10.0, 20.0), (17.0, 10.0), (23.5, 20.0)], tint);
        }
        Power::Shadow => {
            for (x, y, q) in [(7.0, 14.5, 4.8), (12.5, 10.5, 6.2), (17.8, 14.8, 4.5)] {
                c.oval(x, y, q, q, tint, 0.0);
            }
            c.fill(&[(7.0, 13.0), (17.8, 13.0), (17.8, 19.3), (7.0, 19.3)], tint);
        }
        Power::Stars => {
            star(10.0, 13.0, 8.5);
            star(19.0, 5.5, 4.0);
            star(19.5, 19.0, 3.0);
        }
    }
}
