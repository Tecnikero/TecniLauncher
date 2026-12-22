# Lista de KeroClient

`recetas.json` dice qué mods lleva cada cliente. `armar.mjs` lo convierte en el `tecniclients.json`
que lee el launcher, con la dirección y el sha256 de cada mod. Hace falta Node 22 o más nuevo.

## Cambiar algo

1. Si hay un KeroPvP nuevo, sube **solo ese .jar** a R2, con un nombre nuevo (con su versión). No
   pises uno publicado: quien tenga la lista anterior vería un error de hash.
2. Cambia la línea en `recetas.json`:

   | Línea | Qué pone |
   |---|---|
   | `modrinth:sodium` | La última estable para ese Minecraft y loader. |
   | `modrinth:sodium@mc26.3-0.9.2-fabric` | Esa versión (número o id). |
   | `curseforge:238222` | La última. Necesita `KERO_CURSEFORGE_API_KEY`. |
   | `curseforge:238222@5101366` | Ese archivo. |
   | `r2:tecniclient-mc26.3-1.0.4.jar` | Un .jar de R2. |

3. `node armar.mjs recetas.json <TecniLauncher-Data>/tecniclient/tecniclients.json`
4. Revisa lo que dice que cambió y sube `tecniclients.json`.

La versión del cliente sube sola cuando cambian los mods, el loader o Minecraft. Si algo falla, el
archivo no se toca. Sin `@versión`, el mod se actualiza cada vez que se ejecuta el paso 3.

## Launchers viejos

El WPF y Next 0.1.8 y anteriores no conocen `Archivos` y siguen con el zip de `ModpackUrl`. No borres
esos zips de R2 mientras haya gente con esas versiones: se quedan con los mods del zip.

Pruebas: `node --test next/tools/keroclient/armar.test.mjs`.
