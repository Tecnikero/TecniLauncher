// Tipos de las vistas que devuelve el núcleo (`next/crates/kero-view`).
// Mantener en sincronía con los `#[derive(Serialize)]` de ese crate (camelCase).
// Pendiente: generarlos desde Rust en una fase posterior.

export type ErrorCode =
  | "folder_not_found"
  | "not_a_folder"
  | "legacy_data_missing"
  | "legacy_no_valid_data"
  | "store_corrupt"
  | "store_newer_schema"
  | "store_unexpected_link"
  | "prefs_unreadable"
  | "io";

export interface ViewError {
  code: ErrorCode;
  message: string;
}

export interface PathStatus {
  group: "usable" | "incompatible" | "pending";
  label: string;
}

export type IconView =
  | { kind: "builtin"; index: number }
  | { kind: "remote" }
  | { kind: "default" };

export interface LibraryProfile {
  id: string;
  name: string;
  minecraftVersion: string;
  loader: string;
  loaderVersion: string | null;
  gameDir: string;
  gameDirStatus: PathStatus;
  memoryMb: number | null;
  secondsPlayed: number;
  icon: IconView;
  imported: boolean;
  /** `null` si se puede jugar desde Next; si no, el motivo. */
  playBlock: PlayBlock | null;
}

export interface PlayBlock {
  code: "imported" | "external_folder" | "loader";
  message: string;
}

export interface LibraryView {
  folder: string;
  hasData: boolean;
  revision: number;
  /** En orden de pantalla: el último jugado (si se conoce) primero. */
  profiles: LibraryProfile[];
  /** Último perfil con el que Minecraft arrancó bien. Hoy siempre `null` (esquema 1). */
  lastPlayedId: string | null;
  /** Nombre offline de los ajustes de Next, para proponerlo al jugar. */
  offlineName: string | null;
}

export interface LegacyProfile {
  id: string;
  name: string;
  minecraftVersion: string;
  loader: string;
  loaderVersion: string | null;
  gameDir: string;
  gameDirStatus: PathStatus;
  memoryMb: number | null;
  secondsPlayed: number;
  icon: IconView;
}

export interface LegacySettings {
  offlineName: string;
  language: string;
  gameWidth: number;
  gameHeight: number;
  fullscreen: boolean;
  showSnapshots: boolean;
  discordRpc: boolean;
  preferredSource: string;
  preferLatestVersion: boolean;
}

export interface LegacySkipped {
  position: number;
  name: string | null;
  reason: string;
}

export interface LegacyPreviewView {
  folder: string;
  profiles: LegacyProfile[];
  settings: LegacySettings | null;
  lastProfile: string | null;
  warnings: string[];
  skipped: LegacySkipped[];
}

/** Carpeta abierta en Jugar tras elegirla. `rememberError`: por qué no se recordará. */
export interface LibraryChoice {
  library: LibraryView;
  rememberError: string | null;
}

/** Lo que Jugar muestra al iniciar (carpeta recordada). */
export interface StartupLibrary {
  folder: string | null;
  library: LibraryView | null;
  error: ViewError | null;
}

/** Estado de una carga en pantalla. */
export type Load<T> =
  | { kind: "idle" }
  | { kind: "loading" }
  | { kind: "ready"; data: T }
  | { kind: "error"; error: ViewError };

// --- Asistente de importación (`next/crates/kero-wizard`) ---------------------------------------

export type WizardErrorCode =
  | "no_source"
  | "no_destination"
  | "folder_not_found"
  | "not_a_folder"
  | "legacy_data_missing"
  | "legacy_no_valid_data"
  | "source_changed_during_read"
  | "unknown_profiles"
  | "plan_expired"
  | "plan_stale"
  | "nothing_to_import"
  | "busy"
  | "forbidden_destination"
  | "store_corrupt"
  | "store_newer_schema"
  | "store_unexpected_link"
  | "locked"
  | "write_failed"
  | "write_unverified"
  | "io";

export interface WizardError {
  code: WizardErrorCode;
  message: string;
  /** Tras un fallo al aplicar: lo comprobado en el destino después del fallo. */
  checkedState: string | null;
  /** Pasos de recuperación, en orden. */
  recovery: string[];
}

export interface DestView {
  folder: string;
  hasData: boolean;
  revision: number;
  profileCount: number;
}

export type PlanProfileStatus = "new" | "already_imported" | "conflict" | "not_selected";

export interface PlanProfile extends LegacyProfile {
  selected: boolean;
  status: PlanProfileStatus;
  willCreate: boolean;
  reason: string | null;
}

export interface PlanSettings {
  status: "not_selected" | "not_available" | "apply" | "already_imported" | "conflict";
  reason: string | null;
  values: LegacySettings | null;
}

export interface PlannedWrite {
  action: "create" | "replace" | "backup" | "temporary";
  path: string;
  detail: string;
}

export interface PlanView {
  /** Token opaco de un solo uso. El plan autorizado se queda en Rust. */
  token: string;
  sourceFolder: string;
  destFolder: string;
  destHasState: boolean;
  destRevision: number;
  profiles: PlanProfile[];
  settings: PlanSettings;
  warnings: string[];
  skipped: LegacySkipped[];
  summary: {
    create: number;
    alreadyImported: number;
    conflicts: number;
    notSelected: number;
    skippedEntries: number;
    warnings: number;
  };
  hasChanges: boolean;
  writes: PlannedWrite[];
}

export interface ApplyResultView {
  revision: number;
  destFolder: string;
  stateFile: string;
  backup: string | null;
  created: { id: string; name: string }[];
  settingsApplied: boolean;
  verified: boolean;
}

// --- Crear y editar perfiles (`next/crates/kero-profiles`) ---------------------------------------

export type LoaderChoice = "vanilla" | "fabric" | "forge" | "neoforge" | "quilt";

export type IconInput = { kind: "keep" } | { kind: "default" } | { kind: "builtin"; index: number };

export interface GameInput {
  minecraftVersion: string;
  loader: LoaderChoice;
  /** `null` = la última del loader. */
  loaderVersion: string | null;
}

export interface ProfileInput {
  name: string;
  /** Obligatorio al crear. Al editar, `null` = no cambiar (siempre `null` en perfiles importados). */
  game: GameInput | null;
  /** `null` = la memoria por defecto del launcher. */
  memoryMb: number | null;
  icon: IconInput;
}

export type ProfileField = "name" | "minecraftVersion" | "loader" | "loaderVersion" | "memoryMb" | "icon";

export type ProfileErrorCode =
  | "no_folder"
  | "invalid"
  | "name_in_use"
  | "game_locked"
  | "not_found"
  | "changed"
  | "locked"
  | "forbidden_destination"
  | "store_corrupt"
  | "store_newer_schema"
  | "store_unexpected_link"
  | "write_failed"
  | "write_unverified"
  | "io";

export interface ProfileError {
  code: ProfileErrorCode;
  message: string;
  fields: { field: ProfileField; message: string }[];
  recovery: string[];
}

export interface SaveResult {
  /** Perfil creado o editado, para dejarlo seleccionado. */
  profileId: string;
  /** `false` si no había nada que cambiar (no se escribió). */
  written: boolean;
  revision: number;
  backup: string | null;
  /** La carpeta releída después de guardar. */
  library: LibraryView;
}

// --- Jugar ---------------------------------------------------------------------------------------

export type PlayErrorCode =
  | "version_not_found"
  | "unsupported_version"
  | "java_unavailable"
  | "network"
  | "download_corrupt"
  | "rejected"
  | "install_locked"
  | "cancelled"
  | "invalid_player_name"
  | "launch_failed"
  | "io"
  | "busy"
  | "not_playable"
  | "profile_not_found";

export interface PlayError {
  code: PlayErrorCode;
  message: string;
  /** Pasos para resolverlo (del núcleo). */
  recovery: string[];
}

export interface InstallProgress {
  stage: "metadata" | "checking" | "downloading";
  filesDone: number;
  filesTotal: number;
  bytesDone: number;
  bytesTotal: number;
  current: string | null;
}

export interface GameExit {
  code: number | null;
  success: boolean;
  lastLines: string[];
}

export type PlayStatus =
  | { state: "idle" }
  | {
      state: "preparing";
      profileId: string;
      version: string;
      progress: InstallProgress | null;
      cancelling: boolean;
    }
  | {
      state: "running";
      profileId: string;
      pid: number;
      playerName: string;
      downloadedFiles: number;
      javaVersion: string;
    }
  | { state: "exited"; profileId: string; exit: GameExit; logFile: string }
  | { state: "failed"; profileId: string; error: PlayError }
  | { state: "cancelled"; profileId: string };
