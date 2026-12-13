import { t } from "./i18n.ts";
import type { ErrorCode } from "./types";

// En español: se traducen al mostrarlos, porque al cargar este archivo aún no se sabe el idioma.
const TITLES: Record<ErrorCode, string> = {
  folder_not_found: "La carpeta no existe",
  not_a_folder: "No es una carpeta",
  store_corrupt: "Los datos de perfiles.json o config.json están dañados",
  store_newer_schema: "Datos de una versión más nueva de Next",
  store_unexpected_link: "Archivo de datos no admitido",
  prefs_unreadable: "No se pudo leer la carpeta recordada",
  io: "No se pudo leer",
};

const HINTS: Partial<Record<ErrorCode, string>> = {
  store_corrupt: "No se cambió nada. Hay una copia .bak junto al archivo en Data/.",
  store_newer_schema: "No se cambió nada. Actualiza KeroLauncher Next.",
  store_unexpected_link: "El archivo de datos es un enlace y por seguridad no se sigue.",
  prefs_unreadable: "No se cambió nada. Vuelve a abrir Next.",
};

/** Título breve por tipo de error. El detalle viene del núcleo en `message`. */
export const errorTitle = (code: ErrorCode) => t(TITLES[code]);

/** Qué puede hacer el usuario. */
export const errorHint = (code: ErrorCode) => (HINTS[code] ? t(HINTS[code]) : null);
