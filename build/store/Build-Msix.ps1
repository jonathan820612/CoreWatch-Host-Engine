<#
.SYNOPSIS
    Builds a Microsoft Store-ready MSIX package for RustCoreWatch (x64).
    Uses the official Microsoft Partner Center identity:
      Name:      CoreWatch.RustCoreWatch
      Publisher: CN=2295FD1F-8FD6-46D0-88DD-4673418EBBBD

.DESCRIPTION
    Stages RustCoreWatch.exe, pawnio\ blobs, generated Store visual tile PNGs
    (44x44, 50x50, 150x150, 310x150), and AppxManifest.xml, then compiles the
    .msix archive via Windows SDK MakeAppx.exe.
    Microsoft Partner Center automatically signs uploaded .msix packages for Store
    distribution; pass -Sign to additionally sign locally via Sign-ReleaseFile.ps1
    for sideload testing.

.EXAMPLE
    .\build\store\Build-Msix.ps1
    .\build\store\Build-Msix.ps1 -SkipBuild
    .\build\store\Build-Msix.ps1 -Sign
#>
[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [switch]$Sign,
    [string]$OutputDir
)

$ErrorActionPreference = "Stop"
$BuildStartedAt = Get-Date

$StoreDir    = $PSScriptRoot
$BuildDir    = Split-Path -Parent $StoreDir
$ProjectRoot = Split-Path -Parent $BuildDir

# 1. Read canonical SemVer from Cargo.toml and map to 4-part MSIX version (Major.Minor.Patch.0)
$cargoRaw = Get-Content -LiteralPath (Join-Path $ProjectRoot "Cargo.toml") -Raw
if ($cargoRaw -notmatch '(?m)^version\s*=\s*"(\d+)\.(\d+)\.(\d+)') {
    throw "Could not parse numeric version from Cargo.toml."
}
$AppVersion  = "$($Matches[1]).$($Matches[2]).$($Matches[3])"
$MsixVersion = "$AppVersion.0"

# 2. Locate Windows SDK MakeAppx.exe
$makeAppx = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\makeappx.exe" -ErrorAction SilentlyContinue |
    Sort-Object FullName -Descending | Select-Object -First 1
if (-not $makeAppx) {
    throw "Windows 10/11 SDK MakeAppx.exe not found. Install the Windows SDK (Desktop C++ / App Certification Kit)."
}

# 3. Build optimized release binary if needed
$exePath = Join-Path $ProjectRoot "target\release\RustCoreWatch.exe"
if (-not $SkipBuild) {
    Write-Host "[1/4] Building RustCoreWatch v$AppVersion release binary..." -ForegroundColor Cyan
    Push-Location $ProjectRoot
    try {
        & cargo build --locked --release --bin RustCoreWatch
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}
if (-not (Test-Path -LiteralPath $exePath -PathType Leaf)) {
    throw "Release binary not found at $exePath. Run without -SkipBuild first."
}

# 4. Prepare staging directory
if (-not $OutputDir) {
    $OutputDir = Join-Path $ProjectRoot "dist\store"
}
New-Item -ItemType Directory -Path $OutputDir -Force | Out-Null
$stageDir  = Join-Path $OutputDir "stage-$AppVersion"
$assetsDir = Join-Path $stageDir "Assets"
if (Test-Path -LiteralPath $stageDir) {
    Remove-Item -LiteralPath $stageDir -Recurse -Force
}
New-Item -ItemType Directory -Path $assetsDir -Force | Out-Null

Write-Host "[2/4] Staging binaries, PawnIO modules, and Store tile assets..." -ForegroundColor Cyan
Copy-Item -LiteralPath $exePath -Destination (Join-Path $stageDir "RustCoreWatch.exe") -Force
$pawnioSrc = Join-Path $ProjectRoot "assets\pawnio"
if (Test-Path -LiteralPath $pawnioSrc -PathType Container) {
    Copy-Item -LiteralPath $pawnioSrc -Destination (Join-Path $stageDir "pawnio") -Recurse -Force
}

# Generate crisp Store visual assets from images\Icon.png via System.Drawing
Add-Type -AssemblyName System.Drawing
$iconSrc = Join-Path $ProjectRoot "images\Icon.png"
if (-not (Test-Path -LiteralPath $iconSrc -PathType Leaf)) {
    throw "Source icon missing at $iconSrc"
}

function New-StoreTile {
    param([string]$SourcePath, [string]$DestPath, [int]$Width, [int]$Height, [int]$PadPct = 12)
    $src = [System.Drawing.Image]::FromFile($SourcePath)
    try {
        $bmp = New-Object System.Drawing.Bitmap($Width, $Height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        try {
            $g = [System.Drawing.Graphics]::FromImage($bmp)
            try {
                $g.Clear([System.Drawing.Color]::Transparent)
                $g.InterpolationMode  = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                $g.SmoothingMode      = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
                $g.PixelOffsetMode    = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
                $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
                $innerH = [int][Math]::Round($Height * (100 - 2 * $PadPct) / 100.0)
                $innerW = [int][Math]::Round($Width * (100 - 2 * $PadPct) / 100.0)
                $size   = [Math]::Min($innerW, $innerH)
                $x      = [int][Math]::Floor(($Width - $size) / 2.0)
                $y      = [int][Math]::Floor(($Height - $size) / 2.0)
                $g.DrawImage($src, $x, $y, $size, $size)
            } finally { $g.Dispose() }
            $bmp.Save($DestPath, [System.Drawing.Imaging.ImageFormat]::Png)
        } finally { $bmp.Dispose() }
    } finally { $src.Dispose() }
}

New-StoreTile -SourcePath $iconSrc -DestPath (Join-Path $assetsDir "StoreLogo.png")       -Width 50  -Height 50  -PadPct 6
New-StoreTile -SourcePath $iconSrc -DestPath (Join-Path $assetsDir "Square44x44Logo.png") -Width 44  -Height 44  -PadPct 6
New-StoreTile -SourcePath $iconSrc -DestPath (Join-Path $assetsDir "Square150x150Logo.png") -Width 150 -Height 150 -PadPct 14
New-StoreTile -SourcePath $iconSrc -DestPath (Join-Path $assetsDir "Wide310x150Logo.png") -Width 310 -Height 150 -PadPct 14

# 5. Write Microsoft Store AppxManifest.xml
$manifestXml = @"
<?xml version="1.0" encoding="utf-8"?>
<Package
  xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  IgnorableNamespaces="uap rescap">

  <Identity
    Name="CoreWatch.RustCoreWatch"
    Publisher="CN=2295FD1F-8FD6-46D0-88DD-4673418EBBBD"
    Version="$MsixVersion"
    ProcessorArchitecture="x64" />

  <Properties>
    <DisplayName>RustCoreWatch</DisplayName>
    <PublisherDisplayName>CoreWatch</PublisherDisplayName>
    <Logo>Assets\StoreLogo.png</Logo>
  </Properties>

  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.17763.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>

  <Resources>
    <Resource Language="en-us" />
  </Resources>

  <Applications>
    <Application
      Id="RustCoreWatch"
      Executable="RustCoreWatch.exe"
      EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements
        DisplayName="RustCoreWatch"
        Description="Native Windows 10/11 hardware telemetry, thermal &amp; fan lab, standalone RGB studio, Gamepad diagnostics, and developer workbench."
        BackgroundColor="transparent"
        Square150x150Logo="Assets\Square150x150Logo.png"
        Square44x44Logo="Assets\Square44x44Logo.png">
        <uap:DefaultTile Wide310x150Logo="Assets\Wide310x150Logo.png" ShortName="RustCoreWatch" />
      </uap:VisualElements>
    </Application>
  </Applications>

  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
  </Capabilities>
</Package>
"@
[System.IO.File]::WriteAllText((Join-Path $stageDir "AppxManifest.xml"), $manifestXml, [System.Text.UTF8Encoding]::new($false))

# 6. Pack MSIX via MakeAppx.exe
$msixPath = Join-Path $OutputDir "RustCoreWatch-$AppVersion-x64.msix"
if (Test-Path -LiteralPath $msixPath) {
    Remove-Item -LiteralPath $msixPath -Force
}
Write-Host "[3/4] Packing MSIX via $($makeAppx.FullName)..." -ForegroundColor Cyan
& $makeAppx.FullName pack /d $stageDir /p $msixPath /o
if ($LASTEXITCODE -ne 0) {
    throw "MakeAppx pack failed with exit code $LASTEXITCODE"
}

if ($Sign) {
    $signScript = Join-Path $BuildDir "Sign-ReleaseFile.ps1"
    Write-Host "[4/4] Signing MSIX via $signScript..." -ForegroundColor Cyan
    & $signScript -Path $msixPath
} else {
    Write-Host "[4/4] MSIX packaged unsigned (ready for Microsoft Partner Center Store upload, which re-signs automatically)." -ForegroundColor Green
}

$auditScript = Join-Path $BuildDir "Test-DefenderAudit.ps1"
if (Test-Path -LiteralPath $auditScript) {
    & $auditScript -Paths @($msixPath) -ProjectRoot $ProjectRoot -Since $BuildStartedAt
}

$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $msixPath).Hash.ToLower()
$sizeMb = [Math]::Round((Get-Item -LiteralPath $msixPath).Length / 1MB, 2)
Write-Host ""
Write-Host "=================================================================" -ForegroundColor Green
Write-Host "  RustCoreWatch v$AppVersion Microsoft Store MSIX Ready!" -ForegroundColor Green
Write-Host "  File:   $msixPath ($sizeMb MB)" -ForegroundColor Green
Write-Host "  SHA256: $hash" -ForegroundColor Green
Write-Host "=================================================================" -ForegroundColor Green
