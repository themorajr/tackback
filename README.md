# Tackback

**English** · [ไทย](README.th.md)

Tackback remembers where you pinned an app window and pulls it back when Windows throws it onto
the wrong monitor, for example after the monitors slept or the PC was locked.

It is a small native Windows app written in Rust. It waits for events and never polls, needs no
administrator rights, and never uses the network.

![The Tackback window and its list of windows to pin](docs/images/settings-en.png)

**[Download tackback.exe](https://github.com/themorajr/tackback/releases/latest/download/tackback.exe)**
· [All versions](https://github.com/themorajr/tackback/releases)

## Install

For 64-bit Windows 11 and Windows 10 (1703 or newer). So far only Windows 11 has been tried on
a real PC.

1. [Download tackback.exe](https://github.com/themorajr/tackback/releases/latest/download/tackback.exe).
2. Move it to a folder where it can stay. For example, press `Win+R`, open
   `%LOCALAPPDATA%\Programs`, and make a folder named `tackback` there.
3. Double-click it. The first time, its window opens so you can pin something.

The interface is in English. For Thai, open **Advanced** and choose **ไทย**.

### If Windows shows a blue warning

The exe is not signed, so Windows may say that it does not know the publisher. If you downloaded
it from this project's Releases page, choose **More info**, then **Run anyway**.

To check first that the file is the published one, open PowerShell in its folder and compare the
result with the sha256 on the [release page](https://github.com/themorajr/tackback/releases/latest):

```
Get-FileHash tackback.exe
```

## Pin a window

Put the window where you want it, then do one of these:

- Press `Ctrl+Alt+Shift+P` while you are using that window.
- Open Tackback, choose **Pin a window** and pick it from the list.
- Right-click the Tackback icon next to the clock and choose **Pin** with the app's name.

If you cannot see the icon next to the clock, look behind the `^` arrow.

Tackback saves the place, the size, and whether the window is maximized or minimized. This only
changes when you pin. Dragging, resizing or closing a window never does. To give a window
a new place, move it there and pin it again.

## Restore

Tackback moves pinned windows back by itself

- after you unlock the PC or the monitors wake up,
- when the monitors change, such as when you plug one back in,
- when a pinned app opens its window.

It waits about 2.5 seconds first, so that every monitor is on. To do it right away, press
`Ctrl+Alt+Shift+R` or choose **Restore all**.

## Settings

Click the icon next to the clock to open the Tackback window.

| Where | What it does |
|---|---|
| Switch next to an app | Leaves that app alone for now, but keeps its place |
| Bin | Unpins the app. **Undo** is there for a few seconds |
| Restore automatically | Turn it off to stop all automatic moves. The icon turns grey |
| Start with Windows | Starts Tackback when you sign in |
| Advanced | Shortcuts, waiting time, second check and language |

You can close this window. Tackback keeps running next to the clock. To stop it, right-click the
icon and choose **Quit**.

## If something is not right

**Windows are not moved, and it says these are not the monitors you pinned on.**
Each arrangement of monitors has its own pins. After you unplug a monitor or change its
resolution, scaling or position, nothing is moved, so that no window ends up off screen. Go back
to the old arrangement, or pin again for this one. The old pins are kept.

**It says it can't move an app that runs as administrator.**
Windows does not let a normal app move those windows. Start that app normally instead.

**A shortcut does nothing.**
Another app may be using it. Choose a different one under **Advanced**.

**Windows are moved before every monitor is on.**
Raise **Wait for monitors** under **Advanced**.

**Tackback does not start with Windows.**
If you moved `tackback.exe` after turning on **Start with Windows**, start it from its new place
and turn the switch on again.

**A snapped window is back in place but no longer snapped.**
Tackback restores the place and size. Windows does not count that as snapping.

Still stuck? [Open an issue](https://github.com/themorajr/tackback/issues) and say what happened
and at what time. The log is `%APPDATA%\tackback\logs\tackback.log`. Issues are public, so read
the log before you attach it.

## Update

1. Right-click the icon and choose **Quit**.
2. Put the new file in place of the old one.
3. Start it. Your pins are still there.

Tackback never uses the network, so it cannot tell you about new versions. They are on the
[Releases page](https://github.com/themorajr/tackback/releases).

## Uninstall

1. Turn off **Start with Windows**.
2. Right-click the icon and choose **Quit**.
3. Delete `tackback.exe`.
4. To remove your pins too, delete the folder `%APPDATA%\tackback`.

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

`language` is `en` or `th`. Shortcuts are written like `Ctrl+Alt+Shift+P`. An empty text turns one off.

## Build

Needs Rust 1.85 or newer with the MSVC toolchain and a Windows SDK.

```
cargo build --release
```

[docs/releasing.md](docs/releasing.md) says how a new version is published.

## License

[Apache License 2.0](LICENSE). The exe also contains the software listed in
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
