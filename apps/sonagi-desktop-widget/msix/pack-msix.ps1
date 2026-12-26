param(
  [string]$ExePath = "",
  [string]$OutputDir = "",
  [string]$Version = "0.2.0.0"
)

$ErrorActionPreference = 'Stop'

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$widgetRoot = Split-Path -Parent $scriptDir

if ([string]::IsNullOrWhiteSpace($ExePath)) {
  $ExePath = Join-Path $widgetRoot 'src-tauri\target\release\sonagi-desktop-widget.exe'
}
if ([string]::IsNullOrWhiteSpace($OutputDir)) {
  $OutputDir = Join-Path $scriptDir 'out'
}

$manifestPath = Join-Path $scriptDir 'AppxManifest.xml'
$assetsDir = Join-Path $scriptDir 'Assets'

$requiredAssets = @(
  'StoreLogo.png',
  'Square44x44Logo.png',
  'Square150x150Logo.png',
  'Wide310x150Logo.png',
  'SplashScreen.png'
)

if (-not (Test-Path -LiteralPath $manifestPath)) {
  throw "AppxManifest.xml not found: $manifestPath"
}
if (-not (Test-Path -LiteralPath $ExePath)) {
  throw "Executable not found: $ExePath"
}
foreach ($asset in $requiredAssets) {
  $assetPath = Join-Path $assetsDir $asset
  if (-not (Test-Path -LiteralPath $assetPath)) {
    throw "Required MSIX asset not found: $assetPath"
  }
}

# Verify AppxManifest.xml is well-formed and matches requested version.
[xml]$manifest = Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8
$manifestVersion = $manifest.Package.Identity.Version
if ($manifestVersion -ne $Version) {
  throw "AppxManifest.xml Version ($manifestVersion) does not match expected Version ($Version)"
}

# Locate newest x64 makeappx.exe from the Windows SDK.
$sdkBinRoot = 'C:\Program Files (x86)\Windows Kits\10\bin'
if (-not (Test-Path -LiteralPath $sdkBinRoot)) {
  throw "Windows SDK bin directory not found: $sdkBinRoot"
}

$candidates = Get-ChildItem -Path $sdkBinRoot -Directory | ForEach-Object {
  $parsedVersion = $null
  if ([version]::TryParse($_.Name, [ref]$parsedVersion)) {
    $toolPath = Join-Path $_.FullName 'x64\makeappx.exe'
    if (Test-Path -LiteralPath $toolPath) {
      [PSCustomObject]@{
        Version = $parsedVersion
        Path = $toolPath
      }
    }
  }
} | Sort-Object -Property Version -Descending

if (-not $candidates -or @($candidates).Count -eq 0) {
  throw "makeappx.exe not found under $sdkBinRoot\*\x64\"
}

$makeAppx = @($candidates)[0].Path
Write-Host "Using makeappx.exe: $makeAppx"

New-Item -ItemType Directory -Path $OutputDir -Force | Out-Null
$outMsix = Join-Path $OutputDir "sonagi-desktop-widget-$Version-x64.msix"

$tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("sonagi-msix-" + [guid]::NewGuid().ToString('N'))
$stageDir = Join-Path $tempRoot 'stage'
$verifyDir = Join-Path $tempRoot 'verify'

try {
  New-Item -ItemType Directory -Path (Join-Path $stageDir 'Assets') -Force | Out-Null
  Copy-Item -LiteralPath $manifestPath -Destination (Join-Path $stageDir 'AppxManifest.xml') -Force
  Copy-Item -LiteralPath $ExePath -Destination (Join-Path $stageDir 'sonagi-desktop-widget.exe') -Force
  foreach ($asset in $requiredAssets) {
    Copy-Item -LiteralPath (Join-Path $assetsDir $asset) -Destination (Join-Path $stageDir "Assets\$asset") -Force
  }

  & $makeAppx pack /v /d $stageDir /p $outMsix /o
  if ($LASTEXITCODE -ne 0) {
    throw "makeappx pack failed with exit code $LASTEXITCODE"
  }

  if (-not (Test-Path -LiteralPath $outMsix)) {
    throw "MSIX output file was not created: $outMsix"
  }
  $msixSize = (Get-Item -LiteralPath $outMsix).Length
  if ($msixSize -le 0) {
    throw "MSIX output file is empty: $outMsix"
  }
  Write-Host "Packed MSIX: $outMsix ($msixSize bytes)"

  New-Item -ItemType Directory -Path $verifyDir -Force | Out-Null
  & $makeAppx unpack /v /p $outMsix /d $verifyDir /o
  if ($LASTEXITCODE -ne 0) {
    throw "makeappx unpack verification failed with exit code $LASTEXITCODE"
  }

  $expectedEntries = @(
    'AppxManifest.xml',
    'sonagi-desktop-widget.exe'
  ) + ($requiredAssets | ForEach-Object { "Assets\$_" })

  foreach ($entry in $expectedEntries) {
    $verifiedPath = Join-Path $verifyDir $entry
    if (-not (Test-Path -LiteralPath $verifiedPath)) {
      throw "MSIX verification failed: missing entry $entry"
    }
    if ((Get-Item -LiteralPath $verifiedPath).Length -le 0) {
      throw "MSIX verification failed: empty entry $entry"
    }
  }

  Write-Host "MSIX verification passed: all $($expectedEntries.Count) required entries present."
} finally {
  if (Test-Path -LiteralPath $tempRoot) {
    Remove-Item -Recurse -Force -LiteralPath $tempRoot
  }
}
