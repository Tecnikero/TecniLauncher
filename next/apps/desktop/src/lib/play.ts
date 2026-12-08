import { t } from "./i18n.ts";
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
  if (profile.playBlock) return profile.playBlock.message;
  if (isBusy(status)) {
    return statusProfile(status) === profile.id
      ? null
      : t("Ya hay otra instalación o partida en marcha.");
  }
  if (!hasAccount && !usableName(savedName)) return t("Elige tu nombre de jugador offline para poder jugar.");
  return null;
}

/** La ventana de Minecraft acaba de abrirse (para ocultar o minimizar el launcher). */
export function gameOpened(before: PlayStatus, after: PlayStatus): boolean {
  return after.state === "running" && after.started && !(before.state === "running" && before.started);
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
  if (!p || p.stage === "metadata") return t("Consultando a Mojang los datos de la versión y de Java…");
  if (p.stage === "checking") {
    return t("Comprobando archivos ya descargados: {v1} de {v2}", { v1: p.filesDone, v2: p.filesTotal });
  }
  if (!p.bytesTotal && p.current) return t("Descargando {v1} · {v2}", { v1: p.current, v2: mb(p.bytesDone) });
  return t("Descargando {v1} de {v2} archivos · {v3} de {v4}", { v1: p.filesDone, v2: p.filesTotal, v3: mb(p.bytesDone), v4: mb(p.bytesTotal) });
}

/** «1 h 5 min», «3 min», «menos de 1 min». */
export function sessionText(seconds: number): string {
  if (seconds < 60) return "menos de 1 min";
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

const NOT_SAVED = t("No se pudo guardar el último perfil jugado o el tiempo de juego");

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
    return isBusy(s) ? v("info", t("Hay otro perfil preparándose o en juego.")) : null;
  }
  switch (s.state) {
    case "preparing":
      return s.cancelling
        ? v("warn", t("Cancelando…"), t("Se conserva lo ya comprobado."))
        : v("info", t("Preparando Minecraft {v1}", { v1: s.version }), progressText(s.progress));
    case "running": {
      const who = t(
        s.accountType === "msa"
          ? "Minecraft abierto como {v1} (Microsoft)"
          : s.accountType === "mojang"
            ? "Minecraft abierto como {v1} (TecniStudio)"
            : "Minecraft abierto como {v1} (offline)",
        { v1: s.playerName },
      );
      const where =
        s.downloadedFiles > 0
          ? t("Se descargaron {v1} archivos. Java {v2} de Mojang.", { v1: s.downloadedFiles, v2: s.javaVersion })
          : t("Todo estaba descargado. Java {v1} de Mojang.", { v1: s.javaVersion });
      if (s.recordError) {
        return { ...v("warn", who, `${NOT_SAVED}: ${s.recordError}`) };
      }
      return s.started
        ? v("ok", who, where)
        : v(
            "info",
            `${who.replace(/^Minecraft abierto/, "Abriendo Minecraft")}…`,
            `${where} Cuenta como partida cuando se abra la ventana del juego.`,
          );
    }
    case "exited": {
      if (!s.started) {
        return {
          ...v(
            "error",
            `Minecraft se cerró antes de abrir su ventana${s.exit.code === null ? "" : ` (código ${s.exit.code})`}.`,
            `No cuenta como partida ni cambia el último jugado. Salida completa: ${s.logFile}`,
          ),
          lines: s.exit.lastLines.slice(-12),
        };
      }
      const played = t("Partida de {v1}.", { v1: sessionText(s.secondsPlayed) });
      const saved = s.recordError ? ` ${NOT_SAVED}: ${s.recordError}` : "";
      if (s.exit.success) {
        return v(s.recordError ? "warn" : "ok", t("Minecraft se cerró correctamente."), played + saved);
      }
      return {
        ...v(
          "error",
          `Minecraft se cerró con un error${s.exit.code === null ? "" : ` (código ${s.exit.code})`}.`,
          `${played}${saved} Salida completa: ${s.logFile}`,
        ),
        lines: s.exit.lastLines.slice(-12),
      };
    }
    case "failed":
      return errorView(s.error);
    case "cancelled":
      return v("warn", t("Instalación cancelada."), t("Lo ya comprobado se conserva. Puedes volver a pulsar Jugar."));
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
