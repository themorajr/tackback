# Drives the real exe against real Notepad windows. For CI: it closes Notepad
# and uses a config folder of its own.
param([Parameter(Mandatory)] [string] $Exe)
$ErrorActionPreference = "Stop"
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
'@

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
function Send([uint32] $message, [int] $w = 0) {
  $window = [E2E.Native]::FindWindowW("tackback.events", [NullString]::Value)
  if ($window -eq 0) { throw "the background app has no window" }
  [void] [E2E.Native]::PostMessageW($window, $message, $w, 0)
}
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

  Step "live config"
  Set-Content $config "version = " -NoNewline
  Start-Sleep 1
  Check (Select-String "config not reloaded" $log -Quiet) "a broken config is reported"
  Run --pin, notepad.exe -expected 1 | Out-Null
  Check ((Get-Content $config -Raw) -eq "version = ") "a broken config is not overwritten"
  Set-Content $config $fast -NoNewline
  Start-Sleep 1
  Check (Select-String "config reloaded" $log -Quiet) "a repaired config is loaded"
  Check ((Get-Content $config -Raw) -eq $fast) "the background app never wrote the config"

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
