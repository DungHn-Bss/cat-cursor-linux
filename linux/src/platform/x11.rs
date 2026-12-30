use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shape::{self, SO};
use x11rb::protocol::xfixes::{self};
use x11rb::protocol::xinput::{self, ConnectionExt as _, XIEventMask};
use x11rb::protocol::xproto::{
    self, AtomEnum, ColormapAlloc, ConfigureWindowAux, ConnectionExt, CreateWindowAux, EventMask, GrabMode,
    ModMask, PropMode, StackMode, VisualClass, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::xcb_ffi::XCBConnection;

use crate::effects::{draw_cat_effects, FxBuilder, PowerSystem, YarnBall};
use crate::follower::{Follower, MouseSample};
use crate::math::V2;
use crate::model::Model;
use crate::platform::gnome::SharedPointer;
use crate::platform::wayland::AppEvent;
use crate::renderer::GpuRenderer;
use crate::rig::{build_rig, CANVAS_H, CANVAS_W, ORIGIN_U};
use crate::sounds::SoundEngine;

struct CursorGuard {
    conn: XCBConnection,
    win: u32,
    hidden: bool,
}

impl CursorGuard {
    /// Uses its own connection, so the server brings the arrow back even if we crash.
    fn new(win: u32) -> Result<Self, String> {
        let (conn, _) = XCBConnection::connect(None).map_err(|e| e.to_string())?;
        xfixes::query_version(&conn, 4, 0)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| format!("XFixes missing: {}", e))?;
        Ok(Self { conn, win, hidden: false })
    }
    fn set(&mut self, hide: bool) {
        if hide != self.hidden {
            let _ = if hide {
                xfixes::hide_cursor(&self.conn, self.win)
            } else {
                xfixes::show_cursor(&self.conn, self.win)
            };
            let _ = self.conn.flush();
            self.hidden = hide;
        }
    }
}

impl Drop for CursorGuard {
    fn drop(&mut self) {
        self.set(false);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Area {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
}

/// The monitors, each one pixel short: a window that covers a whole monitor counts as a full-screen app,
/// and GNOME would hide its top bar and notifications for it.
fn monitors(conn: &XCBConnection, root: u32) -> Vec<Area> {
    let mut all: Vec<Area> = conn
        .randr_get_monitors(root, true)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|r| {
            r.monitors
                .iter()
                .map(|m| Area { x: m.x as i32, y: m.y as i32, w: m.width as u32, h: m.height as u32 })
                .collect()
        })
        .unwrap_or_default();
    if all.is_empty() {
        let (w, h) = root_size(conn, root).unwrap_or((1920, 1080));
        all.push(Area { x: 0, y: 0, w, h });
    }
    for a in &mut all {
        a.h = a.h.saturating_sub(1).max(1);
    }
    all
}

fn root_size(conn: &XCBConnection, root: u32) -> Option<(u32, u32)> {
    let g = conn.get_geometry(root).ok()?.reply().ok()?;
    Some((g.width as u32, g.height as u32))
}

/// The monitor under a point, or `now` when it is in none (between two monitors of different sizes).
fn monitor_at(all: &[Area], x: f32, y: f32, now: Area) -> Area {
    let inside = |a: &&Area| {
        x >= a.x as f32 && y >= a.y as f32 && x < (a.x + a.w as i32) as f32 && y < (a.y + a.h as i32 + 1) as f32
    };
    all.iter()
        .find(inside)
        .copied()
        .unwrap_or(if all.contains(&now) { now } else { all[0] })
}

/// Control-Alt-Shift-C, with and without Caps Lock and Num Lock.
fn grab_toggle(conn: &XCBConnection, root: u32) -> Option<()> {
    let s = conn.setup();
    let (min, max) = (s.min_keycode, s.max_keycode);
    let map = conn.get_keyboard_mapping(min, max - min + 1).ok()?.reply().ok()?;
    let at = map
        .keysyms
        .chunks(map.keysyms_per_keycode.max(1) as usize)
        .position(|k| k.contains(&0x63))?;
    let mods = ModMask::CONTROL | ModMask::M1 | ModMask::SHIFT;
    for extra in [ModMask::from(0u16), ModMask::LOCK, ModMask::M2, ModMask::LOCK | ModMask::M2] {
        conn.grab_key(true, root, mods | extra, min + at as u8, GrabMode::ASYNC, GrabMode::ASYNC).ok()?;
    }
    Some(())
}

pub fn run_x11(
    model: Arc<Mutex<Model>>,
    events_rx: std::sync::mpsc::Receiver<AppEvent>,
    running: Arc<AtomicBool>,
    duration_secs: Option<f64>,
    shell: Option<SharedPointer>, // GNOME on Wayland: the pointer comes from the Shell extension
) -> Result<(), String> {
    let (conn, screen_num) =
        XCBConnection::connect(None).map_err(|e| format!("X11 connect failed: {}", e))?;
    let screen = &conn.setup().roots[screen_num];
    let root = screen.root;
    let mut root_px = (screen.width_in_pixels as u32, screen.height_in_pixels as u32);
    let mut areas = monitors(&conn, root);
    let mut area = areas[0];

    // Find a 32-bit ARGB TrueColor visual
    let visual = screen
        .allowed_depths
        .iter()
        .find(|d| d.depth == 32)
        .and_then(|d| d.visuals.iter().find(|v| v.class == VisualClass::TRUE_COLOR))
        .map(|v| v.visual_id)
        .ok_or("No 32-bit ARGB visual found on X11")?;

    let colormap = conn.generate_id().map_err(|e| e.to_string())?;
    conn.create_colormap(ColormapAlloc::NONE, colormap, root, visual)
        .map_err(|e| e.to_string())?;

    let win = conn.generate_id().map_err(|e| e.to_string())?;
    let aux = CreateWindowAux::new()
        .background_pixel(0)
        .border_pixel(0)
        .colormap(colormap)
        .override_redirect(1)
        .event_mask(EventMask::EXPOSURE | EventMask::STRUCTURE_NOTIFY);
    conn.create_window(
        32,
        win,
        root,
        area.x as i16,
        area.y as i16,
        area.w as u16,
        area.h as u16,
        0,
        WindowClass::INPUT_OUTPUT,
        visual,
        &aux,
    )
    .map_err(|e| e.to_string())?;

    // Empty input shape so clicks pass straight through
    shape::rectangles(&conn, SO::SET, shape::SK::INPUT, xproto::ClipOrdering::UNSORTED, win, 0, 0, &[])
        .map_err(|e| format!("XShape failed: {}", e))?;
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, b"cat-cursor\0cat-cursor\0")
        .map_err(|e| e.to_string())?;
    let intern = |n: &str| -> Result<u32, String> {
        let c = conn.intern_atom(false, n.as_bytes()).map_err(|e| e.to_string())?;
        Ok(c.reply().map_err(|e| e.to_string())?.atom)
    };
    // 2 = never take this window out of compositing, it is see-through
    conn.change_property32(PropMode::REPLACE, win, intern("_NET_WM_BYPASS_COMPOSITOR")?, AtomEnum::CARDINAL, &[2])
        .map_err(|e| e.to_string())?;
    let compositor = intern(&format!("_NET_WM_CM_S{}", screen_num))?;
    let mut mapped = false;
    let mut warned = false;

    // Raw events give quick clicks, the wheel and "a key was pressed". Control, Shift and the like are not typing.
    let modifiers: Vec<u8> = conn
        .get_modifier_mapping()
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|r| r.keycodes)
        .unwrap_or_default();
    let raw_ok = conn
        .xinput_xi_query_version(2, 2)
        .ok()
        .and_then(|c| c.reply().ok())
        .is_some()
        && conn
            .xinput_xi_select_events(
                root,
                &[xinput::EventMask {
                    deviceid: xinput::Device::ALL_MASTER.into(),
                    mask: vec![XIEventMask::RAW_BUTTON_PRESS | XIEventMask::RAW_KEY_PRESS],
                }],
            )
            .is_ok();
    grab_toggle(&conn, root);
    conn.flush().map_err(|e| e.to_string())?;
    let mut cursor_guard = CursorGuard::new(root)?;

    // Create wgpu surface using Xlib/XCB raw handle
    use raw_window_handle::{RawDisplayHandle, RawWindowHandle, XcbDisplayHandle, XcbWindowHandle};
    use std::num::NonZeroU32;
    use std::ptr::NonNull;

    let xcb_conn = conn.get_raw_xcb_connection();
    let raw_display = RawDisplayHandle::Xcb(XcbDisplayHandle::new(
        NonNull::new(xcb_conn),
        screen_num as i32,
    ));
    let raw_window = RawWindowHandle::Xcb(XcbWindowHandle::new(
        NonZeroU32::new(win).ok_or("invalid X11 window id")?,
    ));

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
        ..Default::default()
    });
    let surface = unsafe {
        instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: raw_display,
                raw_window_handle: raw_window,
            })
            .map_err(|e| format!("X11 wgpu surface failed: {}", e))?
    };
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: Some(&surface),
        force_fallback_adapter: false,
    }))
    .ok_or("No GPU adapter for X11")?;
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("cat-x11-dev"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .map_err(|e| e.to_string())?;

    let caps = surface.get_capabilities(&adapter);
    let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) {
        wgpu::CompositeAlphaMode::PreMultiplied
    } else {
        caps.alpha_modes[0]
    };
    let format = caps.formats.iter().copied().find(|f| !f.is_srgb()).unwrap_or(caps.formats[0]);
    let mut config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: area.w,
        height: area.h,
        present_mode: wgpu::PresentMode::Fifo,
        alpha_mode,
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };
    surface.configure(&device, &config);

    let renderer = GpuRenderer::new(&device, format);
    let sounds = SoundEngine::new();
    let mut follower = Follower::default();
    let mut powers = PowerSystem::default();
    let mut yarn = YarnBall::default();
    let mut fx = FxBuilder::default();

    let mut prev_mask = 0u16;
    let start = Instant::now();
    let mut last_frame = Instant::now();
    let mut last_check: Option<Instant> = None;
    let mut last_reload = Instant::now();
    let mut pointer = V2::new(area.x as f32 + area.w as f32 * 0.5, area.y as f32 + area.h as f32 * 0.5);
    let mut placed = false;
    let mut fade = 1.0_f32;
    let mut typing_hidden = false;

    while running.load(Ordering::Relaxed) {
        if let Some(dur) = duration_secs {
            if start.elapsed().as_secs_f64() >= dur {
                break;
            }
        }
        // Things that only need checking now and then
        if last_check.map_or(true, |t| t.elapsed().as_secs_f32() > 1.0) {
            last_check = Some(Instant::now());
            root_px = root_size(&conn, root).unwrap_or(root_px);
            areas = monitors(&conn, root);
            // Without a compositor a see-through window is a black screen, so stay away until there is one.
            let clear = shell.is_some()
                || conn
                    .get_selection_owner(compositor)
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .is_some_and(|r| r.owner != 0);
            if clear {
                if !mapped {
                    let _ = conn.map_window(win);
                }
                let _ = conn.configure_window(win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
            } else {
                if mapped {
                    let _ = conn.unmap_window(win);
                }
                if !warned {
                    warned = true;
                    log::error!("No compositor is running, so the cat can't be drawn. Turn on compositing in your desktop's settings, or start picom.");
                }
            }
            mapped = clear;
            let _ = conn.flush();
            if let Some(s) = &shell {
                if !warned && start.elapsed().as_secs() >= 5 && s.lock().unwrap().is_none() {
                    warned = true;
                    log::error!("The Cat Cursor GNOME extension isn't sending the pointer. Log out and in once after installing, then run: gnome-extensions enable cat-cursor@catcursor.github.io");
                }
            }
        }
        if last_reload.elapsed().as_millis() > 500 {
            last_reload = Instant::now();
            model.lock().unwrap().reload_if_changed();
        }

        let (mut scroll, mut typed, mut toggled, mut raw_clicks) = (0.0_f32, false, false, [0; 3]);
        while let Ok(Some(ev)) = conn.poll_for_event() {
            match ev {
                Event::KeyPress(_) => {
                    toggled = true;
                    let mut m = model.lock().unwrap();
                    m.config.enabled = !m.config.enabled;
                    m.save_config();
                }
                Event::XinputRawKeyPress(k) => typed |= !modifiers.iter().any(|m| *m as u32 == k.detail),
                Event::XinputRawButtonPress(b) => match b.detail {
                    n @ 1..=3 => raw_clicks[n as usize - 1] += 1,
                    4 => scroll += 6.0,
                    5 => scroll -= 6.0,
                    _ => {}
                },
                _ => {}
            }
        }

        while let Ok(ev) = events_rx.try_recv() {
            match ev {
                AppEvent::Toggle => {
                    let mut m = model.lock().unwrap();
                    m.config.enabled = !m.config.enabled;
                    m.save_config();
                }
                AppEvent::TossYarn => {
                    if yarn.present {
                        yarn.remove();
                    } else {
                        yarn.toss(pointer);
                    }
                }
                AppEvent::SyncCursor => {} // X11 queries exact pointer every frame
                AppEvent::Quit => running.store(false, Ordering::Relaxed),
            }
        }

        let from_shell = shell.as_ref().and_then(|s| *s.lock().unwrap());
        let mask = if let Some(p) = from_shell {
            pointer = V2::new(p.x * root_px.0 as f32 / p.stage_w, p.y * root_px.1 as f32 / p.stage_h);
            p.mask
        } else if let Some(p) = conn.query_pointer(root).ok().and_then(|c| c.reply().ok()) {
            pointer = V2::new(p.root_x as f32, p.root_y as f32);
            p.mask.bits()
        } else {
            prev_mask
        };
        let (px, py) = (pointer.x, pointer.y);
        // Everything is reckoned in whole-desktop pixels; only the drawing is moved to the monitor's window.
        let height = root_px.1;
        if !placed || (from_shell.is_some() && start.elapsed().as_millis() < 300) {
            placed = true;
            follower.jump(V2::new(px, height as f32 - py));
        }
        let next = monitor_at(&areas, px, py, area);
        if next != area {
            let _ = conn.configure_window(
                win,
                &ConfigureWindowAux::new().x(next.x).y(next.y).width(next.w).height(next.h),
            );
            let _ = conn.flush();
            if (next.w, next.h) != (area.w, area.h) {
                config.width = next.w;
                config.height = next.h;
                surface.configure(&device, &config);
            }
            area = next;
        }
        let left = (mask & (1 << 8)) != 0;
        let mid = (mask & (1 << 9)) != 0;
        let right = (mask & (1 << 10)) != 0;
        let prev_left = (prev_mask & (1 << 8)) != 0;
        let prev_mid = (prev_mask & (1 << 9)) != 0;
        let prev_right = (prev_mask & (1 << 10)) != 0;
        prev_mask = mask;

        let now = Instant::now();
        let dt = now.duration_since(last_frame).as_secs_f64().clamp(0.001, 0.05);
        last_frame = now;

        let (enabled, style, cfg_size, opacity, allow_sleep, toy, sound_on, sound_vol, look, hide_typing, arrow_off, show_dot) = {
            let m = model.lock().unwrap();
            (
                m.config.enabled,
                m.current(),
                m.config.size,
                m.config.opacity,
                m.config.naps,
                m.config.toy,
                m.config.sounds,
                m.config.sound_volume,
                m.config.look,
                m.config.hide_typing,
                m.config.hide_pointer && !m.config.companion && shell.is_none(),
                m.config.show_dot,
            )
        };

        cursor_guard.set(arrow_off && enabled && mapped);
        // Under GNOME, X11 only hears about clicks in X11 apps; the extension sees them all.
        let clicks = if raw_ok && from_shell.is_none() {
            [raw_clicks[0], raw_clicks[1], raw_clicks[2]]
        } else {
            [(left && !prev_left) as i32, (mid && !prev_mid) as i32, (right && !prev_right) as i32]
        };

        let sample = MouseSample {
            p: V2::new(px, height as f32 - py),
            left,
            right,
            other: mid,
            left_clicks: clicks[0],
            right_clicks: clicks[2],
            other_clicks: clicks[1],
            scroll,
            typed,
            ..Default::default()
        };

        let k = (cfg_size / 100.0).max(0.25);
        follower.size = k;
        follower.allow_sleep = allow_sleep;
        follower.toy = toy;
        if enabled {
            follower.step(dt, sample);
            if sound_on {
                if let Some(cue) = follower.cue {
                    sounds.play_cue(cue, style.animal, sound_vol);
                }
            }
        }
        if hide_typing && typed && follower.idle > 0.3 {
            typing_hidden = true;
        }
        if follower.idle < 0.05 || !hide_typing || !enabled || toggled {
            typing_hidden = false;
        }
        let target = if enabled && !typing_hidden { 1.0 } else { 0.0 };
        fade += (target - fade) * (1.0 - (-10.0 * dt as f32).exp());
        let alpha = fade * opacity;
        let q = k * follower.shrink;
        let mut rig = build_rig(
            &follower.anim.pose,
            &style,
            follower.anim.heading + follower.anim.spin(),
            follower.anim.eyes(),
            -1.0,
            follower.anim.time,
            1.0,
            follower.anim.wind,
        );
        let quad_w = CANVAS_W * q;
        let quad_h = CANVAS_H * q;
        let screen_h = height as f32;
        rig.u.view[0] = q;
        rig.u.view[1] = quad_h;
        rig.u.quad = [
            follower.pos.x - ORIGIN_U.x * q - area.x as f32,
            screen_h - (follower.pos.y - ORIGIN_U.y * q + quad_h) - area.y as f32,
            quad_w,
            quad_h,
        ];
        rig.u.screen = [area.w as f32, area.h as f32, alpha, 0.0];

        powers.step(dt as f32, &style, &follower, &rig, q, screen_h, alpha);
        yarn.step(dt as f32, V2::new(px, py), root_px.0 as f32, screen_h);
        fx.clear();
        if alpha > 0.01 {
            powers.draw(&mut fx, &style, alpha);
            draw_cat_effects(&mut fx, &follower, &rig, &style, look, q, screen_h, alpha);
        }
        yarn.draw(&mut fx, look);
        if cursor_guard.hidden && show_dot {
            fx.circle(pointer, 4.5, 20, [1.0, 1.0, 1.0, 1.0]); // where a click lands, now the arrow is gone
            fx.circle(pointer, 3.0, 20, [0.25, 0.25, 0.25, 1.0]);
        }
        for v in &mut fx.verts {
            v.pos[0] -= area.x as f32;
            v.pos[1] -= area.y as f32;
        }

        if !mapped {
            std::thread::sleep(std::time::Duration::from_millis(200));
            continue;
        }
        let frame = match surface.get_current_texture() {
            Ok(f) => Some(f),
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                surface.configure(&device, &config);
                None
            }
            Err(e) => {
                log::warn!("Surface error: {:?}", e);
                None
            }
        };
        if let Some(frame) = frame {
            let view = frame.texture.create_view(&Default::default());
            renderer.render_frame(&device, &queue, &view, area.w, area.h, &rig.u, &rig.prims, &fx.verts);
            frame.present();
        }
        let frame_dur = now.elapsed();
        let want = crate::platform::frame_time(&follower, alpha, yarn.present);
        if frame_dur < want {
            std::thread::sleep(want - frame_dur);
        }
    }

    drop(cursor_guard);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_monitor_under_the_pointer() {
        let a = Area { x: 0, y: 0, w: 1920, h: 1079 };
        let b = Area { x: 1920, y: 200, w: 1280, h: 719 };
        let all = [a, b];
        assert_eq!(monitor_at(&all, 10.0, 1079.0, b), a); // the left-out last row is still this monitor
        assert_eq!(monitor_at(&all, 1920.0, 300.0, a), b);
        assert_eq!(monitor_at(&all, 2000.0, 50.0, a), a); // a gap: stay
        assert_eq!(monitor_at(&[a], 2000.0, 50.0, b), a); // the old monitor is gone
    }
}
