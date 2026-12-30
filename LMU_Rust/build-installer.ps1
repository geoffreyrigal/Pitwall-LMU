# Fabrique dist\PitwallSetup.exe en une commande :
#   powershell -ExecutionPolicy Bypass -File .\build-installer.ps1
# 1. compile pitwall.exe (site intégré) ; 2. télécharge cloudflared.exe s'il
# manque ; 3. récupère le plugin rF2 de ton jeu ; 4. installe Inno Setup s'il
# manque ; 5. compile l'installateur.
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

Write-Host "1/5 Compilation de pitwall.exe..." -ForegroundColor Cyan
cargo build --release --bin pitwall
if ($LASTEXITCODE -ne 0) { throw "La compilation a échoué" }

$cloudflared = Join-Path $PSScriptRoot "installer\cloudflared.exe"
if (-not (Test-Path $cloudflared)) {
    Write-Host "2/5 Téléchargement de cloudflared..." -ForegroundColor Cyan
    $url = "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-windows-amd64.exe"
    Invoke-WebRequest -Uri $url -OutFile $cloudflared -UseBasicParsing
} else {
    Write-Host "2/5 cloudflared déjà présent (supprime installer\cloudflared.exe pour le mettre à jour)" -ForegroundColor Cyan
}

# Plugin de mémoire partagée rF2 : copié depuis le jeu installé sur ce PC
# (Pitwall l'installera dans le jeu de ceux qui ne l'ont pas)
$plugin = Join-Path $PSScriptRoot "installer\rFactor2SharedMemoryMapPlugin64.dll"
if (-not (Test-Path $plugin)) {
    Write-Host "3/5 Recherche du plugin rF2 dans Le Mans Ultimate..." -ForegroundColor Cyan
    $steam = (Get-ItemProperty -Path "HKCU:\Software\Valve\Steam" -Name SteamPath -ErrorAction SilentlyContinue).SteamPath
    $bibliotheques = @()
    if ($steam) {
        $bibliotheques += $steam
        $vdf = Join-Path $steam "steamapps\libraryfolders.vdf"
        if (Test-Path $vdf) {
            $bibliotheques += Select-String -Path $vdf -Pattern '"path"\s+"(.+)"' |
                ForEach-Object { $_.Matches[0].Groups[1].Value -replace '\\\\', '\' }
        }
    }
    $source = $bibliotheques |
        ForEach-Object { Join-Path $_ "steamapps\common\Le Mans Ultimate\Plugins\rFactor2SharedMemoryMapPlugin64.dll" } |
        Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $source) {
        throw "rFactor2SharedMemoryMapPlugin64.dll introuvable dans Le Mans Ultimate\Plugins : copie-le à la main dans installer\"
    }
    Copy-Item $source $plugin
    Write-Host "    copié depuis $source"
} else {
    Write-Host "3/5 Plugin rF2 déjà présent (installer\rFactor2SharedMemoryMapPlugin64.dll)" -ForegroundColor Cyan
}

function Find-Iscc {
    $candidats = @(
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    )
    $candidats | Where-Object { Test-Path $_ } | Select-Object -First 1
}
$iscc = Find-Iscc
if (-not $iscc) {
    Write-Host "4/5 Installation d'Inno Setup..." -ForegroundColor Cyan
    winget install --id JRSoftware.InnoSetup -e --accept-source-agreements --accept-package-agreements
    $iscc = Find-Iscc
    if (-not $iscc) { throw "ISCC.exe introuvable après l'installation d'Inno Setup" }
} else {
    Write-Host "4/5 Inno Setup déjà installé" -ForegroundColor Cyan
}

Write-Host "5/5 Fabrication de l'installateur..." -ForegroundColor Cyan
& $iscc "installer\pitwall.iss"
if ($LASTEXITCODE -ne 0) { throw "Inno Setup a échoué" }

Write-Host "`nTerminé : $PSScriptRoot\dist\PitwallSetup.exe" -ForegroundColor Green
