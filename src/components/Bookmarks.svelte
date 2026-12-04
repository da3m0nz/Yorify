<script lang="ts">
  import { api, type Bookmark } from "../lib/api";
  import { time } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { addBookmark, ask, modal, player, playAt } from "../lib/state.svelte";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  let list = $state<Bookmark[]>([]);
  const load = () => api.bookmarks().then((b) => (list = b));
  load();

  async function add() {
    await addBookmark();
    load();
  }
  async function rename(b: Bookmark) {
    const note = await ask(t("bookmark.note"), b.note);
    if (note === null) return;
    await api.deleteBookmark(b.id);
    await api.addBookmark(b.track_id, b.position_ms, note);
    load();
  }
  async function remove(b: Bookmark) {
    await api.deleteBookmark(b.id);
    load();
  }
</script>

<Modal title={t("bookmark.all")} onclose={() => (modal.bookmarks = false)}>
  {#if list.length}
    <ul>
      {#each list as b (b.id)}
        <li>
          <button class="main" onclick={() => { playAt(b.track_id, b.position_ms); modal.bookmarks = false; }}>
            <Cover id={b.album_id} has={b.has_cover} size="40px" radius="6px" />
            <span class="text">
              <span class="title ellipsis"><bdi>{b.note || b.title}</bdi></span>
              <span class="sub ellipsis"><bdi>{b.note ? `${b.title} · ${b.artist}` : b.artist}</bdi></span>
            </span>
            <span class="at tabular" dir="ltr">{time(b.position_ms)}</span>
          </button>
          <button class="icon-btn" aria-label={t("bookmark.note")} onclick={() => rename(b)}><Icon name="lyrics" size={16} /></button>
          <button class="icon-btn" aria-label={t("action.remove")} onclick={() => remove(b)}><Icon name="trash" size={16} /></button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="empty">{t("bookmark.empty")}</p>
  {/if}

  {#snippet footer()}
    {#if player.track}<button class="btn" onclick={add}><Icon name="bookmark" size={16} /> {t("bookmark.add")}</button>{/if}
    <button class="btn primary" onclick={() => (modal.bookmarks = false)}>{t("action.done")}</button>
  {/snippet}
</Modal>

<style>
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 420px;
    overflow: auto;
  }
  li {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px;
    border-radius: var(--radius-sm);
    text-align: start;
  }
  .main:hover {
    background: var(--bg-hover);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .title {
    font-weight: 500;
  }
  .sub,
  .at {
    font-size: 13px;
    color: var(--text-2);
  }
  .empty {
    color: var(--text-2);
  }
</style>
