// Ajustes › Minecraft: qué opciones se pueden elegir y cómo se escriben en `options.txt`. Las mismas
// que acepta `kero_play::game_options`. Los textos van en español: se traducen al mostrarlos.

/** `clave de options.txt` → valor. Lo que no está queda como lo trae Minecraft. */
export type GameOptions = Record<string, string>;

export interface Slider {
  key: string;
  label: string;
  min: number;
  max: number;
  step: number;
  /** Valor de Minecraft, para colocar la barra cuando no se ha elegido nada. */
  initial: number;
  toFile: (n: number) => string;
  fromFile: (v: string) => number;
  /** `{n}` es el número. */
  show: (n: number) => { text: string; n?: number };
}

const whole = { toFile: (n: number) => String(n), fromFile: (v: string) => Math.round(Number(v)) };
/** Porcentaje guardado como fracción de `full`. */
const percent = (full = 100) => ({
  toFile: (n: number) => String(n / full),
  fromFile: (v: string) => Math.round(Number(v) * full),
  show: (n: number) => ({ text: "{n}%", n }),
});

const volume = (id: string, label: string): Slider => ({
  key: `soundCategory_${id}`,
  label,
  min: 0,
  max: 100,
  step: 1,
  initial: 100,
  ...percent(),
});

export const SOUND: Slider[] = [
  volume("master", "Volumen general"),
  volume("music", "Música"),
  volume("record", "Discos y bloques musicales"),
  volume("weather", "Clima"),
  volume("block", "Bloques"),
  volume("hostile", "Criaturas hostiles"),
  volume("neutral", "Criaturas pacíficas"),
  volume("player", "Jugadores"),
  volume("ambient", "Ambiente"),
  volume("voice", "Voces"),
  volume("ui", "Botones y menús"),
];

const chunks = (key: string, label: string, min: number, initial: number): Slider => ({
  key,
  label,
  min,
  max: 32,
  step: 1,
  initial,
  ...whole,
  show: (n) => ({ text: "{n} chunks", n }),
});

export const VIDEO: Slider[] = [
  {
    key: "fov",
    label: "Campo de visión (FOV)",
    min: 30,
    max: 110,
    step: 1,
    initial: 70,
    toFile: (n) => String((n - 70) / 40),
    fromFile: (v) => Math.round(Number(v) * 40 + 70),
    show: (n) => ({ text: "{n}°", n }),
  },
  chunks("renderDistance", "Distancia de renderizado", 2, 12),
  chunks("simulationDistance", "Distancia de simulación", 5, 12),
  {
    key: "maxFps",
    label: "FPS máximos",
    min: 10,
    max: 260,
    step: 10,
    initial: 120,
    ...whole,
    show: (n) => (n >= 260 ? { text: "Sin límite" } : { text: "{n} FPS", n }),
  },
  { key: "gamma", label: "Brillo", min: 0, max: 100, step: 1, initial: 50, ...percent() },
];

export const SENSITIVITY: Slider = {
  key: "mouseSensitivity",
  label: "Sensibilidad del ratón",
  min: 0,
  max: 200,
  step: 1,
  initial: 100,
  ...percent(200),
};

export interface Choice {
  key: string;
  label: string;
  hint?: string;
  /** Valor y texto. `raw`: no se traduce. */
  values: { value: string; text: string; raw?: boolean }[];
}

const YES_NO = [
  { value: "true", text: "Sí" },
  { value: "false", text: "No" },
];
const HOLD_TOGGLE = [
  { value: "false", text: "Mantener" },
  { value: "true", text: "Alternar" },
];

export const LANGUAGE: Choice = {
  key: "lang",
  label: "Idioma del juego",
  values: [
    ["es_es", "Español (España)"],
    ["es_mx", "Español (México)"],
    ["es_ar", "Español (Argentina)"],
    ["es_cl", "Español (Chile)"],
    ["es_ec", "Español (Ecuador)"],
    ["es_uy", "Español (Uruguay)"],
    ["es_ve", "Español (Venezuela)"],
    ["en_us", "English (US)"],
    ["en_gb", "English (UK)"],
    ["pt_br", "Português (Brasil)"],
    ["pt_pt", "Português (Portugal)"],
    ["fr_fr", "Français"],
    ["de_de", "Deutsch"],
    ["it_it", "Italiano"],
  ].map(([value, text]) => ({ value, text, raw: true })),
};

export const GUI_SCALE: Choice = {
  key: "guiScale",
  label: "Tamaño de la interfaz (GUI)",
  hint: "Si no cabe en la ventana, Minecraft usa el mayor que quepa.",
  values: [
    { value: "0", text: "Automático" },
    ...[1, 2, 3, 4, 5, 6].map((n) => ({ value: String(n), text: String(n), raw: true })),
  ],
};

export const VIDEO_CHOICES: Choice[] = [
  { key: "enableVsync", label: "Sincronización vertical (VSync)", values: YES_NO },
  { key: "bobView", label: "Movimiento de cámara al andar", values: YES_NO },
];

export const CONTROL_CHOICES: Choice[] = [
  { key: "invertYMouse", label: "Invertir ratón (eje Y)", values: YES_NO },
  { key: "autoJump", label: "Salto automático", values: YES_NO },
  { key: "toggleCrouch", label: "Agacharse", values: HOLD_TOGGLE },
  { key: "toggleSprint", label: "Correr", values: HOLD_TOGGLE },
];

// --- Teclas --------------------------------------------------------------------------------------

export interface Binding {
  key: string;
  label: string;
  n?: number;
  /** Tecla de Minecraft si no se cambia. */
  initial: string;
}

const bind = (id: string, label: string, initial: string): Binding => ({ key: `key_key.${id}`, label, initial });

export const BINDINGS: Binding[] = [
  bind("forward", "Avanzar", "key.keyboard.w"),
  bind("back", "Retroceder", "key.keyboard.s"),
  bind("left", "Izquierda", "key.keyboard.a"),
  bind("right", "Derecha", "key.keyboard.d"),
  bind("jump", "Saltar", "key.keyboard.space"),
  bind("sneak", "Agacharse", "key.keyboard.left.shift"),
  bind("sprint", "Correr", "key.keyboard.left.control"),
  bind("attack", "Atacar / Romper", "key.mouse.left"),
  bind("use", "Usar / Colocar", "key.mouse.right"),
  bind("pickItem", "Elegir bloque", "key.mouse.middle"),
  bind("inventory", "Inventario", "key.keyboard.e"),
  bind("swapOffhand", "Cambiar a la otra mano", "key.keyboard.f"),
  bind("drop", "Soltar objeto", "key.keyboard.q"),
  bind("chat", "Abrir chat", "key.keyboard.t"),
  bind("command", "Abrir comandos", "key.keyboard.slash"),
  bind("playerlist", "Lista de jugadores", "key.keyboard.tab"),
  bind("togglePerspective", "Cambiar perspectiva", "key.keyboard.f5"),
  bind("screenshot", "Captura de pantalla", "key.keyboard.f2"),
  ...[1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => ({ ...bind(`hotbar.${n}`, "Casilla {n}", `key.keyboard.${n}`), n })),
];

/** `KeyboardEvent.code` (posición física) → nombre de Minecraft, que también va por posición. */
const CODES: Record<string, string> = {
  Space: "space",
  Enter: "enter",
  Tab: "tab",
  Backspace: "backspace",
  Delete: "delete",
  Insert: "insert",
  Home: "home",
  End: "end",
  PageUp: "page.up",
  PageDown: "page.down",
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
  CapsLock: "caps.lock",
  NumLock: "num.lock",
  ScrollLock: "scroll.lock",
  Pause: "pause",
  ShiftLeft: "left.shift",
  ShiftRight: "right.shift",
  ControlLeft: "left.control",
  ControlRight: "right.control",
  AltLeft: "left.alt",
  AltRight: "right.alt",
  Minus: "minus",
  Equal: "equal",
  BracketLeft: "left.bracket",
  BracketRight: "right.bracket",
  Semicolon: "semicolon",
  Quote: "apostrophe",
  Backquote: "grave.accent",
  Backslash: "backslash",
  IntlBackslash: "world.2",
  Comma: "comma",
  Period: "period",
  Slash: "slash",
  NumpadAdd: "keypad.add",
  NumpadSubtract: "keypad.subtract",
  NumpadMultiply: "keypad.multiply",
  NumpadDivide: "keypad.divide",
  NumpadDecimal: "keypad.decimal",
  NumpadEnter: "keypad.enter",
};

/** Tecla pulsada como la escribe Minecraft, o `null` si no se puede usar. */
export function keyFromCode(code: string): string | null {
  const m = /^(?:Key([A-Z])|Digit(\d)|F([1-9]|1\d|2[0-5])|Numpad(\d))$/.exec(code);
  if (m) {
    const name = m[1]?.toLowerCase() ?? m[2] ?? (m[3] ? `f${m[3]}` : `keypad.${m[4]}`);
    return `key.keyboard.${name}`;
  }
  return Object.hasOwn(CODES, code) ? `key.keyboard.${CODES[code]}` : null;
}

/** Botón del ratón (`MouseEvent.button`) como lo escribe Minecraft. */
export function keyFromButton(button: number): string | null {
  return ["key.mouse.left", "key.mouse.middle", "key.mouse.right", "key.mouse.4", "key.mouse.5"][button] ?? null;
}

const NAMES: Record<string, string> = {
  "key.keyboard.unknown": "Ninguna",
  "key.keyboard.space": "Espacio",
  "key.keyboard.enter": "Intro",
  "key.keyboard.tab": "Tab",
  "key.keyboard.backspace": "Retroceso",
  "key.keyboard.delete": "Supr",
  "key.keyboard.insert": "Insert",
  "key.keyboard.home": "Inicio",
  "key.keyboard.end": "Fin",
  "key.keyboard.page.up": "Re Pág",
  "key.keyboard.page.down": "Av Pág",
  "key.keyboard.up": "Flecha arriba",
  "key.keyboard.down": "Flecha abajo",
  "key.keyboard.left": "Flecha izquierda",
  "key.keyboard.right": "Flecha derecha",
  "key.keyboard.caps.lock": "Bloq Mayús",
  "key.keyboard.num.lock": "Bloq Num",
  "key.keyboard.left.shift": "Mayús izquierda",
  "key.keyboard.right.shift": "Mayús derecha",
  "key.keyboard.left.control": "Ctrl izquierdo",
  "key.keyboard.right.control": "Ctrl derecho",
  "key.keyboard.left.alt": "Alt izquierdo",
  "key.keyboard.right.alt": "Alt derecho",
  "key.mouse.left": "Clic izquierdo",
  "key.mouse.right": "Clic derecho",
  "key.mouse.middle": "Clic central",
};

/** Nombre visible: `text` se traduce (con `{n}`); `raw` se muestra tal cual. */
export function keyName(value: string, layout?: ReadonlyMap<string, string>): { text?: string; n?: string; raw?: string } {
  if (Object.hasOwn(NAMES, value)) return { text: NAMES[value] };
  const mouse = /^key\.mouse\.(\w+)$/.exec(value);
  if (mouse) return { text: "Botón {n} del ratón", n: mouse[1] };
  const name = value.replace(/^key\.keyboard\./, "");
  const pad = /^keypad\.(.+)$/.exec(name);
  const signs: Record<string, string> = { add: "+", subtract: "-", multiply: "*", divide: "/", decimal: "." };
  if (pad) return { text: "{n} (teclado numérico)", n: signs[pad[1]] ?? pad[1] };
  // Lo que pone de verdad en el teclado del usuario (la tecla «;» americana es la «ñ»).
  const code = Object.keys(CODES).find((c) => CODES[c] === name) ?? (/^[a-z]$/.test(name) ? `Key${name.toUpperCase()}` : null);
  const printed = code ? layout?.get(code) : undefined;
  if (printed?.trim()) return { raw: printed.toUpperCase() };
  const us: Record<string, string> = {
    minus: "-", equal: "=", "left.bracket": "[", "right.bracket": "]", semicolon: ";", apostrophe: "'",
    "grave.accent": "`", backslash: "\\", comma: ",", period: ".", slash: "/", "world.2": "<",
  };
  return { raw: us[name] ?? name.toUpperCase() };
}

/** Acciones que comparten tecla con otra, contando las que siguen como en Minecraft. */
export function repeatedKeys(options: GameOptions): Set<string> {
  const byValue = new Map<string, string[]>();
  for (const b of BINDINGS) {
    const v = options[b.key] ?? b.initial;
    if (v !== "key.keyboard.unknown") byValue.set(v, [...(byValue.get(v) ?? []), b.key]);
  }
  return new Set([...byValue.values()].filter((k) => k.length > 1).flat());
}

/** Copia con la opción cambiada; `null` la quita. */
export function withOption(options: GameOptions, key: string, value: string | null): GameOptions {
  const next = { ...options };
  if (value === null) delete next[key];
  else next[key] = value;
  return next;
}
