import { t } from "./i18n.ts";
import type { ErrorCode } from "./types";

/** Título breve por tipo de error. El detalle viene del núcleo en `message`. */
export const errorTitle: Record<ErrorCode, string> = {
  folder_not_found: t("La carpeta no existe"),
  not_a_folder: t("No es una carpeta"),
  store_corrupt: t("Los datos de perfiles.json o config.json están dañados"),
  store_newer_schema: t("Datos de una versión más nueva de Next"),
  store_unexpected_link: t("Archivo de datos no admitido"),
  prefs_unreadable: t("No se pudo leer la carpeta recordada"),
  io: t("No se pudo leer"),
};

/** Qué puede hacer el usuario. */
export const errorHint: Partial<Record<ErrorCode, string>> = {
  store_corrupt:
    "No se ha modificado nada. Puedes restaurar a mano la copia .bak que hay junto al archivo en Data/.",
  store_newer_schema: t("No se ha modificado nada. Usa una versión más reciente de KeroLauncher Next."),
  store_unexpected_link: t("El archivo de datos es un enlace y por seguridad no se sigue."),
  prefs_unreadable:
    "Las preferencias de la app no se han modificado. Elige la carpeta otra vez para recordarla.",
};
