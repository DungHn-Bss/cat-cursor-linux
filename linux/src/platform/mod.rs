pub mod evdev_input;
pub mod gnome;
pub mod wayland;
pub mod x11;

use crate::follower::Follower;
use crate::pose::Act;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Auto,
    Wayland,
    X11,
    Gnome,
}

impl Backend {
    pub fn resolve(self) -> Backend {
        match self {
            Backend::Auto => Self::detect(
                std::env::var_os("WAYLAND_DISPLAY").is_some(),
                &std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
            ),
            b => b,
        }
    }

    pub fn detect(wayland: bool, desktop: &str) -> Backend {
        if !wayland {
            Backend::X11
        } else if desktop.split(':').any(|d| d.eq_ignore_ascii_case("gnome")) {
            Backend::Gnome
        } else {
            Backend::Wayland
        }
    }
}

/// How long one frame lasts. Little happens while the cat sleeps or is off, so draw less often then.
pub fn frame_time(follower: &Follower, alpha: f32, yarn: bool) -> Duration {
    Duration::from_millis(if yarn {
        16
    } else if alpha < 0.01 {
        50
    } else if follower.anim.act == Act::Sleep && follower.idle > 45.0 {
        66
    } else {
        16
    })
}
