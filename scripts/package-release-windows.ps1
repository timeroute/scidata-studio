# Package SciData Studio as a Windows Inno Setup installer (.exe).
$ErrorActionPreference = "Stop"

function Require-Env([string]$Name) {
  $val = [Environment]::GetEnvironmentVariable($Name)
  if ([string]::IsNullOrWhiteSpace($val)) {
    throw "Environment variable $Name is required"
  }
  return $val
}

$Asset = Require-Env "ASSET"
$Version = Require-Env "VERSION"
$Target = Require-Env "TARGET"

$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

$Exe = Join-Path $Root "target\$Target\release\scidata-studio.exe"
if (-not (Test-Path $Exe)) {
  throw "missing binary: $Exe"
}

$Stage = Join-Path $Root "dist\stage-$Asset"
$Dist = Join-Path $Root "dist"
New-Item -ItemType Directory -Force -Path $Dist | Out-Null
if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
New-Item -ItemType Directory -Force -Path $Stage | Out-Null

Copy-Item $Exe (Join-Path $Stage "scidata-studio.exe")
$IconIco = Join-Path $Root "resources\icons\scidata-studio.ico"
if (-not (Test-Path $IconIco)) {
  throw "missing icon: $IconIco"
}
Copy-Item $IconIco (Join-Path $Stage "scidata-studio.ico")
Copy-Item (Join-Path $Root "README.md") $Stage -ErrorAction SilentlyContinue
Copy-Item (Join-Path $Root "README.zh-CN.md") $Stage -ErrorAction SilentlyContinue
Copy-Item (Join-Path $Root "CHANGELOG.md") $Stage -ErrorAction SilentlyContinue
Copy-Item (Join-Path $Root "CHANGELOG.zh-CN.md") $Stage -ErrorAction SilentlyContinue

if ($env:VCPKG_PREFIX -and (Test-Path (Join-Path $env:VCPKG_PREFIX "bin"))) {
  Get-ChildItem (Join-Path $env:VCPKG_PREFIX "bin\*.dll") | Copy-Item -Destination $Stage
}
if ($env:VULKAN_SDK) {
  $vulkanDll = Join-Path $env:VULKAN_SDK "Bin\vulkan-1.dll"
  if (Test-Path $vulkanDll) {
    Copy-Item $vulkanDll $Stage -ErrorAction SilentlyContinue
  }
}

$WinArch = switch ($Asset) {
  "windows-x86_64" { "x64compatible" }
  "windows-aarch64" { "arm64" }
  default { throw "unsupported Windows asset: $Asset" }
}

$OutputBase = "scidata-studio-$Version-$Asset-setup"
$IssTpl = Join-Path $Root "packaging\windows\scidata-studio.iss.tpl"
$Iss = Join-Path $Dist "scidata-studio-$Asset.iss"
$IssText = Get-Content -Raw $IssTpl
$IssText = $IssText.Replace("__VERSION__", $Version)
$IssText = $IssText.Replace("__WIN_ARCH__", $WinArch)
$IssText = $IssText.Replace("__SOURCE_DIR__", $Stage)
$IssText = $IssText.Replace("__OUTPUT_DIR__", $Dist)
$IssText = $IssText.Replace("__OUTPUT_BASE__", $OutputBase)
$IssText = $IssText.Replace("__ICON_ICO__", $IconIco)
Set-Content -Path $Iss -Value $IssText -Encoding UTF8

$IsccCandidates = @(
  "${env:LOCALAPPDATA}\Programs\Inno Setup 6\ISCC.exe",
  "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
  "C:\Program Files\Inno Setup 6\ISCC.exe",
  "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
  "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
)
$Iscc = $IsccCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $Iscc) {
  throw "ISCC.exe (Inno Setup 6) not found"
}

& $Iscc $Iss
if ($LASTEXITCODE -ne 0) {
  throw "Inno Setup compilation failed with exit code $LASTEXITCODE"
}

$Setup = Join-Path $Dist "$OutputBase.exe"
if (-not (Test-Path $Setup)) {
  throw "expected installer missing: $Setup"
}

Get-ChildItem $Dist -Filter "*.exe" | Format-Table Name, Length
