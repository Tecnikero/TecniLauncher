<script lang="ts" module>
  // Iconos de trazo 24 × 24 (mismo estilo que los del launcher WPF). Solo SVG en el código: nada
  // se interpreta como HTML.
  export type IconName =
    | "play"
    | "mods"
    | "pack"
    | "bolt"
    | "friends"
    | "settings"
    | "search"
    | "plus"
    | "folder"
    | "more"
    | "clock"
    | "refresh"
    | "back"
    | "import"
    | "user"
    | "check"
    | "edit"
    | "terminal";
</script>

<script lang="ts">
  let { name, size = 18 }: { name: IconName; size?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
>
  {#if name === "play"}
    <path d="M8 5l11 7-11 7z" fill="currentColor" stroke="none" />
  {:else if name === "mods"}
    <path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z" />
  {:else if name === "pack"}
    <path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z" /><path d="M4 7.5l8 4.5 8-4.5M12 12v9" />
  {:else if name === "terminal"}
    <path d="M4 5h16v14H4z" /><path d="M8 10l3 2-3 2M13 15h3" />
  {:else if name === "bolt"}
    <path d="M13 2L4 14h8l-1 8 9-12h-8z" />
  {:else if name === "friends"}
    <circle cx="9" cy="8" r="3.5" /><path d="M2.5 20c0-3.6 2.9-6 6.5-6s6.5 2.4 6.5 6" /><path
      d="M16 4.6a3.5 3.5 0 010 6.8M18 14.4c2 .7 3.5 2.7 3.5 5.6"
    />
  {:else if name === "settings"}
    <path d="M4 6h9M17 6h3M4 12h3M11 12h9M4 18h7M15 18h5M15 4v4M9 10v4M13 16v4" />
  {:else if name === "search"}
    <circle cx="11" cy="11" r="7" /><path d="M16 16l4 4" />
  {:else if name === "plus"}
    <path d="M12 5v14M5 12h14" />
  {:else if name === "check"}
    <path d="M5 12.5l4.5 4.5L19 7.5" />
  {:else if name === "edit"}
    <path d="M4 20h4L19 9l-4-4L4 16z M13.5 6.5l4 4" />
  {:else if name === "folder"}
    <path d="M3 7a2 2 0 012-2h4l2 2h8a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z" />
  {:else if name === "more"}
    <circle cx="5" cy="12" r="1.6" fill="currentColor" /><circle
      cx="12"
      cy="12"
      r="1.6"
      fill="currentColor"
    /><circle cx="19" cy="12" r="1.6" fill="currentColor" />
  {:else if name === "clock"}
    <circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" />
  {:else if name === "refresh"}
    <path d="M4 12a8 8 0 1 0 2.4-5.7M4 4v4h4" />
  {:else if name === "back"}
    <path d="M15 5l-7 7 7 7" />
  {:else if name === "import"}
    <path d="M12 4v11M7 10l5 5 5-5M5 20h14" />
  {:else if name === "user"}
    <circle cx="12" cy="8" r="4" /><path d="M4 21c0-4 3.6-7 8-7s8 3 8 7" />
  {/if}
</svg>
