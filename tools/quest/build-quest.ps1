# Builds a Meta Quest APK (arm64, OpenXR, hand tracking + controllers) from an XR workspace
# whose application crate is a `cdylib` loaded by Android's NativeActivity. Everything that
# names the application is a parameter; a game calls this from a wrapper of a few lines.
#
#   pwsh engine/tools/quest/build-quest.ps1 -Workspace my/xr/Cargo.toml -Package my-xr `
#       -AppId com.example.quest -AndroidManifest my/android/AndroidManifest.xml `
#       -Assets my/assets -Keystore my/android/debug.keystore -Out dist/My-quest.apk [-Install] [-Debug]
#
#   -Workspace        XR workspace manifest
#   -TargetDir        where the build, the APK staging dir and the NDK junction go (default:
#                     target/ next to the workspace manifest); games share one to build Bevy once
#   -Package          cargo package of the application library
#   -Library          library name inside lib<name>.so (default: -Package with '-' -> '_')
#   -AppId            Android package id (the `package` of the manifest); used by -Install
#   -AndroidManifest  the application's AndroidManifest.xml (see AndroidManifest.template.xml)
#   -Assets           directory packed as the APK asset root (Bevy's Android reader opens it)
#   -ExtraAssets      another directory added at the asset root (files kept out of the repository)
#   -NativeLibs       extra native libraries, <dir>/<abi>/*.so, one folder or several (default:
#                     libs/ next to this script - the Khronos OpenXR loader); '' for none (an
#                     app without XR)
#   -Dex              classes.dex for an application with Java code (its manifest then says
#                     android:hasCode="true"); none by default
#   -Abi              arm64-v8a (default, the headset) or x86_64 (an Android emulator)
#   -ApiLevel         Android API level the native code is linked for (default 29)
#   -Keystore         signing key store (created as a debug key when missing)
#   -Out              the APK to write
#   -Install          `adb install -r` on the connected headset, let it play sound (the
#                     headset sets the app op PLAY_AUDIO of an app installed so to `ignore`,
#                     which mutes it) and start the app
#   -Debug            cargo debug profile instead of release
#   -Fast             the `quest-dev` profile of the workspace (release without link-time
#                     optimisation, incremental): a quick build to try a change on the headset
#
# Needs: rustup target aarch64-linux-android, an Android SDK (build-tools + a platform),
# NDK and JDK. They are taken from ANDROID_HOME / ANDROID_NDK_HOME / JAVA_HOME when set,
# otherwise from a Unity editor with Android Build Support (it bundles all three).
param(
    [string]$Workspace,
    [string]$TargetDir,
    [string]$Package,
    [string]$Library,
    [string]$AppId,
    [string]$AndroidManifest,
    [string]$Assets,
    [string]$ExtraAssets,
    [string[]]$NativeLibs = @(Join-Path $PSScriptRoot 'libs'),
    [string]$Dex,
    [ValidateSet('arm64-v8a', 'x86_64')][string]$Abi = 'arm64-v8a',
    [int]$ApiLevel = 29,
    [string]$Keystore,
    [string]$Out,
    [switch]$Install,
    [switch]$Debug,
    [switch]$Fast
)
$ErrorActionPreference = 'Stop'

# (No [Parameter(Mandatory)]: it would make this an advanced script, where -Debug is taken.)
foreach ($name in 'Workspace', 'Package', 'AppId', 'AndroidManifest', 'Assets', 'Keystore', 'Out') {
    if (-not (Get-Variable $name -ValueOnly)) { throw "build-quest: -$name is required" }
}
if (-not $Library) { $Library = $Package.Replace('-', '_') }
$Workspace = (Resolve-Path $Workspace).Path
$target = if ($TargetDir) { $TargetDir } else { Join-Path (Split-Path $Workspace -Parent) 'target' }
New-Item -ItemType Directory -Force $target | Out-Null
$target = (Resolve-Path $target).Path
$apiLevel = $ApiLevel
$triple = if ($Abi -eq 'x86_64') { 'x86_64-linux-android' } else { 'aarch64-linux-android' }
$tripleEnv = $triple.Replace('-', '_')

function Find-UnityAndroid {
    Get-ChildItem 'C:\Program Files\Unity\Hub\Editor' -Directory -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending |
        ForEach-Object { Join-Path $_.FullName 'Editor\Data\PlaybackEngines\AndroidPlayer' } |
        Where-Object { Test-Path (Join-Path $_ 'NDK\source.properties') } |
        Select-Object -First 1
}

function Test-Tool([string]$path) { [bool]$path -and (Test-Path $path) }

$unity = Find-UnityAndroid
$sdk = @($env:ANDROID_HOME, $env:ANDROID_SDK_ROOT, "$env:LOCALAPPDATA\Android\Sdk", $(if ($unity) { "$unity\SDK" })) |
    Where-Object { Test-Tool $_ } | Select-Object -First 1
$ndk = @($env:ANDROID_NDK_HOME, $env:ANDROID_NDK_ROOT, $(if ($unity) { "$unity\NDK" })) |
    Where-Object { Test-Tool $_ } | Select-Object -First 1
if (-not $ndk -and $sdk -and (Test-Path "$sdk\ndk")) {
    $ndk = (Get-ChildItem "$sdk\ndk" -Directory | Sort-Object Name -Descending | Select-Object -First 1).FullName
}
# apksigner needs a JDK; the one bundled with Unity is known to work with these build-tools.
$jdk = @($(if ($unity) { "$unity\OpenJDK" }), $env:JAVA_HOME) |
    Where-Object { Test-Tool $_ } | Select-Object -First 1
if (-not $sdk) { throw 'Android SDK not found: set ANDROID_HOME' }
if (-not $ndk) { throw 'Android NDK not found: set ANDROID_NDK_HOME' }
if (-not $jdk) { throw 'JDK not found: set JAVA_HOME' }

$buildTools = (Get-ChildItem "$sdk\build-tools" -Directory | Sort-Object Name -Descending | Select-Object -First 1).FullName
$platformJar = (Get-ChildItem "$sdk\platforms" -Directory | Sort-Object Name -Descending | Select-Object -First 1).FullName + '\android.jar'
Write-Host "SDK  $sdk`nNDK  $ndk`nJDK  $jdk"

# cc-rs and the linker wrappers break on spaces ("Program Files"): go through a junction.
if ($ndk -match ' ') {
    $junction = Join-Path $target 'ndk'
    New-Item -ItemType Directory -Force (Split-Path $junction) | Out-Null
    if (-not (Test-Path $junction)) { New-Item -ItemType Junction -Path $junction -Target $ndk | Out-Null }
    $ndk = $junction
}
$toolchain = "$ndk\toolchains\llvm\prebuilt\windows-x86_64\bin"
$clang = "$toolchain\$triple$apiLevel-clang.cmd"

# --- 1. native library ------------------------------------------------------------------
Set-Item "env:CARGO_TARGET_$($tripleEnv.ToUpper())_LINKER" $clang
Set-Item "env:CC_$tripleEnv" $clang
Set-Item "env:CXX_$tripleEnv" "$toolchain\$triple$apiLevel-clang++.cmd"
Set-Item "env:AR_$tripleEnv" "$toolchain\llvm-ar.exe"
$env:ANDROID_NDK_HOME = $ndk
$env:ANDROID_NDK_ROOT = $ndk

$clock = [System.Diagnostics.Stopwatch]::StartNew()
$profile = if ($Debug) { 'debug' } elseif ($Fast) { 'quest-dev' } else { 'release' }
$cargoArgs = @('build', '--manifest-path', $Workspace, '--target-dir', $target, '-p', $Package, '--lib', '--target', $triple)
if ($Debug) { } elseif ($Fast) { $cargoArgs += '--profile', 'quest-dev' } else { $cargoArgs += '--release' }
& cargo @cargoArgs
if ($LASTEXITCODE) { throw 'cargo build failed' }
Write-Host ("cargo    {0:N0} s" -f $clock.Elapsed.TotalSeconds); $clock.Restart()
$soName = "lib$Library.so"
$so = "$target\$triple\$profile\$soName"

# --- 2. APK contents --------------------------------------------------------------------
$stage = "$target\apk"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
$libDir = "$stage\lib\$Abi"
New-Item -ItemType Directory -Force $libDir | Out-Null
& "$toolchain\llvm-strip.exe" --strip-unneeded -o "$libDir\$soName" $so
if ($LASTEXITCODE) { throw 'strip failed' }
foreach ($libs in $NativeLibs | Where-Object { $_ -and (Test-Path "$_\$Abi") }) { Copy-Item "$libs\$Abi\*.so" $libDir }
# C++ dependencies (basis-universal and meshopt, via Jackdaw's runtime) link the NDK's shared
# C++ library, which the APK has to carry itself.
$needed = & "$toolchain\llvm-readelf.exe" -d "$libDir\$soName"
if ($needed -match 'libc\+\+_shared\.so') {
    Copy-Item "$ndk\toolchains\llvm\prebuilt\windows-x86_64\sysroot\usr\lib\$triple\libc++_shared.so" $libDir
}

$unaligned = "$stage\unaligned.apk"
& "$buildTools\aapt2.exe" link -o $unaligned --manifest $AndroidManifest -I $platformJar
if ($LASTEXITCODE) { throw 'aapt2 failed' }

Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::Open($unaligned, 'Update')
try {
    foreach ($file in Get-ChildItem $libDir -File) {
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $zip, $file.FullName, "lib/$Abi/$($file.Name)", 'Optimal') | Out-Null
    }
    if ($Dex) {
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $zip, (Resolve-Path $Dex).Path, 'classes.dex', 'Optimal') | Out-Null
    }
    # Assets go to the APK asset root: Bevy's Android reader opens paths relative to it.
    # (Added here and not with "aapt2 -A", which writes backslash entry names on Windows.)
    foreach ($root in @($Assets, $ExtraAssets) | Where-Object { $_ }) {
        $assetRoot = (Resolve-Path $root).Path
        foreach ($file in Get-ChildItem $assetRoot -File -Recurse) {
            $name = 'assets/' + $file.FullName.Substring($assetRoot.Length + 1).Replace('\', '/')
            [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $file.FullName, $name, 'Optimal') | Out-Null
        }
    }
} finally { $zip.Dispose() }

Write-Host ("package  {0:N0} s" -f $clock.Elapsed.TotalSeconds); $clock.Restart()
# --- 3. align + sign --------------------------------------------------------------------
New-Item -ItemType Directory -Force (Split-Path $Out -Parent) | Out-Null
$apk = [System.IO.Path]::GetFullPath($Out)
& "$buildTools\zipalign.exe" -f -p 4 $unaligned $apk
if ($LASTEXITCODE) { throw 'zipalign failed' }

$env:JAVA_HOME = $jdk
$env:PATH = "$jdk\bin;$env:PATH"
if (-not (Test-Path $Keystore)) {
    & "$jdk\bin\keytool.exe" -genkeypair -keystore $Keystore -storepass android -keypass android `
        -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -dname 'CN=Android Debug,O=Android,C=US'
    if ($LASTEXITCODE) { throw 'keytool failed' }
}
& "$buildTools\apksigner.bat" sign --ks $Keystore --ks-pass pass:android --key-pass pass:android `
    --ks-key-alias androiddebugkey $apk
if ($LASTEXITCODE) { throw 'apksigner failed' }
& "$buildTools\apksigner.bat" verify $apk
if ($LASTEXITCODE) { throw 'APK signature did not verify' }
Remove-Item "$apk.idsig" -ErrorAction SilentlyContinue

Write-Host ("sign     {0:N0} s" -f $clock.Elapsed.TotalSeconds)
Write-Host ("APK  {0}  ({1:N1} MB)" -f $apk, ((Get-Item $apk).Length / 1MB))

if ($Install) {
    & "$sdk\platform-tools\adb.exe" install -r $apk
    if ($LASTEXITCODE) { throw 'adb install failed' }
    & "$sdk\platform-tools\adb.exe" shell appops set $AppId PLAY_AUDIO allow
    & "$sdk\platform-tools\adb.exe" shell am start -n "$AppId/android.app.NativeActivity"
}
