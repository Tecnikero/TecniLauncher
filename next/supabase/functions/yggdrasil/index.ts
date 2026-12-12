// Skins y capas de TecniStudio para authlib-injector (WPF y Next). `verify_jwt` desactivado: lo
// pide Minecraft y los perfiles son públicos. La clave que firma está en `firma.ts`.
import { createClient } from "https://esm.sh/@supabase/supabase-js@2.39.3"
import { signer } from "./firma.ts"

const supabaseUrl = Deno.env.get('SUPABASE_URL') ?? ''
const supabaseKey = Deno.env.get('SUPABASE_SERVICE_ROLE_KEY') ?? ''

const db = createClient(supabaseUrl, supabaseKey)

async function rpc(fn: string, args?: Record<string, unknown>) {
  const { data, error } = await db.rpc(fn, args)
  if (error) throw new Error(`${fn} ${error.code}`)
  return data
}

const firmante = signer({
  read: () => rpc("skins_firma_leer"),
  create: (clave) => rpc("skins_firma_crear", { p_clave: clave }),
})

const JSON_HEADERS = { "Content-Type": "application/json" }

Deno.serve(async (req) => {
  const url = new URL(req.url)

  // ---------- Metadata del servidor ----------
  if (url.pathname === '/' || url.pathname.endsWith('yggdrasil') || url.pathname.endsWith('yggdrasil/')) {
    let firma
    try {
      firma = await firmante()
    } catch (e) {
      console.error("Error leyendo la firma:", e instanceof Error ? e.message : "")
      return new Response(JSON.stringify({ error: "Internal Server Error", errorMessage: "Firma" }), { status: 500, headers: JSON_HEADERS })
    }
    return new Response(JSON.stringify({
      meta: {
        serverName: "TecniStudio API",
        implementationName: "TecniStudio Yggdrasil",
        implementationVersion: "1.1.0"
      },
      skinDomains: [
        "res.cloudinary.com",
        "pub-205948132a4a412298aa5b3696673752.r2.dev",
        "tecnistudio.online",
        ".supabase.co"
      ],
      signaturePublickey: firma.publicKey
    }), { headers: JSON_HEADERS })
  }

  // ---------- Perfil con texturas (skin + capa) ----------
  if (url.pathname.includes('/sessionserver/session/minecraft/profile/')) {
    try {
      const parts = url.pathname.split('/')

      // Normaliza el UUID: sin guiones, sin query ni .json
      const uuidCrudo = parts[parts.length - 1].split('?')[0].replace('.json', '').replaceAll('-', '')

      if (uuidCrudo.length !== 32) {
        return new Response(
          JSON.stringify({ error: "Bad Request", errorMessage: "Formato de UUID incorrecto" }),
          { status: 400, headers: JSON_HEADERS })
      }

      // Reconstruye el UUID con guiones para la BD
      const dbUuid = `${uuidCrudo.slice(0, 8)}-${uuidCrudo.slice(8, 12)}-${uuidCrudo.slice(12, 16)}-${uuidCrudo.slice(16, 20)}-${uuidCrudo.slice(20)}`

      const { data: perfil, error: errPerfil } = await db
        .from('perfiles').select('username').eq('id', dbUuid).single()

      const { data: skin, error: errSkin } = await db
        .from('skins_y_capas')
        .select('*')
        .eq('perfil_id', dbUuid)
        .limit(1)
        .maybeSingle()

      if (errSkin) console.error("Error leyendo skin:", errSkin)

      if (errPerfil || !perfil) {
        return new Response(
          JSON.stringify({ error: "Not Found", errorMessage: "El perfil no existe en la BD" }),
          { status: 404, headers: JSON_HEADERS })
      }

      const texturasJson: any = {
        timestamp: Date.now(),
        profileId: uuidCrudo,
        profileName: perfil.username,
        textures: {}
      }

      // Skin (metadata solo si es slim; clásico no lleva nada)
      if (skin?.skin_url) {
        texturasJson.textures.SKIN = { url: skin.skin_url }
        if (skin.es_slim) {
          texturasJson.textures.SKIN.metadata = { model: "slim" }
        }
      }

      // Capa equipada
      if (skin?.capa_url) {
        texturasJson.textures.CAPE = { url: skin.capa_url }
      }

      const base64Texturas = btoa(JSON.stringify(texturasJson))

      const firmaBase64 = await (await firmante()).sign(base64Texturas)

      return new Response(JSON.stringify({
        id: uuidCrudo,
        name: perfil.username,
        properties: [{
          name: "textures",
          value: base64Texturas,
          signature: firmaBase64
        }]
      }), { headers: JSON_HEADERS })

    } catch (e) {
      console.error("Error en el servidor:", e)
      return new Response(JSON.stringify({
        error: "Internal Server Error",
        errorMessage: e instanceof Error ? e.message : String(e)
      }), { status: 500, headers: JSON_HEADERS })
    }
  }

  return new Response("Ruta no encontrada: " + url.pathname, { status: 404 })
})
