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
}

export interface LibraryView {
  folder: string;
  hasData: boolean;
  revision: number;
  /** En orden de pantalla: el último jugado (si se conoce) primero. */
  profiles: LibraryProfile[];
  /** Último perfil con el que Minecraft arrancó bien. Hoy siempre `null` (esquema 1). */
  lastPlayedId: string | null;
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

/** Estado de una carga en pantalla. */
export type Load<T> =
  | { kind: "idle" }
  | { kind: "loading" }
  | { kind: "ready"; data: T }
  | { kind: "error"; error: ViewError };
