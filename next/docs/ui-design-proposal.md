# KeroLauncher Next · propuesta visual

> **Nota (7-12-2026):** con la decisión D3 revisada, Next usa la carpeta `.TecniLauncher` del WPF
> en el sitio. El asistente de importación (Fase 2C) y sus maquetas `importar.html` quedan
> retirados; en Jugar se elige directamente la carpeta `.TecniLauncher`. Ver
> `storage-and-import.md`.

> **Estado: revisión 4 (4 de diciembre de 2026). Todas las decisiones están aprobadas.** La implementación empieza por la estructura visual y Jugar. La
> interfaz actual de Next (Fase 2A, `827f2a9`) sigue siendo una herramienta técnica provisional y
> no se ha modificado.
>
> - **Aprobado:** la distribución de Jugar (perfiles a la izquierda, detalle a la derecha) con la
>   regla del último perfil jugado (D1).
> - **Aprobado:** las maquetas de Complementos y ModPacks tal como aparecen en las capturas
>   `06`–`08` y `18`–`22`, como secciones separadas con la organización del WPF actual (D2),
>   incluido el botón Instalar violeta con texto oscuro y «Instalado» en `#15803D` (D15). La
>   propuesta de «Tienda» unificada queda descartada.
> - **Aprobado:** D3–D10 y D13 según la recomendación; D11, D12 y D14 con condiciones (ver
>   sección 8). También la apariencia de Ajustes y del asistente de importación de las maquetas.
> - **Pendiente:** nada.
>
> Diseño aprobado. La primera entrega (estructura visual y Jugar, solo lectura) se aprobó el
> 4/12/2026; su estado está en la sección 10.

- Maquetas: [`next/design/mockups/`](../design/mockups/) (abre `index.html`).
- Capturas: [`next/design/screenshots/`](../design/screenshots/).
- Cómo abrirlas: [`next/design/README.md`](../design/README.md).

## 1. Cómo se ha hecho y qué se ha observado

**Observado en ejecución:**

- **Las maquetas de esta propuesta**, en el navegador integrado y en Chrome sin ventana, a 1240 px
  y a 900 × 600, en los tres idiomas.
- **La app provisional de Next** (Fase 2A), probada antes en Windows.

**El launcher WPF no se ha abierto.** Al arrancar, `MainWindow` (`InicializarLauncher`):

- busca actualizaciones y puede ofrecer instalarlas;
- descarga noticias de GitHub;
- inicia Discord RPC;
- carga la sesión y los perfiles reales del usuario.

Abrirlo habría tocado red, cuentas y datos reales. Por eso **todo lo que sigue sobre el WPF está
deducido del código**, salvo que se indique otra cosa. Esto se revisó:

- `TecniLauncher/MainWindow.xaml`: 2676 líneas. Paleta, estilos, vistas, modales y aviso flotante.
- `TecniLauncher/MainWindow.xaml.cs` y sus archivos parciales: arranque, actualizaciones, mods que
  requieren descarga manual y actualización de mods.
- `VentanaBienvenida.xaml`, `VentanaConsentimiento.xaml` y `VentanaMensaje.xaml`.
- `lang/es-ES.xaml`, `lang/en-US.xaml` y `lang/pt-BR.xaml`: 382 claves cada uno.
- `Resources/` (iconos 1–10 y `steve.png`), `KeroLogo.png` y `KeroLogo.ico`.
- Los nombres de `Services/` y `Models/`, para saber qué funciones existen.

**Revisión 2:** Johan indicó que adjuntaba una captura de la pantalla Complementos del launcher
actual como referencia principal. Esa imagen no llegó a esta conversación. La maqueta de
Complementos se ha rehecho a partir de `MainWindow.xaml` (`VistaMods`, plantilla de tarjeta,
`PanelInstalados` y `OverlayVersiones`) y de los textos de `lang/*.xaml`. Si algo no coincide con la
captura, hay que reenviarla y se ajusta.

No hay capturas del WPF en esta entrega. Si se quiere comparar sobre pantallas reales, puede
hacer capturas él mismo o aprobar que el launcher se abra con una copia de datos de prueba y sin
conexión.

## 2. El launcher WPF hoy (deducido del código)

### Ventana

- Tamaño inicial de 1000 × 650 y mínimo de 900 × 600. Sin marco del sistema, con esquinas de
  12 px y botones propios de minimizar, maximizar y cerrar.
- En pantallas pequeñas, todo el contenido se reduce con un `LayoutTransform`
  (`AjustarTamanoAPantalla`).
- **Barra lateral de 236 px:**
  - logotipo de texto «Kero**Launcher**» («Launcher» en azul), la versión y «by TecniStudio»;
  - 6 entradas con icono y color propio;
  - tarjeta de cuenta con avatar, nombre y botón «Iniciar sesión»;
  - enlaces a Discord y GitHub.
- **Contenido:** cabecera con icono de color, título de 22 px en negrita y tarjetas de 12–16 px
  de radio.

### Pantallas y funciones

| Sección WPF | Qué hace |
|---|---|
| **Jugar** | Carrusel de noticias de GitHub y barra inferior con selector de perfil y botón «JUGAR AHORA». Con la consola de depuración activa, añade la pestaña «Consola» (copiar, limpiar, abrir registros). |
| **Perfiles** | Tarjetas de 272 px con icono, versión, loader, tiempo jugado, Jugar, Mods, Editar, Carpeta, Compartir y Eliminar. Botones «Crear nuevo perfil» e «Importar instancia», que usa un **código de 6 cifras**: no es la importación del launcher antiguo. |
| **Complementos** («Tienda de complementos») | Perfil de destino, buscador y pestañas Explorar e Instalados. Tipos: Mods, Texturas y Shaders. Filtros por categoría, versión y loader. Selector de versiones de Modrinth y CurseForge. En Instalados: activar, desactivar, eliminar y «Buscar actualizaciones». Para los mods de CurseForge con la descarga desde launchers bloqueada, abre su página oficial. |
| **ModPacks** | Búsqueda en Modrinth o CurseForge, detalle con descripción en WebView, selección de versión e instalación con progreso. |
| **KeroClient** | Pestañas PvP y Eventos: perfiles optimizados con RAM ajustable y un botón para instalar o jugar. |
| **Ajustes** | Una sola página con: idioma, General (ocultar el launcher al jugar, snapshots), Vídeo (resolución, pantalla completa), Almacenamiento (limpiar caché), Depuración (consola), Integraciones (Discord RPC), Plataforma preferida (fuente, versión de mods), Privacidad (estadísticas) y Personalización (skin de TecniStudio/Ely.by con visor 3D). |
| Modales | Inicio de sesión (Microsoft, cuenta de TecniStudio, sin conexión), crear o editar perfil (nombre, loader, versión, versión del loader, RAM, icono), compartir instancia, importar por código, panel de carga y aviso flotante («toast»). |
| Ventanas aparte | Bienvenida (novedades), consentimiento de estadísticas y mensajes de confirmación. |

## 3. Qué conservar y qué mejorar

| Tema | Se conserva | Se cambia (propuesta) |
|---|---|---|
| **Colores** | Toda la paleta oscura (`#0E0F12`, `#121418`, `#17191E`…), el azul `#5B8CFF` y el color de cada sección: Jugar azul, Perfiles ámbar, Complementos violeta, ModPacks turquesa, KeroClient rosa, Ajustes gris. También los colores de los loaders y de Modrinth y CurseForge. | **Texto atenuado:** de `#5C626C` (3,0:1) a `#7D838D` (4,8:1). **Botones primarios pequeños:** fondo `#3A68D8` (5,1:1 con blanco), porque el blanco sobre `#5B8CFF` da 3,16:1. El botón Jugar mantiene `#5B8CFF` con texto de 19 px en negrita, que cuenta como texto grande. Ver D3 y D4. |
| **Logotipo** | El logotipo de texto «Kero**Launcher**» y «by TecniStudio». | Añadir el icono `KeroLogo.png` junto al texto en la barra lateral (D6). En la ventana mínima solo se ve el icono. |
| **Tipografía** | Segoe UI, tamaños y pesos del WPF: título 22 px en negrita, filas de 14 px seminegrita y descripciones de 12 px. | En Linux y macOS, la fuente del sistema (D7). Las mayúsculas sostenidas («GESTIÓN DE PERFILES», «CREAR NUEVO PERFIL») pasan a mayúscula solo inicial, salvo «JUGAR AHORA» (D5). |
| **Iconos** | Los iconos de trazo de 24 × 24 del WPF y los 10 iconos pixelados de perfil. | Ninguno, salvo un icono nuevo para Amigos. Los iconos remotos se muestran con la inicial del perfil mientras no se descargan, como ya hace Next. |
| **Distribución** | Barra lateral a la izquierda con la cuenta abajo, cabecera de página con icono de color y tarjetas. | **Barra lateral solo con iconos** por debajo de 1000 px (con nombre en la descripción emergente), en vez de reducir todo el contenido. Las rutas, los ID y los errores técnicos van en desplegables («Detalles técnicos», «Ver ruta», «Ver detalles del error»). |
| **Perfiles y Jugar** | Jugar como pantalla de inicio, botón grande «JUGAR AHORA» con brillo azul y tiempo jugado en ámbar. | **Aprobado (D1).** Jugar y Perfiles se unen. A la izquierda, la lista con buscador; a la derecha, el perfil elegido con sus acciones y la barra de lanzamiento debajo. **Orden de la lista:** al abrir, el último perfil jugado va arriba y queda seleccionado. Cambiar la selección no reordena la lista. «Último jugado» solo se actualiza cuando Minecraft arranca correctamente (no al pulsar Jugar ni si falla). Las noticias quedan como tarjeta secundaria (D8). Editar y Eliminar pasan al menú «⋯». |
| **Complementos** | **Aprobado (D2, D15).** **Todo lo del WPF actual, en el mismo orden:** perfil objetivo arriba con versión y loader visibles; buscador con botón Buscar; pestañas Explorar e Instalados; selector Mods / Texturas / Shaders; filtros de categoría, versión de Minecraft y loader con botón para volver a los valores del perfil; tarjetas con icono, autor, fuentes disponibles (logos de Modrinth y CurseForge en cada tarjeta), descargas, «Recomendado», descripción, botón Instalar y botón «⋯» de versiones. Instalados con contador, «Buscar actualizaciones», interruptor y Eliminar. Selector de versiones por mod. **No hay selector global Modrinth/CurseForge.** | Solo contraste, ventana pequeña y teclado: texto oscuro en Instalar (D15), verde más oscuro en «Instalado» (D15), foco visible, los desactivados al 55 % en vez del 45 %, y a 900 × 600 filtros sin etiqueta y tarjetas más estrechas. El título pasa a mayúscula inicial solo si se aprueba D5. |
| **ModPacks** | **Aprobado (D2).** Sección propia, como en el WPF: título y subtítulo, fuente Modrinth / CurseForge, buscador con Buscar, tarjetas con «Ver detalles» y detalle con versión, Instalar, progreso y descripción. | Solo contraste, ventana pequeña y teclado. La descripción usa los colores del launcher en lugar de la página web tal cual. |
| **Cuentas y ajustes** | Todas las opciones existentes con sus textos actuales y la tarjeta de cuenta en la barra lateral. | Ajustes se divide en **«Launcher»** y **«Cuenta»**. El inicio de sesión sale del modal y pasa a Ajustes › Cuenta, que reúne Microsoft, TecniStudio, sin conexión y la skin. Amigos aparece como «Próximamente», sin controles. |
| **Progreso y errores** | Aviso flotante abajo a la derecha con barra de color y barras de progreso finas. | La barra de lanzamiento muestra tres estados: listo, preparando (paso, archivos, %, tiempo y Cancelar) y error. El error lleva frase clara, acción («Reintentar») y detalles técnicos plegados. El panel de carga a pantalla completa solo se usaría para actualizar el launcher. |

## 4. Navegación propuesta

```
Barra lateral
  Jugar          ← pantalla de inicio: elegir perfil y jugar (antes «Jugar» + «Perfiles»)
  Complementos   ← mods, texturas y shaders (igual que el WPF)
  ModPacks       ← paquetes completos (igual que el WPF)
  KeroClient     ← sin cambios de contenido en esta propuesta
  Amigos         ← «Próximamente», no se puede pulsar
  ───
  Ajustes        ← pestañas «Launcher» y «Cuenta»
  [tarjeta de cuenta] → Ajustes › Cuenta
```

- **Importación del launcher antiguo:**
  - asistente al **primer arranque**, si no hay datos de Next y existe la carpeta del launcher
    antiguo (D12);
  - siempre disponible en **Ajustes › Launcher › Importar desde TecniLauncher**.
  - Pasos: Origen → Perfiles → Avisos → Confirmar → Resultado. «Ahora no» cierra el asistente sin
    hacer nada.
- **Importar instancia por código** (la del WPF) sigue en Jugar como «Usar código», junto a «Crear
  perfil». Son cosas distintas y no se mezclan con el asistente.
- **Regla de detalles:** solo se muestra lo que hace falta para decidir. Las rutas completas, los ID,
  los nombres de archivo y las trazas de error van en un desplegable cerrado.

## 5. Maquetas

Todas están en `next/design/mockups/` y llevan la barra «PROPUESTA VISUAL · NO ES LA APP».

| Pantalla | Archivo | Capturas |
|---|---|---|
| Jugar y selección de perfil | `jugar.html` | `01-jugar`, `02-jugar-preparando`, `03-jugar-error`, `04-jugar-900x600-pt-foco`, `05-jugar-notas` |
| Complementos | `complementos.html` | `06-complementos`, `07-complementos-instalados`, `08-complementos-versiones`, `18-complementos-900x600-foco`, `19-complementos-notas-en` |
| ModPacks | `modpacks.html` | `20-modpacks`, `21-modpacks-detalle`, `22-modpacks-instalando-900x600-pt` |
| Ajustes › Launcher | `ajustes-launcher.html` | `09-ajustes-launcher`, `10-ajustes-launcher-en`, `11-ajustes-launcher-900x600-pt` |
| Ajustes › Cuenta | `ajustes-cuenta.html` | `12-ajustes-cuenta` |
| Asistente de importación | `importar.html` | `13-importar-1-origen` … `17-importar-resultado` |

Las capturas con «notas» llevan etiquetas que indican qué viene del WPF, qué existe hoy en Next y
qué es nuevo.

## 6. Ventanas pequeñas, escalado, teclado e idiomas

- **Tamaño:**
  - se mantiene el mínimo del WPF, 900 × 600;
  - por debajo de 1000 px de ancho, la barra lateral se queda en 72 px solo con iconos;
  - a 900 × 600, Jugar oculta las noticias para que el perfil y el botón Jugar quepan sin
    desplazarse (captura `04`);
  - a 900 × 600, Complementos oculta las etiquetas de los campos (quedan como nombre accesible),
    reduce alturas y muestra tres columnas de tarjetas; «Recomendado» pasa a la línea siguiente si
    no cabe (captura `18`).
- **Escalado:**
  - medidas en píxeles CSS: el sistema escala a 125 %, 150 % o 200 % sin `LayoutTransform`;
  - no se reduce el contenido para que quepa;
  - a 150 % en una pantalla de 1366 × 768, el mínimo de 900 × 600 equivale a 1350 × 900 px
    físicos y **no cabe en altura**. Hay que bajar el mínimo o permitir desplazamiento (D14).
    Se comprobará en la app real.
- **Teclado:**
  - orden de tabulación: barra lateral → buscador → lista → acciones → Jugar;
  - en la lista de perfiles, flechas para moverse y Intro para jugar con el perfil elegido;
  - Esc cierra modales y desplegables, y los modales retienen el foco;
  - Ctrl+F lleva al buscador de la página;
  - Complementos: perfil objetivo → buscador → Buscar → pestañas → tipo → filtros → tarjetas
    (Instalar y «⋯» de cada una). Flechas dentro de pestañas y tipo. Intro en el buscador busca.
    Esc cierra «Versiones».
- **Foco visible:**
  - el WPF lo desactiva en botones y listas (`FocusVisualStyle="{x:Null}"`);
  - la propuesta usa un anillo de 2 px `#9DBBFF` con separación de 2 px en todo lo que se puede
    enfocar (capturas `04`, `14` y `18`).
- **Contraste:**

  | Par | Ratio | Resultado |
  |---|---|---|
  | Texto principal sobre el fondo | 16,5:1 | Pasa |
  | Texto secundario sobre el fondo | 6,0:1 | Pasa |
  | Texto secundario sobre una tarjeta | 5,5:1 | Pasa |
  | Texto atenuado WPF (`#5C626C`) | 3,0:1 | Falla: se propone `#7D838D` (4,8:1) |
  | Blanco sobre `#5B8CFF` | 3,16:1 | Solo vale para texto grande |
  | Blanco sobre `#3A68D8` | 5,1:1 | Pasa |
  | Texto oscuro sobre los botones ámbar | 8,9:1 | Pasa |
  | Texto oscuro sobre los botones rosa | 6,8:1 | Pasa |
  | Blanco sobre Instalar violeta `#A07CFF` (WPF) | 3,1:1 | Falla: se propone texto oscuro (6,1:1) |
  | Blanco sobre «Instalado» `#1F9D55` (WPF) | 3,5:1 | Falla: se propone fondo `#15803D` (5,0:1) |
  | Fila desactivada al 45 % (WPF) | < 4,5:1 | Se propone 55 % |

- **Textos largos:**
  - todo el texto de las maquetas cambia entre es, en y pt;
  - los botones no tienen anchura fija;
  - las descripciones pasan a la línea siguiente;
  - los nombres de perfil se cortan con «…» y muestran el nombre completo al pasar el ratón;
  - el caso más largo probado es pt-BR en Ajustes («Configurações», «Ocultar o launcher ao
    jogar»).

## 7. Qué existe y qué falta

**Implementado hoy en Next (solo lectura, interfaz provisional):**

- Biblioteca: elegir una carpeta de datos y ver sus perfiles.
- Vista previa de la importación del launcher antiguo: perfiles, ajustes compatibles, advertencias
  y entradas omitidas.
- Importación real con el comando `kero-import` y con el asistente de la app (Fase 2C).
- Ajustes informativos, sin controles.

**Existe en el WPF y falta migrar:**

- Jugar:
  - instalar y lanzar Vanilla, Forge, Fabric, Quilt y NeoForge;
  - Java;
  - ocultar el launcher al jugar;
  - consola del juego.
- Perfiles: crear, editar, eliminar, abrir carpeta, tiempo jugado, iconos, y compartir o importar
  con código.
- Complementos:
  - Modrinth y CurseForge: mods, texturas y shaders;
  - filtros, versiones e instalados (activar, desactivar, eliminar, actualizar);
  - mods de descarga manual.
- ModPacks: búsqueda, detalle e instalación.
- KeroClient: PvP y Eventos.
- Noticias.
- Cuentas: Microsoft, TecniStudio y sin conexión; skin con visor 3D.
- Ajustes: idioma, resolución, pantalla completa, snapshots, caché, Discord RPC, fuente preferida,
  versión de mods, estadísticas con consentimiento y consola.
- Ventana de bienvenida, avisos flotantes y actualización automática.

**Nuevo, previsto para después:**

- Amigos.
- Actualizaciones firmadas de Next.
- Sesiones guardadas en el almacén seguro del sistema.
- Interfaz probada en Linux y macOS.

## 8. Decisiones (todas aprobadas el 4/12/2026)

| # | Decisión | Resultado |
|---|---|---|
| D1 | Unir «Jugar» y «Perfiles» en una sola pantalla Jugar. | **APROBADO** (4/12/2026), con este ajuste: al abrir, el último perfil jugado va arriba y queda seleccionado; cambiar la selección no reordena; «último jugado» se actualiza cuando Minecraft arranca correctamente. |
| D2 | ~~Unir «Complementos» y «ModPacks» en «Tienda».~~ | **APROBADO** (4/12/2026): no se unen. Maquetas `complementos.html` y `modpacks.html` aprobadas tal como aparecen en las capturas `06`–`08` y `18`–`22`. «Complementos» y «ModPacks» siguen separados en la barra lateral, con la organización del WPF actual y la presentación unificada de fuentes en cada tarjeta. La propuesta de Tienda unificada se descarta. |
| D3 | Botones primarios pequeños con fondo `#3A68D8`, manteniendo `#5B8CFF` en Jugar, enlaces y acentos. | **APROBADO** (4/12/2026) según la recomendación. |
| D4 | Subir el texto atenuado a `#7D838D`. | **APROBADO** (4/12/2026). |
| D5 | Quitar las mayúsculas sostenidas salvo en «JUGAR AHORA». | **APROBADO** (4/12/2026). |
| D6 | Añadir el icono `KeroLogo.png` junto al logotipo de texto. | **APROBADO** (4/12/2026). |
| D7 | Fuente: Segoe UI en Windows y la del sistema en Linux y macOS, o incluir una fuente propia igual en todos. | **APROBADO** (4/12/2026): fuente del sistema. |
| D8 | Noticias como tarjeta secundaria en Jugar, oculta en la ventana mínima. | **APROBADO** (4/12/2026). |
| D9 | KeroClient sigue como sección propia, sin rediseño en esta propuesta. | **APROBADO** (4/12/2026). |
| D10 | Amigos visible en la barra lateral como «Próximamente», sin poder pulsarlo, u oculto hasta que exista. | **APROBADO** (4/12/2026): visible y desactivado. |
| D11 | Barra de título propia como en el WPF, o la nativa del sistema. | **APROBADO con condiciones** (4/12/2026): barra propia en Windows y nativa en macOS y Linux. Hay que conservar mover, redimensionar y maximizar. |
| D12 | Primer arranque: ¿se comprueba solo que existe la carpeta `.TecniLauncher` (sin leer nada) para ofrecer el asistente, o el usuario la elige siempre a mano? | **APROBADO con condiciones** (4/12/2026), para el futuro asistente: solo se comprueba si existe la carpeta conocida `.TecniLauncher`. Se ofrece la importación sin leer su contenido hasta que el usuario acepte. No se busca por todo el equipo ni se importa automáticamente. No se implementa en la entrega de Jugar. |
| D13 | Mantener un color por sección en la navegación. | **APROBADO** (4/12/2026). |
| D14 | Ventana mínima en pantallas pequeñas con escalado alto: bajar el mínimo (por ejemplo, 800 × 520) o mantener 900 × 600 y desplazar el contenido. | **APROBADO con condiciones** (4/12/2026): 800 × 520 como objetivo inicial. La ventana se adapta al espacio disponible y permite desplazamiento. No se da por validado hasta comprobar el escalado real. |
| D15 | Complementos: botón Instalar con texto oscuro sobre el violeta, y «Instalado» en verde `#15803D` con texto blanco. | **APROBADO** (4/12/2026), tal como aparece en las capturas. |

## 9. Fuera de alcance

- No se ha cambiado la app de Next, el launcher WPF ni sus datos.
- No hay maqueta de KeroClient, de crear o editar perfil ni de la consola. Se harán cuando se
  aprueben estas pantallas.
- Siguiente paso, tras la aprobación: convertir los tokens aprobados en CSS de la app y rehacer la
  interfaz provisional pantalla a pantalla, empezando por Jugar.

## 10. Estado de implementación (primera entrega, aprobada el 4/12/2026)

**Hecho (solo lectura):** barra lateral y estilo aprobados (D3–D10, D13); pantalla Jugar conectada
al lector (lista, búsqueda, selección, detalle real, estados de carga, error y vacío, teclado);
Ajustes y acceso a la vista previa de importación; ventana mínima 800 × 520 con desplazamiento
(D14). Capturas en `next/design/screenshots/app/`.

**Pendiente (no terminado):**

| Tema | Estado |
|---|---|
| Barra de título propia en Windows (D11) | Hecha (2026-12-20, sin publicar): `tauri.windows.conf.json` quita el marco y `TitleBar.svelte` dibuja minimizar, maximizar/restaurar y cerrar. Se arrastra, doble clic maximiza y los bordes cambian el tamaño. Linux y macOS siguen con la nativa. |
| Persistencia del último perfil jugado | Hecho. `state.json` (esquema 2) guarda `last_played` solo cuando Minecraft arranca de verdad; al abrir Jugar va arriba y seleccionado. Reglas en `play-vanilla.md`. |
| Validación adicional del escalado (D14) | Parcial. Probado en un equipo Windows a unos 125–150 % reales y a 150 % simulado. Falta comprobar otros equipos, escalados y sistemas. |
| Detección de `.TecniLauncher` al arrancar (D12) | Sin hacer. El asistente existe (abajo), pero el origen se elige siempre a mano. |

**Asistente de importación (Fase 2C, pendiente de revisión):** implementado desde Ajustes ›
Launcher con la maqueta aprobada. Cambios respecto a la maqueta: el paso «Avisos» se llama
«Revisión» y muestra también nuevos, ya importados, conflictos y omitidos; el paso «Origen» pide
además la carpeta de datos de Next (destino) y muestra su ruta; «Confirmar» lista las rutas que se
crean, sustituyen o copian. No recuerda sus carpetas entre reinicios. Probado en Windows con datos
ficticios; falta la prueba visual en Linux y macOS. Detalles en `apps/desktop/README.md`.

**Carpeta de Jugar recordada (pendiente de revisión):** Jugar abre al iniciar la última carpeta de
datos elegida y muestra un error claro si ya no sirve, con «Cambiar carpeta…» y «Volver a leer».
Se guarda solo la ruta, en `preferences.json` de la app, separada de `state.json`. Probado en
Windows con datos ficticios; falta la prueba visual en Linux y macOS.

**Crear y editar perfiles (Fase 2D, pendiente de revisión):** «Crear perfil» en la lista de Jugar
(y en los estados vacíos) y «Editar» en el perfil seleccionado abren un cuadro con el mismo estilo
que el asistente: nombre, versión, loader, versión del loader, memoria e icono. En perfiles
importados la versión y el loader se muestran bloqueados con su motivo. Los errores aparecen junto
a cada campo; los de guardado (datos cambiados, carpeta bloqueada, fallo al escribir) arriba con
sus pasos. «Eliminar» sigue deshabilitado en «…». «Usar código» y «Compartir» siguen
deshabilitados y explicados como códigos de instancia, distintos de «Importar desde
TecniLauncher». Probado en Windows con datos ficticios; falta la prueba visual en Linux y macOS.
