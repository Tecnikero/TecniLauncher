// ¿Se ve la ventana de Next? Oculta o minimizada (por ejemplo, jugando) no hace falta leer el chat
// ni la lista de Amigos: se retoma al volver.
export const page = $state({ visible: typeof document === "undefined" || !document.hidden });

if (typeof document !== "undefined") {
  document.addEventListener("visibilitychange", () => {
    page.visible = !document.hidden;
  });
}
