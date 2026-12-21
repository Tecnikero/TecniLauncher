# Paso de los usuarios del KeroLauncher WPF a Next (preparado 2026-12-20)

## Cómo funciona

El WPF ya sabe actualizarse solo (`TecniLauncher/Services/UpdateService.cs`, en la rama `legacy/wpf`). Lee
`TecniLauncher-Data/LauncherUpdate/versionV2.json`, baja `TecniLauncherUpdate.zip` y comprueba su
sha256 y su firma ECDSA (la clave de siempre). Después copia el contenido encima de su carpeta
(`%APPDATA%\TecniLauncher`) y abre `TecniLauncher.exe`. **No hace falta tocar el código del WPF.**

La última actualización del WPF, la **1.7.0**, trae dos archivos:

| Archivo en el zip | Qué es |
|---|---|
| `TecniLauncher.exe` | El puente (`next/tools/kero-puente`, Rust, 260 KB, con el icono de KeroLauncher). Sustituye al exe del WPF. |
| `KeroLauncher-Next-setup.exe` | El instalador NSIS de Next (el `-setup.exe` del Release). |

Lo que hace el puente al abrirse:

1. Si Next ya está instalado (registro `HKCU\Software\TecniStudio\KeroLauncher` o
   `…\KeroLauncher Next`, o `%LOCALAPPDATA%\KeroLauncher\kero-desktop.exe` y la carpeta vieja), lo
   abre y termina. Así los accesos
   directos «KeroLauncher» del WPF siguen sirviendo.
2. Si no, avisa: «KeroLauncher se renovó…». Con Aceptar, ejecuta el instalador en
   modo pasivo (`/P`: solo una barra de progreso) y abre Next. Con Cancelar no hace nada: la
   próxima vez que se abra, vuelve a preguntar.

Los datos no se mueven: Next usa la misma carpeta `.TecniLauncher` (perfiles, mundos, ajustes,
KeroClient). Las sesiones del WPF están cifradas con DPAPI y Next no las lee: **cada usuario tiene que
volver a iniciar sesión** (Microsoft o TecniStudio). Solo Windows: el WPF no existe en Linux ni Mac.

## Nombre: «KeroLauncher» (desde la 0.1.8)

Next se llama solo «KeroLauncher»: ventana, barra de tareas, menú Inicio, «Aplicaciones» y carpeta
(`%LOCALAPPDATA%\KeroLauncher`). Lo que **no** cambia es el identificador
(`online.tecnistudio.kerolauncher.next`): de él dependen los ajustes, las sesiones guardadas en el
almacén de credenciales y la instancia única.

Hasta la 0.1.7 se instalaba como «KeroLauncher Next». Para que al actualizar no queden dos, el
instalador tiene un gancho (`src-tauri/windows/hooks.nsh`) que, tras instalar, ejecuta en silencio el
desinstalador viejo (sin borrar datos), quita su carpeta y crea los accesos directos con el nombre
nuevo (el del escritorio, solo si existía).

El acceso «KeroLauncher» del menú Inicio del WPF queda sustituido por el de Next (mismo nombre). Si
alguien desinstala después el WPF desde «Aplicaciones», Inno Setup podría borrar ese acceso: se
vuelve a crear reinstalando Next.

## Publicarlo (lo hace el dueño)

1. Publicar la versión de Next que se va a dar (Release con su `-setup.exe`).
2. Armar el zip:
   `pwsh -File next/tools/puente-wpf.ps1 -Setup "<...>\KeroLauncher_x.y.z_x64-setup.exe"`
   Deja `TecniLauncherUpdate.zip` y `versionV2.json` en `Z:\Proyectos\Launcher\release-1.7.0-puente`.
   Con `-Critica`, quien diga que no a la actualización no puede seguir usando el WPF.
3. Firmar: `Z:\Proyectos\Launcher\TecniLauncher-firma\firmar.ps1 -Zip <...>\TecniLauncherUpdate.zip`
   y poner la firma en `Firma` de `versionV2.json`.
4. Probar en un Windows sin Next (otra cuenta de usuario o una VM con el WPF 1.6.3).
5. Subir los dos archivos a `TecniLauncher-Data/LauncherUpdate/`. Desde ese momento, todos los WPF
   que se abran ofrecen la 1.7.0.

Para volver atrás: subir otra vez el `versionV2.json` y el zip de la 1.6.3 (`release-1.6.3`). Quien ya
se pasó se queda con Next.

## Ramas

- `legacy/wpf`: el WPF 1.6.3, tal como estaba en `master`. Subida el 2026-12-20. Ahí se arreglaría
  algo urgente del WPF.
- `master`: Next. El 2026-12-20 se unió la rama de Next, se quitaron las carpetas del WPF
  (`TecniLauncher/`, `TecniLauncher.Analytics*`, `TecniLauncher.slnx`) y se subió. Next sigue en
  `next/`: mover todo a la raíz obligaría a cambiar los workflows y las rutas, y no aporta nada.

## Estado (2026-12-21)

- Next 0.1.8 publicada; `stable.json` y `beta.json` la ofrecen.
- Puente 1.7.0 publicado en `TecniLauncher-Data`. Descargado y comprobado: el sha256 coincide, la
  firma es válida con la clave pública del WPF y el instalador de dentro es el del Release 0.1.8.
- En el PC del dueño, la carpeta del WPF ya tiene el puente publicado, y KeroLauncher 0.1.8 está
  instalado sin que quede la carpeta «KeroLauncher Next».

## Sin confirmar

- El gancho del instalador que quita «KeroLauncher Next». En el PC del dueño la carpeta vieja ya no
  está, pero sigue la clave `HKCU\Software\TecniStudio\KeroLauncher Next`, que el gancho debería
  borrar: puede que la instalación vieja se quitara a mano antes. La clave sola no molesta (el puente
  solo abre un exe que exista).
- El puente en un Windows sin Next, visto de principio a fin.
- El reemplazo del paquete `kero-launcher-next` por el nuevo en Linux (`.deb` y `.rpm`).
