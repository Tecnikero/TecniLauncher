// Tipos de las vistas que devuelve el núcleo (`next/crates/kero-view`).
// Mantener en sincronía con los `#[derive(Serialize)]` de ese crate (camelCase).
// Pendiente: generarlos desde Rust en una fase posterior.

export type ErrorCode =
  | "folder_not_found"
  | "not_a_folder"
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
  /** Siempre `true`: los perfiles vienen de `perfiles.json`; versión y loader no se cambian. */
  imported: boolean;
  /** `null` si se puede jugar desde Next; si no, el motivo. */
  playBlock: PlayBlock | null;
}

export interface PlayBlock {
  code: "external_folder" | "loader";
  message: string;
}

export interface LibraryView {
  folder: string;
  hasData: boolean;
  revision: number;
  /** En orden de pantalla: el último jugado (si se conoce) primero. */
  profiles: LibraryProfile[];
  /** Último perfil jugado (`UltimoPerfil` de `config.json`). */
  lastPlayedId: string | null;
  /** Nombre offline guardado (Ajustes › Cuenta). */
  offlineName: string | null;
  /** UUID offline de ese nombre (igual que en el WPF), o `null` si el nombre no vale para jugar. */
  offlineUuid: string | null;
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

// --- Crear y editar perfiles (`next/crates/kero-profiles`) ---------------------------------------

/** Versión de Minecraft del selector (`kero-minecraft::catalog`). */
export interface GameVersion {
  id: string;
  kind: string;
}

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
  /** Obligatorio al crear. Al editar, `null` = no cambiar (siempre `null`: versión y loader no se cambian). */
  game: GameInput | null;
  /** `null` = la memoria por defecto del launcher. */
  memoryMb: number | null;
  icon: IconInput;
}

export type ProfileField =
  | "name"
  | "minecraftVersion"
  | "loader"
  | "loaderVersion"
  | "memoryMb"
  | "icon"
  | "offlineName";

export type ProfileErrorCode =
  | "no_folder"
  | "invalid"
  | "name_in_use"
  | "game_locked"
  | "not_found"
  | "changed"
  | "locked"
  | "in_use"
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

export interface ShareResult {
  code: string;
  mods: number;
  shaders: number;
  textures: number;
  skipped: number;
}

/** Importación por código en marcha. */
export interface ImportProgress {
  done: number;
  total: number;
  cancelling: boolean;
}

export interface ImportResult {
  profileId: string;
  name: string;
  installed: number;
  failed: string[];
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
      /** `msa` (Microsoft) o `mojang` (TecniStudio); `null` = offline. */
      accountType?: string | null;
      downloadedFiles: number;
      javaVersion: string;
      /** Arranque confirmado: la ventana de Minecraft se abrió. */
      started: boolean;
      recordError: string | null;
      /** Se juega sin las skins de TecniStudio: no se pudieron preparar. */
      skinsError?: string | null;
      noPass?: boolean;
    }
  | {
      state: "exited";
      profileId: string;
      exit: GameExit;
      logFile: string;
      /** `false`: se cerró antes de abrir su ventana (no cuenta). */
      started: boolean;
      secondsPlayed: number;
      recordError: string | null;
      /** Lo cerró el jugador con «Cerrar» desde Next. */
      stopped: boolean;
    }
  | { state: "failed"; profileId: string; error: PlayError }
  | { state: "cancelled"; profileId: string };

// --- Cuentas --------------------------------------------------------------------------------------

export type AccountKind = "microsoft" | "tecnistudio";
export type ActiveAccount = "offline" | AccountKind;

export interface AccountInfo {
  name: string;
  uuid: string;
}

/** Código para escribir en microsoft.com/link (no es secreto). */
export interface DeviceCode {
  userCode: string;
  verificationUri: string;
  expiresIn: number;
}

/** Cuentas conectadas (sin tokens). */
export interface AccountsView {
  active: ActiveAccount;
  microsoft: AccountInfo | null;
  tecnistudio: AccountInfo | null;
  /** Esta compilación incluye la conexión con TecniStudio. */
  tecnistudioAvailable: boolean;
}

/** Un cliente de KeroClient (lista oficial). */
export interface ClientView {
  id: string;
  name: string;
  version: string;
  description: string;
  icon: string;
  mods: string[];
  minecraftVersion: string;
  loader: string;
  event: boolean;
  /** "" si no está instalado. */
  installedVersion: string;
  ramGb: number;
}

export interface ClientsView {
  pvp: ClientView[];
  events: ClientView[];
  /** Versión PvP elegida la última vez. */
  selectedPvp: string | null;
}

/** Complementos (Modrinth). */
export type AddonKind = "mod" | "resourcepack" | "shader";

export interface AddonUpdate {
  file: string;
  title: string;
  source: AddonSource;
  projectId: string;
  versionId: string;
  versionName: string;
}
export type AddonSource = "modrinth" | "curseforge";

export interface AddonHit {
  projectId: string;
  slug: string;
  title: string;
  description: string;
  author: string;
  iconUrl: string | null;
  downloads: number;
  categories: string[];
}

export interface AddonVersion {
  projectId: string;
  versionId: string;
  name: string;
  /** `release`, `beta` o `alpha`. */
  versionType: string;
  filename: string;
  url: string;
  sha1: string;
}

export interface AddonInstallReport {
  installed: string[];
  /** Dependencias obligatorias sin versión compatible. */
  missing: string[];
}

export interface InstalledAddon {
  file: string;
  /** Dónde se reconoció el archivo, o `null`. */
  source: AddonSource | null;
  enabled: boolean;
  size: number;
  projectId: string | null;
  title: string | null;
  iconUrl: string | null;
}

/** Modpacks. */
export interface Pack {
  id: string;
  title: string;
  description: string;
  author: string;
  iconUrl: string | null;
  downloads: number;
  url: string;
}

export interface PackVersion {
  id: string;
  name: string;
  gameVersions: string[];
  versionType: string;
}

export interface ManualFile {
  name: string;
  url: string | null;
  folder: string;
  sha1: string;
}

export type DescInline =
  | { kind: "text"; text: string; bold: boolean; italic: boolean }
  | { kind: "code"; text: string }
  | { kind: "link"; text: string; url: string }
  | { kind: "break" };

export type DescBlock =
  | { kind: "heading"; level: number; inlines: DescInline[] }
  | { kind: "paragraph"; inlines: DescInline[] }
  | { kind: "quote"; inlines: DescInline[] }
  | { kind: "list"; ordered: boolean; items: DescInline[][] }
  | { kind: "code"; text: string }
  | { kind: "image"; url: string; alt: string; link: string | null }
  | { kind: "rule" };

export interface PackDetails {
  body: DescBlock[];
  gallery: { url: string; thumb: string; title: string }[];
}

export interface CollectedFiles {
  found: string[];
  missing: ManualFile[];
}

export type PackStatus =
  | { state: "idle" }
  | { state: "working"; title: string; step: "pack" | "files" | "finishing"; done: number; total: number; cancelling: boolean }
  | { state: "done"; title: string; profileId: string; profileName: string; manual: ManualFile[] }
  | { state: "failed"; title: string; error: PlayError }
  | { state: "cancelled"; title: string };

/** Ajustes › Launcher. */
export interface Options {
  showSnapshots: boolean;
  gameWidth: number;
  gameHeight: number;
  fullscreen: boolean;
  preferredSource: AddonSource;
  preferLatestVersion: boolean;
  hideOnPlay: boolean;
  discordRpc: boolean;
  debugConsole: boolean;
  /** `es-ES`, `en-US` o `pt-BR`. */
  language: string;
  /** RAM para perfiles nuevos (MB). */
  defaultMemoryMb: number;
  /** Recibir versiones beta de Next. */
  betaUpdates: boolean;
}

/** Bytes que liberaría «Limpiar caché». */
export interface CacheSummary {
  total: number;
  installers: number;
  logs: number;
  temporary: number;
  items: number;
}

/** Trozo nuevo del registro del juego (consola de depuración). */
export interface ConsoleChunk {
  file: string;
  text: string;
  next: number;
  reset: boolean;
  running: boolean;
}

export interface StatsView {
  available: boolean;
  enabled: boolean;
  /** Tras desactivar: `false` si el servidor no confirmó el borrado. */
  deleted: boolean;
}

export interface SkinView {
  account: "offline" | "microsoft" | "tecnistudio";
  name: string;
  skinUrl: string | null;
  capeUrl: string | null;
  viewerUrl: string | null;
}

/** Amigos v1 (función `social` de TecniStudio). */
export type SocialKind = "tecnistudio" | "microsoft";
export interface SocialUser {
  id: string;
  name: string;
  kind: SocialKind;
}
export interface SocialFriend extends SocialUser {
  online: boolean;
  /** ISO, redondeada a 5 min; `null` si la oculta. */
  lastSeen: string | null;
}
export interface SocialRequest extends SocialUser {
  requestId: string;
}
export interface ChatMessage {
  id: number;
  mine: boolean;
  /** Texto plano: se muestra tal cual, nunca como HTML. */
  body: string;
  at: string;
}
export type ReportReason = "spam" | "acoso" | "inapropiado" | "otro";
export interface SocialOverview {
  me: SocialUser & {
    allowRequests: "everyone" | "nobody";
    presenceVisible: "friends" | "nobody";
    lastSeenVisible: "friends" | "nobody";
  };
  friends: SocialFriend[];
  incoming: SocialRequest[];
  outgoing: SocialRequest[];
  blocked: SocialUser[];
}

/** Mundos de amigos P2P (túnel iroh). */
export interface WorldLan {
  /** `null`: dentro de un mundo, pero aún no abierto en LAN. */
  port: number | null;
  version: string;
  loader: string;
  profile: string;
}
/** Por dónde van los datos y el ping (ms) con la otra persona. */
export interface WorldRoute {
  path: "direct" | "relay" | "unknown";
  ping: number | null;
}
export interface WorldHost {
  port: number;
  /** Texto de la invitación (`kero-world:1;…`): vale solo mientras el mundo está abierto. */
  invite: string;
  addrs: string[];
  guests: ({ id: string; name: string } & WorldRoute)[];
}
export interface WorldJoin extends WorldRoute {
  /** `127.0.0.1:<puerto>` para Minecraft. */
  address: string;
  /** La misma, para mostrarla (sin `:25565`). */
  shownAddress: string;
  version: string;
  loader: string;
  /** Cuenta del anfitrión: microsoft | tecnistudio | offline; vacío si no se sabe. */
  hostAccount: string;
  /** Tu cuenta en uso ahora. */
  myAccount: string;
}
export interface WorldJoinState {
  active: WorldJoin | null;
  closed: string | null;
}
