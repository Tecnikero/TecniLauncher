# Datos de Next: la carpeta `.TecniLauncher` del WPF, usada en el sitio

Decisión D3 revisada (2026-12-06, plan maestro `docs/architecture/kero-next-foundation.md` §5):
Next **no importa ni copia** los datos del launcher WPF. Lee y escribe los mismos archivos, con el
mismo formato. El WPF se retira cuando Next se publique; no hay convivencia.

La importación anterior (`kero-import`, `kero-wizard`, `state.json` propio) se retiró. El nombre de
este archivo se mantiene porque lo citan mensajes de error.

## Carpetas

```
.TecniLauncher/                  # Windows: %APPDATA%\.TecniLauncher
  Data/
    perfiles.json                # lista de perfiles (clave: "Nombre")
    config.json                  # ajustes; Next usa UltimoPerfil y UltimoNombreOffline
    perfiles.json.bak, config.json.bak   # copia anterior, como el WPF
    kero-store.lock              # solo mientras Next guarda
  Global/                        # raíz de Minecraft compartida (versions, libraries, assets, runtime)
  Instances/<Nombre>/            # carpeta de cada perfil (RutaCarpeta)
```

## Capas

| Crate | Papel |
|---|---|
| `kero-legacy::wpf` | Abre, cambia y guarda `perfiles.json` y `config.json` con el formato del WPF. |
| `kero-legacy::store` | Carga los dos archivos en el modelo de Next (`kero_storage::StoreFile`) y aplica sobre ellos solo los cambios (`load_wpf`, `commit_wpf`). |
| `kero-profiles` | Crear y editar perfiles y el nombre offline: validación, revisión, bloqueo y verificación. |
| `kero-play` | Último jugado y tiempo de juego al jugar. |
| `kero-view` | Vista de solo lectura para la interfaz. |

## Correspondencia de campos

| Next | WPF |
|---|---|
| ID del perfil | `Nombre` (renombrar cambia el ID) |
| nombre, versión, loader, versión del loader | `Nombre`, `Version`, `TipoLoader`, `VersionLoaderExacta` |
| memoria | `MemoriaRam` (si no hay valor, se escribe 4096) |
| icono | `IconoPath` (`/Resources/Icons/iconN.png` o URL de Modrinth, que se conserva) |
| carpeta de juego | `RutaCarpeta` |
| tiempo jugado | `SegundosJugados` |
| modo rendimiento | `ModoRendimientoActivado` |
| último jugado | `UltimoPerfil` de `config.json` |
| nombre offline | `UltimoNombreOffline` de `config.json` |

Campos calculados que el WPF también escribe y Next recalcula al cambiar un perfil:
`TiempoJugadoFormateado` (`"0h 0m"`, `"{m}m "` con espacio final bajo una hora, `"{h}h {m}m"`) y
`DetallesVisuales` (`"{loader[ versión]}  •  {GB} GB RAM"`, con el separador decimal que ya usaba
el archivo). Al leer se ignoran.

## Formato al escribir

Igual que `System.Text.Json` con `WriteIndented` y `JavaScriptEncoder.Default` (verificado byte a
byte contra .NET 10 con los fixtures `crates/kero-legacy/tests/fixtures/stj_escapes*`):

- Sangría de 2 espacios, `"clave": valor`, saltos CRLF, sin BOM y sin salto final.
- `"`, `&`, `'`, `+`, `<`, `>`, `` ` `` y todo lo no ASCII como `\uXXXX` en mayúsculas (pares
  sustitutos para emoji).
- Se conserva el orden de las claves y de los perfiles.

Al leer se acepta un BOM UTF-8 inicial (como `File.ReadAllText`); al guardar se escribe sin él.

## Reglas al guardar

- **Solo si algo cambió** (se compara el contenido, no los bytes): un archivo sin cambios no se
  reescribe aunque esté formateado de otra manera.
- **Solo los campos cambiados.** Los campos que Next no conoce y los perfiles que no entiende
  (omitidos al leer: sin nombre, repetidos, tipos raros) se conservan tal cual. Next no borra
  perfiles.
- **Perfil nuevo:** se añade al final con los campos y el orden del WPF y se crea su carpeta
  `Instances/<Nombre>`. Si esa carpeta ya existe, no se reutiliza: error `name_in_use`.
- **Renombrar:** como el WPF, si la carpeta del perfil se llama como él, se renombra con el perfil.
  Si ya existe una carpeta con el nombre nuevo, no se mezclan: error y no se guarda nada. Si el
  perfil era el último jugado, `UltimoPerfil` pasa al nombre nuevo.
- **Nombres:** 1–48 caracteres, sin `\ / : * ? " < > |`, sin nombres reservados de Windows (`CON`,
  `NUL`, `COM1`…) ni punto final, y sin repetir otro sin distinguir mayúsculas.
- **Versión y loader** de un perfil existente no se cambian (como en el WPF).
- **Revisión:** la interfaz envía la huella de los dos archivos que vio. Si otro programa los
  cambió entretanto, se rechaza con `changed` y no se escribe nada.
- **Guardado atómico como el WPF:** temporal `.tmp` + sincronizar + copia del actual a `.bak` +
  sustituir. Primero se mueven o crean las carpetas; si eso falla, los archivos no se tocan.
- **Archivo dañado:** se informa (`store_corrupt`, con la `.bak` si existe) y nunca se reescribe.
- **Verificación:** tras guardar se vuelven a leer los archivos; el éxito solo se informa si
  contienen lo guardado.
- **Bloqueo:** `Data/kero-store.lock` evita que dos ventanas de Next guarden a la vez. El WPF no lo
  conoce (no conviven: el WPF se retira al publicar Next).

## Recuperación

- Para volver atrás un guardado: cerrar Next y copiar `perfiles.json.bak` (o `config.json.bak`)
  sobre el archivo. Solo hay una copia: la del guardado anterior.
- Un `*.tmp` huérfano (corte de energía) no se usa; se puede borrar a mano.

### ¿Bloqueo activo o abandonado?

El bloqueo **no caduca solo**: romper un bloqueo vivo podría permitir dos escrituras a la vez.
`kero-store.lock` contiene `pid=<n> host=<equipo> created_unix_nanos=<hora>`. Antes de borrarlo:

1. Si `host` es otro equipo (carpeta en red), compruébalo en ese equipo. Si no puedes, no lo borres.
2. En ese equipo, mira si el proceso existe y es KeroLauncher Next:
   - Windows: `tasklist /FI "PID eq <n>"`
   - Linux/macOS: `ps -p <n> -o comm=`
3. Es **abandonado** solo si ese proceso no existe (o es otro programa, porque el PID se
   reutilizó), o si el equipo se reinició después de la hora del bloqueo.
4. Si sigue vivo o hay dudas, **no lo borres**: espera a que termine.
5. Solo entonces borra `kero-store.lock` y vuelve a guardar.

## Qué no se lee ni se toca

- Sesiones, tokens y secretos de `config.json`: se conservan sin leerse ni mostrarse.
- Mundos, mods y demás contenido de `Instances/`: solo se consulta si la carpeta existe (y se
  renombra con el perfil, como hace el WPF).
- Nada fuera de la carpeta `.TecniLauncher` elegida, salvo las preferencias de la app
  (`kero-prefs`, solo la ruta de esa carpeta).

## Pruebas

- `crates/kero-legacy/tests/wpf.rs`: ida y vuelta byte a byte, ediciones iguales a las de .NET,
  escapes, archivos dañados o ausentes, campos calculados.
- `crates/kero-legacy/tests/store.rs`: guardar sin cambios no escribe; una edición conserva perfiles
  omitidos y campos desconocidos; renombrar sobre una carpeta existente se rechaza.
- `crates/kero-profiles/tests/profiles.rs`: crear (campos, orden, carpeta, `.bak`), carpeta ya
  existente, editar solo lo cambiado, renombrar moviendo la carpeta, validación, revisión cambiada,
  archivo dañado, nombre offline, carpeta vacía.
- `crates/kero-play/tests/play.rs` y `crates/kero-view/tests/view.rs`.

Todas usan copias temporales de fixtures; ninguna toca el `.TecniLauncher` real.

## Probar con datos falsos

```powershell
cd next
$d = Join-Path $env:TEMP "kero-wpf-demo"
Copy-Item -Recurse crates\kero-legacy\tests\fixtures\normal "$d\tecni"
cargo run -q -p kero-legacy --bin kero-inspect -- --legacy-root "$d\tecni"
```

Luego elige `$d\tecni` en Jugar. Borra `$d` al terminar.
