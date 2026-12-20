// Permisos de la ventana: solo los comandos propios de la app, sin escritura genérica.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const root = new URL("../src-tauri/", import.meta.url);
const commands = [
  "startup_library",
  "choose_library_folder",
  "open_profile_folder",
  "account_status",
  "account_use",
  "account_logout",
  "account_login_tecnistudio",
  "account_microsoft_cancel",
  "account_microsoft_start",
  "account_microsoft_wait",
  "reload_library",
  "profile_create",
  "profile_update",
  "play_start",
  "play_cancel",
  "play_stop",
  "play_status",
  "account_set_offline_name",
  "catalog_minecraft_versions",
  "catalog_loader_versions",
  "client_list",
  "client_set_ram",
  "client_set_pvp",
  "client_play",
  "addons_search",
  "addons_install",
  "addons_installed",
  "addons_versions",
  "onboarding_get",
  "onboarding_done",
  "update_check",
  "update_install",
  "addons_updates",
  "addons_apply_updates",
  "profile_delete",
  "share_create",
  "friends_call",
  "world_lan",
  "world_host_start",
  "world_host_view",
  "world_host_kick",
  "world_host_stop",
  "world_join",
  "world_join_view",
  "world_join_stop",
  "world_play",
  "notify_os",
  "system_memory_mb",
  "share_import",
  "share_import_status",
  "share_import_cancel",
  "addons_set_enabled",
  "addons_remove",
  "addons_sources",
  "modpacks_search",
  "modpacks_versions",
  "modpacks_install",
  "modpacks_status",
  "modpacks_cancel",
  "modpacks_missing",
  "window_state",
  "window_minimize",
  "window_toggle_maximize",
  "window_close",
  "window_start_drag",
  "modpacks_details",
  "modpacks_open_link",
  "modpacks_open_page",
  "modpacks_collect",
  "options_get",
  "options_set",
  "options_cache_size",
  "options_clear_cache",
  "game_options_get",
  "game_options_set",
  "game_options_from_profile",
  "game_options_apply",
  "console_read",
  "stats_status",
  "stats_set",
  "skin_info",
  "open_link",
];

test("la ventana solo tiene permiso para los comandos de la app", () => {
  const cap = JSON.parse(readFileSync(new URL("capabilities/main.json", root), "utf8"));
  assert.deepEqual(cap.windows, ["main"]);
  const expected = commands.map((c) => `allow-${c.replaceAll("_", "-")}`);
  assert.deepEqual([...cap.permissions].sort(), [...expected].sort());
  // Nada de sistema de archivos, shell, diálogo desde el frontend ni permisos de core.
  for (const p of cap.permissions as string[]) {
    assert.ok(!p.includes(":"), `permiso de plugin no esperado: ${p}`);
  }
});

test("build.rs declara exactamente los mismos comandos", () => {
  const build = readFileSync(new URL("build.rs", root), "utf8");
  const declared = [...build.matchAll(/"([a-z_]+)"/g)].map((m) => m[1]);
  assert.deepEqual([...declared].sort(), [...commands].sort());
});
