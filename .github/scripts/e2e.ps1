# Drives the real exe against real Notepad windows. For CI: it closes Notepad
# and uses a config folder of its own.
param([Parameter(Mandatory)] [string] $Exe, [string] $Shots = "screenshots")
$ErrorActionPreference = "Stop"
New-Item $Shots -ItemType Directory -Force | Out-Null
$Shots = Resolve-Path $Shots
$Exe = Resolve-Path $Exe
$env:APPDATA = Join-Path ([IO.Path]::GetTempPath()) "tackback-e2e"
Remove-Item $env:APPDATA -Recurse -Force -ErrorAction Ignore
New-Item $env:APPDATA -ItemType Directory | Out-Null
$config = "$env:APPDATA/tackback/config.toml"
$log = "$env:APPDATA/tackback/logs/tackback.log"

Add-Type -Namespace E2E -Name Native -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern System.IntPtr FindWindowW(string className, string title);
[DllImport("user32.dll")]
public static extern bool PostMessageW(System.IntPtr window, uint message, System.IntPtr w, System.IntPtr l);
[DllImport("user32.dll")]
public static extern bool ShowWindow(System.IntPtr window, int command);
[DllImport("user32.dll")]
public static extern bool SetForegroundWindow(System.IntPtr window);
[DllImport("user32.dll")]
public static extern void keybd_event(byte key, byte scan, uint flags, System.IntPtr extra);
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern uint RegisterWindowMessageW(string name);
[DllImport("user32.dll")]
public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")]
public static extern void mouse_event(uint flags, int x, int y, int data, System.IntPtr extra);
public struct Rect { public int Left, Top, Right, Bottom; }
[DllImport("user32.dll")]
public static extern bool GetWindowRect(System.IntPtr window, out Rect rect);
[DllImport("user32.dll")]
public static extern bool RegisterHotKey(System.IntPtr window, int id, uint modifiers, uint key);
'@

Add-Type -AssemblyName System.Windows.Forms, System.Drawing

function Step($name) { Write-Host "`n== $name" }
function Check($condition, $message) {
  if (-not $condition) { throw "FAILED: $message" }
  Write-Host "ok: $message"
}
function Run([string[]] $arguments, [int] $expected = 0) {
  $text = & $Exe @arguments 2>&1 | Out-String
  Write-Host $text.TrimEnd()
  if ($LASTEXITCODE -ne $expected) { throw "$arguments returned $LASTEXITCODE, expected $expected" }
  $text
}
function Place([string[]] $where, [int] $expected = 0) {
  Run (@("--place", "notepad.exe") + $where) $expected | Out-Null
}
function NotepadFrame { FrameOf "notepad.exe" }
function FrameOf($name) {
  $text = & $Exe --list-windows | Out-String
  if ($text -match "$([regex]::Escape($name))  \[main\][\s\S]*?state   (\w+)[\s\S]*?frame   (\S+ \S+)") {
    "$($Matches[2]) $($Matches[1])"
  }
}
function WaitFrame($expected, $message, $name = "notepad.exe") {
  foreach ($i in 1..40) {
    $frame = FrameOf $name
    if ($frame -eq $expected) { Write-Host "ok: $message"; return }
    Start-Sleep -Milliseconds 250
  }
  Get-Content $log | Out-Host
  throw "FAILED: $message. It is at '$frame', expected '$expected'"
}
function WaitOpen($name) {
  foreach ($i in 1..40) { if (FrameOf $name) { return }; Start-Sleep -Milliseconds 250 }
  throw "$name did not open"
}
function StartNotepad {
  Start-Process notepad.exe
  WaitOpen "notepad.exe"
}
function Press([byte[]] $keys) {
  foreach ($key in $keys) { [E2E.Native]::keybd_event($key, 0, 0, 0) }
  [array]::Reverse($keys)
  foreach ($key in $keys) { [E2E.Native]::keybd_event($key, 0, 2, 0) }
  Start-Sleep -Milliseconds 300
}
function Focus($window) {
  # Windows lets a process change the focus right after an Alt key press.
  Press 0x12
  [void] [E2E.Native]::SetForegroundWindow($window)
  Start-Sleep -Milliseconds 500
}
function FocusNotepad { Focus (Get-Process notepad)[0].MainWindowHandle }
function Screenshot($name) {
  $area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $image = [System.Drawing.Bitmap]::new($area.Width, $area.Height)
  $graphics = [System.Drawing.Graphics]::FromImage($image)
  $graphics.CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
  $image.Save("$Shots/$name.png")
}
function SettingsArea {
  $window = [E2E.Native]::FindWindowW("tackback.settings", [NullString]::Value)
  if ($window -eq 0) { return }
  $area = [E2E.Native+Rect]::new()
  [void] [E2E.Native]::GetWindowRect($window, [ref] $area)
  $area
}
function OpenSettings {
  $second = Start-Process $Exe -PassThru -Wait
  Check ($second.ExitCode -eq 0) "a second start hands over to the first"
  foreach ($i in 1..20) { if (SettingsArea) { break }; Start-Sleep -Milliseconds 250 }
  Check (SettingsArea) "the settings window opens"
  # A script may not pass on the focus the way Explorer does.
  Focus ([E2E.Native]::FindWindowW("tackback.settings", [NullString]::Value))
  Start-Sleep -Milliseconds 700
}
# Clicks inside the settings window. The runner has a scale of 100%.
function Click($x, $y) {
  $area = SettingsArea
  [void] [E2E.Native]::SetCursorPos($area.Left + $x, $area.Top + $y)
  Start-Sleep -Milliseconds 150
  [E2E.Native]::mouse_event(2, 0, 0, 0, 0)
  [E2E.Native]::mouse_event(4, 0, 0, 0, 0)
  Start-Sleep -Milliseconds 400
}
function ShootSettings($name) {
  $area = SettingsArea
  $image = [System.Drawing.Bitmap]::new($area.Right - $area.Left, $area.Bottom - $area.Top)
  $graphics = [System.Drawing.Graphics]::FromImage($image)
  $graphics.CopyFromScreen($area.Left, $area.Top, 0, 0, $image.Size)
  $image.Save("$Shots/settings-$name.png")
}
# Saving flushes to disk, which can take a while on a busy runner.
function ConfigHas($pattern, $message, $expected = $true) {
  foreach ($i in 1..20) {
    if ([bool] (Select-String $pattern $config -Quiet) -eq $expected) { Write-Host "ok: $message"; return }
    Start-Sleep -Milliseconds 250
  }
  Get-Content $config | Out-Host
  throw "FAILED: $message"
}
function WaitLog($text, $count, $message) {
  foreach ($i in 1..20) {
    if (@(Select-String $text $log).Count -ge $count) { Write-Host "ok: $message"; return }
    Start-Sleep -Milliseconds 250
  }
  throw "FAILED: $message"
}
function Send([uint32] $message, [int] $w = 0, [int] $l = 0) {
  $window = [E2E.Native]::FindWindowW("tackback.events", [NullString]::Value)
  if ($window -eq 0) { throw "the background app has no window" }
  [void] [E2E.Native]::PostMessageW($window, $message, $w, $l)
}
$COMMAND = 0x111; $TRAY = 0x8001; $CONTEXTMENU = 0x7B
$CTRL = 0x11; $ALT = 0x12; $SHIFT = 0x10
$run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$DISPLAYCHANGE = 0x7E; $SESSION = 0x2B1; $LOCK = 7; $UNLOCK = 8
$pinned = "60,70 640x420 normal"
$dragged = @("200", "150", "500", "300")

try {
  Step "list windows"
  Check ((Run --list-windows) -match "MONITORS") "listing prints to a pipe"

  Step "place"
  StartNotepad
  Place 50, 60, 600, 400
  Place 120, 80, 500, 300, maximized
  Place 50, 60, 600, 400
  Place 100, 100, 640, 480, minimized
  Place 30, 40, 600, 400
  Place 9000, 9000, 600, 400 -expected 1
  $restore = 9
  [void] [E2E.Native]::ShowWindow((Get-Process notepad)[0].MainWindowHandle, $restore)
  Start-Sleep 1
  Check ((NotepadFrame) -eq "30,40 600x400 normal") "a minimized window reopens where it was placed"

  Place 50, 60, 600, 400, maximized
  Place 80, 90, 620, 410, maximized
  [void] [E2E.Native]::ShowWindow((Get-Process notepad)[0].MainWindowHandle, $restore)
  Start-Sleep 1
  Check ((NotepadFrame) -eq "80,90 620x410 normal") "a maximized window returns to the size it was given"

  Step "pin and restore"
  Place 60, 70, 640, 420
  Run --pin, notepad.exe | Out-Null
  $saved = Get-Content $config -Raw
  Write-Host $saved
  Place $dragged
  Check ((Run --restore) -match "frame 60,70 640x420, normal") "restored to the pinned place"
  Check ((Get-Content $config -Raw) -eq $saved) "restoring did not touch the config"
  Run --pin, notepad.exe | Out-Null
  Check (@(Select-String "exe_name" $config).Count -eq 1) "pinning twice gives one pin"
  Check (Test-Path "$config.bak") "the previous config is kept"

  Step "background app"
  $fast = (Get-Content $config -Raw) -replace "restore_delay_ms = \d+", "restore_delay_ms = 600" `
    -replace "verify_delay_ms = \d+", "verify_delay_ms = 500" `
    -replace "launch_delay_ms = \d+", "launch_delay_ms = 300" `
    -replace 'log_level = "info"', 'log_level = "debug"'
  Set-Content $config $fast -NoNewline
  Place $dragged
  $app = Start-Process $Exe -PassThru
  WaitFrame $pinned "restores at startup"
  Start-Sleep 2

  Place $dragged
  Start-Sleep 2
  Check ((NotepadFrame) -eq "200,150 500x300 normal") "a moved window is left alone until an event"

  Send $SESSION $LOCK
  Send $DISPLAYCHANGE
  Start-Sleep 2
  Check ((NotepadFrame) -eq "200,150 500x300 normal") "nothing moves while locked"
  Send $SESSION $UNLOCK
  WaitFrame $pinned "restores after unlock"
  Start-Sleep 2

  Place $dragged
  1..3 | ForEach-Object { Send $DISPLAYCHANGE; Start-Sleep -Milliseconds 200 }
  WaitFrame $pinned "restores after a display change"
  Start-Sleep 2

  Place @($dragged + "minimized")
  Send $DISPLAYCHANGE
  WaitFrame "60,70 640x420 minimized" "a minimized window stays minimized"
  Start-Sleep 2
  # Stands in for the scaling Windows does on a monitor with another DPI.
  Place 65, 75, 800, 525, minimized
  [void] [E2E.Native]::ShowWindow((Get-Process notepad)[0].MainWindowHandle, $restore)
  WaitFrame $pinned "and is put right when it opens again"
  Start-Sleep 1

  Place $dragged
  Stop-Process -Name notepad -Force
  Start-Sleep 1
  StartNotepad
  WaitFrame $pinned "restores an app that was just opened"
  Start-Sleep 2 # for the second check

  Step "shortcuts"
  Place $dragged
  Press $CTRL, $ALT, $SHIFT, 0x52
  WaitFrame $pinned "Ctrl+Alt+Shift+R restores"
  Start-Sleep 2
  Screenshot "restored"
  Place $dragged
  FocusNotepad
  Press $CTRL, $ALT, $SHIFT, 0x50
  WaitLog "notepad.exe pinned at 200,150 500x300" 1 "Ctrl+Alt+Shift+P pins the focused window"
  Set-Content $config $fast -NoNewline
  Start-Sleep 1

  Step "tray"
  WaitLog "tray icon added" 1 "the tray icon is there"
  Send ([E2E.Native]::RegisterWindowMessageW("TaskbarCreated"))
  WaitLog "tray icon added" 2 "the tray icon returns after Explorer restarts"
  Place 100, 60, 500, 300
  FocusNotepad
  Send $TRAY ((600 -shl 16) -bor 700) $CONTEXTMENU
  Start-Sleep 1
  Screenshot "menu"
  # Without a real click the menu cannot get the keyboard focus here, so choose
  # the pin item and close the menu with messages.
  Send $COMMAND 1
  Send 0x1F
  WaitLog "notepad.exe pinned at 100,60 500x300" 1 "the menu pins the topmost window"
  Set-Content $config $fast -NoNewline
  Start-Sleep 1

  Send $COMMAND 3
  WaitLog "automatic restore: false" 1 "pausing works"
  Check ((Get-Content $config -Raw) -eq ($fast -replace "auto_restore = true", "auto_restore = false")) "pausing changes only that setting"
  Send $SESSION $LOCK
  Send $SESSION $UNLOCK
  Start-Sleep 2
  Check ((NotepadFrame) -eq "100,60 500x300 normal") "nothing moves while paused"
  Send $COMMAND 2
  WaitFrame $pinned "restore from the menu works while paused"
  Screenshot "paused"
  Send $COMMAND 3
  WaitLog "automatic restore: true" 1 "resuming works"

  Send $COMMAND 4
  Start-Sleep 1
  Check ((Get-ItemProperty $run).tackback -eq "`"$Exe`"") "starts with Windows"
  Send $COMMAND 4
  Start-Sleep 1
  Check (-not (Get-ItemProperty $run).tackback) "no longer starts with Windows"

  Step "settings"
  OpenSettings
  $area = SettingsArea
  Check (($area.Right - $area.Left) -eq 480) "it is 480 pixels wide"
  $height = $area.Bottom - $area.Top
  ShootSettings "home"
  Click 434 ($height - 122)
  ConfigHas "auto_restore = false" "the switch pauses"
  Click 434 ($height - 122)
  ConfigHas "auto_restore = true" "and resumes"
  Click 388 258
  ConfigHas "enabled = false" "a pin can be turned off"
  Click 388 258
  ConfigHas "enabled = true" "and on again"
  Click 442 258
  ConfigHas "notepad.exe" "a pin can be removed" $false
  ShootSettings "unpinned"
  Click 382 ($height - 38)
  ConfigHas "notepad.exe" "and brought back with undo"
  Place 90, 80, 520, 320
  Click 130 ($height - 186)
  ShootSettings "pick"
  foreach ($i in 0..3) {
    if (Select-String "notepad.exe pinned at 90,80 520x320" $log -Quiet) { break }
    if ($i) { Click 130 ($height - 186) }
    Click 200 (160 + 60 * $i)
  }
  ConfigHas "width = 520" "a window can be picked from the list"
  ShootSettings "picked"
  Start-Sleep 6 # until the message no longer covers the button
  Click 240 ($height - 34)
  Click 368 130
  ShootSettings "advanced"
  Press $CTRL, $ALT, 0x4B
  ConfigHas 'pin = "Ctrl\+Alt\+K"' "a new shortcut is saved"
  Click 436 265
  ConfigHas "restore_delay_ms = 1100" "the delay can be changed"
  Click 412 402
  ConfigHas 'language = "th"' "the language can be changed"
  ShootSettings "advanced-thai"
  Press 0x1B
  Press 0x09
  ShootSettings "keyboard"
  Press 0x1B
  Start-Sleep -Milliseconds 500
  Check (-not (SettingsArea)) "Esc closes it"
  Check (-not $app.HasExited) "tackback keeps running"
  $theme = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
  New-Item $theme -Force -ErrorAction Ignore | Out-Null
  Set-ItemProperty $theme AppsUseLightTheme 0
  OpenSettings
  ShootSettings "dark"
  Click 457 20
  Check (-not (SettingsArea)) "the close button closes it"
  Set-Content $config $fast -NoNewline
  Start-Sleep 1

  Step "live config"
  Check ([E2E.Native]::RegisterHotKey(0, 1, 6, 0x7B)) "the script holds Ctrl+Shift+F12"
  Set-Content $config ($fast -replace "Ctrl\+Alt\+Shift\+P", "Ctrl+Shift+F12") -NoNewline
  WaitLog "shortcut Ctrl\+Shift\+F12 is not available" 1 "a taken shortcut is reported"
  Set-Content $config "version = " -NoNewline
  Start-Sleep 1
  Check (Select-String "config not reloaded" $log -Quiet) "a broken config is reported"
  Run --pin, notepad.exe -expected 1 | Out-Null
  Check ((Get-Content $config -Raw) -eq "version = ") "a broken config is not overwritten"
  Set-Content $config $fast -NoNewline
  Start-Sleep 1
  Check (Select-String "config reloaded" $log -Quiet) "a repaired config is loaded"
  Check ((Get-Content $config -Raw) -eq $fast) "the background app never wrote the config"

  Send $COMMAND 6
  Start-Sleep 2
  Check (Select-String "MAIN WINDOWS" "$env:APPDATA/tackback/logs/windows.txt" -Quiet) "the window list is written"

  Step "an app that ships two clients"
  $discord = Join-Path $env:APPDATA "Discord.exe"
  $csc = "$env:windir\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
  & $csc /nologo /target:winexe "/out:$discord" "$PSScriptRoot\fake-app.cs"
  Check ($LASTEXITCODE -eq 0) "the stand-in app compiles"
  Start-Process $discord "Zed::Window", "Discord"
  WaitOpen "Discord.exe"
  Run --place, Discord.exe, 40, 50, 700, 480 | Out-Null
  Run --pin, Discord.exe | Out-Null
  Stop-Process -Name Discord -Force
  Start-Sleep 1
  $saved = Get-Content $config -Raw
  $moves = @(Select-String "Discord.exe moved" $log).Count
  Start-Process $discord "Chrome_WidgetWin_1", "Discord", "splash"
  WaitOpen "Discord.exe"
  Start-Sleep -Milliseconds 1500
  Check (@(Select-String "Discord.exe moved" $log).Count -eq $moves) "a splash screen is left alone"
  WaitFrame "40,50 700x480 normal" "the other client goes to the same pin" "Discord.exe"
  Check ((Get-Content $config -Raw) -eq $saved) "without touching the config"
  Run --pin, Discord.exe | Out-Null
  Check (@(Select-String 'exe_name = "Discord.exe"' $config).Count -eq 1) "and shares that pin"

  Step "a chat in its own window"
  $line = Join-Path $env:APPDATA "LINE.exe"
  Copy-Item $discord $line
  $main = Start-Process $line "Qt663QWindowIcon", "LINE" -PassThru
  WaitOpen "LINE.exe"
  Run --place, LINE.exe, 60, 40, 720, 500 | Out-Null
  Run --pin, LINE.exe | Out-Null
  Stop-Process $main -Force
  Start-Sleep 1
  $moves = @(Select-String "LINE.exe moved" $log).Count
  Start-Process $line "Qt663QWindowIcon", "Somebody"
  Start-Sleep 2
  Send $DISPLAYCHANGE
  Start-Sleep 2
  $text = & $Exe --list-windows | Out-String
  Check ($text -match "LINE\.exe  \[chat\]") "the chat is open and known as one"
  Check (@(Select-String "LINE.exe moved" $log).Count -eq $moves) "it stays where it is without the main window"
  Run --pin, LINE.exe -expected 1 | Out-Null
  Start-Process $line "Qt663QWindowIcon", "LINE"
  WaitFrame "60,40 720x500 normal" "the main window still goes to its pin" "LINE.exe"
  Check (@(Select-String "LINE.exe moved" $log).Count -eq $moves + 1) "and the chat still stays"

  Step "quit"
  Run --quit | Out-Null
  Check ($app.WaitForExit(3000)) "quits when asked"
  Run --quit -expected 1 | Out-Null
  Check (-not (Select-String "Notepad|Somebody" $log -CaseSensitive -Quiet)) "no window title in the log"
} catch {
  if (Test-Path $log) { Write-Host "`n-- log"; Get-Content $log | Out-Host }
  throw
} finally {
  Stop-Process -Name tackback, notepad, Discord, LINE -Force -ErrorAction Ignore
}
Write-Host "`nall checks passed"
exit 0 # not the code of the last command that was meant to fail
