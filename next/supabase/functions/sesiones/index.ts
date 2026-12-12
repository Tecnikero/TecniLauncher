// Sesiones de juego de TecniStudio (ver `handler.ts`). `verify_jwt` desactivado: Minecraft no manda
// la clave de Supabase; `pase` valida el token del jugador, `join` su pase, y lo demás es público, como en Mojang.
// Los tokens no se guardan ni se registran.
import "jsr:@supabase/functions-js/edge-runtime.d.ts";
import { createClient } from "npm:@supabase/supabase-js@2";
import { type Deps, handle } from "./handler.ts";

const base = Deno.env.get("SUPABASE_URL")!;
const db = createClient(base, Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!, {
  auth: { persistSession: false, autoRefreshToken: false },
});
const get = (url: string) => fetch(url, { signal: AbortSignal.timeout(8000), redirect: "error" });

async function rpc<T>(fn: string, args: Record<string, unknown>): Promise<T> {
  const { data, error } = await db.rpc(fn, args);
  if (error) throw new Error(`${fn} ${error.code}`);
  return data as T;
}

const deps: Deps = {
  async userOf(token) {
    const { data, error } = await db.auth.getUser(token);
    return error ? null : data.user?.id ?? null;
  },
  savePass: (user, hash) => rpc("juego_pase_crear", { p_user: user, p_hash: hash }),
  passUser: (hash) => rpc("juego_pase_usuario", { p_hash: hash }),
  save: (user, serverId) => rpc("juego_entrar", { p_user: user, p_server: serverId }),
  take: (name, serverId) => rpc("juego_comprobar", { p_name: name, p_server: serverId }),
  skins: (path) => get(`${base}/functions/v1/yggdrasil${path}`),
  mojang: (name, serverId) =>
    get(
      "https://sessionserver.mojang.com/session/minecraft/hasJoined?" +
        new URLSearchParams({ username: name, serverId }),
    ),
};

Deno.serve(async (req) => {
  try {
    return await handle(req, deps);
  } catch (e) {
    console.error("sesiones", (e as Error)?.message);
    return new Response(JSON.stringify({ error: "Internal Server Error", errorMessage: "" }), {
      status: 500,
      headers: { "Content-Type": "application/json" },
    });
  }
});
