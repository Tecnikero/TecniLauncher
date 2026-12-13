<script lang="ts">
  import { t, tCore } from "../lib/i18n";
  import type { PathStatus } from "../lib/types";

  let { status }: { status: PathStatus } = $props();

  const tone = $derived(
    status.group === "usable" ? "success" : status.group === "pending" ? "warning" : "danger",
  );
  const text = $derived(
    status.group === "usable"
      ? t("Carpeta encontrada")
      : status.group === "pending"
        ? t("Pendiente de comprobar")
        : t("Incompatible"),
  );
</script>

<span class="badge {tone}" title={tCore(status.label)}>{text}</span>
