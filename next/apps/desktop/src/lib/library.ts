import { t, tCore } from "./i18n.ts";
// Estado de Jugar al iniciar y al elegir carpeta, sin Svelte, para probarlo con `node --test`.
import type { LibraryChoice, LibraryView, Load, StartupLibrary } from "./types";

export interface PlayStart {
  view: Load<LibraryView>;
  /** Hay una carpeta abierta (aunque haya fallado): se puede «Volver a leer» y «Cambiar». */
  chosen: boolean;
  /** Carpeta recordada que no se pudo abrir al iniciar, para explicarlo en el error. */
  failedFolder: string | null;
}

/** Qué muestra Jugar al iniciar según la carpeta recordada. */
export function fromStartup(s: StartupLibrary): PlayStart {
  if (s.library) return { view: { kind: "ready", data: s.library }, chosen: true, failedFolder: null };
  if (s.error) {
    return { view: { kind: "error", error: { ...s.error, message: tCore(s.error.message) } }, chosen: s.folder !== null, failedFolder: s.folder };
  }
  return { view: { kind: "idle" }, chosen: false, failedFolder: null };
}

/** Aviso cuando la carpeta se abrió pero no se podrá recordar para la próxima vez. */
export function rememberNote(choice: LibraryChoice): string | null {
  return choice.rememberError
    ? t("Esta carpeta no se recordará la próxima vez: {v1}", { v1: tCore(choice.rememberError) })
    : null;
}
