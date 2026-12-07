param(
    [string]$Version = "1.0.0",
    [string]$Toolchain = ""
)

$ErrorActionPreference = "Stop"
$env:Path = "$env:USERPROFILE\.cargo\bin;" + $env:Path

$cargoPrefix = @()
if ($Toolchain -ne "") {
    $cargoPrefix = @("+$Toolchain")
}

Write-Host "==> Generating multi-size icon..." -ForegroundColor Cyan
powershell -ExecutionPolicy Bypass -File .\assets\generate_icon.ps1

Write-Host "==> Running unit tests..." -ForegroundColor Cyan
& cargo @cargoPrefix test
if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }

Write-Host "==> Building release binary..." -ForegroundColor Cyan
& cargo @cargoPrefix build --release
if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }

$distDir = Join-Path $PSScriptRoot "dist"
New-Item -ItemType Directory -Force -Path $distDir | Out-Null

$exePath = Join-Path $PSScriptRoot "target\release\GlassDo.exe"
$portableZip = Join-Path $distDir "GlassDo-v$Version-portable-x64.zip"
if (Test-Path $portableZip) { Remove-Item $portableZip -Force }

Write-Host "==> Packaging portable zip..." -ForegroundColor Cyan
$stageDir = Join-Path $distDir "_portable_stage"
if (Test-Path $stageDir) { Remove-Item $stageDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $stageDir | Out-Null
Copy-Item $exePath $stageDir
Copy-Item (Join-Path $PSScriptRoot "LICENSE") $stageDir -ErrorAction SilentlyContinue
Copy-Item (Join-Path $PSScriptRoot "README.md") $stageDir -ErrorAction SilentlyContinue
Compress-Archive -Path "$stageDir\*" -DestinationPath $portableZip
Remove-Item $stageDir -Recurse -Force

$iscc = @(
    "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
    "C:\Program Files\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1

if ($iscc) {
    Write-Host "==> Building Inno Setup installer..." -ForegroundColor Cyan
    & $iscc "/DMyAppVersion=$Version" (Join-Path $PSScriptRoot "installer\glassdo.iss")
    if ($LASTEXITCODE -ne 0) { throw "ISCC failed" }
} else {
    Write-Warning "Inno Setup 6 (ISCC.exe) not found locally; skipping .exe installer build."
}

Write-Host "==> Generating SHA256 checksums..." -ForegroundColor Cyan
$checksumFile = Join-Path $distDir "SHA256SUMS.txt"
Get-ChildItem $distDir -File | Where-Object { $_.Name -ne "SHA256SUMS.txt" } | ForEach-Object {
    $hash = (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $($_.Name)"
} | Set-Content -Path $checksumFile -Encoding UTF8

Write-Host "==> Build & package complete! Outputs in $distDir" -ForegroundColor Green
Get-ChildItem $distDir | Select-Object Name, Length
