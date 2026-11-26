# Measures GPU frame cost on a connected Quest with nobody wearing it.
#
#   pwsh engine/tools/quest/bench-quest.ps1 -AppId com.example.quest -FlagsProperty debug.example.flags `
#       -Flags 'bot,freeze=6,stages=default+msaa1+unlit' -Seconds 45
#
#   -AppId          Android package id of the installed application
#   -FlagsProperty  system property the XR shell reads its debug flags from (eng-shell-xr
#                   `XrShell`'s property name)
#   -Flags          debug flags for this run (`benchpose` is always added: the view looks at
#                   the stage from where a player stands)
#   -Seconds        how long to record
#   -Log            where the filtered logcat goes (default: target/ next to this script)
#
# Holds the proximity sensor "on face" so the app keeps rendering, starts the app with the
# given debug flags, records logcat and prints per-stage numbers (bench-quest.py). The headset
# should lie facing a lit room: tracking lost in the dark hides the app behind a system dialog.
param(
    [string]$AppId,
    [string]$FlagsProperty,
    [string]$Flags = 'bot,freeze=6,stages=default',
    [int]$Seconds = 30,
    [string]$Log = "$PSScriptRoot\target\bench-quest.log"
)
$ErrorActionPreference = 'Stop'
if (-not $AppId) { throw 'bench-quest: -AppId is required' }
if (-not $FlagsProperty) { throw 'bench-quest: -FlagsProperty is required' }
$adb = @($env:ANDROID_HOME, "$env:LOCALAPPDATA\Android\Sdk") + (Get-ChildItem 'C:\Program Files\Unity\Hub\Editor' -Directory -ErrorAction SilentlyContinue |
    ForEach-Object { "$($_.FullName)\Editor\Data\PlaybackEngines\AndroidPlayer\SDK" }) |
    Where-Object { $_ -and (Test-Path "$_\platform-tools\adb.exe") } | Select-Object -First 1 | ForEach-Object { "$_\platform-tools\adb.exe" }
if (-not $adb) { throw 'adb not found' }

$all = "benchpose,$Flags"
if ($all.Length -gt 91) { throw "flags longer than an Android property allows (91): $all" }
& $adb shell am broadcast -a com.oculus.vrpowermanager.prox_close | Out-Null
& $adb shell input keyevent KEYCODE_WAKEUP
& $adb shell setprop $FlagsProperty $all
& $adb shell am force-stop $AppId
& $adb logcat -c
New-Item -ItemType Directory -Force (Split-Path $Log) | Out-Null
# Streamed and filtered: system chatter would push these lines out of the ring buffer.
$logcat = Start-Process -FilePath $adb -ArgumentList 'logcat', 'VrApi:I', 'RustStdoutStderr:I', '*:S' -PassThru -NoNewWindow -RedirectStandardOutput $Log
& $adb shell am start -n "$AppId/android.app.NativeActivity" | Out-Null
Start-Sleep -Seconds $Seconds
Stop-Process -Id $logcat.Id -ErrorAction SilentlyContinue
& $adb shell setprop $FlagsProperty '""'
& $adb shell am force-stop $AppId
& $adb shell am broadcast -a com.oculus.vrpowermanager.automation_disable | Out-Null
python "$PSScriptRoot\bench-quest.py" $Log
