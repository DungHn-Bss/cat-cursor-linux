//! GNOME on Wayland tells no app where the pointer is, so our small Shell extension (linux/gnome-extension) sends it over D-Bus.
//! The cat itself is then drawn by the X11 backend, through XWayland.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dbus::blocking::{stdintf::org_freedesktop_dbus::RequestNameReply, Connection};
use dbus::message::MatchRule;

pub const BUS_NAME: &str = "io.github.catcursor.Pointer";

#[derive(Clone, Copy, Debug)]
pub struct ShellPointer {
    pub x: f32,
    pub y: f32,
    /// Button bits, the same as in an X11 pointer reply.
    pub mask: u16,
    pub stage_w: f32,
    pub stage_h: f32,
}

pub type SharedPointer = Arc<Mutex<Option<ShellPointer>>>;

/// Owning the bus name is what makes the extension start sending; it stops when this process ends.
pub fn listen() -> Result<SharedPointer, String> {
    let conn = Connection::new_session().map_err(|e| format!("D-Bus session failed: {}", e))?;
    let got = conn
        .request_name(BUS_NAME, false, false, true)
        .map_err(|e| format!("D-Bus name failed: {}", e))?;
    if got != RequestNameReply::PrimaryOwner {
        return Err("Cat Cursor is already running".into());
    }
    let shared: SharedPointer = Arc::default();
    let out = Arc::clone(&shared);
    conn.add_match(
        MatchRule::new_signal(BUS_NAME, "Motion"),
        move |(x, y, mask, w, h): (i32, i32, u32, i32, i32), _, _| {
            if w > 0 && h > 0 {
                *out.lock().unwrap() = Some(ShellPointer {
                    x: x as f32,
                    y: y as f32,
                    mask: mask as u16,
                    stage_w: w as f32,
                    stage_h: h as f32,
                });
            }
            true
        },
    )
    .map_err(|e| format!("D-Bus match failed: {}", e))?;
    std::thread::spawn(move || while conn.process(Duration::from_secs(1)).is_ok() {});
    Ok(shared)
}
