# Download prebuilt Windows x64 PDFium shared library from bblanchon/pdfium-binaries
# Usage (PowerShell): .\scripts\fetch-pdfium.ps1

$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
$OutDir = Join-Path $RootDir "src-tauri\resources\libs"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$Url = "https://github.com/bblanchon/pdfium-binaries/releases/latest/download/pdfium-win-x64.tgz"
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("pdfium_" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

try {
    $TgzPath = Join-Path $TmpDir "pdfium.tgz"
    Write-Host "[fetch-pdfium] Downloading $Url ..."
    Invoke-WebRequest -Uri $Url -OutFile $TgzPath -UseBasicParsing

    tar -xzf $TgzPath -C $TmpDir
    $DllSrc = Join-Path $TmpDir "bin\pdfium.dll"
    if (-not (Test-Path $DllSrc)) {
        throw "pdfium.dll not found inside downloaded archive."
    }
    $DllDst = Join-Path $OutDir "pdfium.dll"
    Copy-Item -Path $DllSrc -Destination $DllDst -Force
    Write-Host "[fetch-pdfium] Installed $DllDst"
}
finally {
    if (Test-Path $TmpDir) {
        Remove-Item -Path $TmpDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
