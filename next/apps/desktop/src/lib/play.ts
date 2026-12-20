import { t, tCore } from "./i18n.ts";
// Barra de Jugar sin Svelte, para probarla con `node --test`.
import type { InstallProgress, LibraryProfile, PlayError, PlayStatus } from "./types";

/** Mismas reglas que el núcleo: 3–16 letras sin acentos, números o «_». */
export function playerNameError(name: string): string | null {
  const n = name.trim();
  if (/^[A-Za-z0-9_]{3,16}$/.test(n)) return null;
  return t("De 3 a 16 caracteres: letras sin acentos, números o _.");
}

/** Nombre guardado si vale para jugar; si no, `null` (hay que elegir uno). */
export function usableName(saved: string | null): string | null {
  return saved && playerNameError(saved) === null ? saved.trim() : null;
}

export const isBusy = (s: PlayStatus) => s.state === "preparing" || s.state === "running";

/** Perfil del estado (si lo hay). */
export const statusProfile = (s: PlayStatus) => (s.state === "idle" ? null : s.profileId);

/** Por qué no se puede pulsar JUGAR ahora, o `null`. */
export function playDisabledReason(
  profile: LibraryProfile,
  status: PlayStatus,
  savedName: string | null,
  /** Se juega con una cuenta (Microsoft o TecniStudio): no hace falta nombre offline. */
  hasAccount = false,
): string | null {
  if (profile.playBlock) return tCore(profile.playBlock.message);
  if (isBusy(status)) {
    return statusProfile(status) === profile.id
      ? null
      : t("Ya hay otra instalación o partida en marcha.");
  }
  if (!hasAccount && !usableName(savedName)) return t("Elige tu nombre de jugador offline para poder jugar.");
  return null;
}

/** El estado cambió de forma que hay que volver a leer la carpeta (último jugado o tiempo). */
export function needsReload(before: PlayStatus, after: PlayStatus): boolean {
  const startedNow =
    after.state === "running" && after.started && !(before.state === "running" && before.started);
  const endedNow = after.state === "exited" && before.state !== "exited";
  return startedNow || endedNow;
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
  if (!p || p.stage === "metadata") return t("Buscando la versión…");
  if (p.stage === "checking") {
    return t("Comprobando archivos: {v1} de {v2}", { v1: p.filesDone, v2: p.filesTotal });
  }
  if (!p.bytesTotal && p.current) return t("Descargando {v1} · {v2}", { v1: tCore(p.current), v2: mb(p.bytesDone) });
  return t("Descargando {v1} de {v2} archivos · {v3} de {v4}", { v1: p.filesDone, v2: p.filesTotal, v3: mb(p.bytesDone), v4: mb(p.bytesTotal) });
}

/** «1 h 5 min», «3 min», «menos de 1 min». */
export function sessionText(seconds: number): string {
  if (seconds < 60) return t("menos de 1 min");
  const m = Math.floor(seconds / 60);
  if (m < 60) return `${m} min`;
  return `${Math.floor(m / 60)} h ${m % 60} min`;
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

/** Qué contar del estado para el perfil `profileId`. `null` = nada que contar. Mensajes cortos. */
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
    return isBusy(s) ? v("info", t("Hay otro perfil en marcha.")) : null;
  }
  const code = (c: number | null) => (c === null ? "" : ` (${t("código {v1}", { v1: c })})`);
  switch (s.state) {
    case "preparing":
      return s.cancelling
        ? v("warn", t("Cancelando…"))
        : v("info", t("Preparando Minecraft {v1}", { v1: s.version }), progressText(s.progress));
    case "running": {
      if (!s.started) return v("info", t("Abriendo Minecraft…"));
      const who = t("Jugando como {v1}", { v1: s.playerName });
      if (s.recordError) return v("warn", who, t("No se pudo guardar el tiempo de juego."));
      if (s.noPass)
        return v("warn", who, t("TecniStudio no respondió: puedes jugar, pero no entrar a mundos de amigos ni servidores. Cierra y vuelve a abrir el juego más tarde."));
      if (s.skinsError) return v("warn", who, t("Juegas sin skins ni capas de TecniStudio: el servidor de skins no respondió."));
      return v("ok", who);
    }
    case "exited": {
      if (!s.started && !s.stopped) {
        return {
          ...v("error", t("Minecraft no pudo abrirse") + code(s.exit.code), t("Mira las últimas líneas del juego.")),
          lines: s.exit.lastLines.slice(-12),
        };
      }
      const played = s.started ? t("Jugaste {v1}.", { v1: sessionText(s.secondsPlayed) }) : null;
      const saved = s.recordError ? " " + t("No se pudo guardar el tiempo de juego.") : "";
      if (s.stopped) return v("info", t("Cerraste Minecraft."), played ? played + saved : null);
      if (s.exit.success) return v(s.recordError ? "warn" : "ok", t("Partida terminada."), played + saved);
      return {
        ...v("error", t("Minecraft se cerró por un error") + code(s.exit.code), played + saved),
        lines: s.exit.lastLines.slice(-12),
      };
    }
    case "failed":
      return errorView(s.error);
    case "cancelled":
      return v("warn", t("Descarga cancelada."));
  }
}

export function errorView(e: PlayError): StatusView {
  return { tone: "error", title: tCore(e.message), detail: null, steps: (e.recovery ?? []).map(tCore), lines: [] };
}

export function toPlayError(e: unknown): PlayError {
  if (e && typeof e === "object" && "code" in e && "message" in e) {
    const x = e as PlayError;
    return { code: x.code, message: tCore(x.message), recovery: (x.recovery ?? []).map(tCore) };
  }
  return { code: "io", message: String(e), recovery: [] };
}
