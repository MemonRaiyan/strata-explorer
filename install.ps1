# Strata Explorer — One-Line Windows Installer (No Git / No Clone / No Rust Required)
# Usage:
#   irm https://raw.githubusercontent.com/MemonRaiyan/strata-explorer/main/install.ps1 | iex
#
# Optional parameters (if downloaded and run locally):
#   .\install.ps1 -Portable      # Download portable single .exe to %LOCALAPPDATA%\Programs\Strata Explorer
#   .\install.ps1 -NoLaunch      # Install without launching immediately

param(
    [string]$Repo = "MemonRaiyan/strata-explorer",
    [switch]$Portable,
    [switch]$NoLaunch
)

$ErrorActionPreference = "Stop"

Write-Host ""
Write-Host "========================================" -ForegroundColor Cyan
Write-Host "   Strata Explorer — One-Click Setup    " -ForegroundColor Cyan
Write-Host "========================================" -ForegroundColor Cyan
Write-Host "Fetching latest release from github.com/$Repo ..." -ForegroundColor Gray

$headers = @{ "User-Agent" = "StrataExplorer-Installer" }
$apiUrl = "https://api.github.com/repos/$Repo/releases/latest"

try {
    $release = Invoke-RestMethod -Uri $apiUrl -Headers $headers -UseBasicParsing
} catch {
    Write-Host "Could not fetch latest release from $apiUrl." -ForegroundColor Red
    Write-Host "Make sure a GitHub Release has been published first." -ForegroundColor Yellow
    exit 1
}

$version = $release.tag_name
Write-Host "Latest version: $version" -ForegroundColor Green

if ($Portable) {
    $asset = $release.assets | Where-Object { $_.name -match "Portable|portable" -and $_.name -like "*.exe" } | Select-Object -First 1
    if (-not $asset) {
        Write-Host "No portable .exe asset found in release $version." -ForegroundColor Red
        exit 1
    }
    $installDir = Join-Path $env:LOCALAPPDATA "Programs\Strata Explorer"
    New-Item -ItemType Directory -Force -Path $installDir | Out-Null
    $exePath = Join-Path $installDir "strata-explorer.exe"
    Write-Host "Downloading $($asset.name) ..." -ForegroundColor Gray
    Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $exePath -UseBasicParsing

    Write-Host "Installed portable build to: $exePath" -ForegroundColor Green
    if (-not $NoLaunch) {
        Start-Process -FilePath $exePath
    }
} else {
    $asset = $release.assets | Where-Object { $_.name -match "Setup" -and $_.name -like "*.exe" } | Select-Object -First 1
    if (-not $asset) {
        Write-Host "Setup installer not found — falling back to portable .exe..." -ForegroundColor Yellow
        $asset = $release.assets | Where-Object { $_.name -like "*.exe" } | Select-Object -First 1
    }
    if (-not $asset) {
        Write-Host "No Windows .exe found in release $version." -ForegroundColor Red
        exit 1
    }

    $tmpPath = Join-Path $env:TEMP $asset.name
    Write-Host "Downloading $($asset.name) ..." -ForegroundColor Gray
    Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $tmpPath -UseBasicParsing

    if ($asset.name -match "Setup") {
        Write-Host "Running one-click installer (no admin required)..." -ForegroundColor Gray
        $args = @("/SILENT", "/NORESTART", "/MERGETASKS=desktopicon")
        $proc = Start-Process -FilePath $tmpPath -ArgumentList $args -Wait -PassThru
        Remove-Item -Path $tmpPath -Force -ErrorAction SilentlyContinue

        if ($proc.ExitCode -ne 0) {
            Write-Host "Installer exited with code $($proc.ExitCode)." -ForegroundColor Red
            exit $proc.ExitCode
        }
        $exePath = Join-Path $env:LOCALAPPDATA "Programs\Strata Explorer\strata-explorer.exe"
        Write-Host "Successfully installed Strata Explorer $version!" -ForegroundColor Green
        Write-Host "Location: $exePath" -ForegroundColor Gray
        if (-not $NoLaunch -and (Test-Path $exePath)) {
            Start-Process -FilePath $exePath
        }
    } else {
        $installDir = Join-Path $env:LOCALAPPDATA "Programs\Strata Explorer"
        New-Item -ItemType Directory -Force -Path $installDir | Out-Null
        $exePath = Join-Path $installDir "strata-explorer.exe"
        Move-Item -Path $tmpPath -Destination $exePath -Force
        Write-Host "Installed portable build to: $exePath" -ForegroundColor Green
        if (-not $NoLaunch) {
            Start-Process -FilePath $exePath
        }
    }
}
