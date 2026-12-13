// Cada cuánto se llama al servidor de Amigos. El plan de Supabase cuenta cada llamada.

/** Próximo latido: más seguido solo si hay algún amigo en línea que pueda escribir. */
export const nextBeat = (friendsOnline: number) => (friendsOnline > 0 ? 60_000 : 150_000);

/** Al pulsar Amigos se actualiza, pero no más seguido que esto: el servidor admite 10 por minuto. */
export const REFRESH_MIN = 8_000;

export const CHAT_MIN = 4_000;
export const CHAT_MAX = 20_000;
/** Próxima lectura del chat: rápida si hay mensajes nuevos; si no, se va espaciando. */
export const nextChat = (last: number, active: boolean) => (active ? CHAT_MIN : Math.min(CHAT_MAX, Math.round(last * 1.4)));
