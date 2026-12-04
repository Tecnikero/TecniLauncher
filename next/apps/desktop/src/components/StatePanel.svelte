<script lang="ts">
  import type { Snippet } from "svelte";
  import { errorHint, errorTitle } from "../lib/errors";
  import type { ViewError } from "../lib/types";

  type Props =
    | { kind: "empty"; title: string; children?: Snippet }
    | { kind: "loading"; title: string; children?: Snippet }
    | { kind: "error"; error: ViewError; children?: Snippet };

  let props: Props = $props();
</script>

<div class="panel {props.kind}" role={props.kind === "error" ? "alert" : "status"}>
  {#if props.kind === "loading"}
    <div class="spinner" aria-hidden="true"></div>
    <h2>{props.title}</h2>
  {:else if props.kind === "empty"}
    <h2>{props.title}</h2>
  {:else}
    <h2>{errorTitle[props.error.code]}</h2>
    <p class="detail mono">{props.error.message}</p>
    {#if errorHint[props.error.code]}
      <p class="dim">{errorHint[props.error.code]}</p>
    {/if}
  {/if}
  {#if props.children}
    <div class="body dim">{@render props.children()}</div>
  {/if}
</div>

<style>
  .panel {
    border: 1px dashed var(--border);
    border-radius: var(--radius);
    padding: 36px 24px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 10px;
  }

  .panel.error {
    border: 1px solid rgba(240, 82, 82, 0.45);
    background: var(--danger-dim);
  }

  .panel.error h2 {
    color: #ff8a8a;
  }

  .detail {
    max-width: 720px;
  }

  .body {
    max-width: 560px;
  }

  .spinner {
    width: 26px;
    height: 26px;
    border-radius: 50%;
    border: 3px solid var(--border);
    border-top-color: var(--accent);
    animation: spin 0.9s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
