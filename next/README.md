# KeroLauncher Next

Núcleo Rust de la próxima versión multiplataforma de KeroLauncher.
Plan completo: [`docs/architecture/kero-next-foundation.md`](../docs/architecture/kero-next-foundation.md).

El launcher WPF (`../TecniLauncher`) sigue siendo la versión en producción. Nada de esta carpeta lo modifica.

## Crates

| Crate | Qué hace |
|---|---|
| `kero-core` | Tipos de dominio (perfil, loader, ajustes) y UUID offline. Sin E/S. |
| `kero-legacy` | Lee **sin escribir** `perfiles.json` y `config.json` del launcher WPF y devuelve una vista previa de la importación. |

## Pruebas

```powershell
cd next
cargo test
```
