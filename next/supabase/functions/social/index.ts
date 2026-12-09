// Amigos v1 de KeroLauncher Next. Autentica al usuario y llama a las funciones `amigos_*` (que
// solo puede ejecutar service_role) con su id ya verificado.
//
// Cabeceras:
//   Authorization: Bearer <token>
//   x-kero-account: tecnistudio | microsoft
// - tecnistudio: el token es el access_token de Supabase Auth; se valida con auth.getUser.
// - microsoft: el token es el access token de Minecraft; se pregunta a Mojang de quién es (UUID y
//   nombre). Nunca se confía en un UUID mandado por el cliente. Solo se guarda el sha256 del token
//   (1 h) para no preguntar a Mojang en cada llamada. El token no se guarda ni se registra.
//
// Cuerpo: { "action": "...", ...parámetros }. Respuesta: JSON; errores { "error": "<código>" }.
import "jsr:@supabase/functions-js/edge-runtime.d.ts";
import { createClient } from "npm:@supabase/supabase-js@2";

const db = createClient(
  Deno.env.get("SUPABASE_URL")!,
  Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!,
  { auth: { persistSession: false, autoRefreshToken: false } },
);

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const NAME = /^[A-Za-z0-9_]{1,16}$/;

class Fail extends Error {
  constructor(public code: string, public status = 400) {
    super(code);
  }
}

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json", "Cache-Control": "no-store" },
  });

async function sha256(text: string): Promise<string> {
  const d = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return Array.from(new Uint8Array(d), (b) => b.toString(16).padStart(2, "0")).join("");
}

async function rpc<T>(fn: string, args: Record<string, unknown>): Promise<T> {
  const { data, error } = await db.rpc(fn, args);
  if (error) {
    const m = /amigos:([a-z_]+)/.exec(error.message ?? "");
    if (m) throw new Fail(m[1]);
    console.error(fn, error.code);
    throw new Fail("server", 500);
  }
  return data as T;
}

/** Devuelve el id social del usuario de la petición. */
async function whoAmI(req: Request): Promise<string> {
  const token = (req.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "").trim();
  if (!token || token.length > 8192) throw new Fail("unauthorized", 401);
  const kind = req.headers.get("x-kero-account");

  if (kind === "tecnistudio") {
    const { data, error } = await db.auth.getUser(token);
    if (error || !data.user) throw new Fail("unauthorized", 401);
    return await rpc<string>("amigos_identity_tecni", { p_user: data.user.id });
  }

  if (kind === "microsoft") {
    const hash = await sha256(token);
    const cached = await rpc<string | null>("amigos_mc_cached", { p_token_sha256: hash });
    if (cached) return cached;
    const r = await fetch("https://api.minecraftservices.com/minecraft/profile", {
      headers: { Authorization: `Bearer ${token}` },
    });
    if (r.status === 401 || r.status === 403 || r.status === 404) throw new Fail("unauthorized", 401);
    if (!r.ok) throw new Fail("mojang", 502);
    const p = await r.json() as { id?: string; name?: string };
    const raw = (p.id ?? "").replace(/-/g, "");
    if (!/^[0-9a-f]{32}$/i.test(raw) || !NAME.test(p.name ?? "")) throw new Fail("unauthorized", 401);
    const uuid = `${raw.slice(0, 8)}-${raw.slice(8, 12)}-${raw.slice(12, 16)}-${raw.slice(16, 20)}-${raw.slice(20)}`;
    return await rpc<string>("amigos_identity_mc", { p_uuid: uuid, p_name: p.name, p_token_sha256: hash });
  }

  throw new Fail("unauthorized", 401);
}

const id = (v: unknown) => {
  if (typeof v !== "string" || !UUID.test(v)) throw new Fail("bad_request");
  return v;
};
const choice = (v: unknown, allowed: string[]) => {
  if (v === undefined || v === null) return null;
  if (typeof v !== "string" || !allowed.includes(v)) throw new Fail("bad_request");
  return v;
};

Deno.serve(async (req) => {
  if (req.method !== "POST") return json({ error: "method" }, 405);
  try {
    const body = await req.json().catch(() => ({})) as Record<string, unknown>;
    const me = await whoAmI(req);
    switch (body.action) {
      case "overview":
        return json(await rpc("amigos_overview", { p_me: me }));
      case "find": {
        const name = String(body.name ?? "").trim();
        if (!NAME.test(name)) return json([]);
        return json(await rpc("amigos_find", { p_me: me, p_name: name }));
      }
      case "send":
        return json({ result: await rpc("amigos_send", { p_me: me, p_target: id(body.target) }) });
      case "respond":
        await rpc("amigos_respond", { p_me: me, p_request: id(body.request), p_accept: body.accept === true });
        return json({ ok: true });
      case "cancel":
        await rpc("amigos_cancel", { p_me: me, p_request: id(body.request) });
        return json({ ok: true });
      case "remove":
        await rpc("amigos_remove", { p_me: me, p_friend: id(body.target) });
        return json({ ok: true });
      case "block":
        await rpc("amigos_block", { p_me: me, p_target: id(body.target) });
        return json({ ok: true });
      case "unblock":
        await rpc("amigos_unblock", { p_me: me, p_target: id(body.target) });
        return json({ ok: true });
      case "heartbeat":
        await rpc("amigos_heartbeat", { p_me: me, p_online: body.online !== false });
        return json({ ok: true });
      case "settings":
        await rpc("amigos_settings", {
          p_me: me,
          p_allow: choice(body.allowRequests, ["everyone", "nobody"]),
          p_presence: choice(body.presenceVisible, ["friends", "nobody"]),
          p_last_seen: choice(body.lastSeenVisible, ["friends", "nobody"]),
        });
        return json({ ok: true });
      case "chat_send": {
        const text = typeof body.body === "string" ? body.body : "";
        if (!text.trim() || text.length > 500) throw new Fail("bad_message");
        return json(await rpc("amigos_chat_send", { p_me: me, p_to: id(body.target), p_body: text }));
      }
      case "chat_list": {
        const after = Number.isSafeInteger(body.after) && (body.after as number) >= 0 ? body.after : 0;
        return json(await rpc("amigos_chat_list", { p_me: me, p_friend: id(body.target), p_after: after }));
      }
      case "chat_unread":
        return json(await rpc("amigos_chat_unread", { p_me: me }));
      case "report":
        await rpc("amigos_report", {
          p_me: me,
          p_target: id(body.target),
          p_reason: choice(body.reason, ["spam", "acoso", "inapropiado", "otro"]) ?? "otro",
        });
        return json({ ok: true });
      default:
        return json({ error: "bad_request" }, 400);
    }
  } catch (e) {
    if (e instanceof Fail) return json({ error: e.code }, e.status);
    console.error("social", (e as Error)?.name);
    return json({ error: "server" }, 500);
  }
});
