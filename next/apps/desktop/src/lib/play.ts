// Barra de Jugar sin Svelte, para probarla con `node --test`.
import type { InstallProgress, LibraryProfile, PlayError, PlayStatus } from "./types";

/** Mismas reglas que el núcleo: 3–16 letras sin acentos, números o «_». */
export function playerNameError(name: string): string | null {
  const n = name.trim();
  if (/^[A-Za-z0-9_]{3,16}$/.test(n)) return null;
  return "De 3 a 16 caracteres: letras sin acentos, números o _.";
}

/** Nombre propuesto: el guardado en Next si es válido; si no, vacío para que lo escriba. */
export function initialPlayerName(saved: string | null): string {
  return saved && playerNameError(saved) === null ? saved.trim() : "";
}

export const isBusy = (s: PlayStatus) => s.state === "preparing" || s.state === "running";

/** Perfil del estado (si lo hay). */
export const statusProfile = (s: PlayStatus) => (s.state === "idle" ? null : s.profileId);

/** Por qué no se puede pulsar JUGAR ahora, o `null`. */
export function playDisabledReason(
  profile: LibraryProfile,
  status: PlayStatus,
  name: string,
): string | null {
  if (profile.playBlock) return profile.playBlock.message;
  if (isBusy(status)) {
    return statusProfile(status) === profile.id
      ? null
      : "Ya hay otra instalación o partida en marcha.";
  }
  return playerNameError(name);
}

function mb(bytes: number): string {
  return `${(bytes / 1_048_576).toFixed(bytes >= 10 * 1_048_576 ? 0 : 1)} MB`;
}

/** 0–1, o `null` si aún no se sabe el total. */
export function progressFraction(p: InstallProgress | null): number | null {
  if (!p || p.stage === "metadata") return null;
  if (p.stage === "checking") return p.filesTotal ? p.filesDone / p.filesTotal : null;
  return p.bytesTotal ? Math.min(1, p.bytesDone / p.bytesTotal) : null;
}

export function progressText(p: InstallProgress | null): string {
  if (!p || p.stage === "metadata") return "Consultando a Mojang los datos de la versión y de Java…";
  if (p.stage === "checking") {
    return `Comprobando archivos ya descargados: ${p.filesDone} de ${p.filesTotal}`;
  }
  return `Descargando ${p.filesDone} de ${p.filesTotal} archivos · ${mb(p.bytesDone)} de ${mb(p.bytesTotal)}`;
}

export interface StatusView {
  tone: "info" | "ok" | "warn" | "error";
  title: string;
  detail: string | null;
  /** Pasos para resolver un error. */
  steps: string[];
  /** Últimas líneas de salida si el juego se cerró con error. */
  lines: string[];
}

/** Qué contar del estado para el perfil `profileId`. `null` = nada que contar. */
export function statusView(s: PlayStatus, profileId: string): StatusView | null {
  if (s.state === "idle") return null;
  const other = s.profileId !== profileId;
  const v = (tone: StatusView["tone"], title: string, detail: string | null = null): StatusView => ({
    tone,
    title,
    detail,
    steps: [],
    lines: [],
  });
  if (other) {
    return isBusy(s) ? v("info", "Hay otro perfil preparándose o en juego.") : null;
  }
  switch (s.state) {
    case "preparing":
      return s.cancelling
        ? v("warn", "Cancelando…", "Se conserva lo ya comprobado.")
        : v("info", `Preparando Minecraft ${s.version}`, progressText(s.progress));
    case "running":
      return v(
        "ok",
        `Minecraft abierto como ${s.playerName} (offline)`,
        s.downloadedFiles > 0
          ? `Se descargaron ${s.downloadedFiles} archivos. Java ${s.javaVersion} de Mojang.`
          : `Todo estaba descargado. Java ${s.javaVersion} de Mojang.`,
      );
    case "exited":
      if (s.exit.success) return v("ok", "Minecraft se cerró correctamente.");
      return {
        ...v(
          "error",
          `Minecraft se cerró con un error${s.exit.code === null ? "" : ` (código ${s.exit.code})`}.`,
          `Salida completa: ${s.logFile}`,
        ),
        lines: s.exit.lastLines.slice(-12),
      };
    case "failed":
      return errorView(s.error);
    case "cancelled":
      return v("warn", "Instalación cancelada.", "Lo ya comprobado se conserva. Puedes volver a pulsar Jugar.");
  }
}

export function errorView(e: PlayError): StatusView {
  return { tone: "error", title: e.message, detail: null, steps: e.recovery ?? [], lines: [] };
}

export function toPlayError(e: unknown): PlayError {
  if (e && typeof e === "object" && "code" in e && "message" in e) {
    const x = e as PlayError;
    return { code: x.code, message: x.message, recovery: x.recovery ?? [] };
  }
  return { code: "io", message: String(e), recovery: [] };
}
