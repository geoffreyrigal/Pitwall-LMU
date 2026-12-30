# Désinstalle Pitwall LMU :
#   powershell -ExecutionPolicy Bypass -File .\uninstall-pitwall.ps1
# Options :
#   -RemoveSettings  supprime aussi %APPDATA%\Pitwall (mot de passe + jeton du tunnel)
#   -KeepSettings    garde les réglages sans poser la question
param(
    [switch]$RemoveSettings,
    [switch]$KeepSettings
)
$ErrorActionPreference = "Stop"

$installation = Join-Path $env:LOCALAPPDATA "Programs\Pitwall"
$reglages = Join-Path $env:APPDATA "Pitwall"

# 1. Arrête pitwall.exe et cloudflared.exe lancés depuis l'installation
#    (pas un autre cloudflared qui tournerait ailleurs sur le PC)
$processus = Get-Process -Name pitwall, cloudflared -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith($installation, [StringComparison]::OrdinalIgnoreCase) }
if ($processus) {
    Write-Host "Arrêt de Pitwall en cours d'exécution..." -ForegroundColor Yellow
    $processus | Stop-Process -Force
    Start-Sleep -Seconds 1
}

# 2. Désinstallateur d'Inno Setup (retire les fichiers, raccourcis et l'entrée
#    dans « Applications installées »)
$desinstallateur = Get-ChildItem -Path $installation -Filter "unins*.exe" -ErrorAction SilentlyContinue |
    Select-Object -First 1
if ($desinstallateur) {
    Write-Host "Désinstallation de Pitwall LMU..." -ForegroundColor Cyan
    Start-Process -FilePath $desinstallateur.FullName `
        -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART" -Wait
} elseif (Test-Path $installation) {
    Write-Host "Désinstallateur absent : suppression directe des fichiers." -ForegroundColor Yellow
} else {
    Write-Host "Pitwall LMU n'est pas installé ($installation absent)." -ForegroundColor Yellow
}

# Restes éventuels (dossier vide, fichiers ajoutés après l'installation)
if (Test-Path $installation) {
    Remove-Item -Path $installation -Recurse -Force -ErrorAction SilentlyContinue
}

# 3. Réglages : mot de passe et jeton du tunnel pitwall.stream
if (Test-Path $reglages) {
    $supprimer = $RemoveSettings
    if (-not $RemoveSettings -and -not $KeepSettings) {
        $reponse = Read-Host "Supprimer aussi les réglages (mot de passe et jeton du tunnel) ? [o/N]"
        $supprimer = $reponse -match '^(o|oui|y|yes)$'
    }
    if ($supprimer) {
        Remove-Item -Path $reglages -Recurse -Force
        Write-Host "Réglages supprimés ($reglages)." -ForegroundColor Cyan
    } else {
        Write-Host "Réglages conservés ($reglages) : une réinstallation les retrouvera." -ForegroundColor Cyan
    }
}

Write-Host "`nPitwall LMU est désinstallé." -ForegroundColor Green
