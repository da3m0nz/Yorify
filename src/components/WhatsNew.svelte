<script lang="ts">
  // The notes of this version, shown once after an update (and from quick search).
  import { getVersion } from "@tauri-apps/api/app";
  import { t } from "../lib/i18n.svelte";
  import { modal } from "../lib/state.svelte";
  import { markdown, notesFor } from "../lib/whatsnew";
  import Modal from "./Modal.svelte";

  let { version }: { version: string } = $props();
  let v = $state("");
  let html = $state("");
  $effect(() => {
    (async () => {
      v = version || (await getVersion());
      html = markdown((await notesFor(v)) ?? t("whatsNew.none"));
    })();
  });
  const close = () => (modal.whatsNew = null);
</script>

<Modal title={t("whatsNew.titleVersion", { version: v })} onclose={close}>
  <!-- Notes bundled with the app, not from the network. -->
  <div class="notes">{@html html}</div>
  {#snippet footer()}
    <button class="btn primary" onclick={close}>{t("whatsNew.done")}</button>
  {/snippet}
</Modal>

<style>
  .notes {
    max-width: 520px;
    line-height: 1.5;
  }
  .notes :global(p) {
    margin: 0 0 12px;
    color: var(--text-2);
  }
  .notes :global(ul) {
    margin: 0 0 12px;
    padding-inline-start: 20px;
  }
  .notes :global(li) {
    margin-bottom: 8px;
  }
  .notes :global(li::marker) {
    color: var(--accent);
  }
  .notes :global(code) {
    font-size: 0.9em;
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--bg-active);
  }
  .notes :global(h3) {
    margin: 16px 0 8px;
    font-size: 15px;
  }
</style>
