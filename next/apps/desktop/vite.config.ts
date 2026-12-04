import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Configuración recomendada por Tauri 2 para Vite: puerto fijo y sin limpiar la consola.
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    // Sin imágenes en línea (data:): la CSP solo admite imágenes propias ('self').
    assetsInlineLimit: 0,
    sourcemap: false,
  },
});
