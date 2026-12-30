# Cat Cursor — Linux Port

Native Rust port of [`brocketdesign/cat-cursor`](https://github.com/brocketdesign/cat-cursor) for Linux:
- **GNOME on Wayland** via a small Shell extension and XWayland.
- **Other Wayland desktops** via `wlr-layer-shell` (`Layer::Overlay` click-through surface) + `evdev` global input + automatic `wl_pointer::Enter` cursor position sync and gain self-calibration.
- **X11** via `x11rb` (32-bit ARGB overlay + `XShape` empty input region + `XFixes` cursor hide/restore + `XQueryPointer`).

## Features

- All **12 built-in characters** + **6 superheroes** (`Voltpaw`, `Emberfox`, `Frostbun`, `Bouldor`, `Duskclaw`, `Novahound`) with power effects (lightning, fire, ice, quake, shadow smoke, stars).
- GPU rendering with **wgpu** (Vulkan/GL) using the ported SDF capsule shader (`src/shaders/cat.wgsl`, drawn only on the cat's bounding quad) and 2D effects shader (`src/shaders/fx.wgsl`).
- Full click-through overlay: clicks, drags, and scrolling pass straight through to underlying windows.
- Supports both **relative mice** (`REL_X/Y/WHEEL`) and **touchpads** (`ABS_MT_POSITION_X/Y` / `ABS_X/Y` with physical `mm` resolution scaling) via `evdev`, with adaptive acceleration and automatic idle re-sync/gain calibration.
- Idle toys (yarn ball, wind-up mouse, feather, plush fish), throwable screen yarn ball, sound effects (`rodio`), system tray (`ksni` StatusNotifierItem), and the same settings window as on the Mac (`egui`).
- 5 embedded languages (`en`, `es`, `fr`, `ja`, `zh-Hans`) plus runtime JSON language loading.

## Desktops

| Desktop | How it works | Extra step |
|---|---|---|
| **X11** (XFCE, Cinnamon, MATE, i3, KDE or GNOME on X11) | Exact pointer from the X server | A compositor must be running. Bare window managers need one, such as `picom` |
| **GNOME on Wayland** (Ubuntu, Fedora) | A small Shell extension sends the pointer, the cat is drawn through XWayland | Turn the extension on once |
| **KDE Plasma, Sway, Hyprland, niri, River, Labwc, Wayfire, COSMIC on Wayland** | `wlr-layer-shell` and `evdev` | Your user must be in the `input` group |

## Install

```bash
./install.sh              # builds, and installs for your user only
./install.sh --uninstall
```

**GNOME on Wayland:** log out and in once, so GNOME finds the extension, then run:

```bash
gnome-extensions enable cat-cursor@catcursor.github.io
```

The extension does nothing while the app is closed. While it runs, it sends the pointer position and the state of the mouse buttons to the app, and nothing else.

**Other Wayland desktops:** these don't tell apps where the pointer is, so the cat reads the mouse itself:

```bash
sudo usermod -aG input $USER    # then log out and in
```

This lets *every* program you start read your mouse and keyboard. Cat Cursor only looks for its own shortcuts and for "a key was pressed", and it keeps and sends nothing, but only do this on a computer you trust.

## Use

```bash
cat-cursor                      # picks the right way for your desktop
cat-cursor --style voltpaw      # start as somebody else
cat-cursor --settings           # the settings window
cat-cursor --toggle             # turn the running cat on or off
cat-cursor --backend x11        # or wayland, or gnome
```

- **Control-Alt-Shift-C** turns the cat on or off. On GNOME (Wayland) add your own shortcut for `cat-cursor --toggle` in **Settings > Keyboard**.
- **Control-Alt-Shift-S** finds the pointer again (Wayland with `evdev` only).
- The **tray icon** has the characters, toys, sounds and settings. GNOME needs the AppIndicator extension for it, which Ubuntu already has.

Settings and your own characters are in `~/.config/cat-cursor/`, or in `$CATCURSOR_DIR`.

The settings are written in Inter, whose licence is in `fonts/OFL.txt`. Chinese, Japanese and Korean use the fonts on your computer.

## What is different from the Mac

- The normal arrow stays visible. On X11 you can hide it: turn off **Companion mode** in the settings. Wayland doesn't let an app do that.
- On GNOME (Wayland) the cat doesn't react to the wheel or to typing in Wayland apps, because GNOME doesn't tell anyone.
- On Wayland desktops with `evdev`, the cat stays on one monitor, and its place is an estimate that is corrected each time the mouse rests.
- It doesn't react to the volume or to apps that are opening, so it only talks in the settings.
- Emoji and your own pictures can't be characters yet.

## Tests

```bash
cargo test
cargo run --release -- --render-test /tmp/cat.png marmalade
RUST_LOG=debug cargo run --release
```

The port was started by [thecapibara](https://github.com/brocketdesign/cat-cursor/pull/94). The GNOME extension follows an idea from [Zwart04](https://github.com/brocketdesign/cat-cursor/pull/98).
