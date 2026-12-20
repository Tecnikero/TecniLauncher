# Arma la última actualización del KeroLauncher WPF (1.7.0): el paso de los usuarios del WPF a Next.
#
#   pwsh -File next/tools/puente-wpf.ps1 -Setup <ruta al KeroLauncher Next_x.y.z_x64-setup.exe> [-Out <carpeta>]
#
# Deja en -Out (por defecto Z:\Proyectos\Launcher\release-1.7.0-puente):
#   TecniLauncherUpdate.zip  -> TecniLauncher.exe (el puente, tools/kero-puente) y KeroLauncher-Next-setup.exe
#   versionV2.json           -> con el sha256 y la firma vacía
#
# Después, a mano (la clave privada solo la usa el dueño):
#   1. Firmar el zip:  Z:\Proyectos\Launcher\TecniLauncher-firma\firmar.ps1 -Zip <Out>\TecniLauncherUpdate.zip
#   2. Poner la firma en "Firma" de versionV2.json.
#   3. Subir los dos a TecniLauncher-Data/LauncherUpdate/ (sustituyen a los de la 1.6.3).
# El WPF ofrece la 1.7.0; al aceptar copia los archivos y abre TecniLauncher.exe, que instala Next.
param(
    [Parameter(Mandatory)][string]$Setup,
    [string]$Out = (Join-Path $PSScriptRoot "..\..\..\release-1.7.0-puente"),
    [string]$Version = "1.7.0",
    [switch]$Critica
)
$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $Setup -PathType Leaf)) { throw "No existe el instalador: $Setup" }
if ($Setup -notmatch '-setup\.exe$') { throw "Tiene que ser el -setup.exe de Next (NSIS), no el .msi." }

$puente = Join-Path $PSScriptRoot "kero-puente"
Push-Location $puente
try { cargo build --release; if ($LASTEXITCODE) { throw "No compiló el puente" } } finally { Pop-Location }
$exe = Join-Path $puente "target\release\kero-puente.exe"

New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$stage = Join-Path $Out "contenido"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory $stage | Out-Null
Copy-Item -LiteralPath $exe (Join-Path $stage "TecniLauncher.exe")
Copy-Item -LiteralPath $Setup (Join-Path $stage "KeroLauncher-Next-setup.exe")

$zip = Join-Path $Out "TecniLauncherUpdate.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip
Remove-Item -Recurse -Force $stage

$sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash.ToLowerInvariant()
$json = [ordered]@{
    VersionMasReciente = $Version
    EsCritica          = [bool]$Critica
    LinkDescarga       = "https://github.com/Tecnikero/TecniLauncher-Data/raw/refs/heads/main/LauncherUpdate/TecniLauncherUpdate.zip"
    Sha256             = $sha
    Firma              = ""
}
$json | ConvertTo-Json | Set-Content -Encoding utf8NoBOM (Join-Path $Out "versionV2.json")

Write-Host "Listo: $zip"
Write-Host "sha256: $sha"
Write-Host "Falta: firmar el zip con firmar.ps1 y poner la firma en versionV2.json."
