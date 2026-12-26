<script lang="ts">
  // Shows a finished card, with Save and Copy.
  import { invoke } from "@tauri-apps/api/core";
  import { save } from "@tauri-apps/plugin-dialog";
  import { t } from "../lib/i18n.svelte";
  import { toast } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  let { title, png, fileName, onclose, note = "" }: { title: string; png: string | null; fileName: string; onclose: () => void; note?: string } =
    $props();

  async function savePng() {
    if (!png) return;
    const path = await save({ defaultPath: fileName, filters: [{ name: "PNG", extensions: ["png"] }] });
    if (!path) return;
    try {
      await invoke("save_image", { path, data: png.split(",")[1] });
      toast(t("share.saved"));
    } catch (e) {
      toast(String(e));
    }
  }

  async function copyPng() {
    if (!png) return;
    try {
      const blob = await (await fetch(png)).blob();
      await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
      toast(t("share.copied"));
    } catch {
      // Some web views (Linux) can't copy pictures: Yorify does it instead.
      try {
        await invoke("copy_image", { data: png.split(",")[1] });
        toast(t("share.copied"));
      } catch {
        toast(t("share.copyFailed"));
      }
    }
  }
</script>

<Modal {title} {onclose}>
  <div class="preview">
    {#if png}
      <img src={png} alt={title} />
    {:else}
      <div class="wait" role="status">{note || t("share.making")}</div>
    {/if}
  </div>
  {#snippet footer()}
    <button class="btn" disabled={!png} onclick={copyPng}><Icon name="queue" size={16} /> {t("share.copy")}</button>
    <button class="btn primary" disabled={!png} onclick={savePng}><Icon name="download" size={16} /> {t("share.save")}</button>
  {/snippet}
</Modal>

<style>
  .preview {
    width: min(360px, 60vw);
    aspect-ratio: 4 / 5;
    display: grid;
    place-items: center;
  }
  img {
    width: 100%;
    height: 100%;
    border-radius: 12px;
    box-shadow: var(--shadow);
  }
  .wait {
    color: var(--text-3);
  }
</style>
