// Única puerta de la interfaz al núcleo.
// La carpeta de Jugar es `.TecniLauncher` (los datos del launcher WPF, usados en el sitio).
// Jugar: `play_start` descarga Minecraft y Java de Mojang en `Global/` y abre el juego (cuenta
// offline, Microsoft o TecniStudio); el avance se consulta con `play_status`.
// La interfaz nunca envía rutas: las carpetas se eligen con el diálogo nativo desde Rust.
// Escrituras: `profile_create` / `profile_update` / `account_set_offline_name` y Jugar, sobre
// `Data/perfiles.json` y `Data/config.json` de la carpeta abierta.
import { invoke } from "@tauri-apps/api/core";
import type {
  WorldHost,
  WorldJoin,
  WorldJoinState,
  WorldLan,
  SocialOverview,
  ChatMessage,
  ReportReason,
  SocialUser,
  AddonUpdate,
  ImportProgress,
  ImportResult,
  ShareResult,
  AccountKind,
  AccountsView,
  AddonHit,
  AddonInstallReport,
  AddonVersion,
  AddonKind,
  AddonSource,
  InstalledAddon,
  CacheSummary,
  ConsoleChunk,
  SkinView,
  StatsView,
  Options,
  Pack,
  PackStatus,
  ManualFile,
  CollectedFiles,
  PackDetails,
  PackVersion,
  ClientsView,
  DeviceCode,
  ActiveAccount,
  GameVersion,
  LoaderChoice,
  LibraryChoice,
  LibraryView,
  PlayStatus,
  ProfileInput,
  SaveResult,
  StartupLibrary,
  ViewError,
} from "./types";
import type { GameOptions } from "./gameOptions";
import { tCore } from "./i18n";
import { toProfileError } from "./profileForm";
import { toPlayError } from "./play";

function toViewError(e: unknown): ViewError {
  if (e && typeof e === "object" && "code" in e && "message" in e) {
    const x = e as ViewError;
    return { ...x, message: tCore(x.message) };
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
/** Guarda el nombre offline en los ajustes de la carpeta abierta (Ajustes › Cuenta). */
export const setOfflineName = (name: string, baseRevision: number) =>
  profileCall<SaveResult>("account_set_offline_name", { name, baseRevision });
/** Edita un perfil de la carpeta abierta. Renombrar mueve su carpeta, como el WPF. */
export const updateProfile = (id: string, input: ProfileInput, baseRevision: number) =>
  profileCall<SaveResult>("profile_update", { id, input, baseRevision });
/** Borra un perfil (y su carpeta si está en Instances), como el WPF. */
export const deleteProfile = (id: string, baseRevision: number) =>
  profileCall<SaveResult>("profile_delete", { id, baseRevision });

async function playCall<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw toPlayError(e);
  }
}

/** Prepara y abre el perfil con el nombre offline guardado. Sigue en segundo plano: ver `playStatus`. */
export const playStart = (profileId: string) => playCall<PlayStatus>("play_start", { profileId });
/** Cancela la descarga en curso (no cierra un juego abierto). */
export const playCancel = () => playCall<PlayStatus>("play_cancel");
/** Cierra Minecraft (botón «Cerrar» con el juego abierto). */
export const playStop = () => playCall<PlayStatus>("play_stop");
export const playStatus = () => playCall<PlayStatus>("play_status");

/** Versiones de Minecraft para el selector (Mojang). */
export const minecraftVersions = (snapshots: boolean) =>
  playCall<GameVersion[]>("catalog_minecraft_versions", { snapshots });
/** Versiones de un loader para una versión de Minecraft, la más nueva primero. */
export const loaderVersions = (loader: Exclude<LoaderChoice, "vanilla">, minecraft: string) =>
  playCall<string[]>("catalog_loader_versions", { loader, minecraft });

/** Abre la carpeta de juego del perfil en el explorador. */
export const openProfileFolder = (profileId: string) =>
  playCall<null>("open_profile_folder", { profileId });

/** Cuentas Microsoft y TecniStudio. Rust nunca devuelve tokens. */
export const accountStatus = () => call<AccountsView>("account_status");
export const accountUse = (active: ActiveAccount) => call<AccountsView>("account_use", { active });
export const accountLogout = (kind: AccountKind) => call<AccountsView>("account_logout", { kind });
export const accountLoginTecnistudio = (email: string, password: string) =>
  call<AccountsView>("account_login_tecnistudio", { email, password });
/** Microsoft: pide un código y abre microsoft.com/link en el navegador. */
export const accountMicrosoftStart = () => call<DeviceCode>("account_microsoft_start");
/** Espera a que el usuario termine en el navegador. */
export const accountMicrosoftWait = () => call<AccountsView>("account_microsoft_wait");
export const accountMicrosoftCancel = () => call<null>("account_microsoft_cancel");

export { toViewError };

/** KeroClient: lista oficial que ve la cuenta en uso. `refresh`: volver a descargarla. */
export const clientList = (refresh: boolean) => playCall<ClientsView>("client_list", { refresh });
/** Guarda la RAM (GB) de un cliente. */
export const clientSetRam = (clientId: string, gb: number) =>
  playCall<null>("client_set_ram", { clientId, gb });
/** Recuerda la versión PvP elegida (`Data/tecniclient_pvp.txt`, como el WPF). */
export const clientSetPvp = (clientId: string) => playCall<null>("client_set_pvp", { clientId });
/** Instala o actualiza el cliente si hace falta y lo abre. El avance: `playStatus` (id `keroclient:<id>`). */
export const clientPlay = (clientId: string) => playCall<PlayStatus>("client_play", { clientId });

/** Complementos (Modrinth) del perfil `profileId`. */
export const addonsSearch = (
  profileId: string,
  source: AddonSource,
  kind: AddonKind,
  query: string,
  category: string | null,
  offset: number,
) => playCall<AddonHit[]>("addons_search", { profileId, source, kind, query, category, offset });
export const addonsInstall = (
  profileId: string,
  source: AddonSource,
  kind: AddonKind,
  projectId: string,
  versionId: string | null = null,
) => playCall<AddonInstallReport>("addons_install", { profileId, source, kind, projectId, versionId });
/** Versiones compatibles con el perfil (la más nueva primero), para «⋯». */
export const addonsVersions = (profileId: string, source: AddonSource, kind: AddonKind, projectId: string) =>
  playCall<AddonVersion[]>("addons_versions", { profileId, source, kind, projectId });
/** Archivos instalados con una versión más nueva (como «Buscar actualizaciones» del WPF). */
export const addonsUpdates = (profileId: string, kind: AddonKind) =>
  playCall<AddonUpdate[]>("addons_updates", { profileId, kind });
export const addonsApplyUpdates = (profileId: string, kind: AddonKind, updates: AddonUpdate[]) =>
  playCall<{ updated: number; failed: string[] }>("addons_apply_updates", { profileId, kind, updates });
export interface UpdateInfo {
  current: string;
  version: string;
  critical: boolean;
  notes: string[];
  /** `stable`, `beta` o `legacy` (`next.json` de la 0.1). */
  channel: "stable" | "beta" | "legacy";
}
/** Versión nueva de Next (o `null`). */
export const updateCheck = () => call<UpdateInfo | null>("update_check");
/** Windows (`-setup.exe`) y Linux (AppImage): baja la actualización, comprueba la firma, la instala
 *  y reinicia Next. En el resto abre la página de la versión en el navegador y devuelve `true`. */
export const updateInstall = () => playCall<boolean>("update_install");
/** ¿Toca mostrar la bienvenida o preguntar por las estadísticas? */
export const onboardingGet = () => call<{ showWelcome: boolean; askConsent: boolean }>("onboarding_get");
export const onboardingDone = (welcome: boolean, consent: boolean) => call<null>("onboarding_done", { welcome, consent });
/** Fuentes disponibles en esta compilación (CurseForge necesita su clave al compilar). */
export const addonsSources = () => call<{ curseforge: boolean }>("addons_sources");
export const addonsInstalled = (profileId: string, kind: AddonKind, identify: boolean) =>
  playCall<InstalledAddon[]>("addons_installed", { profileId, kind, identify });
export const addonsSetEnabled = (profileId: string, kind: AddonKind, file: string, enabled: boolean) =>
  playCall<null>("addons_set_enabled", { profileId, kind, file, enabled });
export const addonsRemove = (profileId: string, kind: AddonKind, file: string) =>
  playCall<null>("addons_remove", { profileId, kind, file });

/** Modpacks (Modrinth o CurseForge). */
export const modpacksSearch = (source: AddonSource, query: string, offset: number) =>
  playCall<Pack[]>("modpacks_search", { source, query, offset });
export const modpacksVersions = (source: AddonSource, packId: string) =>
  playCall<PackVersion[]>("modpacks_versions", { source, packId });
/** Empieza a instalar en segundo plano: ver `modpacksStatus`. */
export const modpacksInstall = (
  source: AddonSource,
  packId: string,
  versionId: string,
  title: string,
  iconUrl: string | null,
) => playCall<PackStatus>("modpacks_install", { source, packId, versionId, title, iconUrl });
export const modpacksStatus = () => playCall<PackStatus>("modpacks_status");
export const modpacksCancel = () => playCall<PackStatus>("modpacks_cancel");
/** Descripción completa (bloques seguros, nunca HTML) y galería. */
export const modpacksDetails = (source: AddonSource, packId: string) =>
  playCall<PackDetails>("modpacks_details", { source, packId });
export const modpacksOpenLink = (url: string) => playCall<void>("modpacks_open_link", { url });
/** Archivos que le faltan a un perfil de modpack (descarga bloqueada en CurseForge). */
export const modpacksMissing = (profileId: string) => playCall<ManualFile[]>("modpacks_missing", { profileId });
export const modpacksOpenPage = (profileId: string, sha1: string) => playCall<void>("modpacks_open_page", { profileId, sha1 });
/** Busca en Descargas (o en otra carpeta si `pick`); `null` si se canceló la elección. */
export const modpacksCollect = (profileId: string, pick: boolean) =>
  playCall<CollectedFiles | null>("modpacks_collect", { profileId, pick });

/** Ajustes › Launcher (se guardan en `Data/config.json`, como el WPF). */
export const optionsGet = () => playCall<Options>("options_get");
export const optionsSet = (options: Options) => playCall<Options>("options_set", { options });
export const optionsCacheSize = () => playCall<CacheSummary>("options_cache_size");
export const optionsClearCache = () => playCall<number>("options_clear_cache");
/** Opciones de Minecraft para perfiles nuevos (solo las elegidas). */
export const gameOptionsGet = () => playCall<GameOptions>("game_options_get");
export const gameOptionsSet = (options: GameOptions) => playCall<GameOptions>("game_options_set", { options });
/** Las que tiene ahora un perfil. Solo lee. */
/** «Aplicar mis opciones» a un perfil que ya existe (con copia previa). Devuelve cuántas cambiaron. */
export const gameOptionsApply = (id: string) => playCall<number>("game_options_apply", { id });
export const gameOptionsFromProfile = (id: string) => playCall<GameOptions>("game_options_from_profile", { id });
/** Al abrirse el juego: oculta o minimiza la ventana; Rust la vuelve a mostrar al terminar. */
/** Consola de depuración: texto nuevo del registro del juego desde `offset`. */
export const consoleRead = (file: string, offset: number) =>
  playCall<ConsoleChunk>("console_read", { file, offset });

/** Estadísticas voluntarias (desactivadas por defecto). */
export const statsStatus = () => playCall<StatsView>("stats_status");
export const statsSet = (enabled: boolean) => playCall<StatsView>("stats_set", { enabled });
/** Skin de la cuenta activa (o la pública del nombre offline). */
export const skinInfo = (offlineName: string | null) => playCall<SkinView>("skin_info", { offlineName });
/** Abre en el navegador uno de los enlaces fijos de la app. */
/** Ventana (barra propia en Windows, ver `src-tauri/src/window.rs`). */
export interface WindowState {
  custom: boolean;
  maximized: boolean;
  os: "windows" | "linux" | "macos" | string;
}
export const windowState = () => invoke<WindowState>("window_state");
export const windowMinimize = () => invoke<void>("window_minimize");
export const windowToggleMaximize = () => invoke<boolean>("window_toggle_maximize");
export const windowClose = () => invoke<void>("window_close");
export const windowStartDrag = () => invoke<void>("window_start_drag");
export const openLink = (link: "skinTecnistudio" | "skinMinecraft" | "privacy" | "discord" | "github") =>
  playCall<null>("open_link", { link });

/** Sube el perfil a TecniStudio y devuelve su código de 6 dígitos (como el WPF). */
export const shareCreate = (profileId: string, mods: boolean, shaders: boolean, textures: boolean) =>
  playCall<ShareResult>("share_create", { profileId, mods, shaders, textures });
/** Crea un perfil desde un código de 6 dígitos. */
export const shareImport = (code: string) => playCall<ImportResult>("share_import", { code });
/** Avance de la importación; `null` si no hay ninguna. */
export const shareImportStatus = () => playCall<ImportProgress | null>("share_import_status");
/** Cancela: se borra el perfil a medias. */
export const shareImportCancel = () => playCall<ImportProgress | null>("share_import_cancel");

// --- Amigos (cuenta activa Microsoft o TecniStudio; los tokens no salen de Rust) ---
const friends = <T>(action: string, args?: Record<string, unknown>) =>
  playCall<T>("friends_call", { action, args: args ?? null });
export const friendsOverview = () => friends<SocialOverview>("overview");
export const friendsFind = (name: string) => friends<SocialUser[]>("find", { name });
export const friendsSend = (target: string) => friends<{ result: "sent" | "friends" }>("send", { target });
export const friendsRespond = (request: string, accept: boolean) => friends("respond", { request, accept });
export const friendsCancel = (request: string) => friends("cancel", { request });
export const friendsRemove = (target: string) => friends("remove", { target });
export const friendsBlock = (target: string) => friends("block", { target });
export const friendsUnblock = (target: string) => friends("unblock", { target });
/** Latido: sigues en línea. Devuelve también los no leídos y cuántos amigos hay en línea. */
export const friendsHeartbeat = () =>
  friends<{ unread?: Record<string, number>; friendsOnline?: number }>("heartbeat", { online: true });
export const friendsSettings = (s: Partial<Pick<SocialOverview["me"], "allowRequests" | "presenceVisible" | "lastSeenVisible">>) =>
  friends("settings", s);
export const chatSend = (target: string, body: string) => friends<ChatMessage>("chat_send", { target, body });
export const chatList = (target: string, after = 0) => friends<ChatMessage[]>("chat_list", { target, after });
export const friendsReport = (target: string, reason: ReportReason) => friends("report", { target, reason });

// --- Mundos de amigos (P2P). Los errores llegan como texto ya listo para mostrar. ---
async function world<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw new Error(typeof e === "string" ? e : e instanceof Error ? e.message : String(e));
  }
}
export const worldLan = () => world<WorldLan | null>("world_lan");
export const worldHostStart = (port: number, version: string, loader: string) =>
  world<WorldHost>("world_host_start", { port, version, loader });
export const worldHostView = () => world<WorldHost | null>("world_host_view");
export const worldHostKick = (id: string) => world<void>("world_host_kick", { id });
export const worldHostStop = () => world<void>("world_host_stop");
export const worldJoin = (invite: string, hostName: string | null) =>
  world<WorldJoin>("world_join", { invite, hostName });
export const worldJoinView = () => world<WorldJoinState>("world_join_view");
export const worldJoinStop = () => world<void>("world_join_stop");
export const worldPlay = (profileId: string) => playCall<PlayStatus>("world_play", { profileId });
export { parseWorldInvite } from "./invite";
