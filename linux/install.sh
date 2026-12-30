#!/bin/sh
# Builds Cat Cursor and installs it for this user only, no root needed. "./install.sh --uninstall" removes it again.
set -eu
cd "$(dirname "$0")"
data=${XDG_DATA_HOME:-$HOME/.local/share}
bin=$HOME/.local/bin
uuid=cat-cursor@catcursor.github.io
extension=$data/gnome-shell/extensions/$uuid
gnome=no
case ":${XDG_CURRENT_DESKTOP:-}:" in *:GNOME:*) gnome=yes ;; esac

if [ "${1:-}" = --uninstall ]; then
    pkill -x cat-cursor 2>/dev/null || true
    rm -f "$bin/cat-cursor" "$data/applications/cat-cursor.desktop" "$data/icons/hicolor/256x256/apps/cat-cursor.png" \
        "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/cat-cursor.desktop"
    rm -rf "$data/cat-cursor/Sounds" "$extension"
    rmdir "$data/cat-cursor" 2>/dev/null || true
    echo "Removed. Your own characters and settings are still in ${XDG_CONFIG_HOME:-$HOME/.config}/cat-cursor"
    exit 0
fi

missing=
command -v cargo >/dev/null || missing="$missing cargo"
command -v pkg-config >/dev/null || missing="$missing pkg-config"
for lib in dbus-1 alsa xkbcommon wayland-client xcb; do
    pkg-config --exists "$lib" 2>/dev/null || missing="$missing $lib"
done
if [ -n "$missing" ]; then
    echo "Missing:$missing" >&2
    echo "  Debian, Ubuntu:  sudo apt install cargo pkg-config libdbus-1-dev libasound2-dev libxkbcommon-dev libxkbcommon-x11-0 libwayland-dev libxcb1-dev" >&2
    echo "  Fedora:          sudo dnf install cargo pkgconf dbus-devel alsa-lib-devel libxkbcommon-devel libxkbcommon-x11 wayland-devel libxcb-devel" >&2
    echo "  Arch:            sudo pacman -S rust pkgconf dbus alsa-lib libxkbcommon libxkbcommon-x11 wayland libxcb" >&2
    exit 1
fi

cargo build --release --locked
pkill -x cat-cursor 2>/dev/null || true
install -Dm755 "${CARGO_TARGET_DIR:-target}/release/cat-cursor" "$bin/cat-cursor"
install -Dm644 -t "$data/cat-cursor/Sounds" ../Sounds/*.wav
install -Dm644 cat-cursor.png "$data/icons/hicolor/256x256/apps/cat-cursor.png"
mkdir -p "$data/applications"
cat > "$data/applications/cat-cursor.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Cat Cursor
Comment=A little cat that runs after your mouse
Exec="$bin/cat-cursor"
Icon=cat-cursor
Categories=Utility;
Terminal=false
Actions=settings;toggle;

[Desktop Action settings]
Name=Settings
Exec="$bin/cat-cursor" --settings

[Desktop Action toggle]
Name=Turn on or off
Exec="$bin/cat-cursor" --toggle
EOF
echo "Installed: $bin/cat-cursor"

if [ $gnome = yes ]; then
    install -Dm644 -t "$extension" gnome-extension/extension.js gnome-extension/metadata.json
    echo "GNOME on Wayland: log out and in once, then run"
    echo "  gnome-extensions enable $uuid"
elif [ "${XDG_SESSION_TYPE:-}" = wayland ] && ! id -nG | tr ' ' '\n' | grep -qx input; then
    echo "Wayland: the cat needs to read your mouse from /dev/input. To allow it, run this, then log out and in:"
    echo "  sudo usermod -aG input $(id -un)"
    echo "Every program you start can then read your mouse and keyboard, so only do this on a computer you trust."
fi
