# Engine boundary check: the engine must not know the game.
#
#   pwsh engine/tools/check-deps.ps1
#
# Fails (exit 1) when
#   (a) a package of the engine's workspace (engine/Cargo.toml) depends on a game's package
#       (m3-*, ac-*) or on anything by a path outside engine/, or
#   (b) a file under engine/ (except engine/vendor, target dirs and this script) mentions a game.
$ErrorActionPreference = 'Stop'

$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$engine = Join-Path $root 'engine'
$self = (Resolve-Path $PSCommandPath).Path
$problems = [System.Collections.Generic.List[string]]::new()

# --- (a) crate dependencies -------------------------------------------------------------
$manifests = @(Join-Path $engine 'Cargo.toml')
$engCrates = 0
foreach ($manifest in $manifests) {
    $json = & cargo metadata --format-version 1 --no-deps --manifest-path $manifest
    if ($LASTEXITCODE) { Write-Host "cargo metadata failed for $manifest"; exit 1 }
    # --no-deps lists the workspace members: the whole engine. Declared dependencies of all
    # kinds (normal, dev, build) are checked by name and, for path ones, by where they point.
    $meta = $json | ConvertFrom-Json
    foreach ($package in $meta.packages) {
        $engCrates++
        foreach ($dep in $package.dependencies) {
            $game = $dep.name -like 'm3-*' -or $dep.name -like 'ac-*'
            $outside = $dep.path -and -not ([string]$dep.path).StartsWith("$engine\", 'OrdinalIgnoreCase')
            if (-not ($game -or $outside)) { continue }
            $kind = if ($dep.kind) { $dep.kind } else { 'normal' }
            $problems.Add("dependency: $($package.name) -> $($dep.name) ($kind) in $manifest")
        }
    }
}

# --- (b) game words in engine files -----------------------------------------------------
$words = @('m3_', 'm3-', 'M3XR', 'com.m3duel', 'Match 3 Duel', 'M3Duel', 'Screen::Game', 'Screen::Menu',
    'async-coop', 'async_coop', 'AsyncCoop', 'Async Coop', 'ac-game', 'ac_game', 'ac-materials', 'ac_materials', 'ac-desktop')
$files = @()
if (Test-Path $engine) {
    $vendor = Join-Path $engine 'vendor'
    $files = Get-ChildItem $engine -File -Recurse -Force | Where-Object {
        $path = $_.FullName
        -not $path.StartsWith("$vendor\", 'OrdinalIgnoreCase') -and
        $path -notmatch '\\target\\' -and
        $path -ne $self
    }
}
foreach ($file in $files) {
    $hits = Select-String -LiteralPath $file.FullName -Pattern $words -SimpleMatch -CaseSensitive
    foreach ($hit in $hits) {
        # The pack manifest header is a frozen file format (it is hashed into every pack id).
        if ($hit.Line.Contains('"m3-pack 1')) { continue }
        $relative = $file.FullName.Substring($root.Length + 1)
        $problems.Add("word: ${relative}:$($hit.LineNumber): $($hit.Line.Trim())")
    }
}

# --- result -----------------------------------------------------------------------------
if ($problems.Count) {
    $problems | ForEach-Object { Write-Host $_ }
    Write-Host "check-deps: FAILED, $($problems.Count) problem(s) ($engCrates engine packages, $($files.Count) engine files)"
    exit 1
}
Write-Host "check-deps: OK ($engCrates engine packages, $($files.Count) engine files scanned)"
exit 0
