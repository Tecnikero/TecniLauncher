<script lang="ts">
  import type { PathStatus } from "../lib/types";

  let { status }: { status: PathStatus } = $props();

  const tone = $derived(
    status.group === "usable" ? "success" : status.group === "pending" ? "warning" : "danger",
  );
  const text = $derived(
    status.group === "usable"
      ? "Carpeta encontrada"
      : status.group === "pending"
        ? "Pendiente de comprobar"
        : "Incompatible",
  );
</script>

<span class="badge {tone}" title={status.label}>{text}</span>
