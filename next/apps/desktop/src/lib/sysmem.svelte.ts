// RAM total del equipo (se pide una vez). Sin dato se supone 16 GB.
import { invoke } from "@tauri-apps/api/core";

export const sysmem = $state<{ totalMb: number | null }>({ totalMb: null });
let asked = false;

export function loadSysmem() {
  if (asked) return;
  asked = true;
  invoke<number | null>("system_memory_mb")
    .then((mb) => (sysmem.totalMb = mb ?? null))
    .catch(() => {});
}
