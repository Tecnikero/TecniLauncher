// Clave que firma las skins. Se crea sola la primera vez y vive cifrada en Vault: no está en el
// código ni en los registros. Solo usa WebCrypto, así que también se prueba con Node.

export interface Store {
  /** Clave guardada, o `null` si aún no hay. */
  read(): Promise<string | null>;
  /** Guarda la clave si no hay otra y devuelve la que vale. */
  create(key: string): Promise<string>;
}

export interface Signer {
  /** Clave pública en PEM: se la da a cada juego al abrirse. */
  publicKey: string;
  sign(text: string): Promise<string>;
}

// Minecraft comprueba las texturas con RSA y SHA-1.
const ALG = { name: "RSASSA-PKCS1-v1_5", hash: "SHA-1" };

const toBase64 = (b: ArrayBuffer) => btoa(Array.from(new Uint8Array(b), (c) => String.fromCharCode(c)).join(""));
const fromBase64 = (s: string) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));

async function newKey(): Promise<string> {
  const pair = await crypto.subtle.generateKey(
    { ...ALG, modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]) },
    true,
    ["sign", "verify"],
  ) as CryptoKeyPair;
  return JSON.stringify({
    privada: toBase64(await crypto.subtle.exportKey("pkcs8", pair.privateKey)),
    publica: toBase64(await crypto.subtle.exportKey("spki", pair.publicKey)),
  });
}

async function load(store: Store): Promise<Signer> {
  const saved = (await store.read()) ?? (await store.create(await newKey()));
  const { privada, publica } = JSON.parse(saved);
  const key = await crypto.subtle.importKey("pkcs8", fromBase64(privada), ALG, false, ["sign"]);
  return {
    publicKey: `-----BEGIN PUBLIC KEY-----\n${publica.match(/.{1,64}/g).join("\n")}\n-----END PUBLIC KEY-----`,
    sign: async (text) => toBase64(await crypto.subtle.sign(ALG.name, key, new TextEncoder().encode(text))),
  };
}

/** Firmante que lee la clave una vez por instancia. Si falla, se reintenta en la próxima petición. */
export function signer(store: Store): () => Promise<Signer> {
  let ready: Promise<Signer> | null = null;
  return () =>
    ready ??= load(store).catch((e) => {
      ready = null;
      throw e;
    });
}
