<script lang="ts">
  import { covers } from "../lib/covers.svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, type ArtworkChoice } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { library, modal, toast } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  let { albumId, title }: { albumId: number; title: string } = $props();

  let choices = $state<ArtworkChoice[] | null>(null);
  let failed = $state(false);
  let saveToFiles = $state(false);
  let busy = $state(false);

  $effect(() => {
    api.findArtwork(albumId).then(
      (c) => (choices = c),
      () => {
        choices = [];
        failed = true;
      },
    );
  });

  async function use(url: string | null, path: string | null) {
    busy = true;
    try {
      await api.setArtwork(albumId, url, path, saveToFiles);
      covers.epoch++;
      library.version++;
      toast(t("art.saved"));
      modal.artwork = null;
    } catch (e) {
      toast(String(e));
    } finally {
      busy = false;
    }
  }

  async function fromFile() {
    const p = await open({ multiple: false, filters: [{ name: "Image", extensions: ["jpg", "jpeg", "png", "webp"] }] });
    if (typeof p === "string") use(null, p);
  }
</script>

<Modal title={t("art.title", { album: title })} wide onclose={() => (modal.artwork = null)}>
  {#if choices === null}
    <p class="status" role="status">{t("art.searching")}</p>
  {:else if !choices.length}
    <p class="status" role="status">{failed ? t("art.offline") : t("art.none")}</p>
  {:else}
    <div class="grid">
      {#each choices as c}
        <button class="choice" disabled={busy} onclick={() => use(c.full, null)} aria-label="{c.artist} — {c.title}">
          <img src={c.preview} alt="" loading="lazy" />
          <span class="t ellipsis"><bdi>{c.title}</bdi></span>
          <span class="a ellipsis"><bdi>{c.artist}</bdi></span>
        </button>
      {/each}
    </div>
  {/if}
  {#snippet footer()}
    <label class="check"><input type="checkbox" bind:checked={saveToFiles} /> {t("art.saveToFiles")}</label>
    <span class="spacer"></span>
    <button class="btn" disabled={busy} onclick={fromFile}><Icon name="folder" size={16} /> {t("art.chooseFile")}</button>
  {/snippet}
</Modal>

<style>
  .status {
    color: var(--text-2);
    padding: 24px 0;
    text-align: center;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 16px;
  }
  .choice {
    display: flex;
    flex-direction: column;
    gap: 4px;
    text-align: start;
    min-width: 0;
    border-radius: var(--radius);
    padding: 4px;
  }
  .choice:hover {
    background: var(--bg-hover);
  }
  .choice img {
    width: 100%;
    aspect-ratio: 1;
    border-radius: var(--radius-sm);
    object-fit: cover;
    background: var(--bg-active);
  }
  .t {
    font-size: 13px;
    font-weight: 600;
  }
  .a {
    font-size: 12px;
    color: var(--text-2);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--text-2);
  }
  .check input {
    accent-color: var(--accent);
  }
  .spacer {
    flex: 1;
  }
</style>
