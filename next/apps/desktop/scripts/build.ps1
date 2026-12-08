# Compila KeroLauncher Next con las claves de CurseForge y TecniStudio (Supabase) metidas dentro.
#
#   .\scripts\build.ps1            -> debug (src-tauri\target\debug\kero-desktop.exe)
#   .\scripts\build.ps1 -Release   -> release con instalador
#   .\scripts\build.ps1 -Reset     -> vuelve a pedir las claves
#
# Las claves se leen de las variables KERO_CURSEFORGE_API_KEY y KERO_SUPABASE_ANON_KEY. Si faltan,
# se piden sin mostrarlas y, si quieres, se guardan en las variables de tu usuario de Windows
# (no en archivos del proyecto). El script nunca las imprime.
param(
    [switch]$Release,
    [switch]$Reset
)
$ErrorActionPreference = 'Stop'

$keys = @(
    @{ Name = 'KERO_CURSEFORGE_API_KEY'; Label = 'clave de la API de CurseForge' },
    @{ Name = 'KERO_SUPABASE_ANON_KEY'; Label = 'clave anon de Supabase (TecniStudio)' }
)

foreach ($k in $keys) {
    $value = if ($Reset) { $null } else {
        [Environment]::GetEnvironmentVariable($k.Name, 'Process') ??
        [Environment]::GetEnvironmentVariable($k.Name, 'User')
    }
    if (-not $value) {
        $secure = Read-Host "Pega la $($k.Label) (Enter para saltarla)" -AsSecureString
        $value = [System.Net.NetworkCredential]::new('', $secure).Password
        if ($value) {
            $save = Read-Host "¿Guardarla en tu usuario de Windows para la próxima vez? (s/n)"
            if ($save -match '^[sSyY]') {
                [Environment]::SetEnvironmentVariable($k.Name, $value, 'User')
                Write-Host "  Guardada en tu usuario." -ForegroundColor DarkGray
            }
        }
    }
    if ($value) {
        [Environment]::SetEnvironmentVariable($k.Name, $value, 'Process')
        Write-Host "$($k.Name): OK" -ForegroundColor Green
    } else {
        [Environment]::SetEnvironmentVariable($k.Name, $null, 'Process')
        Write-Host "$($k.Name): sin clave (esa función saldrá desactivada)" -ForegroundColor Yellow
    }
}

Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    if ($Release) { npx tauri build } else { npx tauri build --debug --no-bundle }
    if ($LASTEXITCODE -ne 0) { throw "La compilación falló." }
} finally {
    Pop-Location
}
