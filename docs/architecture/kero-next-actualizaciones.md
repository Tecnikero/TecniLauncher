# KeroLauncher Next — actualización automática firmada

Desde la 0.2, Next se actualiza con el plugin oficial de Tauri (`tauri-plugin-updater`) y una
clave de firma **propia de Next**, distinta de la ECDSA del WPF.

## Cómo funciona

1. Se sube un tag `next-v*`. «KeroLauncher Next · instaladores» (`kero-next-release.yml`) compila y
   crea el Release en borrador. Con la clave, Windows y Linux suben también su firma `.sig`.
2. Al **publicar** el Release, «KeroLauncher Next · canales» (`kero-next-canales.yml`) arma el
   archivo del canal (`scripts/canal.mjs`) y lo sube a TecniLauncher-Data:
   - `LauncherUpdate/next/stable.json`: versiones sin sufijo (`next-v0.2.0`).
   - `LauncherUpdate/next/beta.json`: versiones con sufijo (`next-v0.2.0-beta.1`) y también las
     estables, para que quien está en Beta no se quede atrás.
   Nunca pone una versión más vieja que la que ya hay. Comprueba que las firmas son de la clave
   pública configurada antes de subir nada.
3. Next mira Stable, y también Beta si en Ajustes › Launcher está «Recibir versiones beta»
   (`preferences.json`, `betaUpdates`). Toma la versión más nueva.
4. «Actualizar ahora» baja el archivo y comprueba la firma, que también lleva la versión
   (`requireSignedVersion`): no se puede colar una versión vieja con un número nuevo. No se
   actualiza con una partida abierta ni con una descarga en marcha.
   - **Windows** (`-setup.exe`): instalador en modo pasivo y Next vuelve a abrirse.
   - **Linux** (AppImage): sustituye el AppImage y reinicia. Solo si Next se abrió como AppImage.
   - **macOS, `.msi`, `.deb`, `.rpm`**: abre la página de la versión (sin cambios respecto a la 0.1).

El archivo del canal usa el formato estático del plugin (`version`, `notes`, `pub_date`,
`platforms`) más un bloque `kero` con `critical` (abre la ventana sola) y `page` (página del
Release). Plataformas: `windows-x86_64-nsis` y `linux-x86_64-appimage`.

## Transición desde la 0.1

Las 0.1.x solo leen `LauncherUpdate/next.json` (firma ECDSA del WPF). La **primera versión con este
actualizador** hay que publicarla también en `next.json`, como hasta ahora (firmar el `-setup.exe`
con `firmar.ps1`). Desde esa versión, los canales hacen el resto. `next.json` puede quedarse
apuntando a esa versión.

Next también usa `next.json` si se compiló sin clave pública (compilaciones locales) o si los
canales no responden.

## Qué configurar (una vez)

En GitHub › TecniLauncher › Settings › Secrets and variables › Actions:

| Nombre | Tipo | Qué es |
|---|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | Secreto | Contenido del archivo de clave privada |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Secreto | Su contraseña |
| `KERO_UPDATER_PUBKEY` | **Variable** (pestaña Variables) | Contenido del `.pub` (no es secreto) |
| `KERO_DATA_TOKEN` | Secreto | Token fine-grained con *Contents: Read and write* solo en TecniLauncher-Data |

Crear la clave (en tu PC, fuera del repo):

```powershell
npx tauri signer generate -w "$HOME\.tauri\kerolauncher-next.key"
```

Guarda la clave privada y su contraseña en un gestor de contraseñas. **Si se pierde, las versiones
ya instaladas no aceptarán actualizaciones firmadas con otra**: habría que volver a pasar por
`next.json` o reinstalar a mano.

Sin `KERO_DATA_TOKEN`, el workflow deja `canal.json` en el Release para subirlo a mano. Sin la clave,
se compila igual y sin actualización firmada.

## Pendiente

- **macOS**: necesita cuenta de Apple (firma y notarización). Entonces: `updater: true` en su fila
  de la matriz de `kero-next-release.yml` y `darwin-x86_64` / `darwin-aarch64` en `scripts/canal.mjs`.
- **Firma de código de Windows (SignPath)**: iría en `bundle.windows.signCommand`, que Tauri ejecuta
  antes de crear el `.sig`. No firmar el instalador después: cambiaría los bytes y el `.sig` ya no
  valdría.
- Probar de verdad: Windows de una versión a otra, Linux con AppImage, canal Beta y la transición
  desde la 0.1.x. Hasta ahora solo hay pruebas automáticas (firma, versión y canales).
