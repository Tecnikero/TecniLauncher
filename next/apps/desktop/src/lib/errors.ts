import type { ErrorCode } from "./types";

/** Título breve por tipo de error. El detalle viene del núcleo en `message`. */
export const errorTitle: Record<ErrorCode, string> = {
  folder_not_found: "La carpeta no existe",
  not_a_folder: "No es una carpeta",
  legacy_data_missing: "No parece una carpeta del launcher antiguo",
  legacy_no_valid_data: "No hay perfiles ni configuración legibles",
  store_corrupt: "Los datos de Next están dañados",
  store_newer_schema: "Datos de una versión más nueva de Next",
  store_unexpected_link: "Archivo de datos no admitido",
  prefs_unreadable: "No se pudo leer la carpeta recordada",
  io: "No se pudo leer",
};

/** Qué puede hacer el usuario. */
export const errorHint: Partial<Record<ErrorCode, string>> = {
  legacy_data_missing:
    "Elige la carpeta .TecniLauncher (la que contiene Data/). En Windows suele estar en %APPDATA%.",
  store_corrupt:
    "No se ha modificado nada. Puedes restaurar una copia de la carpeta backups/ manualmente.",
  store_newer_schema: "No se ha modificado nada. Usa una versión más reciente de KeroLauncher Next.",
  store_unexpected_link: "state.json es un enlace y por seguridad no se sigue.",
  prefs_unreadable:
    "Las preferencias de la app no se han modificado. Elige la carpeta otra vez para recordarla.",
};
