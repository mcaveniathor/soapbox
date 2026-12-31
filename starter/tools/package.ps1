# Put a release build and the files it needs in dist\windows, ready to upload:
#
#   cargo build --release
#   powershell -ExecutionPolicy Bypass -File tools\package.ps1 [-Source target\release]
#
# With -Server, the server program in dist\server-windows, after:
#
#   cargo build --release --bin server --no-default-features --features server
param([string]$Source = "target\release", [switch]$Server)
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")

$name = (Select-String -Path Cargo.toml -Pattern '^name = "(.*)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$program = if ($Server) { "server" } else { $name }
$exe = Join-Path $Source "$program.exe"
$list = Join-Path $Source "$name.package-files"
if ($Server) { $list = Join-Path $Source "$name.server.package-files" }
if (-not (Test-Path -LiteralPath $list)) { $list = Join-Path $Source "$name.files" }
if (-not ((Test-Path -LiteralPath $exe) -and (Test-Path -LiteralPath $list))) {
    throw "no build in $Source; see the top of this script"
}

$out = if ($Server) { "dist\server-windows" } else { "dist\windows" }
if (Test-Path -LiteralPath $out) { Remove-Item -LiteralPath $out -Recurse -Force }
New-Item -ItemType Directory -Path $out | Out-Null
Copy-Item -LiteralPath $exe -Destination $out
foreach ($file in Get-Content -LiteralPath $list -Encoding UTF8) {
    $target = Join-Path $out $file
    New-Item -ItemType Directory -Path (Split-Path -Parent $target) -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $Source $file) -Destination $target -Recurse
}

Write-Host "packaged ${out}:"
Get-ChildItem -LiteralPath $out
