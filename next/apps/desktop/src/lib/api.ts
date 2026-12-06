// Única puerta de la interfaz al núcleo.
// Jugar: `play_start` descarga Minecraft y Java de Mojang dentro de la carpeta de datos y abre el
// juego (cuenta offline); el avance se consulta con `play_status`.
// La interfaz nunca envía rutas: las carpetas se eligen con el diálogo nativo desde Rust.
// Escrituras: `import_apply` (aplica el plan guardado en Rust para un token) y
// `profile_create` / `profile_update`, que solo escriben `state.json` de la carpeta abierta en Jugar.
import { invoke } from "@tauri-apps/api/core";
import type {
  ApplyResultView,
  DestView,
  LegacyPreviewView,
  LibraryChoice,
  LibraryView,
  PlanView,
  PlayStatus,
  ProfileInput,
  SaveResult,
  StartupLibrary,
  ViewError,
} from "./types";
import { toWizardError, type ImportApi } from "./importFlow";
import { toProfileError } from "./profileForm";
import { toPlayError } from "./play";

function toViewError(e: unknown): ViewError {
  if (e && typeof e === "object" && "code" in e && "message" in e) {
    return e as ViewError;
  }
  return { code: "io", message: String(e) };
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw toViewError(e);
  }
}

async function wizardCall<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw toWizardError(e);
  }
}

/** Al iniciar: la carpeta recordada, si la hay (nunca falla: el error viene dentro). */
export const startupLibrary = () => call<StartupLibrary>("startup_library");
/** Abre el diálogo de carpetas y recuerda la elegida. `null` si el usuario cancela. */
export const chooseLibraryFolder = () => call<LibraryChoice | null>("choose_library_folder");
/** Vuelve a leer la carpeta elegida. `null` si aún no se eligió ninguna. */
export const reloadLibrary = () => call<LibraryView | null>("reload_library");

async function profileCall<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw toProfileError(e);
  }
}

/** Crea un perfil en la carpeta abierta. `baseRevision`: la revisión que se ve en Jugar. */
export const createProfile = (input: ProfileInput, baseRevision: number) =>
  profileCall<SaveResult>("profile_create", { input, baseRevision });
/** Edita un perfil de la carpeta abierta (solo en los datos de Next). */
export const updateProfile = (id: string, input: ProfileInput, baseRevision: number) =>
  profileCall<SaveResult>("profile_update", { id, input, baseRevision });

async function playCall<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw toPlayError(e);
  }
}

/** Prepara y abre el perfil con el nombre offline. Sigue en segundo plano: ver `playStatus`. */
export const playStart = (profileId: string, playerName: string) =>
  playCall<PlayStatus>("play_start", { profileId, playerName });
/** Cancela la descarga en curso (no cierra un juego abierto). */
export const playCancel = () => playCall<PlayStatus>("play_cancel");
export const playStatus = () => playCall<PlayStatus>("play_status");

/** Comandos del asistente de importación. */
export const importApi: ImportApi = {
  reset: () => wizardCall<void>("import_reset"),
  cancel: () => wizardCall<void>("import_cancel"),
  chooseSource: () => wizardCall<LegacyPreviewView | null>("import_choose_source"),
  chooseDest: () => wizardCall<DestView | null>("import_choose_dest"),
  prepare: (profileIds, settings) =>
    wizardCall<PlanView>("import_prepare", { profileIds, settings }),
  apply: (token) => wizardCall<ApplyResultView>("import_apply", { token }),
  openInPlay: () => call<LibraryChoice | null>("import_open_in_play"),
};

export { toViewError, toWizardError };
