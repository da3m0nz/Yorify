<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { dialog } from "../lib/state.svelte";

  let input = $state<HTMLInputElement>();
  let text = $state("");

  $effect(() => {
    if (dialog.open) {
      text = dialog.value ?? "";
      queueMicrotask(() => {
        input?.focus();
        input?.select();
      });
    }
  });

  function close(ok: boolean) {
    if (!dialog.open) return;
    dialog.open = false;
    if (!ok) return dialog.resolve(null);
    if (dialog.value === null) return dialog.resolve("");
    const v = text.trim();
    dialog.resolve(v ? v : null);
  }
</script>

{#if dialog.open}
  <!-- A new element for each question, so one asked right after another fades in afresh. -->
  {#key dialog.resolve}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="backdrop" onclick={() => close(false)}>
    <div
      class="dialog"
      role={dialog.danger ? "alertdialog" : "dialog"}
      aria-labelledby="dialog-title"
      tabindex="-1"
      aria-modal="true"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") close(false);
        if (e.key === "Enter") close(true);
      }}
    >
      <h3 id="dialog-title" dir="auto">{dialog.title}</h3>
      {#if dialog.message}<p dir="auto">{dialog.message}</p>{/if}
      {#if dialog.value !== null}
        <input bind:this={input} bind:value={text} dir="auto" spellcheck="false" />
      {/if}
      <div class="actions">
        <button class="btn" onclick={() => close(false)}>{t("action.cancel")}</button>
        <!-- svelte-ignore a11y_autofocus -->
        <button class="btn primary" class:danger={dialog.danger} autofocus={dialog.value === null} onclick={() => close(true)}>
          {dialog.okLabel}
        </button>
      </div>
    </div>
  </div>
  {/key}
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: var(--z-dialog);
    display: grid;
    place-items: center;
    background: var(--scrim);
    animation: fade 0.15s ease;
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  .dialog {
    width: min(400px, 90vw);
    padding: 24px;
    border-radius: var(--radius-lg);
    background: var(--bg-elev);
    border: 1px solid var(--border);
    box-shadow: var(--shadow);
    animation: pop 0.18s ease-out;
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.96);
    }
  }
  h3 {
    margin: 0 0 6px;
    font-size: 17px;
  }
  p {
    margin: 0 0 4px;
    color: var(--text-2);
    white-space: pre-line;
  }
  input {
    width: 100%;
    height: 38px;
    margin-top: 10px;
    padding: 0 12px;
    border-radius: 8px;
    background: var(--bg);
    border: 1px solid var(--border);
    outline: none;
  }
  input:focus {
    border-color: var(--accent);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 20px;
  }
  .danger {
    background: var(--coral-deep);
    color: #fff;
  }
</style>
