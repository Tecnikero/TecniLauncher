# Códigos de instancia («Compartir» y «Usar código») · investigación y plan

> **Estado: investigado y planificado. No está activado en Next.** Los botones «Compartir» y
> «Usar código» de Jugar siguen deshabilitados y explicados.

## Dos importaciones distintas

| | Importar desde TecniLauncher | Usar código de instancia |
|---|---|---|
| Qué trae | Perfiles y ajustes del launcher WPF **de este equipo** | Una instancia que **otra persona** compartió |
| De dónde | Carpeta local `.TecniLauncher/Data` (solo lectura) | Servidor (Supabase) + Modrinth / CurseForge |
| Red | No | Sí |
| Escribe | `state.json` de Next | `state.json` de Next **y** descarga archivos a una carpeta nueva |
| Dónde está | Ajustes › Launcher › Importar… (asistente) | Jugar › «Usar código» (pendiente) |
| Código | `kero-import`, `kero-wizard` (**retirados** el 7-12-2026: Next usa los datos del WPF en el sitio, ver `storage-and-import.md`) | Por hacer (propuesta: `kero-share`) |

En la interfaz y en la documentación se mantienen separadas: nombres, botones y textos distintos;
el asistente nunca pide un código y «Usar código» nunca lee la carpeta del WPF.

## Cómo funciona hoy en el WPF

Código leído (sin modificar, rama `legacy/wpf`): `TecniLauncher/Services/ShareService.cs` y
`TecniLauncher/MainWindow.xaml.cs` (`BtnGenerarCodigo_Click`, importación por código).

### Compartir

1. El usuario elige qué incluir: mods (por defecto), shaders, texturas. Al menos uno.
2. Se leen los archivos de `mods/`, `shaderpacks/` y `resourcepacks/` de la carpeta del perfil
   (solo lectura) y se calcula su SHA-1.
3. Se consulta Modrinth (`POST /v2/version_files`, `algorithm: sha1`) para saber qué versión de
   qué proyecto es cada archivo. Lo que no está en Modrinth se busca en CurseForge por su huella
   (fingerprint), solo si el WPF tiene CurseForge disponible.
4. Se arma un **manifest** (abajo). Lo que no se reconoce no se incluye (se cuenta como
   «omitido»). Nunca se suben archivos, rutas, mundos, ajustes, cuentas ni datos personales.
5. Se envía el manifest a la RPC de Supabase `crear_perfil_compartido` (`{"p_manifest": …}`) con
   la clave pública (anon) del proyecto. Responde un **código de 6 dígitos**. Si el servidor
   rechaza con 4xx y hay entradas de CurseForge, el WPF las quita y reintenta (compatibilidad con
   un servidor que solo acepte Modrinth).

### Manifest (formato 1)

```json
{
  "Formato": 1,
  "Nombre": "Mi pack",
  "VersionMinecraft": "1.21.1",
  "Loader": "Fabric",
  "VersionLoader": "0.16.9",
  "Mods":     [{ "ProjectId": "AANobbMI", "VersionId": "abcdEFGH" },
               { "ProjectId": "238222", "VersionId": "4567890", "Fuente": "curseforge" }],
  "Shaders":  [],
  "Texturas": []
}
```

- `Fuente` ausente = Modrinth (IDs de 8 caracteres alfanuméricos). `"curseforge"` = `ProjectId`
  es el modId y `VersionId` el fileId (números de 1–10 cifras).

### Usar código (importar)

1. El código debe ser exactamente 6 dígitos (`^\d{6}$`).
2. RPC `obtener_perfil_compartido` (`{"p_codigo": "123456"}`). `null` o vacío → «El código no
   existe o ya expiró».
3. **Validación del manifest** en el cliente: `Formato == 1`; versión de Minecraft y de loader con
   `^[A-Za-z0-9._\-+]{1,48}$`; loader en Vanilla/Fabric/Forge/NeoForge/Quilt; nombre recortado a
   48 caracteres (vacío → «Instancia importada»); como máximo 500 mods y 200 shaders/texturas;
   entradas con IDs no válidos se descartan; duplicados se quitan.
4. Nombre único: si ya hay un perfil o carpeta con ese nombre, añade « (1)», « (2)»…
5. **Crea la carpeta** `.TecniLauncher/Instances/<nombre>` y descarga los archivos: Modrinth
   (`/v2/versions?ids=…`) y CurseForge, 3 a la vez, con **lista de hosts permitidos**, extensión
   esperada por tipo, ruta segura dentro de la carpeta (sin `..`) y sin sobrescribir archivos que
   ya existan. Un archivo que falla se lista al final; la instancia queda «incompleta» pero se crea.
6. Añade el perfil (memoria fija 4096 MB, icono por defecto) y guarda `perfiles.json`.
7. Si algo falla antes de guardar (red, cancelar, manifest dañado), **borra la carpeta creada**,
   solo si está dentro de `Instances`.

### ¿Dónde se guarda y cuándo caduca?

- El manifest se guarda en la base de datos Supabase del proyecto del WPF (tabla detrás de las dos
  RPC). El cliente solo conoce los nombres de las RPC; **las definiciones SQL no están en este
  repositorio**.
- **Caducidad: no verificada.** El mensaje del WPF dice «no existe o ya expiró», lo que sugiere que
  el servidor borra o ignora códigos viejos, pero el plazo (y si un código se puede usar varias
  veces) solo se puede saber leyendo las funciones SQL en Supabase. No se ha consultado Supabase
  en esta entrega. **Pendiente:** con el permiso del dueño, leer (sin cambiar) las definiciones de
  `crear_perfil_compartido` y `obtener_perfil_compartido`, sus políticas y si hay un trabajo de
  limpieza; anotar aquí el plazo y los límites (tamaño, frecuencia).
- No requiere sesión de usuario: usa la clave pública (anon). No se envían cuentas ni tokens.

## Compatibilidad que Next debe mantener

Para que un código creado en el WPF funcione en Next y al revés:

- Mismas RPC y mismos nombres de parámetro (`p_manifest`, `p_codigo`), mismo código de 6 dígitos.
- Manifest **formato 1** con los mismos nombres de campo (PascalCase) y el mismo significado de
  `Fuente`. Next lee sin distinguir mayúsculas en los nombres (como el WPF) y escribe exactamente
  el formato 1. Un formato mayor se rechaza con un mensaje claro («código de una versión más
  nueva»).
- Mismas validaciones y límites (regex, loaders, 500/200, nombre de 48). Coinciden con las reglas
  de `kero-profiles` (nombre ≤ 48, versión `[A-Za-z0-9._+-]`), así que un perfil creado por código
  también se puede editar en Next.
- El loader se guarda con el nombre del WPF (`Vanilla`, `Fabric`…) y se convierte al `LoaderKind`
  de Next.

## Qué falta en Next para activarlo (de punta a punta)

1. **Verificar el servidor** (arriba): caducidad, usos y límites. Sin cambiar Supabase.
2. **Cliente de red en Rust** (nuevo crate, p. ej. `kero-share`): HTTPS con tiempo de espera, sin
   seguir redirecciones a otros hosts, y la URL y clave pública como configuración pública de la
   app (nunca secretos; no se leen del WPF). La CSP de la interfaz no cambia: la red es solo de
   Rust.
3. **Lectura y validación del manifest** con las reglas de arriba, con pruebas de manifests
   dañados, gigantes y con IDs raros (sin red: respuestas simuladas).
4. **Descargas seguras:** lista de hosts permitidos (Modrinth CDN y CurseForge), extensión por
   tipo, nombre de archivo saneado, ruta dentro de la carpeta, tamaño máximo, hash comprobado con
   el que da la API, temporal + renombrado, cancelable. CurseForge necesita su propia clave de API:
   decidir si Next la tendrá; si no, esas entradas se informan como «no disponibles».
5. **Carpeta de la instancia:** `<carpeta de datos de Next>/instances/<id>` (como los perfiles
   creados en Next), nunca dentro del WPF. Se crea al empezar a descargar y se borra entera si se
   cancela o falla antes de guardar el perfil, solo si está dentro de `instances/`.
6. **Perfil en `state.json`** con `kero-storage` (revisión base, bloqueo, copia, verificación),
   `gameDir.external = false` y un origen nuevo (`origin.kind = "share-code"` con el código y la
   fecha) para no confundirlo con los importados del WPF. Puede necesitar ampliar el formato de
   `origin` (hoy solo `legacy-wpf`): hacerlo sin romper el esquema 1 o con un esquema 2 migrado.
7. **Interfaz «Usar código»:** cuadro aparte del asistente, con campo de 6 dígitos, vista previa
   (nombre, versión, loader, cuántos archivos y de dónde) **antes** de descargar nada,
   confirmación, progreso, cancelar y resultado (completo o con la lista de fallos).
8. **«Compartir»:** leer (solo lectura) los archivos del perfil, calcular SHA-1 / huellas, consultar
   las APIs, mostrar qué se incluye y qué se omite **antes** de subir, y mostrar el código con
   «Copiar». Nunca subir archivos ni rutas.
9. **Permisos de la app:** dos o tres comandos nuevos en `build.rs` y `capabilities/main.json`,
   con pruebas IPC como las actuales.
10. **Pruebas:** servidor y APIs simulados en local; ningún código real en las pruebas automáticas.

## Datos del usuario

Nada de esto toca `perfiles.json`, `config.json` ni carpetas del WPF. «Usar código» solo crea una
carpeta nueva en la carpeta de datos de Next y un perfil nuevo; «Compartir» solo lee archivos del
perfil y envía IDs públicos de Modrinth/CurseForge.
