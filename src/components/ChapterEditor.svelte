<script lang="ts">
  import { api, type Chapter } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { modal, player, toast } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  let { id }: { id: number } = $props();
  let rows = $state<{ at: string; title: string }[]>([]);

  const stamp = (ms: number) => {
    const s = Math.floor(ms / 1000);
    const h = Math.floor(s / 3600);
    const mm = String(Math.floor((s % 3600) / 60)).padStart(2, "0");
    const ss = String(s % 60).padStart(2, "0");
    return h ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
  };
  /** "1:02:03", "62:03" or "75" (seconds) to milliseconds. */
  const parse = (s: string): number | null => {
    const parts = s.trim().split(":").map(Number);
    if (!parts.length || parts.some((n) => !Number.isFinite(n) || n < 0)) return null;
    return parts.reduce((acc, n) => acc * 60 + n, 0) * 1000;
  };

  $effect(() => {
    api.chapters(id).then((c) => (rows = c.map((x) => ({ at: stamp(x.start_ms), title: x.title }))));
  });

  const playing = $derived(player.s.track_id === id);

  function addHere() {
    rows.push({ at: stamp(playing ? player.position : 0), title: t("chapters.chapter", { n: rows.length + 1 }) });
  }

  async function save() {
    const out: Chapter[] = [];
    for (const r of rows) {
      const ms = parse(r.at);
      if (ms == null) return toast(t("chapters.badTime", { time: r.at }));
      out.push({ start_ms: ms, title: r.title });
    }
    out.sort((a, b) => a.start_ms - b.start_ms);
    await api.setChapters(id, out);
    if (player.s.track_id === id) player.chapters = out;
    toast(t("toast.saved"));
    modal.chapters = null;
  }
</script>

<Modal title={t("chapters.title")} onclose={() => (modal.chapters = null)}>
  <p class="hint">{t("chapters.text")}</p>
  <ul>
    {#each rows as r, i}
      <li>
        <input class="time tabular" dir="ltr" bind:value={r.at} aria-label={t("chapters.start")} />
        <input class="name" dir="auto" bind:value={r.title} aria-label={t("chapters.name")} />
        {#if playing}
          <button class="icon-btn" aria-label={t("chapters.play")} onclick={() => { const ms = parse(r.at); if (ms != null) player.seek(ms); }}><Icon name="play" size={14} /></button>
        {/if}
        <button class="icon-btn" aria-label={t("action.remove")} onclick={() => rows.splice(i, 1)}><Icon name="close" size={16} /></button>
      </li>
    {/each}
  </ul>
  <button class="btn" onclick={addHere}><Icon name="plus" size={16} /> {playing ? t("chapters.addHere") : t("chapters.add")}</button>

  {#snippet footer()}
    <button class="btn" onclick={() => (modal.chapters = null)}>{t("action.cancel")}</button>
    <button class="btn primary" onclick={save}>{t("action.save")}</button>
  {/snippet}
</Modal>

<style>
  .hint {
    margin: 0 0 12px;
    font-size: 13px;
    color: var(--text-2);
  }
  ul {
    list-style: none;
    margin: 0 0 12px;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 360px;
    overflow: auto;
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  input {
    height: 32px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg-active);
    color: var(--text);
    font: inherit;
    outline: none;
  }
  input:focus {
    border-color: var(--accent);
  }
  .time {
    width: 88px;
  }
  .name {
    flex: 1;
    min-width: 0;
  }
</style>
