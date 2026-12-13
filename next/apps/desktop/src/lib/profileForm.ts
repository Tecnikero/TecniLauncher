import { t, tCore } from "./i18n.ts";
// Formulario «Crear perfil» / «Editar perfil», sin Svelte, para probarlo con `node --test`.
// La validación de verdad está en Rust (`kero-profiles`): aquí solo se arma la entrada y se
// reparten los errores por campo. El formulario nunca envía rutas.
import type {
  IconInput,
  LibraryProfile,
  LoaderChoice,
  ProfileError,
  ProfileErrorCode,
  ProfileField,
  ProfileInput,
} from "./types";

export const LOADERS: { value: LoaderChoice; label: string }[] = [
  { value: "vanilla", label: t("Vanilla") },
  { value: "fabric", label: t("Fabric") },
  { value: "forge", label: t("Forge") },
  { value: "neoforge", label: t("NeoForge") },
  { value: "quilt", label: t("Quilt") },
];

/** Iconos incluidos en la app (los 10 del launcher anterior). */
export const BUILTIN_ICONS = Array.from({ length: 10 }, (_, i) => i + 1);
export const MAX_NAME_CHARS = 48;

/** Icono elegido: conservar el actual, la inicial (por defecto) o uno incluido. */
export type IconChoice = "keep" | "default" | number;

export interface FormState {
  name: string;
  minecraftVersion: string;
  loader: LoaderChoice;
  loaderVersion: string;
  /** "" = memoria por defecto del launcher; si no, MB en texto (valor de un `<select>`). */
  memory: string;
  icon: IconChoice;
}

export type FormMode =
  | { kind: "create" }
  | { kind: "edit"; id: string; imported: boolean; remoteIcon: boolean };

export function emptyForm(): FormState {
  return {
    name: "",
    minecraftVersion: "",
    loader: "vanilla",
    loaderVersion: "",
    memory: "",
    icon: "default",
  };
}

/** Loader del formulario a partir de la etiqueta que muestra el núcleo («NeoForge»…). */
export function loaderFromLabel(label: string): LoaderChoice {
  const l = label.trim().toLowerCase();
  return LOADERS.find((x) => x.value === l)?.value ?? "vanilla";
}

export function modeFor(p: LibraryProfile): FormMode {
  return { kind: "edit", id: p.id, imported: p.imported, remoteIcon: p.icon.kind === "remote" };
}

export function formFromProfile(p: LibraryProfile): FormState {
  return {
    name: p.name,
    minecraftVersion: p.minecraftVersion,
    loader: loaderFromLabel(p.loader),
    loaderVersion: p.loaderVersion ?? "",
    memory: p.memoryMb === null ? "" : String(p.memoryMb),
    icon: p.icon.kind === "builtin" ? p.icon.index : p.icon.kind === "remote" ? "keep" : "default",
  };
}

/** Pasos de 0,5 GB desde 1 GB hasta la RAM del equipo (16 GB si no se sabe). */
export function memorySteps(totalMb: number | null): number[] {
  const top = Math.max(1024, Math.floor((totalMb ?? 16384) / 512) * 512);
  const out: number[] = [];
  for (let mb = 1024; mb <= top; mb += 512) out.push(mb);
  return out;
}

export function memoryLabel(mb: number): string {
  if (mb % 512 === 0) return `${(mb / 1024).toLocaleString("es-ES", { maximumFractionDigits: 1 })} GB`;
  return `${(mb / 1024).toLocaleString("es-ES", { maximumFractionDigits: 1 })} GB (${mb} MB)`;
}

/** Opciones de memoria. Si el perfil tiene un valor que no está en la lista, se añade tal cual. */
export function memoryOptions(current: number | null, totalMb: number | null = null): { value: string; label: string }[] {
  const base = memorySteps(totalMb);
  const steps = [...base];
  if (current !== null && !steps.includes(current)) {
    steps.push(current);
    steps.sort((a, b) => a - b);
  }
  return [
    { value: "", label: t("Predeterminada (Ajustes)") },
    ...steps.map((mb) => ({
      value: String(mb),
      label: mb === current && !base.includes(mb) ? `${memoryLabel(mb)} · actual` : memoryLabel(mb),
    })),
  ];
}

function iconInput(icon: IconChoice): IconInput {
  if (icon === "keep") return { kind: "keep" };
  if (icon === "default") return { kind: "default" };
  return { kind: "builtin", index: icon };
}

/**
 * Entrada para Rust. En un perfil importado no se envían versión ni loader (`game: null`):
 * su carpeta de juego ya tiene mundos y mods de esa versión.
 */
export function toInput(form: FormState, mode: FormMode): ProfileInput {
  // Como en el WPF, versión y loader de un perfil existente no se cambian.
  const locked = mode.kind === "edit";
  const loaderVersion = form.loader === "vanilla" ? "" : form.loaderVersion.trim();
  return {
    name: form.name.trim(),
    game: locked
      ? null
      : {
          minecraftVersion: form.minecraftVersion.trim(),
          loader: form.loader,
          loaderVersion: loaderVersion === "" ? null : loaderVersion,
        },
    memoryMb: form.memory === "" ? null : Number(form.memory),
    icon: iconInput(form.icon),
  };
}

/** ¿Cambió algo respecto a cómo se abrió el formulario? Solo para avisar al cancelar. */
export function isDirty(form: FormState, initial: FormState): boolean {
  return (Object.keys(initial) as (keyof FormState)[]).some((k) => form[k] !== initial[k]);
}

export function toProfileError(e: unknown): ProfileError {
  if (e && typeof e === "object" && "code" in e && "message" in e) {
    const o = e as Partial<ProfileError> & { code: ProfileErrorCode; message: string };
    return {
      code: o.code,
      message: tCore(o.message),
      fields: (o.fields ?? []).map((f) => ({ ...f, message: tCore(f.message) })),
      recovery: (o.recovery ?? []).map(tCore),
    };
  }
  return { code: "io", message: String(e), fields: [], recovery: [] };
}

/** Mensajes por campo (el primero de cada campo). */
export function fieldErrors(err: ProfileError | null): Partial<Record<ProfileField, string>> {
  const out: Partial<Record<ProfileField, string>> = {};
  for (const f of err?.fields ?? []) out[f.field] ??= f.message;
  return out;
}

/** Error que no es de un campo concreto (carpeta, bloqueo, escritura…), para el aviso general. */
export function generalError(err: ProfileError | null): ProfileError | null {
  if (!err) return null;
  return err.fields.length > 0 && (err.code === "invalid" || err.code === "name_in_use" || err.code === "game_locked")
    ? null
    : err;
}

/**
 * Quita el error de un campo cuando el usuario lo cambia: el aviso viejo no debe quedarse junto a
 * un valor nuevo. Rust vuelve a validar todo al guardar.
 */
export function withoutField(err: ProfileError | null, field: ProfileField): ProfileError | null {
  if (!err || !err.fields.some((f) => f.field === field)) return err;
  const fields = err.fields.filter((f) => f.field !== field);
  return fields.length === 0 ? null : { ...err, fields };
}

const TITLES: Partial<Record<ProfileErrorCode, string>> = {
  no_folder: "No hay carpeta .TecniLauncher abierta",
  changed: "Los datos cambiaron mientras editabas",
  not_found: "El perfil ya no existe",
  locked: "La carpeta está bloqueada",
  in_use: "El perfil está en uso",
  forbidden_destination: "Carpeta no permitida",
  store_corrupt: "Los datos de perfiles.json o config.json están dañados",
  store_newer_schema: "Datos de una versión más nueva de Next",
  store_unexpected_link: "Archivo de datos no admitido",
  write_failed: "No se pudo guardar",
  write_unverified: "No se pudo comprobar el guardado",
};

export function errorTitle(err: ProfileError): string {
  return t(TITLES[err.code] ?? "No se pudo guardar");
}

/**
 * Envía una sola vez aunque se pulse «Guardar» dos veces (o Enter repetido): mientras hay un
 * guardado en marcha, las demás llamadas devuelven `null` sin llamar a Rust.
 */
export function once<A extends unknown[], T>(fn: (...args: A) => Promise<T>) {
  let pending = false;
  return {
    get pending() {
      return pending;
    },
    async run(...args: A): Promise<T | null> {
      if (pending) return null;
      pending = true;
      try {
        return await fn(...args);
      } finally {
        pending = false;
      }
    },
  };
}
