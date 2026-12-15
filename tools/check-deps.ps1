# Boundary check of the engine: it depends on nothing of the editor or a game.
#
#   pwsh engine/tools/check-deps.ps1
#
# Fails (exit 1) when a package of the engine's workspace (Cargo.toml) depends on anything by a
# path outside the engine, or when a package outside closed/ depends on one inside it (closed/ is
# not under the engine's licence). A game checks that the engine does not name it with
# `fauri check-names` (its `names` in project.ron).
$ErrorActionPreference = 'Stop'

$engine = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$sep = [IO.Path]::DirectorySeparatorChar
$closed = (Join-Path $engine 'closed') + $sep
$manifest = Join-Path $engine 'Cargo.toml'
$problems = [System.Collections.Generic.List[string]]::new()

$json = & cargo metadata --format-version 1 --no-deps --manifest-path $manifest
if ($LASTEXITCODE) { Write-Host "cargo metadata failed for $manifest"; exit 1 }
# --no-deps lists the workspace members with the dependencies they declare, of all kinds.
$meta = $json | ConvertFrom-Json
foreach ($package in $meta.packages) {
    $open = -not ([string]$package.manifest_path).StartsWith($closed, 'OrdinalIgnoreCase')
    foreach ($dep in $package.dependencies) {
        if (-not $dep.path) { continue }
        $path = [string]$dep.path
        $kind = if ($dep.kind) { $dep.kind } else { 'normal' }
        if (-not $path.StartsWith("$engine$sep", 'OrdinalIgnoreCase')) {
            $problems.Add("outside the engine: $($package.name) -> $($dep.name) ($kind) at $path")
        } elseif ($open -and "$path$sep".StartsWith($closed, 'OrdinalIgnoreCase')) {
            $problems.Add("open depends on closed: $($package.name) -> $($dep.name) ($kind)")
        }
    }
}

if ($problems.Count) {
    $problems | ForEach-Object { Write-Host $_ }
    Write-Host "check-deps: FAILED, $($problems.Count) problem(s) ($($meta.packages.Count) engine packages)"
    exit 1
}
Write-Host "check-deps: OK ($($meta.packages.Count) engine packages)"
exit 0
