# Propuesta visual de KeroLauncher Next (maquetas)

> **Esto no es la app.** Son maquetas estáticas para revisar el diseño antes de implementarlo.
> Usan datos ficticios y recursos locales. No tienen red, cuentas, instalaciones ni escritura de
> datos. Todas las pantallas y decisiones están aprobadas (4/12/2026).

Documento con el análisis y las decisiones: [`../docs/ui-design-proposal.md`](../docs/ui-design-proposal.md).

## Contenido

```
design/
  mockups/       páginas HTML de la propuesta (index.html es el índice)
    assets/      logo, iconos 1–10 y skin por defecto copiados del launcher WPF
  screenshots/   capturas de las maquetas (1240 px de ancho, y 960 px para la ventana mínima)
```

## Abrirlas

Con cualquier servidor estático local, por ejemplo:

```powershell
cd next/design/mockups
python -m http.server 8765 --bind 127.0.0.1
```

Y abre `http://127.0.0.1:8765/`. También funcionan abriendo los `.html` directamente.

La barra amarilla de arriba no forma parte del diseño. Sirve para:

- cambiar el idioma (español, inglés, portugués) y comprobar textos largos;
- probar la ventana mínima (900 × 600);
- mostrar notas sobre qué existe hoy en el WPF y en Next;
- ver el anillo de foco de teclado;
- cambiar de estado (listo, preparando, error) o de paso del asistente.

También se puede con la URL: `jugar.html?size=small&lang=pt&focus=1&state=error`.
