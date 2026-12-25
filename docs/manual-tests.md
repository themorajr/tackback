# Manual tests

What CI cannot check: real monitors that sleep, mixed scaling, and the real Discord and LINE.
CI already covers moving, pinning, locking, shortcuts, the tray menu and settings with Notepad
on one monitor.

Before you start, set `log_level = "debug"` in `config.toml`. After a failure, look in
`%APPDATA%\tackback\logs\tackback.log`.

| # | Do this | Expect |
|---|---|---|
| 1a | Pin Discord and LINE. Drag both away and press `Ctrl+Alt+Shift+R` | Both return to the exact position and size |
| 1b | Open a Discord popout and a LINE chat in its own window, then restore | Only the main windows move |
| 1c | Close both to the tray, then open them again | Each lands at its pinned place within about 3 seconds |
| 1d | Quit both and start them again | Same. Splash screens and updaters are left alone |
| 2 | Lock with `Win+L`, wait until all monitors sleep, then unlock | Both return about 3 to 5 seconds after the last monitor is on |
| 3 | Pin a window on a 125% monitor, drag it to a 100% monitor, restore. Then the other way round | Position and size are exact, in one move or two |
| 4 | Pin a maximized window, move it to another monitor and maximize it there, then restore | It is maximized on the pinned monitor |
| 5a | Unplug or disable one monitor | Nothing moves, and settings say that the monitors do not match |
| 5b | Connect it again | Pinned windows return |
| 6 | Drag a pinned window, then lock and unlock | It returns to the pinned place, not the dragged one. `config.toml` is unchanged |
| 7 | Turn on "Start with Windows" and restart the PC | The tray icon is there, and pinned apps land in place |
| 8 | Restart Explorer from Task Manager | The tray icon comes back |
| 9 | Play a game in fullscreen and let a monitor event happen | The game keeps the focus and does not move |
| 10 | Move the settings window between monitors with different scaling | Text stays sharp and the layout stays the same |
