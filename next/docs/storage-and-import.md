# Almacén de Next e importación desde el launcher WPF (Fase 1B)

Estado: validado en CI en Windows, Ubuntu y macOS sobre el commit `3da58ca`
([ejecución 47385390178](https://github.com/Tecnikero/TecniLauncher/actions/runs/47385390178)):
68 pruebas en Windows y 69 en Ubuntu y macOS. Dos pruebas de enlaces simbólicos son solo de
Unix y la de *junctions* es solo de Windows.

La prueba de alias por mayúsculas elige su rama al ejecutarse, según el sistema de archivos del
directorio temporal. El registro del CI no indica qué rama tomó en cada sistema. No se probó una
carpeta que distinga mayúsculas en Windows. Las limitaciones de abajo siguen vigentes.

## Capas

| Capa | Crate | Escribe |
|---|---|---|
| Lectura del formato antiguo | `kero-legacy` | Nunca |
| Planificación | `kero-import` (`plan`) | Nunca |
| Escritura del formato nuevo | `kero-storage` (`commit`), llamado por `kero-import` (`apply`) | Solo en el destino |

`plan` no crea ni modifica nada, ni en el origen ni en el destino. `apply` solo acepta un plan ya
generado y vuelve a comprobar todo antes de escribir.

## Formato del almacén

Una carpeta de destino elegida explícitamente. No hay destino por defecto.

```
<destino>/
  state.json                     estado completo (esquema 1)
  backups/state.r000001-<n>.json copia del estado anterior a cada guardado
  kero-store.lock                solo mientras se guarda
  state.json.tmp-<pid>-<n>       solo durante un guardado (o tras un corte)
```

`state.json`:

```json
{
  "schema_version": 1,
  "revision": 1,
  "profiles": [
    {
      "id": "f8a8186f-2887-378d-8022-d6432319c1fe",
      "name": "Neo",
      "minecraft_version": "1.21.1",
      "loader": "neoforge",
      "loader_version": null,
      "game_dir": { "path": "C:\\...\\Instances\\Neo", "external": true },
      "memory_mb": 4096,
      "performance_mode": false,
      "seconds_played": 0,
      "icon": { "builtin": 1 },
      "origin": {
        "kind": "legacy-wpf",
        "source_id": "C:\\Users\\...\\.TecniLauncher",
        "legacy_key": "Neo",
        "imported_at_revision": 1,
        "imported_values_hash": "..."
      }
    }
  ],
  "settings": { "offline_name": "...", "language": "es-ES", "preferred_source": "modrinth", "...": "...", "origin": { "...": "..." } },
  "imports": [
    { "revision": 1, "kind": "legacy-wpf", "source_id": "...", "source_fingerprint": "...",
      "created_profiles": ["..."], "settings_applied": true }
  ]
}
```

Reglas:

- `schema_version` es obligatorio. Si es **mayor** que el que entiende esta versión, se devuelve
  `NewerSchema` y no se toca nada. Si falta o es menor, el archivo se trata como dañado.
- Campos desconocidos = archivo dañado (`deny_unknown_fields`). No se adivina.
- IDs de perfil repetidos = archivo dañado.
- `state.json` que sea un enlace simbólico se rechaza.
- Un `state.json` dañado nunca se repara ni se sobrescribe solo. El error lista las copias de
  `backups/` disponibles para que el usuario elija.
- `game_dir.external` siempre es `true`: Next guarda la ruta como referencia y no escribe dentro.
- Los iconos por URL se guardan como texto. No se descargan.

## Comando

```
kero-import --legacy-root <RUTA> --dest <RUTA> [--profile <ID>]... [--all-profiles] [--settings] [--confirm <CÓDIGO>]
```

- Sin `--confirm`: vista previa. No escribe nada (ni siquiera crea el destino).
- `--profile <ID>`: el ID es el que muestra la vista previa (UUID). Un nombre no sirve.
  Un ID desconocido es error de uso.
- `--all-profiles` y `--profile` no se pueden mezclar.
- `--settings`: importa también los ajustes compatibles. Sin él, no se tocan.
- `--confirm <CÓDIGO>`: aplica el plan solo si el código coincide con el plan que se acaba de
  calcular con los mismos argumentos. Si algo cambió, el código cambia y no se escribe nada.

| Código | Significado |
|---|---|
| 0 | Vista previa generada, plan aplicado o nada que aplicar |
| 2 | Argumentos incorrectos (incluye IDs desconocidos y `--confirm` sin selección) |
| 3 | El origen no existe o no tiene `Data/` |
| 4 | El origen no tiene perfiles ni configuración legibles |
| 5 | Error de lectura del sistema |
| 6 | Plan desactualizado: cambió el origen o el destino, o el código no coincide |
| 7 | Destino prohibido |
| 8 | Almacén de destino inutilizable (dañado, esquema más nuevo, enlace inesperado) |
| 9 | Destino bloqueado por otra importación |
| 10 | Falló la escritura; el estado anterior sigue intacto |

La vista previa muestra: perfiles del origen con su ID y estado, **se crearán**, **ya importados**,
**conflictos pendientes**, ajustes, rutas (utilizables / incompatibles / pendientes de comprobar),
advertencias, entradas omitidas y el código del plan.

## Identidad y duplicados

El WPF no tiene IDs: un perfil se identifica por su nombre. En Next:

- **Identidad de origen** = (`legacy-wpf`, `source_id`, `legacy_key`).
  `source_id` es la ruta canónica de la carpeta antigua (enlaces resueltos; en Windows y macOS con
  las mayúsculas reales del disco). `legacy_key` es el nombre exacto en el WPF.
- **ID de Next** = UUID v3 de esa identidad con un espacio de nombres fijo. Mismo origen y mismo
  nombre en el WPF → mismo ID en cada ejecución. El ID no depende del nombre que tenga en Next.
- Para saber si un perfil ya se importó se busca su identidad en `origin`, no el nombre visible.
  Renombrar o editar un perfil en Next no crea duplicados ni se sobrescribe.

### Límites (probados en `tests/import.rs`)

La identidad depende de la ruta de la carpeta antigua y del nombre en el WPF. Si cambia alguna,
el perfil se ve como **otro perfil**. Entonces solo lo frenan las comprobaciones de nombre y de
carpeta de juego, que no siempre bastan:

| Situación | Resultado | Prueba |
|---|---|---|
| Se mueve la carpeta antigua; en Next siguen los mismos nombres | Conflicto `NameInUse` en todos | `moving_the_legacy_folder_changes_identity` |
| Se mueve; los perfiles se renombraron en Next; mismas rutas de juego | Conflicto `GameDirInUse` | idem |
| Se mueve; renombrados en Next **y** las rutas de juego cambiaron | **Perfiles nuevos: duplicados** de los ya importados | idem |
| Se renombra un perfil en el WPF, misma carpeta | Conflicto `GameDirInUse` | `renaming_a_profile_in_wpf` |
| Se renombra en el WPF **y** cambia su carpeta | **Perfil nuevo**; el antiguo sigue en Next | idem |
| El mismo origen escrito con otras mayúsculas (Windows/macOS) | Mismos ID | `case_aliases_are_judged_by_the_file_system_not_by_text` |

La comparación de carpetas de juego es por texto (en rutas de Windows sin distinguir mayúsculas ni
`\`/`/`). No comprueba el disco: dos textos distintos para la misma carpeta no se detectan.
Antes de confirmar, revisa la lista «SE CREARÁN» de la vista previa.

## Conflictos

Nunca se sobrescribe nada. Un perfil o ajuste en conflicto no se importa y se lista.

| Conflicto | Cuándo |
|---|---|
| `SourceChangedSinceImport` | Ya importado, pero sus valores cambiaron en el WPF después |
| `NameInUse` | Otro perfil del destino, o de la misma importación, tiene ese nombre (sin distinguir mayúsculas) |
| `GameDirInUse` | Otro perfil del destino apunta a la misma carpeta |
| `IdInUse` | El ID ya existe con otro origen |
| `PathNotUtf8` | La ruta no es texto válido y no se puede guardar sin perder datos |
| Ajustes `AlreadyPresent` | El destino ya tiene ajustes de otro origen o creados en Next |
| Ajustes `SourceChangedSinceImport` | Ya importados, pero cambiaron en el WPF |

"Ya importado" compara los valores del origen con la huella guardada en `imported_values_hash`, no
con los valores actuales de Next. Así las ediciones hechas en Next no se pierden ni crean conflictos.

## Rutas de juego

| Estado | Grupo |
|---|---|
| Existe (ruta nativa de este sistema) | Utilizable |
| No existe (ruta nativa) | Pendiente de comprobar |
| UNC en Windows | Pendiente de comprobar (no se accede a la red) |
| Ruta de Windows en Linux/macOS, o POSIX en Windows | Incompatible (nunca se reinterpreta) |
| Relativa | Incompatible |

La ruta se guarda siempre con el texto original.

## Destinos prohibidos

Se rechaza un destino que:

- esté vacío, tenga `..`, o exista y no sea carpeta;
- sea la carpeta antigua, esté dentro o la contenga;
- sea una carpeta de juego existente, esté dentro o la contenga.

Cómo se compara:

- Las carpetas se comparan por su **identidad en disco**, no por el texto: (dispositivo, inodo) en
  Linux/macOS y (número de serie del volumen, índice del archivo) en Windows. Así se detectan alias
  por mayúsculas, enlaces simbólicos, *junctions* y nombres cortos 8.3, sin pasar nada a minúsculas
  y sin suponer si el sistema de archivos distingue mayúsculas.
- Si el destino aún no existe, se busca su antecesor existente más profundo y se compara ese y
  todos sus antecesores con cada carpeta protegida. Lo que falta se creará dentro de él.
- Si el destino existe, además se comprueba que no sea antecesor de ninguna carpeta protegida.
- Si algo no se puede comprobar (permisos, enlace roto, error de lectura), el destino se rechaza
  con código 7 y el motivo. Nunca se escribe "por si acaso".
- La validación se repite justo antes de escribir, después de crear la carpeta.

Límites: en ReFS el índice de 64 bits puede no ser único; un cambio de enlaces entre la última
validación y la escritura (carrera) no se puede excluir del todo.

## Escritura

`apply`:

1. Valida el destino otra vez y crea la carpeta si falta.
2. Toma `kero-store.lock` (creación exclusiva). Si existe → código 9.
3. Comprueba la huella del origen (`perfiles.json`, `perfiles.json.bak`, `config.json`) y la del
   `state.json` del destino. Si alguna cambió → código 6.
4. Escribe un temporal completo, lo fuerza a disco (`sync_all`), lo vuelve a leer y lo compara.
5. Copia el `state.json` anterior a `backups/` y fuerza la copia a disco.
6. Renombra el temporal sobre `state.json`. **Es el único punto de confirmación.**
7. En Linux/macOS fuerza a disco la carpeta. Suelta el bloqueo.

`state.json` solo se modifica en el paso 6. Ningún otro paso lo abre para escribir.

## Garantías

Hay que distinguir tres cosas:

**Atomicidad (frente a errores y procesos que mueren).**
Si la operación falla o el proceso muere antes del paso 6, `state.json` no se ha tocado: sigue
siendo el anterior. Esto se justifica porque solo el renombrado lo cambia. Sobre el renombrado:
- Linux y macOS: `rename(2)` sustituye el archivo de forma atómica (POSIX).
- Windows: `std::fs::rename` usa la API de renombrado con sustitución. Microsoft no lo documenta
  como atómico. En NTFS es una operación de metadatos, pero no lo garantizamos.
Solo hay un archivo de estado: no se promete atomicidad entre varios archivos porque no hace falta.

**Persistencia ante cortes de energía.**
- El temporal y la copia se fuerzan a disco antes del renombrado (en macOS `sync_all` usa
  `F_FULLFSYNC`).
- En Linux/macOS también se fuerza la carpeta tras renombrar. En Windows no hay forma estándar de
  forzar el renombrado: tras un corte puede verse el estado anterior aunque el comando dijera que
  terminó.
- Tras un corte, lo esperable con sistemas de archivos con diario (NTFS, ext4, APFS) es ver el
  `state.json` anterior o el nuevo completo. No se puede garantizar en todos los sistemas de
  archivos ni con discos que mienten sobre su caché.

**Recuperación desde copias.**
Si `state.json` aparece dañado, Next no lo repara ni lo sobrescribe: falla con código 8 y lista
las copias de `backups/`. Para volver a una copia: cerrar Next, comprobar que no hay bloqueo
activo (ver abajo) y copiar el archivo elegido de `backups/` sobre `state.json`. Cada guardado deja
una copia del estado que sustituye; la primera importación no deja copia porque no había estado.

## Recuperación tras un fallo

- Error normal (código 10): el temporal de la operación se borró y el bloqueo se soltó. Basta
  con generar un plan nuevo. Solo se borran los temporales creados por esa misma operación.
- Proceso muerto o corte de energía: pueden quedar `kero-store.lock` y un
  `state.json.tmp-<pid>-<n>`. El siguiente intento falla con código 9 y no escribe nada.

### ¿Bloqueo activo o abandonado?

El bloqueo **no caduca solo**: romper un bloqueo vivo podría permitir dos escrituras a la vez.
`kero-store.lock` contiene `pid=<n> host=<equipo> created_unix_nanos=<hora>`. Antes de borrarlo:

1. Si `host` es otro equipo (destino en red), compruébalo en ese equipo. Si no puedes, no lo borres.
2. En ese equipo, mira si el proceso existe y es `kero-import`:
   - Windows: `tasklist /FI "PID eq <n>"`
   - Linux/macOS: `ps -p <n> -o comm=`
3. Es **abandonado** solo si ese proceso no existe (o es otro programa, porque el PID se reutilizó),
   o si el equipo se reinició después de la hora del bloqueo.
4. Si sigue vivo o hay dudas, **no lo borres**: espera a que termine.
5. Solo entonces borra `kero-store.lock` y genera un plan nuevo (el código anterior ya no vale).

El temporal huérfano no se usa ni se borra solo. Se puede borrar a mano una vez el bloqueo está
resuelto; nunca contiene el estado confirmado.

## Qué cubren las pruebas

Cubierto (`crates/kero-import/tests/import.rs`, `crates/kero-storage/tests/store.rs`):

- Error inyectado tras escribir el temporal y tras la copia: `state.json` igual byte a byte,
  temporal borrado, bloqueo suelto, el mismo plan se reintenta y la copia contiene el estado anterior.
- Proceso "muerto" simulado tras escribir el temporal: quedan bloqueo y temporal, `state.json`
  intacto, el siguiente intento falla con bloqueo, y tras borrar el bloqueo un plan nuevo funciona
  sin tocar el temporal ajeno.
- Importaciones concurrentes en hilos: gana una, las demás terminan con bloqueo o plan caducado y
  el estado queda válido.
- `state.json` cambiado por otro entre la lectura y el guardado: no se sobrescribe.

No cubierto: cortes de energía reales, caídas del sistema operativo, disco lleno, fallos del propio
renombrado y procesos separados compitiendo (las pruebas de concurrencia usan hilos de un proceso).

## Asistente de la app de escritorio (Fase 2C)

El asistente (`apps/desktop`, crate `kero-wizard`) usa el mismo `plan` y `apply`; no añade reglas.

- El plan se calcula y se guarda en Rust. La interfaz recibe una vista y un token de un solo uso;
  no puede cambiar el contenido autorizado ni enviar rutas.
- Al confirmar, se vuelve a planificar con las mismas carpetas y selección. Si el código no
  coincide (origen cambiado, destino cambiado u otro cambio), se rechaza con el motivo y hay que
  revisar otra vez. No se aplica nunca un plan distinto de forma automática.
- Cambiar origen, destino o selección, cancelar o cerrar anula el token. Un segundo envío mientras
  se guarda recibe «ocupado» y después «plan caducado»: se escribe una sola vez.
- El destino se valida al elegirlo y otra vez al aplicar (destinos prohibidos, enlaces, bloqueo).
- Tras un fallo se informa el estado comprobado: si `state.json` sigue en la revisión del plan y si
  queda `kero-store.lock`, con los pasos de «Recuperación tras un fallo».
- El éxito solo se informa tras volver a leer el destino y ver la nueva revisión y los perfiles.
- No se recuerdan el origen ni el destino del asistente entre reinicios, ni se busca
  `.TecniLauncher` al arrancar. Solo Jugar recuerda su carpeta (`kero-prefs`, fuera de
  `state.json`).
- Guardar no se puede cancelar a medias.

Pruebas: `crates/kero-wizard/tests/wizard.rs` (13) y `apps/desktop/src-tauri/src/tests.rs` (6, IPC
simulado con los permisos reales), todas con fixtures y carpetas temporales.

## Crear y editar perfiles (Fase 2D)

Crate `kero-profiles`, comandos `profile_create` y `profile_update` de la app. Usa el mismo
almacén; no cambia el formato (esquema 1).

- **Solo escribe `state.json`** de la carpeta abierta en Jugar (más la copia en `backups/`, el
  temporal y `kero-store.lock` durante el guardado, como la importación). Nunca escribe en el
  launcher WPF ni en carpetas de juego.
- **Revisión base:** la interfaz envía la revisión que estaba viendo. Si `state.json` cambió (otra
  ventana, una importación, un cambio a mano), se rechaza con `changed` y no se guarda nada. Se
  valida otra vez con el bloqueo ya tomado.
- **Validación en Rust** antes de escribir: nombre (1–48 caracteres, sin `\ / : * ? " < > |` ni
  controles, ni `.`/`..`), nombre único sin distinguir mayúsculas (mismo criterio que
  `NameInUse`), versión de Minecraft y de loader con `[A-Za-z0-9._+-]`, Vanilla sin versión de
  loader, memoria 512–65 536 MB (un valor importado fuera de rango se conserva si no se cambia) e
  icono 1–10. Los errores van por campo.
- **Perfil nuevo:** ID UUID v4 aleatorio (sin colisión con los existentes), `gameDir` =
  `<carpeta de datos>/instances/<id>` con `external: false`. La carpeta **no** se crea: se creará al
  instalar el juego. El nombre visible no forma parte de la ruta, así que renombrar nunca mueve
  carpetas (el WPF sí las movía).
- **Editar un perfil importado** (`origin` presente): solo cambian nombre, memoria e icono. Versión
  y loader se rechazan con `game_locked`, porque la carpeta de juego externa ya tiene mundos y mods
  de esa versión. Se conservan `id`, `origin`, `gameDir`, tiempo jugado y modo rendimiento.
- **Reimportar no pisa lo editado:** el plan busca la identidad en `origin` y compara con
  `imported_values_hash` (los valores del WPF en el momento de importar), no con los valores
  actuales de Next. El perfil sale «ya importado» y no se escribe nada. Probado en
  `crates/kero-profiles/tests/profiles.rs` (`imported_profiles_can_be_edited_only_in_next`).
- Si no había cambios, no se escribe (`written: false`). Tras guardar se vuelve a leer `state.json`
  y se comprueba la revisión y el perfil; si no coincide, `write_unverified`.

## Qué no se importa nunca

Sesiones (TecniStudio, Microsoft), tokens, contraseñas, secretos, analítica y el último perfil
usado. Solo se leen `Data/perfiles.json`, `Data/perfiles.json.bak` y `Data/config.json`.
Las instancias, mundos, mods y demás archivos del launcher antiguo no se copian, mueven, borran ni
modifican. El nombre offline se guarda tal cual, así el UUID offline sigue siendo el mismo.

## Probar con datos falsos

No uses tus datos reales. Con una copia del fixture en una carpeta temporal:

```powershell
cd next
$t = Join-Path $env:TEMP "kero-prueba-$(Get-Random)"
Copy-Item -Recurse crates\kero-legacy\tests\fixtures\normal "$t\legacy"

# 1. Vista previa: no escribe nada.
cargo run -q -p kero-import --bin kero-import -- --legacy-root "$t\legacy" --dest "$t\next" --all-profiles --settings

# 2. Confirmar con el código que mostró la vista previa.
cargo run -q -p kero-import --bin kero-import -- --legacy-root "$t\legacy" --dest "$t\next" --all-profiles --settings --confirm <CÓDIGO>

# 3. Repetir: todo aparece como "ya importado".
cargo run -q -p kero-import --bin kero-import -- --legacy-root "$t\legacy" --dest "$t\next" --all-profiles --settings

Remove-Item -Recurse -Force $t
```

En Linux/macOS lo mismo con `t=$(mktemp -d)` y `cp -r`.

Pruebas automáticas: `cargo test --workspace` (todas usan carpetas temporales).
