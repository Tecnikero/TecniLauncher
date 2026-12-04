# KeroLauncher Next

Núcleo Rust de la próxima versión multiplataforma de KeroLauncher.
Plan completo: [`docs/architecture/kero-next-foundation.md`](../docs/architecture/kero-next-foundation.md).

El launcher WPF (`../TecniLauncher`) sigue siendo la versión en producción. Nada de esta carpeta lo modifica.

## Crates

| Crate | Qué hace |
|---|---|
| `kero-core` | Tipos de dominio (perfil, loader, ajustes) y UUID offline. Sin E/S. |
| `kero-legacy` | Lee **sin escribir** `perfiles.json` y `config.json` del launcher WPF y devuelve una vista previa de la importación. |

## Vista previa de migración (solo lectura)

```powershell
cd next
cargo run -p kero-legacy --bin kero-inspect -- --legacy-root "$env:APPDATA\.TecniLauncher"
```

Muestra perfiles, último perfil, configuración, rutas de Windows, advertencias y entradas omitidas.
No crea, modifica, mueve ni borra archivos, y no lee sesiones ni secretos.

| Código | Significado |
|---|---|
| 0 | Vista previa generada |
| 2 | Argumentos incorrectos |
| 3 | La carpeta no existe o no tiene `Data/` |
| 4 | No hay perfiles ni configuración legibles |
| 5 | Error de lectura del sistema |

## Pruebas

```powershell
cd next
cargo test --workspace
```

En GitHub se ejecutan en Windows, Ubuntu y macOS con `.github/workflows/kero-next-tests.yml`.
