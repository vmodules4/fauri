# Sends changed asset files to an installed app on a Quest, without building its APK again: the
# app (eng-shell-xr with the `devassets` flag) reads them before its own and shows the scenes
# again as their files change.
#
#   pwsh engine/tools/quest/push-assets.ps1 -AppId com.my.game -FlagsProperty debug.mygame.flags -Assets games/my/assets
#        [-Since <git ref>] [-All] [-Device <serial or ip:port>] [-Restart] [-Clear]
#
# Which files: those that differ from git `-Since` (default HEAD: what is not committed yet,
# untracked files too), or every file with -All; a file sent before with the same content is
# not sent again. Over Wi-Fi: `adb connect <headset ip>:5555` once, then -Device <ip>:5555.
# The flag is added to the app's flags property if missing; that takes a restart (-Restart).
# -Clear empties the folder on the headset (the app shows its own assets again).
param(
    [Parameter(Mandatory)] [string]$AppId,
    [Parameter(Mandatory)] [string]$FlagsProperty,
    [Parameter(Mandatory)] [string]$Assets,
    [string]$Since = 'HEAD',
    [switch]$All,
    [string]$Device,
    [switch]$Restart,
    [switch]$Clear
)
$ErrorActionPreference = 'Stop'
$adb = @($env:ANDROID_HOME, "$env:LOCALAPPDATA\Android\Sdk") + (Get-ChildItem 'C:\Program Files\Unity\Hub\Editor' -Directory -ErrorAction SilentlyContinue |
    ForEach-Object { "$($_.FullName)\Editor\Data\PlaybackEngines\AndroidPlayer\SDK" }) |
    Where-Object { $_ -and (Test-Path "$_\platform-tools\adb.exe") } | Select-Object -First 1 | ForEach-Object { "$_\platform-tools\adb.exe" }
if (-not $adb) { throw 'adb not found (Android SDK or Unity Android support)' }
$target = if ($Device) { @('-s', $Device) } else { @() }
function Adb { & $adb @target @args; if ($LASTEXITCODE) { throw "adb $args failed" } }
if ((& $adb @target get-state 2>$null) -ne 'device') {
    throw 'no headset: plug it in (and allow USB debugging in it), or `adb connect <ip>:5555` and -Device <ip>:5555'
}

$assets = (Resolve-Path $Assets).Path
$remote = "/sdcard/Android/data/$AppId/files/assets"
$state = Join-Path $env:LOCALAPPDATA "eng-quest\pushed-$AppId.txt"
New-Item -ItemType Directory -Force (Split-Path $state) | Out-Null

if ($Clear) {
    Adb shell rm -rf $remote
    Remove-Item $state -ErrorAction SilentlyContinue
    Write-Host "cleared $remote"
    return
}

# The files to look at, relative to the assets folder.
if ($All) {
    $files = Get-ChildItem $assets -Recurse -File | ForEach-Object { $_.FullName.Substring($assets.Length + 1).Replace('\', '/') }
} else {
    Push-Location $assets
    try {
        $changed = @(& git diff --name-only --relative $Since -- .) + @(& git ls-files --others --exclude-standard)
    } finally { Pop-Location }
    $files = $changed | Where-Object { $_ } | Sort-Object -Unique
}

# What was sent before (path -> hash), to send only what differs.
$sent = @{}
if (Test-Path $state) { Get-Content $state | ForEach-Object { $path, $hash = $_ -split "`t"; $sent[$path] = $hash } }
$count = 0
foreach ($file in $files) {
    $local = Join-Path $assets $file
    if (-not (Test-Path $local)) {
        # Gone here: gone there too (the app's own file shows again).
        if ($sent.ContainsKey($file)) { Adb shell rm -f "$remote/$file"; $sent.Remove($file); Write-Host "removed $file" }
        continue
    }
    $hash = (Get-FileHash $local -Algorithm SHA1).Hash
    if ($sent[$file] -eq $hash) { continue }
    Adb push $local "$remote/$file" | Out-Null
    $sent[$file] = $hash
    $count++
    Write-Host "sent $file"
}
$sent.GetEnumerator() | Sort-Object Key | ForEach-Object { "$($_.Key)`t$($_.Value)" } | Set-Content $state
Write-Host "$count file(s) sent to $remote"

# The app reads the folder only with the `devassets` flag.
$flags = (& $adb @target shell getprop $FlagsProperty).Trim()
if (($flags -split ',') -notcontains 'devassets' -and ($flags -split ',' | Where-Object { $_ -like 'devassets=*' }).Count -eq 0) {
    $flags = (@($flags -split ',' | Where-Object { $_ }) + 'devassets') -join ','
    Adb shell setprop $FlagsProperty $flags
    Write-Host "flags: $flags (the app reads them when it starts)"
    if (-not $Restart) { Write-Host 'restart the app once (-Restart) so that it reads the folder' }
}
if ($Restart) {
    Adb shell am force-stop $AppId
    Adb shell am start -n "$AppId/android.app.NativeActivity" | Out-Null
    Write-Host "restarted $AppId"
}
