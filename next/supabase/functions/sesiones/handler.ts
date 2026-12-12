// Sesiones de juego de TecniStudio para authlib-injector (lo que Minecraft pide a Mojang al entrar
// a un mundo). Sin Deno ni Supabase aquí: se prueba con Node.
//
// - Anfitrión TecniStudio: entran cuentas TecniStudio (se comprueban aquí) y Microsoft (se pregunta
//   a Mojang con los mismos datos que ya manda cualquier servidor; aquí no llega ningún token suyo).
// - Minecraft no recibe el token de la cuenta: Next lo cambia aquí (`/pase`) por un pase de 24 h que
//   solo sirve para entrar a mundos. Así dura más y los mods no ven el token de verdad.
// - Anfitrión Microsoft: no pasa por aquí. Su juego pregunta a Mojang y solo entra Microsoft.

export interface Deps {
  /** Id del dueño del token de TecniStudio, o `null` si no vale. */
  userOf(token: string): Promise<string | null>;
  /** Guarda el hash de un pase de juego nuevo (24 h). */
  savePass(user: string, hash: string): Promise<void>;
  /** Id del dueño de un pase que sigue valiendo, o `null`. */
  passUser(hash: string): Promise<string | null>;
  /** Apunta que `user` quiere entrar al servidor `serverId`. */
  save(user: string, serverId: string): Promise<void>;
  /** Id de quien lo apuntó hace menos de un minuto con ese nombre. Solo sirve una vez. */
  take(name: string, serverId: string): Promise<string | null>;
  /** Función `yggdrasil`: datos del servidor (`""`) y perfiles con skin y capa firmados. */
  skins(path: string): Promise<Response>;
  /** `hasJoined` de Mojang. */
  mojang(name: string, serverId: string): Promise<Response>;
}

const SESSION = "/sessionserver/session/minecraft/";
const NAME = /^[A-Za-z0-9_]{1,16}$/;
const SERVER_ID = /^-?[0-9a-f]{1,40}$/;
const UUID = /^[0-9a-f]{32}$/;
const PASS = /^kp_[A-Za-z0-9_-]{43}$/;
const HEADERS = { "Content-Type": "application/json", "Cache-Control": "no-store" };

const plain = (id: string) => id.replaceAll("-", "").toLowerCase();
const fail = (status: number, error: string, errorMessage: string) =>
  new Response(JSON.stringify({ error, errorMessage }), { status, headers: HEADERS });
const nobody = () => new Response(null, { status: 204 });

function newPass(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(32));
  return "kp_" + btoa(String.fromCharCode(...bytes)).replaceAll("+", "-").replaceAll("/", "_").replace("=", "");
}

async function hash(pass: string): Promise<string> {
  const d = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(pass));
  return Array.from(new Uint8Array(d), (b) => b.toString(16).padStart(2, "0")).join("");
}

/** Copia el cuerpo si la respuesta es un 200 con JSON. */
async function relay(r: Response): Promise<Response | null> {
  if (r.status !== 200) {
    await r.body?.cancel();
    return null;
  }
  return new Response(await r.text(), { headers: HEADERS });
}

export async function handle(req: Request, deps: Deps): Promise<Response> {
  const url = new URL(req.url);
  const at = url.pathname.indexOf(SESSION);

  if (req.method === "POST" && /\/sesiones\/pase$/.test(url.pathname)) {
    const token = /^Bearer (\S{1,8192})$/.exec(req.headers.get("authorization") ?? "")?.[1];
    const user = token ? await deps.userOf(token) : null;
    if (!user) return fail(403, "ForbiddenOperationException", "Invalid token.");
    const pass = newPass();
    await deps.savePass(user, await hash(pass));
    return new Response(JSON.stringify({ pase: pass }), { headers: HEADERS });
  }

  if (at < 0) {
    if (req.method !== "GET" || !/\/sesiones\/?$/.test(url.pathname)) return fail(404, "Not Found", "Ruta");
    return (await relay(await deps.skins(""))) ?? fail(502, "Bad Gateway", "Skins");
  }
  const route = url.pathname.slice(at + SESSION.length);

  if (route === "join" && req.method === "POST") {
    const text = await req.text();
    let body: Record<string, unknown> = {};
    try {
      if (text.length <= 16384) body = JSON.parse(text) ?? {};
    } catch {
      // Cuerpo que no es JSON: se rechaza abajo.
    }
    const { accessToken, selectedProfile, serverId } = body;
    if (
      typeof accessToken !== "string" || typeof selectedProfile !== "string" ||
      typeof serverId !== "string" || !SERVER_ID.test(serverId)
    ) return fail(400, "IllegalArgumentException", "Datos no válidos");
    const user = PASS.test(accessToken) ? await deps.passUser(await hash(accessToken)) : null;
    if (!user || plain(user) !== plain(selectedProfile)) {
      return fail(403, "ForbiddenOperationException", "Invalid token.");
    }
    await deps.save(user, serverId);
    return nobody();
  }

  if (route === "hasJoined" && req.method === "GET") {
    const name = url.searchParams.get("username") ?? "";
    const serverId = url.searchParams.get("serverId") ?? "";
    if (!NAME.test(name) || !SERVER_ID.test(serverId)) return nobody();
    const user = await deps.take(name, serverId);
    const answer = user
      ? await deps.skins(`${SESSION}profile/${plain(user)}`)
      : await deps.mojang(name, serverId);
    return (await relay(answer)) ?? nobody();
  }

  const profile = /^profile\/([0-9a-fA-F-]{32,36})$/.exec(route);
  if (profile && req.method === "GET") {
    const id = plain(profile[1]);
    if (!UUID.test(id)) return fail(400, "Bad Request", "UUID");
    return (await relay(await deps.skins(`${SESSION}profile/${id}`))) ?? nobody();
  }

  return fail(404, "Not Found", "Ruta");
}
