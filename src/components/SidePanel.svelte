<script lang="ts">
  import type { Snippet } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { panel } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  let { title, actions, children }: { title: string; actions?: Snippet; children: Snippet } = $props();
</script>

<aside class="panel material" aria-label={title}>
  <header>
    <h2>{title}</h2>
    <div class="actions">
      {@render actions?.()}
      <button class="icon-btn" onclick={() => (panel.open = null)} aria-label={t("action.close")}><Icon name="close" size={16} /></button>
    </div>
  </header>
  <div class="body">{@render children()}</div>
</aside>

<style>
  .panel {
    width: 336px;
    height: 100%;
    display: flex;
    flex-direction: column;
    border-inline-start: 1px solid var(--border);
    animation: fade-in 0.18s ease-out;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 40px 8px 8px 24px;
    padding-inline: 24px 8px;
  }
  h2 {
    margin: 0;
    font-size: 18px;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
</style>
