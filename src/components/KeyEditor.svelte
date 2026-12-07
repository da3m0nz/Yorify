<script lang="ts">
  // Lists every action with its key inside Yorify and its system-wide key.
  // Click a key, then press the new combination (Esc cancels, Delete clears).
  import { api, type AppSettings } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { ACTIONS, actionLabel, comboOf, keyCaps, keyState, loadKeys } from "../lib/keys.svelte";
  import { toast } from "../lib/state.svelte";

  let { app = $bindable() }: { app: AppSettings } = $props();
  let editing = $state<{ action: string; scope: "app" | "global" } | null>(null);

  function start(action: string, scope: "app" | "global") {
    editing = { action, scope };
    keyState.recording = true;
  }

  function stop() {
    editing = null;
    keyState.recording = false;
  }

  async function save() {
    try {
      await api.setAppSettings($state.snapshot(app));
    } catch (e) {
      toast(String(e));
    }
    await loadKeys();
  }

  function onKey(e: KeyboardEvent) {
    if (!editing) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") return stop();
    const map = editing.scope === "app" ? app.app_keys : app.global_keys;
    if (e.key === "Backspace" || e.key === "Delete") {
      map[editing.action] = "";
    } else {
      const combo = comboOf(e);
      if (!combo) return; // a modifier on its own: wait for the key
      // System-wide keys need a modifier, or they would take that key from every app.
      if (editing.scope === "global" && !combo.includes("+")) {
        toast(t("keys.needModifier"));
        return;
      }
      // One key does one thing: take it from any other action.
      for (const [a, k] of Object.entries(map)) if (k === combo) map[a] = "";
      map[editing.action] = combo;
    }
    stop();
    save();
  }

  async function reset() {
    const d = await api.defaultAppSettings();
    app.app_keys = d.app_keys;
    app.global_keys = d.global_keys;
    save();
  }
</script>

<svelte:window onkeydown={onKey} />

<table class="keys">
  <thead>
    <tr>
      <th scope="col">{t("keys.action")}</th>
      <th scope="col">{t("keys.inApp")}</th>
      <th scope="col">{t("keys.global")}</th>
    </tr>
  </thead>
  <tbody>
    {#each ACTIONS as a (a.id)}
      <tr>
        <th scope="row">{actionLabel(a.id)}</th>
        {#each ["app", "global"] as const as scope}
          {@const ok = scope === "app" ? a.app : a.global && app.global_shortcuts}
          {@const combo = (scope === "app" ? app.app_keys : app.global_keys)[a.id] ?? ""}
          <td>
            {#if ok}
              <button
                class="key"
                class:recording={editing?.action === a.id && editing.scope === scope}
                aria-label="{actionLabel(a.id)}, {scope === 'app' ? t('keys.inApp') : t('keys.global')}: {combo ? keyCaps(combo).join(' ') : t('keys.none')}"
                onclick={() => start(a.id, scope)}
                onblur={() => editing?.action === a.id && editing.scope === scope && stop()}
              >
                {#if editing?.action === a.id && editing.scope === scope}
                  {t("keys.press")}
                {:else if combo}
                  {#each keyCaps(combo) as k}<kbd>{k}</kbd>{/each}
                {:else}
                  <span class="none">{t("keys.none")}</span>
                {/if}
              </button>
            {/if}
          </td>
        {/each}
      </tr>
    {/each}
  </tbody>
</table>
<p class="hint">{t("keys.hint")} <button class="link-btn" onclick={reset}>{t("keys.reset")}</button></p>

<style>
  .keys {
    width: 100%;
    border-collapse: collapse;
    margin: 8px 0;
    font-size: 13px;
  }
  th,
  td {
    padding: 4px 8px 4px 0;
    text-align: start;
    font-weight: 400;
  }
  thead th {
    color: var(--text-3);
    font-size: 12px;
  }
  tbody th {
    color: var(--text);
  }
  .key {
    min-width: 120px;
    min-height: 28px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border-radius: 6px;
    background: var(--bg-hover);
    color: var(--text-2);
    font-size: 12px;
  }
  .key:hover {
    background: var(--bg-active);
  }
  .key.recording {
    box-shadow: 0 0 0 2px var(--accent);
    color: var(--text);
  }
  kbd {
    display: inline-block;
    min-width: 20px;
    padding: 0 5px;
    border-radius: 5px;
    border: 1px solid var(--border);
    background: var(--bg-elev);
    font-family: inherit;
    font-size: 12px;
    text-align: center;
    color: var(--text);
  }
  .none {
    color: var(--text-3);
  }
  .link-btn {
    color: var(--accent-text);
    font-size: inherit;
  }
  .hint {
    font-size: 13px;
    color: var(--text-2);
  }
</style>
