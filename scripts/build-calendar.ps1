# Build the two standalone calendar crates into the paths used by setup-calendar.ps1.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
foreach ($name in @('calendar-backend', 'calendar-sync')) {
    $dir = Join-Path $root "tools\calendar\$name"
    Write-Host "Building $name"
    Push-Location $dir
    try {
        cargo build --release --locked --target-dir "$dir\target"
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed for $name" }
    } finally { Pop-Location }
    if (!(Test-Path "$dir\target\release\$name.exe" -PathType Leaf)) {
        throw "Missing calendar executable: $name"
    }
}
