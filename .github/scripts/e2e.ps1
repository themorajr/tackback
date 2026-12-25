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
function NotepadFrame {
  $text = & $Exe --list-windows | Out-String
  if ($text -match "notepad\.exe  \[main\][\s\S]*?state   (\w+)[\s\S]*?frame   (\S+ \S+)") {
    "$($Matches[2]) $($Matches[1])"
  }
}
function WaitFrame($expected, $message) {
  foreach ($i in 1..40) {
    $frame = NotepadFrame
    if ($frame -eq $expected) { Write-Host "ok: $message"; return }
    Start-Sleep -Milliseconds 250
  }
  Get-Content $log | Out-Host
  throw "FAILED: $message. It is at '$frame', expected '$expected'"
}
function StartNotepad {
  Start-Process notepad.exe
  foreach ($i in 1..40) { if (NotepadFrame) { return }; Start-Sleep -Milliseconds 250 }
  throw "Notepad did not open"
}
function Press([byte[]] $keys) {
  foreach ($key in $keys) { [E2E.Native]::keybd_event($key, 0, 0, 0) }
  [array]::Reverse($keys)
  foreach ($key in $keys) { [E2E.Native]::keybd_event($key, 0, 2, 0) }
  Start-Sleep -Milliseconds 300
}
function FocusNotepad {
  # Windows lets a process change the focus right after an Alt key press.
  Press 0x12
  [void] [E2E.Native]::SetForegroundWindow((Get-Process notepad)[0].MainWindowHandle)
  Start-Sleep -Milliseconds 500
}
function Screenshot($name) {
  $area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $image = [System.Drawing.Bitmap]::new($area.Width, $area.Height)
  $graphics = [System.Drawing.Graphics]::FromImage($image)
  $graphics.CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
  $image.Save("$Shots/$name.png")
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
  [void] [E2E.Native]::ShowWindow((Get-Process notepad)[0].MainWindowHandle, 9)
  Start-Sleep 1
  Check ((NotepadFrame) -eq "30,40 600x400 normal") "a minimized window reopens where it was placed"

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
  $second = Start-Process $Exe -PassThru -Wait
  Check ($second.ExitCode -eq 1) "a second copy refuses to run"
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

  Step "quit"
  Run --quit | Out-Null
  Check ($app.WaitForExit(3000)) "quits when asked"
  Run --quit -expected 1 | Out-Null
  Check (-not (Select-String "Notepad" $log -CaseSensitive -Quiet)) "no window title in the log"
} catch {
  if (Test-Path $log) { Write-Host "`n-- log"; Get-Content $log | Out-Host }
  throw
} finally {
  Stop-Process -Name tackback, notepad -Force -ErrorAction Ignore
}
Write-Host "`nall checks passed"
exit 0 # not the code of the last command that was meant to fail
