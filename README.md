# tackback

A small native Windows utility that tacks app windows to fixed coordinates across
several monitors and pulls them back after sleep, lock or reboot.

A position is saved only when you explicitly pin a window. Dragging, resizing or closing
a window never changes a saved position.

> Work in progress. The settings window comes next.

## Build

Needs Rust 1.85 or newer with the MSVC toolchain and a Windows SDK.

```
cargo build --release
```

## Use it

Start `tackback.exe`. It sits in the tray and has no window.

- **Pin:** put a window where you want it, then press `Ctrl+Alt+Shift+P`, or click the tray
  icon and pick the pin item. It names the app it will pin.
- **Restore now:** `Ctrl+Alt+Shift+R`, or the tray menu.
- **Pause:** turn off automatic restore in the tray menu. The icon turns grey.
- **Start with Windows:** also in the tray menu. It needs no administrator rights.

It restores after unlock, wake-up, a display change, and when a pinned app opens its window.
It waits for events and never polls. The log is in `%APPDATA%\tackback\logs`.

Windows does not let a normal app move the windows of an app that runs as administrator.
tackback tells you when that happens.

## Command line

```
tackback --list-windows | more
tackback --place Discord.exe 2560 289 1080 1200
```

`--list-windows` shows each window's class, title, state and visible frame. Use
`--log-file out.txt` to save the list. It contains window titles, so read it before you share it.

`--place` moves an app's main window once and saves nothing. Coordinates are physical
pixels of the frame you see, and can be negative.

```
tackback --pin Discord.exe
tackback --restore
```

`--pin` saves where the app's main window is now, for the monitors connected now. Pinning
again updates the same entry. `--restore` moves every pinned window back.

`--quit` stops the tackback that runs in the background.

## Settings file

`%APPDATA%\tackback\config.toml`. The previous version is kept beside it as
`config.toml.bak`. Each arrangement of monitors has its own profile. When the connected
monitors match no profile exactly, nothing is moved. Edits apply as soon as you save.

In a pin, `window_class` accepts `*` for any text, and the optional `title_contains` and
`exclude_titles` narrow down which window it applies to.

Shortcuts are written like `Ctrl+Alt+Shift+P`. An empty text turns one off.
