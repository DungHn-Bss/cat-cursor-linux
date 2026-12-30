//! The settings window. Layout, colours and controls follow the Mac app (Studio.swift and Play.swift).
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{pos2, vec2, Align, Align2, Color32, FontFamily, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, TextureHandle, Ui, UiBuilder, WidgetInfo, WidgetType};

use crate::effects::{draw_cat_effects, paint_toy, FxBuilder, PowerSystem};
use crate::follower::Follower;
use crate::lang::{self, tr, tr_fill};
use crate::math::{wrap_angle, V2};
use crate::model::{store_dir, Look, Model};
use crate::platform::Backend;
use crate::pose::{Act, Animator};
use crate::renderer::Offscreen;
use crate::rig::{build_rig, RigFrame, CANVAS_H, CANVAS_W, ORIGIN_U};
use crate::sounds::SoundEngine;
use crate::studio_draw::{ball, bubble, face, hex, power, rope, shade, wedge, Bit};
use crate::style::{Accessory, Animal, Pattern, Power, Style};
use crate::toys::Plaything;

const INK: Color32 = Color32::BLACK;
const FULL: Rect = Rect { min: Pos2::ZERO, max: pos2(1.0, 1.0) };
const TABS: [(&str, Bit); 6] = [
    ("edit.coat", Bit::Coat),
    ("edit.face", Bit::PupilSize),
    ("edit.shape", Bit::Ears),
    ("edit.extras", Bit::Extras),
    ("edit.sticker", Bit::Edge),
    ("tab.cursor", Bit::Size),
];
const SWATCHES: [&str; 9] = ["050505", "FFFFFF", "8A5A3C", "F08A2C", "F3CB57", "D8382E", "F2A0B5", "8E4FD0", "3E86D0"];

// ---- text
#[derive(Clone, Copy)]
enum W {
    Plain,
    Semi,
    Bold,
    Black,
}

fn font(size: f32, w: W) -> FontId {
    let family = match w {
        W::Plain => FontFamily::Proportional,
        W::Semi => FontFamily::Name("semi".into()),
        W::Bold => FontFamily::Name("bold".into()),
        W::Black => FontFamily::Name("black".into()),
    };
    FontId::new(size, family)
}

/// Inter comes with the app. Chinese, Japanese and Korean come from the computer's own fonts, the current language first,
/// because they share characters but not shapes.
fn load_fonts(ctx: &egui::Context) {
    let mut d = egui::FontDefinitions::default();
    let mut after = d.families[&FontFamily::Proportional].clone();
    let mut wanted = vec!["zh-cn", "zh-tw", "ja", "ko"];
    let now = lang::current_id();
    if let Some(i) = wanted.iter().position(|w| now.starts_with(&w[..2])) {
        let first = wanted.remove(i);
        wanted.insert(0, first);
    }
    let mut seen = Vec::new();
    for w in wanted {
        let Ok(out) = std::process::Command::new("fc-match").args(["-f", "%{file}\n%{index}", &format!("sans-serif:lang={}", w)]).output() else { break };
        let out = String::from_utf8_lossy(&out.stdout).to_string();
        let Some((file, index)) = out.split_once('\n') else { continue };
        if seen.contains(&out) {
            continue;
        }
        if let Ok(bytes) = std::fs::read(file) {
            let mut f = egui::FontData::from_owned(bytes);
            f.index = index.trim().parse::<u32>().unwrap_or(0) & 0xffff;
            d.font_data.insert(w.into(), Arc::new(f));
            after.insert(seen.len(), w.into());
            seen.push(out);
        }
    }
    for (family, name, bytes) in [
        (FontFamily::Proportional, "inter", &include_bytes!("../fonts/Inter-Regular.otf")[..]),
        (FontFamily::Name("semi".into()), "inter-semi", &include_bytes!("../fonts/Inter-SemiBold.otf")[..]),
        (FontFamily::Name("bold".into()), "inter-bold", &include_bytes!("../fonts/Inter-Bold.otf")[..]),
        (FontFamily::Name("black".into()), "inter-black", &include_bytes!("../fonts/Inter-Black.otf")[..]),
    ] {
        d.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
        let mut l = vec![name.to_string()];
        l.extend(after.clone());
        d.families.insert(family, l);
    }
    ctx.set_fonts(d);
}

fn label(ui: &mut Ui, text: impl Into<String>, size: f32, w: W, color: Color32) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(text).font(font(size, w)).color(color)).wrap())
}

/// Text in the middle of a box, on at most `rows` lines.
fn centred(ui: &Ui, r: Rect, text: &str, f: FontId, color: Color32, rows: usize) {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), f, color, r.width());
    job.halign = Align::Center;
    job.wrap.max_rows = rows;
    let g = ui.painter().layout_job(job);
    ui.painter().galley(pos2(r.center().x, r.center().y - g.size().y / 2.0), g, color);
}

// ---- controls
fn say(r: &Response, kind: WidgetType, text: &str, on: Option<bool>) {
    r.widget_info(|| match on {
        Some(v) => WidgetInfo::selected(kind, true, v, text),
        None => WidgetInfo::labeled(kind, true, text),
    });
}

/// Shows where the keyboard is, but not after a click.
fn ring(ui: &Ui, r: &Response, radius: f32) {
    if r.has_focus() && !r.hovered() {
        ui.painter().rect_stroke(r.rect, radius, Stroke::new(2.0, hex("2F7CF6")), StrokeKind::Outside);
    }
}

fn pill_width(ui: &Ui, text: &str) -> f32 {
    ui.painter().layout_no_wrap(text.into(), font(12.0, W::Semi), INK).size().x + 24.0
}

fn pill_at(ui: &mut Ui, r: Rect, look: Look, text: &str, on: bool) -> Response {
    let resp = ui.interact(r, ui.id().with(("pill", text)), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, 14.0, if on { look.accent() } else { look.card() });
    if resp.is_pointer_button_down_on() {
        p.rect_filled(r, 14.0, shade(0.12));
    } else if resp.hovered() {
        p.rect_filled(r, 14.0, shade(0.04));
    }
    p.text(r.center(), Align2::CENTER_CENTER, text, font(12.0, if on { W::Semi } else { W::Plain }), if on { look.ink() } else { INK });
    ring(ui, &resp, 14.0);
    say(&resp, WidgetType::Button, text, on.then_some(true));
    resp
}

/// Where each button goes when they flow over centred rows, and how high that is.
fn flow(ui: &Ui, area: Rect, texts: &[String]) -> (Vec<Rect>, f32) {
    let gap = 6.0;
    let widths: Vec<f32> = texts.iter().map(|t| pill_width(ui, t)).collect();
    let mut rows: Vec<Vec<usize>> = vec![vec![]];
    let mut x = 0.0;
    for (i, w) in widths.iter().enumerate() {
        if x + w > area.width() && x > 0.0 {
            rows.push(vec![]);
            x = 0.0;
        }
        rows.last_mut().unwrap().push(i);
        x += w + gap;
    }
    let mut out = vec![Rect::NOTHING; texts.len()];
    for (n, row) in rows.iter().enumerate() {
        let total: f32 = row.iter().map(|i| widths[*i]).sum::<f32>() + gap * (row.len().max(1) - 1) as f32;
        let mut x = area.center().x - total / 2.0;
        for i in row {
            out[*i] = Rect::from_min_size(pos2(x, area.top() + n as f32 * (28.0 + gap)), vec2(widths[*i], 28.0));
            x += widths[*i] + gap;
        }
    }
    (out, rows.len() as f32 * (28.0 + gap) - gap)
}

/// Says whether the value changed, and whether the handle was just let go.
fn slider(ui: &mut Ui, look: Look, s: &Style, text: &str, part: Bit, v: &mut f32, range: std::ops::RangeInclusive<f32>) -> (bool, bool) {
    let (lo, hi) = (*range.start(), *range.end());
    ui.spacing_mut().item_spacing.y = 1.0;
    label(ui, text, 12.5, W::Semi, INK);
    ui.spacing_mut().item_spacing.y = 13.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click_and_drag());
    let rad = if look == Look::Yarn { 18.0 } else { 20.0 };
    let run = (rect.width() - 2.0 * rad).max(1.0);
    let place = |v: f32| ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    let mut f = place(*v);
    let (was, mut done) = (f, false);

    let grab_id = resp.id.with("grab");
    if let Some(p) = resp.interact_pointer_pos() {
        let x = p.x - rect.left();
        let grab = ui.data(|d| d.get_temp::<f32>(grab_id)).unwrap_or_else(|| {
            let off = x - (rad + f * run);
            if off.abs() <= rad { off } else { 0.0 }
        });
        ui.data_mut(|d| d.insert_temp(grab_id, grab));
        f = ((x - grab - rad) / run).clamp(0.0, 1.0);
    }
    if resp.drag_stopped() || resp.clicked() {
        done = true;
    }
    if !resp.is_pointer_button_down_on() {
        ui.data_mut(|d| d.remove::<f32>(grab_id));
    }
    if resp.has_focus() {
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
        let step = ui.input(|i| i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32) * 0.04;
        if step != 0.0 {
            f = (f + step).clamp(0.0, 1.0);
            done = true;
        }
    }

    if look == Look::Yarn {
        // The strand wobbles for a moment after each move.
        let now = ui.input(|i| i.time);
        let id = resp.id.with("wobble");
        let (mut push, mut from, last) = ui.data(|d| d.get_temp::<(f32, f64, f32)>(id)).unwrap_or((0.0, -9.0, f));
        let fade = |t: f64| (-t * 3.6).exp() as f32;
        if f != last {
            push = (push * fade(now - from) + (f - last) * 5.0).clamp(-1.0, 1.0);
            from = now;
        }
        ui.data_mut(|d| d.insert_temp(id, (push, from, f)));
        let t = now - from;
        rope(ui.painter(), rect, f, if t < 1.4 { push * fade(t) * (t * 26.0).cos() as f32 } else { 0.0 });
    } else {
        wedge(ui.painter(), rect, rad + f * run, look.accent());
        let at = pos2(rect.left() + rad + f * run, rect.center().y);
        for (grow, a) in [(2.5, 0.05), (1.5, 0.09), (0.5, 0.14)] {
            ui.painter().circle_filled(at + vec2(0.0, 1.5), rad + grow, shade(a));
        }
        ui.painter().circle_filled(at, rad, Color32::WHITE);
        part.draw(ui.painter(), Rect::from_center_size(at, vec2(34.0, 34.0)), f, s);
    }
    ring(ui, &resp, 10.0);
    resp.widget_info(|| WidgetInfo::slider(true, (f * 100.0).round() as f64, text));
    if f != was {
        *v = lo + f * (hi - lo);
    }
    (f != was, done)
}

/// Draws the switch itself, 54 by 30.
fn switch(ui: &Ui, r: Rect, look: Look, s: &Style, t: f32) {
    let p = ui.painter();
    let mix = |a: &str, b: Color32| -> Color32 {
        let a = hex(a);
        let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)) as u8;
        Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
    };
    if look == Look::Yarn {
        p.rect_filled(Rect::from_min_size(pos2(r.left() + 3.0, r.center().y - 2.0), vec2(48.0, 4.0)), 2.0, mix("D9C6B1", look.accent()));
        ball(p, pos2(r.left() + 13.5 + 27.0 * t, r.center().y), 12.5, mix("B9A58F", look.accent()), t * 4.36);
    } else {
        p.rect_filled(Rect::from_min_size(pos2(r.left() + 2.0, r.center().y - 13.0), vec2(50.0, 26.0)), 13.0, mix("D2CFC8", look.accent()));
        face(p, Rect::from_min_size(pos2(r.left() - 1.0 + 26.0 * t, r.center().y - 16.0), vec2(30.0, 30.0)), s);
    }
}

fn toggle(ui: &mut Ui, look: Look, s: &Style, text: &str, on: &mut bool) -> bool {
    let w = ui.available_width();
    let color = if ui.is_enabled() { INK } else { shade(0.45) };
    let g = ui.painter().layout(text.into(), font(12.5, W::Semi), color, w - 66.0);
    let (r, resp) = ui.allocate_exact_size(vec2(w, g.size().y.max(30.0)), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.22);
    ui.painter().galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, color);
    switch(ui, Rect::from_center_size(pos2(r.right() - 27.0, r.center().y), vec2(54.0, 30.0)), look, s, t);
    ring(ui, &resp, 8.0);
    say(&resp, WidgetType::Checkbox, text, Some(*on));
    resp.clicked()
}

fn field(ui: &mut Ui, look: Look, text: &str, v: &mut String) -> bool {
    ui.spacing_mut().item_spacing.y = 5.0;
    let name = label(ui, text, 12.5, W::Semi, INK);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    ui.painter().rect(r, 10.0, Color32::WHITE, Stroke::new(1.0, shade(0.16)), StrokeKind::Inside);
    ui.spacing_mut().item_spacing.y = 13.0;
    let edit = egui::TextEdit::singleline(v).id_salt(text).frame(false).font(font(13.0, W::Plain)).text_color(INK).vertical_align(Align::Center);
    let resp = ui.put(r.shrink2(vec2(10.0, 4.0)), edit).labelled_by(name.id);
    if resp.has_focus() {
        ui.painter().rect_stroke(r, 10.0, Stroke::new(1.5, look.accent()), StrokeKind::Inside);
    }
    ui.add_space(4.0);
    resp.changed()
}

/// Ready-made colours, and a well for any other one.
fn swatches(ui: &mut Ui, look: Look, text: &str, v: &mut String) -> bool {
    let was = v.clone();
    ui.spacing_mut().item_spacing.y = 5.0;
    label(ui, text, 12.5, W::Semi, INK);
    ui.spacing_mut().item_spacing.y = 13.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let (r, well) = ui.allocate_exact_size(vec2(27.0, 27.0), Sense::click());
        let c = r.center();
        for i in 0..48 {
            let a = |i: i32| i as f32 / 48.0 * std::f32::consts::TAU;
            let k: Color32 = egui::ecolor::Hsva::new(i as f32 / 48.0, 0.9, 1.0, 1.0).into();
            ui.painter().line_segment([c + 11.0 * vec2(a(i).cos(), a(i).sin()), c + 11.0 * vec2(a(i + 1).cos(), a(i + 1).sin())], Stroke::new(5.0, k));
        }
        ui.painter().circle(c, 8.0, hex(v), Stroke::new(1.5, Color32::WHITE));
        let any = tr("edit.anyColour");
        say(&well, WidgetType::ColorButton, &format!("{}: {}", text, any), None);
        ring(ui, &well, 13.0);
        let popup = well.id.with("picker");
        if well.on_hover_text(&any).clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        let anchor = ui.interact(r, popup.with("anchor"), Sense::hover());
        egui::popup::popup_below_widget(ui, popup, &anchor, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
            ui.set_min_width(200.0);
            let mut k = hex(v);
            if egui::color_picker::color_picker_color32(ui, &mut k, egui::color_picker::Alpha::Opaque) {
                *v = format!("{:02X}{:02X}{:02X}", k.r(), k.g(), k.b());
            }
        });
        for h in SWATCHES {
            let (r, resp) = ui.allocate_exact_size(vec2(26.0, 27.0), Sense::click());
            let on = h.eq_ignore_ascii_case(v);
            if look == Look::Yarn {
                ball(ui.painter(), r.center(), 11.0, hex(h), 0.0);
            } else {
                ui.painter().circle(r.center(), 11.5, hex(h), Stroke::new(1.0, shade(0.18)));
            }
            if on {
                ui.painter().circle_stroke(r.center(), 13.5, Stroke::new(2.0, INK));
            }
            ring(ui, &resp, 13.0);
            say(&resp, WidgetType::RadioButton, &format!("{} #{}", text, h), Some(on));
            if resp.clicked() {
                *v = h.to_string();
            }
        }
    });
    *v != was
}

struct Tile {
    text: String,
    on: bool,
    /// Pictures come from the GPU, signs are drawn.
    picture: Option<TextureHandle>,
    sign: Option<(Power, Color32)>,
}

/// Choices as pictures. Returns the one that was clicked.
fn tiles(ui: &mut Ui, look: Look, text: &str, across: usize, all: &[Tile]) -> Option<usize> {
    let mut picked = None;
    ui.spacing_mut().item_spacing.y = 5.0;
    label(ui, text, 12.5, W::Semi, INK);
    let gap = 6.0;
    let w = (ui.available_width() - gap * (across - 1) as f32) / across as f32;
    let side = if all.iter().any(|t| t.sign.is_some()) { 38.0 } else { 50.0 };
    let h = side + if across > 3 { 34.0 } else { 22.0 };
    let rows = all.len().div_ceil(across);
    ui.spacing_mut().item_spacing.y = 13.0;
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (h + gap) - gap), Sense::hover());
    for (i, t) in all.iter().enumerate() {
        let r = Rect::from_min_size(area.min + vec2((i % across) as f32 * (w + gap), (i / across) as f32 * (h + gap)), vec2(w, h));
        let resp = ui.interact(r, ui.id().with((text, i)), Sense::click());
        ui.painter().rect_filled(r, 10.0, if t.on { look.accent() } else { look.tile() });
        if resp.hovered() && !t.on {
            ui.painter().rect_filled(r, 10.0, shade(0.04));
        }
        let pic = Rect::from_center_size(pos2(r.center().x, r.top() + 4.0 + side / 2.0), vec2(side, side));
        if let Some(p) = &t.picture {
            ui.painter().image(p.id(), pic, FULL, Color32::WHITE);
        }
        if let Some((k, tint)) = t.sign {
            power(ui.painter(), Rect::from_center_size(pic.center() + vec2(0.0, 2.0), vec2(26.0, 26.0)), k, tint);
        }
        let words = Rect::from_min_max(pos2(r.left() + 3.0, pic.bottom()), r.right_bottom() - vec2(3.0, 3.0));
        centred(ui, words, &t.text, font(10.5, if t.on { W::Bold } else { W::Plain }), if t.on { look.ink() } else { INK }, 2);
        ring(ui, &resp, 10.0);
        say(&resp, WidgetType::RadioButton, &t.text, Some(t.on));
        if resp.clicked() {
            picked = Some(i);
        }
    }
    picked
}

fn divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, shade(0.12));
}

// ---- pictures of characters
struct Pics {
    gpu: Option<Offscreen>,
    cache: HashMap<String, TextureHandle>,
}

impl Pics {
    fn new() -> Self {
        let gpu = Offscreen::new().map_err(|e| log::error!("The settings can't show pictures: {}", e)).ok();
        Self { gpu, cache: HashMap::new() }
    }

    fn keep(&mut self, ctx: &egui::Context, key: String, img: Option<Vec<u8>>, px: u32) -> Option<TextureHandle> {
        let img = egui::ColorImage::from_rgba_premultiplied([px as usize; 2], &img?);
        let t = ctx.load_texture(&key, img, egui::TextureOptions::LINEAR);
        self.cache.insert(key, t.clone());
        Some(t)
    }

    /// Twice as many pixels as are shown, for smooth edges.
    fn px(ctx: &egui::Context, side: f32) -> u32 {
        (side * ctx.pixels_per_point() * 2.0).round() as u32
    }

    fn character(&mut self, ctx: &egui::Context, s: &Style, side: f32, badge: bool) -> Option<TextureHandle> {
        let px = Self::px(ctx, side);
        let look = Style { id: String::new(), name: String::new(), word: String::new(), ..s.clone() };
        let key = format!("{} {} {:?}", px, badge, look);
        if let Some(t) = self.cache.get(&key) {
            return Some(t.clone());
        }
        if self.cache.len() > 220 {
            self.cache.clear();
        }
        let mut a = Animator::default();
        a.heading = if badge { -1.75 } else { -2.2 };
        if badge {
            a.play(Act::Sit, true);
        }
        a.snap();
        if badge {
            (a.pose.head_pitch, a.pose.head_roll, a.pose.eye_open) = (0.3, 0.1, 1.0);
            (a.pose.ear_back, a.pose.tail_side, a.pose.tail_up) = (0.0, 0.0, 0.0);
        }
        let mut rig = build_rig(&a.pose, s, a.heading, a.eyes(), -1.0, 0.4, if badge { 0.0 } else { 1.0 }, 0.0);
        // The part of the canvas to show; its y goes up.
        let (x, y, size) = match (badge, s.animal) {
            (false, _) => (52.0, 38.0, 142.0),
            (true, Animal::Bunny) => (58.0, 78.0, 124.0),
            (true, _) => (72.0, 74.0, 96.0),
        };
        let k = px as f32 / size;
        rig.u.view[0] = k;
        rig.u.view[1] = CANVAS_H * k;
        rig.u.quad = [-x * k, -(CANVAS_H - y - size) * k, CANVAS_W * k, CANVAS_H * k];
        rig.u.screen = [px as f32, px as f32, 1.0, 0.0];
        let img = self.gpu.as_mut()?.render(&rig.u, &rig.prims, &[], px, px).ok();
        self.keep(ctx, key, img, px)
    }

    fn toy(&mut self, ctx: &egui::Context, toy: Plaything, look: Look, side: f32) -> Option<TextureHandle> {
        let px = Self::px(ctx, side);
        let key = format!("{} {:?} {:?}", px, toy, look);
        if let Some(t) = self.cache.get(&key) {
            return Some(t.clone());
        }
        let mut fx = FxBuilder::default();
        let (all, one) = (px as f32, px as f32 / 40.0);
        let mid = V2::new(all / 2.0, all / 2.0);
        match toy {
            Plaything::None => {
                let grey = [0.0, 0.0, 0.0, 0.4];
                let (r, w) = (all * 0.24, all * 0.04);
                fx.ring(mid, r, r, w, 48, grey);
                let d = V2::new(r - w, w - r) * 0.7071;
                fx.line(mid - d, mid + d, w, grey);
            }
            Plaything::Any => {
                for (i, t) in Plaything::REAL.into_iter().enumerate() {
                    let up = if t == Plaything::Feather { 9.0 * one * 0.52 } else { 0.0 };
                    let at = V2::new(all * if i % 2 == 0 { 0.27 } else { 0.73 }, all * if i < 2 { 0.28 } else { 0.74 } - up);
                    paint_toy(&mut fx, t, at, one * 0.52, 0.0, 1.0, 0.1, 1.0, look);
                }
            }
            t => {
                let (dx, dy) = match t {
                    Plaything::Mouse => (3.0, 3.0),
                    Plaything::Feather => (0.0, -9.0),
                    Plaything::Yarn => (-2.0, 0.0),
                    _ => (0.0, 0.0),
                };
                paint_toy(&mut fx, t, mid + V2::new(dx, dy) * one, one, 0.0, 1.0, 0.1, 1.0, look);
            }
        }
        let mut u: crate::rig::Uniforms = Default::default(); // opacity 0: no character, only the toy
        u.screen = [all, all, 0.0, 0.0];
        let img = self.gpu.as_mut()?.render(&u, &[], &fx.verts, px, px).ok();
        self.keep(ctx, key, img, px)
    }
}

// ---- the big preview
struct Stage {
    f: Follower,
    act: Act,
    bones: bool,
    fx: FxBuilder,
    powers: PowerSystem,
    /// How far it has "run", so that a trail stays behind although the character runs on the spot.
    way: V2,
    tex: Option<TextureHandle>,
    /// Set when the computer can't keep up: then it draws fewer pixels.
    slow: bool,
}

impl Stage {
    fn new() -> Self {
        let mut f = Follower::default();
        f.anim.heading = -2.2;
        f.anim.snap();
        Self { f, act: Act::Idle, bones: false, fx: Default::default(), powers: Default::default(), way: V2::default(), tex: None, slow: false }
    }

    fn play(&mut self, a: Act, toy: Plaything) {
        self.act = a;
        self.f.cue = Some(a);
        self.f.anim.toys = toy;
        self.f.anim.play(a, true);
    }

    fn frame(&mut self, ctx: &egui::Context, gpu: &mut Offscreen, s: &Style, look: Look, dt: f32, width: f32) -> RigFrame {
        let sharp = ctx.pixels_per_point();
        let k = width / CANVAS_W * sharp * if sharp < 1.5 && !self.slow { 2.0 } else { 1.0 };
        let (w, h) = ((CANVAS_W * k) as u32, (CANVAS_H * k) as u32);
        let a = &mut self.f.anim;
        a.gait = if self.act == Act::Run { 2.7 } else { 1.5 };
        if a.finished() {
            a.play(self.act, true);
        }
        a.step(dt);
        let spinner = if a.act == Act::Loading { crate::math::frac(a.time * 1.1) } else { -1.0 };
        let mut rig = build_rig(&a.pose, s, a.heading + a.spin(), a.eyes(), spinner, a.time, 1.0, a.wind);
        rig.u.view[0] = k;
        rig.u.view[1] = CANVAS_H * k;
        rig.u.quad = [0.0, 0.0, CANVAS_W * k, CANVAS_H * k];
        rig.u.screen = [w as f32, h as f32, 1.0, 0.0];

        let home = V2::new(ORIGIN_U.x * k, ORIGIN_U.y * k);
        if self.act == Act::Run {
            self.way = self.way + V2::new(a.heading.cos(), a.heading.sin() * 0.42) * (230.0 * k * dt);
        }
        self.f.pos = home + self.way;
        self.powers.step(dt, s, &self.f, &rig, k, h as f32, 1.0);
        self.f.cue = None;
        self.fx.clear();
        self.powers.draw(&mut self.fx, s, 1.0);
        for v in &mut self.fx.verts {
            v.pos[0] -= self.way.x;
            v.pos[1] += self.way.y;
        }
        self.f.pos = home;
        draw_cat_effects(&mut self.fx, &self.f, &rig, s, look, k, h as f32, 1.0);
        let began = Instant::now();
        let img = gpu.render(&rig.u, &rig.prims, &self.fx.verts, w, h);
        self.slow |= began.elapsed() > Duration::from_millis(30);
        if let Ok(img) = img {
            let img = egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], &img);
            match &mut self.tex {
                Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                None => self.tex = Some(ctx.load_texture("stage", img, egui::TextureOptions::LINEAR)),
            }
        }
        rig
    }
}

// ---- opening with the computer
fn autostart_file() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("autostart/cat-cursor.desktop"))
}

fn set_autostart(on: bool) -> Result<(), String> {
    let f = autostart_file().ok_or("no home folder")?;
    if !on {
        return std::fs::remove_file(f).map_err(|e| e.to_string());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let text = format!("[Desktop Entry]\nType=Application\nName=Cat Cursor\nExec=\"{}\"\nIcon=cat-cursor\nTerminal=false\n", exe.display());
    std::fs::create_dir_all(f.parent().unwrap()).and_then(|_| std::fs::write(f, text)).map_err(|e| e.to_string())
}

// ---- the window
enum Picked {
    Add(PathBuf),
    Create(PathBuf),
}

struct Studio {
    model: Model,
    pics: Pics,
    stage: Stage,
    sounds: SoundEngine,
    backend: Backend,
    tab: usize,
    /// The style on the tiles. It follows a moment later, so dragging a slider stays smooth.
    shown: Style,
    changed_at: Instant,
    dirty: bool,
    checked: Instant,
    speaking: bool,
    deleting: Option<Style>,
    notice: Option<String>,
    files: Option<Receiver<Option<Picked>>>,
    autostart: bool,
    scroll_to: Option<String>,
    fonts_for: String,
}

impl Studio {
    fn new(ctx: &egui::Context) -> Self {
        let model = Model::load();
        load_fonts(ctx);
        ctx.set_theme(egui::Theme::Light);
        ctx.style_mut(|s| {
            s.interaction.selectable_labels = false;
            s.spacing.scroll = egui::style::ScrollStyle::solid();
            s.spacing.scroll.bar_width = 6.0;
            s.spacing.scroll.handle_min_length = 40.0;
            s.visuals.extreme_bg_color = shade(0.05);
        });
        let tab = if std::env::args().any(|a| a == "--cursortab") { 5 } else { 0 };
        Self {
            shown: model.current(),
            scroll_to: Some(model.config.selected.clone()),
            model,
            pics: Pics::new(),
            stage: Stage::new(),
            sounds: SoundEngine::new(),
            backend: Backend::Auto.resolve(),
            tab,
            changed_at: Instant::now(),
            dirty: false,
            checked: Instant::now(),
            speaking: false,
            deleting: None,
            notice: None,
            files: None,
            autostart: autostart_file().is_some_and(|f| f.exists()),
            fonts_for: lang::current_id(),
        }
    }

    fn select(&mut self, id: &str) {
        self.model.config.selected = id.into();
        self.scroll_to = Some(id.into());
        self.dirty = true;
    }

    fn sound(&self, a: Act) {
        if self.model.config.sounds {
            self.sounds.play_cue(a, self.model.current().animal, self.model.config.sound_volume);
        }
    }

    fn header(&mut self, ui: &mut Ui, r: Rect) {
        let (look, s) = (self.model.config.look, self.model.current());
        let y = r.center().y;
        let badge = Rect::from_center_size(pos2(r.left() + 18.0, y), vec2(36.0, 36.0));
        ui.painter().circle_filled(badge.center(), 18.0, look.badge());
        if let Some(t) = self.pics.character(ui.ctx(), &s, 36.0, true) {
            egui::Image::new(&t).corner_radius(18.0).paint_at(ui, badge);
        }
        ui.painter().text(pos2(badge.right() + 10.0, y), Align2::LEFT_CENTER, "Cat Cursor", font(17.0, W::Bold), INK);

        // On or off
        let on = self.model.config.enabled;
        let words = tr(if on { "state.on" } else { "state.off" });
        let w = ui.painter().layout_no_wrap(words.clone(), font(13.0, W::Semi), INK).size().x;
        let sw = Rect::from_min_max(pos2(r.right() - 54.0, y - 15.0), pos2(r.right(), y + 15.0));
        let all = Rect::from_min_max(pos2(sw.left() - 10.0 - w, y - 15.0), sw.max);
        let resp = ui.interact(all, ui.id().with("enabled"), Sense::click());
        ui.painter().text(pos2(all.left(), y), Align2::LEFT_CENTER, &words, font(13.0, W::Semi), INK);
        let t = ui.ctx().animate_bool_with_time(resp.id, on, 0.22);
        switch(ui, sw, look, &s, t);
        ring(ui, &resp, 8.0);
        say(&resp, WidgetType::Checkbox, "Cat Cursor", Some(on));
        if resp.clicked() {
            self.model.config.enabled = !on;
            self.dirty = true;
        }

        // The cat says hello in the language it speaks.
        let name = lang::all().into_iter().find(|l| l.id == lang::current_id()).map_or("English".into(), |l| l.name);
        let meow = tr("word.meow");
        let nw = ui.painter().layout_no_wrap(name.clone(), font(13.0, W::Semi), INK).size().x;
        let mw = ui.painter().layout_no_wrap(meow.clone(), font(11.5, W::Black), INK).size().x + 18.0;
        let right = all.left() - 22.0;
        let spot = Rect::from_min_max(pos2(right - nw - 6.0 - mw, y - 14.0), pos2(right, y + 16.0));
        let lr = ui.interact(spot, ui.id().with("language"), Sense::click());
        let b = Rect::from_min_size(pos2(spot.left(), y - 13.0), vec2(mw, 29.0));
        bubble(ui.painter(), b, Color32::WHITE);
        ui.painter().text(pos2(b.center().x, b.center().y - 3.0), Align2::CENTER_CENTER, &meow, font(11.5, W::Black), INK);
        ui.painter().text(pos2(right, y), Align2::RIGHT_CENTER, &name, font(13.0, W::Semi), INK);
        ring(ui, &lr, 8.0);
        say(&lr, WidgetType::Button, &format!("{}: {}", tr("language.title"), name), None);
        if lr.clicked() {
            self.speaking = !self.speaking;
        }
        if self.speaking {
            self.language_picker(ui.ctx(), pos2(spot.right() + 30.0, spot.bottom() + 6.0), &lr);
        }

        // Which way the settings look
        let box_ = Rect::from_min_max(pos2(spot.left() - 16.0 - 78.0, y - 16.0), pos2(spot.left() - 16.0, y + 16.0));
        ui.painter().rect_filled(box_, 16.0, shade(0.08));
        for (i, k) in [Look::Yarn, Look::Parts].into_iter().enumerate() {
            let c = Rect::from_min_size(box_.min + vec2(2.0 + i as f32 * 38.0, 2.0), vec2(36.0, 28.0));
            let resp = ui.interact(c, ui.id().with(("look", i)), Sense::click());
            if look == k {
                ui.painter().rect_filled(c.translate(vec2(0.0, 1.0)), 14.0, shade(0.12));
                ui.painter().rect_filled(c, 14.0, Color32::WHITE);
            }
            if k == Look::Yarn {
                ball(ui.painter(), c.center(), 10.0, Look::Yarn.accent(), 0.0);
            } else {
                Bit::Ears.draw(ui.painter(), Rect::from_center_size(c.center(), vec2(24.0, 24.0)), 0.8, &s);
            }
            let words = format!("{}: {}", tr("look.title"), tr(if k == Look::Yarn { "look.yarn" } else { "look.parts" }));
            ring(ui, &resp, 14.0);
            say(&resp, WidgetType::RadioButton, &words, Some(look == k));
            if resp.on_hover_text(words).clicked() {
                self.model.config.look = k;
                self.dirty = true;
            }
        }
    }

    fn stage_column(&mut self, ui: &mut Ui, r: Rect) {
        let (look, s) = (self.model.config.look, self.model.current());
        let view = Rect::from_min_size(r.min, vec2(r.width(), 326.0));
        let resp = ui.interact(view, ui.id().with("stage"), Sense::drag());
        if resp.dragged() {
            self.stage.f.anim.heading = wrap_angle(self.stage.f.anim.heading + resp.drag_delta().x * 0.014);
        }
        let p = ui.painter().with_clip_rect(view);
        p.add(egui::Shape::ellipse_filled(view.center() + vec2(0.0, 74.0), vec2(150.0, 63.0), shade(0.055)));
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        if let Some(gpu) = &mut self.pics.gpu {
            let rig = self.stage.frame(ui.ctx(), gpu, &s, look, dt, 436.0);
            let k = 436.0 / CANVAS_W;
            let img = Rect::from_center_size(view.center() - vec2(0.0, 20.0), vec2(436.0, CANVAS_H * k));
            let at = |q: V2| img.min + vec2(q.x, CANVAS_H - q.y) * k;
            if let Some(t) = &self.stage.tex {
                p.image(t.id(), img, FULL, Color32::WHITE);
            }
            if self.stage.bones {
                for (i, b) in rig.bones.iter().enumerate() {
                    let c = hex(["E8536B", "4FB3E0", "E8536B", "4FB3E0", "9A6BE8", "E5B437", "62D08C", "62D08C"][i % 8]);
                    let pts: Vec<Pos2> = b.iter().map(|q| at(*q)).collect();
                    p.add(egui::Shape::line(pts.clone(), Stroke::new(1.3 * k, c)));
                    for q in pts {
                        p.circle(q, 1.5 * k, Color32::WHITE, Stroke::new(0.7 * k, c));
                    }
                }
            }
            let a = &self.stage.f.anim;
            if a.act == Act::Meow {
                self.shout(&p, a, at(V2::new(rig.head.x, rig.ear_top.y)), &s, k, view);
            }
        }

        // Under the picture
        let words = tr("stage.bones");
        let w = pill_width(ui, &words);
        let b = Rect::from_min_max(pos2(view.right() - w, view.bottom() - 28.0), view.max);
        if pill_at(ui, b, look, &words, self.stage.bones).clicked() {
            self.stage.bones = !self.stage.bones;
        }
        ui.painter().text(pos2(b.left() - 8.0, b.center().y), Align2::RIGHT_CENTER, tr("stage.turn"), font(11.0, W::Plain), look.soft());

        let texts: Vec<String> = Act::ALL.iter().map(|a| tr(&format!("move.{}", a.raw()))).collect();
        let area = Rect::from_min_max(pos2(r.left(), view.bottom() + 12.0), r.max);
        let (spots, high) = flow(ui, area, &texts);
        // Scrolls when a small window or a wordy language leaves too little room.
        ui.allocate_new_ui(UiBuilder::new().max_rect(area).id_salt("moves"), |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let (got, _) = ui.allocate_exact_size(vec2(area.width(), high), Sense::hover());
                for ((a, t), spot) in Act::ALL.into_iter().zip(&texts).zip(spots) {
                    if pill_at(ui, spot.translate(got.min - area.min), look, t, self.stage.act == a).clicked() {
                        self.stage.play(a, self.model.config.toy);
                        self.sound(a);
                    }
                }
            });
        });
    }

    fn shout(&self, p: &egui::Painter, a: &Animator, top: Pos2, s: &Style, k: f32, view: Rect) {
        let pop = (a.t / 0.13).min(1.0) * if a.t < 0.13 { 1.12 } else { 1.0 };
        let out = ((a.t - 0.88) / 0.22).clamp(0.0, 1.0);
        let size = (0.62 + 0.5 * a.loudness) * pop * (1.0 - out * 0.35) * k;
        if size < 0.1 {
            return;
        }
        let fade = |c: Color32| c.gamma_multiply(1.0 - out);
        let left = if a.heading.cos() > 0.2 { 1.0 } else { -1.0 };
        let g = p.layout_no_wrap(s.says(), font((20.0 * size).round().max(6.0), W::Black), fade(hex("0A0A0A")));
        let half = vec2((g.size().x / 2.0 + 14.0 * size).max(30.0 * size), 17.0 * size);
        let at = pos2((top.x + left * 26.0 * k).clamp(view.left() + half.x + 4.0, view.right() - half.x - 4.0), (top.y - 24.0 * k).max(view.top() + half.y + 4.0));
        let line = Stroke::new(2.0 * k, fade(hex("0A0A0A")));
        for (x, y, r) in [(-left * 14.0, 24.0, 4.2), (-left * 18.0, 32.0, 2.6)] {
            p.circle(at + vec2(x, y) * size, r * size, fade(Color32::WHITE), line);
        }
        p.add(egui::epaint::EllipseShape { center: at, radius: half, fill: fade(Color32::WHITE), stroke: line });
        p.galley(at - g.size() / 2.0, g, INK);
    }

    fn panel(&mut self, ui: &mut Ui, r: Rect) {
        let (look, s) = (self.model.config.look, self.model.current());
        let w = (r.width() - 6.0 * 5.0) / 6.0;
        for (i, (key, part)) in TABS.into_iter().enumerate() {
            let c = Rect::from_min_size(r.min + vec2(i as f32 * (w + 6.0), 0.0), vec2(w, 44.0));
            let resp = ui.interact(c, ui.id().with(("tab", i)), Sense::click());
            ui.painter().rect_filled(c, 14.0, if self.tab == i { look.accent() } else { look.card() });
            if resp.hovered() && self.tab != i {
                ui.painter().rect_filled(c, 14.0, shade(0.04));
            }
            part.draw(ui.painter(), Rect::from_center_size(c.center(), vec2(34.0, 34.0)), 0.62, &s);
            ring(ui, &resp, 14.0);
            say(&resp, WidgetType::RadioButton, &tr(key), Some(self.tab == i));
            if resp.on_hover_text(tr(key)).clicked() {
                self.tab = i;
            }
        }
        let card = Rect::from_min_max(pos2(r.left(), r.top() + 52.0), r.max);
        ui.painter().rect_filled(card, 16.0, look.card());
        ui.painter().text(card.min + vec2(14.0, 14.0), Align2::LEFT_TOP, tr(TABS[self.tab].0), font(15.0, W::Bold), INK);
        let inner = Rect::from_min_max(card.min + vec2(14.0, 40.0), card.max - vec2(6.0, 8.0));
        ui.allocate_new_ui(UiBuilder::new().max_rect(inner).id_salt("card"), |ui| {
            egui::ScrollArea::vertical().id_salt(self.tab).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(r.width() - 28.0 - 8.0);
                ui.spacing_mut().item_spacing.y = 13.0;
                ui.add_space(2.0);
                if self.tab == 5 {
                    self.cursor_settings(ui);
                } else {
                    self.style_editor(ui);
                }
                ui.add_space(8.0);
            });
        });
    }

    fn style_tiles<T: Copy + PartialEq>(&mut self, ui: &mut Ui, text: &str, all: &[T], now: T, name: impl Fn(T) -> String, put: impl Fn(&mut Style, T)) -> Option<T> {
        let look = self.model.config.look;
        let items: Vec<Tile> = all
            .iter()
            .map(|x| {
                let mut s = self.shown.clone();
                put(&mut s, *x);
                Tile { text: name(*x), on: *x == now, picture: self.pics.character(ui.ctx(), &s, 50.0, false), sign: None }
            })
            .collect();
        tiles(ui, look, &tr(text), 4, &items).map(|i| all[i])
    }

    fn style_editor(&mut self, ui: &mut Ui) {
        let look = self.model.config.look;
        let was = self.model.current();
        let mut s = was.clone();
        match self.tab {
            0 => {
                let mut name = s.title();
                if field(ui, look, &tr("edit.name"), &mut name) {
                    s.name = name;
                }
                if Style::is_builtin_id(&s.id) {
                    ui.add_space(-8.0);
                    label(ui, tr("edit.copyNote"), 11.0, W::Plain, shade(0.6));
                }
                // The Linux version can't draw pictures and emoji yet, so it doesn't offer them.
                if let Some(a) = self.style_tiles(ui, "edit.character", &Animal::ALL[..5], s.animal, Animal::label, |s, a| s.animal = a) {
                    if s.word == s.animal.default_word() {
                        s.word = a.default_word().into();
                    }
                    if a == Animal::Fox {
                        s.fluff = 2.4;
                    } else if s.animal == Animal::Fox {
                        s.fluff = 1.0;
                    }
                    s.animal = a;
                }
                if let Some(p) = self.style_tiles(ui, "edit.pattern", &Pattern::ALL, s.pattern, Pattern::label, |s, p| s.pattern = p) {
                    s.pattern = p;
                }
                swatches(ui, look, &tr("edit.mainColour"), &mut s.fur);
                if s.pattern != Pattern::Solid || s.animal == Animal::Bear {
                    swatches(ui, look, &tr("edit.secondColour"), &mut s.fur2);
                }
                swatches(ui, look, &tr("edit.insideEars"), &mut s.inner);
            }
            1 => {
                slider(ui, look, &was, &tr("edit.eyeSize"), Bit::EyeSize, &mut s.eye_size, 0.6..=1.4);
                slider(ui, look, &was, &tr("edit.pupilSize"), Bit::PupilSize, &mut s.pupil_size, 0.3..=0.95);
                swatches(ui, look, &tr("edit.eyes"), &mut s.eye);
                swatches(ui, look, &tr("edit.pupils"), &mut s.pupil);
                if matches!(s.animal, Animal::Cat | Animal::Bunny | Animal::Bear) {
                    toggle(ui, look, &was, &tr("edit.nose"), &mut s.nose);
                }
            }
            2 => {
                slider(ui, look, &was, &tr("edit.body"), Bit::Body, &mut s.chub, 0.8..=1.35);
                slider(ui, look, &was, &tr("edit.head"), Bit::Head, &mut s.head, 0.8..=1.25);
                slider(ui, look, &was, &tr("edit.ears"), Bit::Ears, &mut s.ears, 0.5..=1.5);
                slider(ui, look, &was, &tr("edit.tail"), Bit::Tail, &mut s.tail, 0.4..=1.3);
                if !matches!(s.animal, Animal::Bunny | Animal::Bear) {
                    slider(ui, look, &was, &tr("edit.fluff"), Bit::Fluff, &mut s.fluff, 0.8..=3.0);
                }
            }
            3 => {
                if let Some(a) = self.style_tiles(ui, "edit.wearing", &Accessory::ALL, s.accessory, Accessory::label, |s, a| s.accessory = a) {
                    s.accessory = a;
                }
                if s.accessory != Accessory::None || s.pattern.raw() >= 6 {
                    swatches(ui, look, &tr("edit.itsColour"), &mut s.accessory_color);
                }
                let tint = |on: bool| if on { look.ink() } else { hex(&s.accent) };
                let items: Vec<Tile> = Power::ALL
                    .iter()
                    .map(|p| Tile { text: p.label(), on: *p == s.power(), picture: None, sign: Some((*p, tint(*p == s.power()))) })
                    .collect();
                if let Some(i) = tiles(ui, look, &tr("edit.power"), 4, &items) {
                    s.hero = (i > 0).then_some(Power::ALL[i]);
                }
                if s.power() != Power::None {
                    swatches(ui, look, &tr("edit.powerColour"), &mut s.accent);
                }
            }
            _ => {
                slider(ui, look, &was, &tr("edit.edgeWidth"), Bit::Edge, &mut s.outline_width, 0.0..=2.0);
                swatches(ui, look, &tr("edit.edgeColour"), &mut s.outline);
                let mut says = s.says();
                if field(ui, look, &tr("edit.says"), &mut says) {
                    s.word = says.chars().take(10).collect();
                }
                if s.power() == Power::None {
                    swatches(ui, look, &tr("edit.hearts"), &mut s.accent);
                }
            }
        }
        if s != was {
            self.model.edit_current(|t| {
                let id = t.id.clone();
                *t = s;
                t.id = id;
            });
            if self.model.config.selected != was.id {
                self.scroll_to = Some(self.model.config.selected.clone());
            }
            self.dirty = true;
        }
    }

    fn cursor_settings(&mut self, ui: &mut Ui) {
        let (look, s) = (self.model.config.look, self.model.current());
        let was = serde_json::to_string(&self.model.config).unwrap_or_default();
        slider(ui, look, &s, &tr("cursor.size"), Bit::Size, &mut self.model.config.size, 36.0..=150.0);
        slider(ui, look, &s, &tr("cursor.opacity"), Bit::Opacity, &mut self.model.config.opacity, 0.3..=1.0);
        if self.backend == Backend::Wayland {
            // Only here is the pointer's place an estimate, see linux/README.md
            slider(ui, look, &s, "Mouse speed", Bit::Tail, &mut self.model.config.sensitivity, 0.3..=2.5);
        }
        divider(ui);
        let items: Vec<Tile> = Plaything::ALL
            .iter()
            .map(|t| Tile { text: t.label(), on: *t == self.model.config.toy, picture: self.pics.toy(ui.ctx(), *t, look, 50.0), sign: None })
            .collect();
        if let Some(i) = tiles(ui, look, &tr("toy.title"), 3, &items) {
            self.model.config.toy = Plaything::ALL[i];
            if Plaything::ALL[i] != Plaything::None {
                self.stage.play(Act::Play, Plaything::ALL[i]); // show it at once
            }
        }
        label(ui, tr("toy.note"), 11.5, W::Plain, shade(0.65));
        divider(ui);

        ui.spacing_mut().item_spacing.y = 10.0;
        let c = &mut self.model.config;
        let x11 = self.backend == Backend::X11;
        let mut hide = x11 && c.hide_pointer && !c.companion;
        let row = ui.add_enabled_ui(x11, |ui| toggle(ui, look, &s, &tr("cursor.hideArrow"), &mut hide));
        if row.inner {
            (c.hide_pointer, c.companion) = (true, !hide);
        }
        row.response.on_disabled_hover_text("Only X11 lets an app hide the arrow.");
        ui.add_enabled_ui(hide, |ui| toggle(ui, look, &s, &tr("cursor.dot"), &mut c.show_dot));
        toggle(ui, look, &s, &tr("cursor.typing"), &mut c.hide_typing);
        toggle(ui, look, &s, &tr("cursor.naps"), &mut c.naps);
        divider(ui);
        let mut hear = toggle(ui, look, &s, &tr("cursor.sounds"), &mut c.sounds);
        let on = c.sounds;
        ui.add_enabled_ui(on, |ui| hear |= slider(ui, look, &s, &tr("cursor.volume"), Bit::Volume, &mut c.sound_volume, 0.05..=1.0).1);
        if hear {
            self.sound(Act::Meow);
        }
        divider(ui);
        let mut auto = self.autostart;
        if toggle(ui, look, &s, &tr("cursor.login"), &mut auto) {
            match set_autostart(auto) {
                Ok(()) => self.autostart = auto,
                Err(e) => self.notice = Some(e),
            }
        }
        divider(ui);
        label(ui, tr("cursor.reactsTitle"), 12.5, W::Bold, INK);
        ui.spacing_mut().item_spacing.y = 4.0;
        for k in ["click", "drag", "scroll", "gentle", "hard", "alone"] {
            if k != "scroll" || self.backend != Backend::Gnome {
                label(ui, tr(&format!("reacts.{}", k)), 12.0, W::Plain, shade(0.65));
            }
        }
        if self.backend != Backend::Gnome {
            ui.add_space(6.0);
            label(ui, tr_fill("cursor.shortcut", &[("keys", "Control-Alt-Shift-C")]), 12.0, W::Plain, shade(0.65));
        }
        self.dirty |= serde_json::to_string(&self.model.config).unwrap_or_default() != was;
    }

    fn gallery(&mut self, ui: &mut Ui, r: Rect) {
        let look = self.model.config.look;
        let y = r.top() + 14.0;
        ui.painter().text(pos2(r.left() + 20.0, y), Align2::LEFT_CENTER, tr("gallery.title"), font(13.0, W::Bold), INK);
        let mut right = r.right() - 20.0;
        let mut keys = vec!["gallery.copy", "gallery.surprise"];
        if !Style::is_builtin_id(&self.model.config.selected) {
            keys.insert(0, "gallery.delete");
        }
        for k in keys {
            let words = tr(k);
            let b = Rect::from_min_max(pos2(right - pill_width(ui, &words), y - 14.0), pos2(right, y + 14.0));
            right = b.left() - 8.0;
            if pill_at(ui, b, look, &words, false).clicked() {
                match k {
                    "gallery.delete" => self.deleting = Some(self.model.current()),
                    "gallery.copy" => self.model.duplicate(),
                    _ => {
                        let s = Style::random();
                        self.model.config.selected = s.id.clone();
                        self.model.custom.push(s);
                    }
                }
                self.scroll_to = Some(self.model.config.selected.clone());
                self.dirty = true;
            }
        }

        let area = Rect::from_min_max(pos2(r.left(), r.top() + 34.0), r.max);
        let mut all: Vec<Style> = self.model.custom.iter().rev().cloned().collect();
        all.extend(Style::builtins());
        all.retain(|s| s.animal != Animal::Picture);
        ui.allocate_new_ui(UiBuilder::new().max_rect(area).id_salt("gallery"), |ui| {
            // A plain mouse wheel moves the row sideways too.
            if ui.rect_contains_pointer(area) {
                ui.input_mut(|i| {
                    if i.smooth_scroll_delta.x == 0.0 {
                        i.smooth_scroll_delta.x = std::mem::take(&mut i.smooth_scroll_delta.y);
                    }
                });
            }
            egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.add_space(20.0);
                    for s in &all {
                        let on = s.id == self.model.config.selected;
                        let (c, resp) = ui.allocate_exact_size(vec2(86.0, 100.0), Sense::click());
                        if self.scroll_to.as_deref() == Some(&s.id) {
                            ui.scroll_to_rect(c, Some(Align::Center));
                            self.scroll_to = None;
                        }
                        if !ui.is_rect_visible(c) {
                            continue;
                        }
                        ui.painter().rect_filled(c, 12.0, if on { look.accent() } else { look.card() });
                        if resp.hovered() && !on {
                            ui.painter().rect_filled(c, 12.0, shade(0.04));
                        }
                        if let Some(t) = self.pics.character(ui.ctx(), s, 72.0, false) {
                            ui.painter().image(t.id(), Rect::from_center_size(pos2(c.center().x, c.top() + 42.0), vec2(72.0, 72.0)), FULL, Color32::WHITE);
                        }
                        let words = Rect::from_min_max(pos2(c.left() + 4.0, c.top() + 78.0), c.max - vec2(4.0, 4.0));
                        centred(ui, words, &s.title(), font(11.0, if on { W::Bold } else { W::Plain }), if on { look.ink() } else { INK }, 1);
                        ring(ui, &resp, 12.0);
                        say(&resp, WidgetType::RadioButton, &s.title(), Some(on));
                        if resp.clicked() {
                            self.select(&s.id);
                        }
                    }
                    ui.add_space(20.0);
                });
            });
        });
    }

    /// Every language shows how its cats say hello.
    fn language_picker(&mut self, ctx: &egui::Context, corner: Pos2, button: &Response) {
        let (look, s) = (self.model.config.look, self.model.current());
        let say_of = |l: &lang::Language| l.texts.get("word.meow").cloned().unwrap_or_else(|| "MEOW!".into());
        let mut cards = vec![(String::new(), lang::system().map_or("MEOW!".into(), |l| say_of(&l)), tr("language.auto"))];
        cards.extend(lang::all().iter().map(|l| (l.id.clone(), say_of(l), l.name.clone())));
        let own = lang::all().iter().any(|l| l.id == lang::current_id() && l.file.is_some());
        let frame = egui::Frame::new().fill(look.card()).corner_radius(14.0).inner_margin(16.0).stroke(Stroke::new(1.0, shade(0.12))).shadow(egui::Shadow { offset: [0, 4], blur: 18, spread: 0, color: shade(0.25) });
        let area = egui::Area::new("languages".into()).order(egui::Order::Foreground).fixed_pos(corner).pivot(Align2::RIGHT_TOP).constrain(true).show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_width(284.0);
                ui.spacing_mut().item_spacing.y = 12.0;
                label(ui, tr("language.title"), 15.0, W::Bold, INK);
                let rows = cards.len().div_ceil(2);
                egui::ScrollArea::vertical().max_height(330.0).show(ui, |ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(278.0, rows as f32 * 82.0 - 8.0), Sense::hover());
                    for (i, (id, word, name)) in cards.iter().enumerate() {
                        let c = Rect::from_min_size(r.min + vec2(1.0 + (i % 2) as f32 * 142.0, 1.0 + (i / 2) as f32 * 82.0), vec2(133.0, 72.0));
                        let on = self.model.config.language == *id;
                        let resp = ui.interact(c, ui.id().with(("card", i)), Sense::click());
                        let b = Rect::from_min_size(c.min, vec2(c.width(), 44.0));
                        bubble(ui.painter(), b, if on { look.accent() } else { Color32::WHITE });
                        centred(ui, b.translate(vec2(0.0, -3.0)), word, font(17.0, W::Black), if on { look.ink() } else { INK }, 1);
                        face(ui.painter(), Rect::from_min_size(pos2(c.left(), c.top() + 47.0), vec2(22.0, 22.0)), &s);
                        let g = ui.painter().layout(name.clone(), font(12.5, if on { W::Bold } else { W::Plain }), INK, c.width() - 27.0);
                        ui.painter().galley(pos2(c.left() + 27.0, c.top() + 59.0 - g.size().y / 2.0), g, INK);
                        ring(ui, &resp, 8.0);
                        say(&resp, WidgetType::RadioButton, name, Some(on));
                        if resp.clicked() {
                            self.model.config.language = id.clone();
                            lang::use_lang(id);
                            self.dirty = true;
                            self.speaking = false;
                        }
                    }
                });
                ui.spacing_mut().item_spacing.y = 6.0;
                let mut keys = vec!["language.add", "language.create"];
                if own {
                    keys.push("language.remove");
                }
                for k in keys {
                    let (r, resp) = ui.allocate_exact_size(vec2(284.0, 30.0), Sense::click());
                    ui.painter().rect_filled(r, 9.0, shade(if resp.hovered() { 0.1 } else { 0.06 }));
                    ui.painter().text(pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, tr(k), font(12.0, W::Semi), INK);
                    ring(ui, &resp, 9.0);
                    say(&resp, WidgetType::Button, &tr(k), None);
                    if resp.clicked() {
                        self.speaking = false;
                        match k {
                            "language.add" => self.ask_file(true),
                            "language.create" => self.ask_file(false),
                            _ => {
                                lang::remove(&lang::current_id());
                                self.model.config.language.clear();
                                lang::use_lang("");
                                self.dirty = true;
                            }
                        }
                    }
                }
            });
        });
        let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p) && !button.rect.contains(p)));
        if outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.speaking = false;
        }
    }

    /// The desktop's own file window, on a thread of its own so that the cat keeps moving.
    fn ask_file(&mut self, add: bool) {
        let (tx, rx) = channel();
        let title = tr("language.pick");
        std::thread::spawn(move || {
            let d = rfd::FileDialog::new().add_filter("JSON", &["json"]);
            let _ = tx.send(if add { d.set_title(title).pick_file().map(Picked::Add) } else { d.set_file_name("my-language.json").save_file().map(Picked::Create) });
        });
        self.files = Some(rx);
    }

    fn take_file(&mut self) {
        let Some(got) = self.files.as_ref().and_then(|r| r.try_recv().ok()) else { return };
        self.files = None;
        match got {
            Some(Picked::Add(p)) => match lang::add(&p) {
                Ok(id) => {
                    lang::use_lang(&id);
                    self.model.config.language = id.clone();
                    self.dirty = true;
                    let all = lang::all();
                    let find = |id: &str| all.iter().find(|l| l.id == id);
                    if let (Some(l), Some(en)) = (find(&id), find("en")) {
                        let main = |k: &&String| !k.ends_with(".mac") && !k.ends_with(".windows");
                        let total = en.texts.keys().filter(main).count();
                        let done = l.texts.keys().filter(main).filter(|k| en.texts.contains_key(*k)).count();
                        self.notice = Some(tr_fill("language.added", &[("name", &l.name), ("done", &done.to_string()), ("total", &total.to_string())]));
                    }
                }
                Err(e) => self.notice = Some(e),
            },
            Some(Picked::Create(p)) => {
                self.notice = Some(match std::fs::write(&p, lang::template()) {
                    Ok(()) => {
                        if let Some(dir) = p.parent() {
                            let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
                        }
                        tr("language.created")
                    }
                    Err(e) => e.to_string(),
                });
            }
            None => {}
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let look = self.model.config.look;
        let (title, text) = match (&self.deleting, &self.notice) {
            (Some(s), _) => (tr_fill("delete.ask", &[("name", &s.title())]), tr("delete.warning")),
            (_, Some(n)) => (String::new(), n.clone()),
            _ => return,
        };
        let frame = egui::Frame::new().fill(look.card()).corner_radius(16.0).inner_margin(20.0);
        let m = egui::Modal::new("dialog".into()).frame(frame).show(ctx, |ui| {
            ui.set_width(300.0);
            ui.spacing_mut().item_spacing.y = 10.0;
            if !title.is_empty() {
                label(ui, title, 15.0, W::Bold, INK);
            }
            label(ui, text, 13.0, W::Plain, INK);
            let (r, _) = ui.allocate_exact_size(vec2(300.0, 28.0), Sense::hover());
            let yes = if self.deleting.is_some() { tr("delete.title") } else { "OK".into() };
            let b = Rect::from_min_max(pos2(r.right() - pill_width(ui, &yes), r.top()), r.max);
            pill_at(ui, b, look, &yes, true).clicked()
        });
        let yes = m.inner;
        if yes && self.deleting.is_some() {
            self.model.remove_current();
            self.scroll_to = Some(self.model.config.selected.clone());
            self.dirty = true;
        }
        if yes || m.should_close() {
            self.deleting = None;
            self.notice = None;
        }
    }
}

impl eframe::App for Studio {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.take_file();
        if self.fonts_for != lang::current_id() {
            self.fonts_for = lang::current_id();
            load_fonts(ctx);
        }
        let look = self.model.config.look;
        ctx.style_mut(|s| {
            s.visuals.selection.bg_fill = look.accent().gamma_multiply(0.35);
            s.visuals.selection.stroke = Stroke::new(1.0, INK);
            for w in [&mut s.visuals.widgets.inactive, &mut s.visuals.widgets.hovered, &mut s.visuals.widgets.active] {
                w.bg_fill = shade(0.22); // the scroll bars
                w.fg_stroke.color = shade(0.3);
            }
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(look.page())).show(ctx, |ui| {
            let r = ui.max_rect();
            let low = r.bottom() - 156.0;
            self.header(ui, Rect::from_min_max(r.min + vec2(20.0, 12.0), pos2(r.right() - 20.0, r.top() + 52.0)));
            let split = r.right() - 20.0 - 330.0;
            self.stage_column(ui, Rect::from_min_max(pos2(r.left() + 20.0, r.top() + 58.0), pos2(split - 18.0, low - 6.0)));
            self.panel(ui, Rect::from_min_max(pos2(split, r.top() + 58.0), pos2(r.right() - 20.0, low - 12.0)));
            self.gallery(ui, Rect::from_min_max(pos2(r.left(), low), pos2(r.right(), r.bottom() - 4.0)));
        });
        self.dialogs(ctx);

        let now = self.model.current();
        if self.shown != now {
            if self.shown.id != now.id || !ctx.input(|i| i.pointer.any_down()) || self.changed_at.elapsed() > Duration::from_millis(180) {
                self.shown = now;
                self.changed_at = Instant::now();
            }
        } else {
            self.changed_at = Instant::now();
        }
        if self.checked.elapsed() > Duration::from_millis(150) {
            self.checked = Instant::now();
            if self.dirty {
                self.model.save();
                self.dirty = false;
            } else {
                self.model.reload_if_changed(); // changed from the tray or with the shortcut
            }
        }
        ctx.request_repaint_after(Duration::from_millis(if ctx.input(|i| i.focused) { 16 } else { 40 }));
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.dirty {
            self.model.save();
        }
    }
}

pub fn run_studio() -> Result<(), String> {
    let _ = std::fs::create_dir_all(store_dir());
    let icon = image::load_from_memory(include_bytes!("../cat-cursor.png")).map(|i| i.into_rgba8()).ok();
    let mut view = egui::ViewportBuilder::default()
        .with_inner_size([940.0, 730.0])
        .with_min_inner_size([860.0, 690.0])
        .with_title("Cat Cursor")
        .with_app_id("cat-cursor");
    if let Some(i) = icon {
        view = view.with_icon(egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() });
    }
    let options = eframe::NativeOptions { viewport: view, ..Default::default() };
    eframe::run_native("cat-cursor", options, Box::new(|cc| Ok(Box::new(Studio::new(&cc.egui_ctx)))))
        .map_err(|e| format!("The settings can't open: {}", e))
}
