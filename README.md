# tackback

A small native Windows utility that tacks app windows to fixed coordinates across
several monitors and pulls them back after sleep, lock or reboot.

A position is saved only when you explicitly pin a window. Dragging, resizing or closing
a window never changes a saved position.

> Work in progress. Phase 1 reads and moves windows from the command line. Pinning,
> automatic restore, the tray icon and settings come next.

## Build

Needs Rust 1.85 or newer with the MSVC toolchain and a Windows SDK.

```
cargo build --release
```

## Try it

```
tackback --list-windows | more
tackback --place Discord.exe 2560 289 1080 1200
```

`--list-windows` shows each window's class, title, state and visible frame. Use
`--log-file out.txt` to save the list. It contains window titles, so read it before you share it.

`--place` moves an app's main window once and saves nothing. Coordinates are physical
pixels of the frame you see, and can be negative.
