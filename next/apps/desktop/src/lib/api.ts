// Única puerta de la interfaz al núcleo. Solo comandos de lectura.
// La interfaz nunca envía rutas: las carpetas se eligen con el diálogo nativo desde Rust.
import { invoke } from "@tauri-apps/api/core";
import type { LegacyPreviewView, LibraryView, ViewError } from "./types";

function toViewError(e: unknown): ViewError {
  if (e && typeof e === "object" && "code" in e && "message" in e) {
    return e as ViewError;
  }
  return { code: "io", message: String(e) };
}

async function call<T>(cmd: string): Promise<T> {
  try {
    return await invoke<T>(cmd);
  } catch (e) {
    throw toViewError(e);
  }
}

/** Abre el diálogo de carpetas. `null` si el usuario cancela. */
export const chooseLibraryFolder = () => call<LibraryView | null>("choose_library_folder");
/** Vuelve a leer la carpeta elegida. `null` si aún no se eligió ninguna. */
export const reloadLibrary = () => call<LibraryView | null>("reload_library");
export const chooseLegacyFolder = () => call<LegacyPreviewView | null>("choose_legacy_folder");
export const reloadLegacyPreview = () => call<LegacyPreviewView | null>("reload_legacy_preview");

export { toViewError };
