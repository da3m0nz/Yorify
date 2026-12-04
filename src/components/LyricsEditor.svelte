<script lang="ts">
  import { api } from "../lib/api";
  import { time } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { lyricsChanged, modal, player, toast } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  let { id }: { id: number } = $props();

  type Row = { time: number | null; text: string };
  let step = $state<"text" | "sync">("text");
  let text = $state("");
  let rows = $state<Row[]>([]);
  let cursor = $state(0);
  let saving = $state(false);
  let list = $state<HTMLOListElement>();

  // Start from the lyrics the song already has, if any.
  $effect(() => {
    api.lyrics(id).then((l) => {
      if (!l) return;
      rows = l.lines.map((x) => ({ time: x.time_ms ?? null, text: x.text }));
      text = l.lines.map((x) => x.text).join("\n");
    });
  });

  const playingThis = $derived(player.s.track_id === id);

  function toSync() {
    const lines = text.split(/\r?\n/).map((s) => s.trim());
    while (lines.length && !lines[lines.length - 1]) lines.pop();
    // Keep times already set for lines that didn't change.
    rows = lines.map((s, i) => ({ text: s, time: rows[i]?.text === s ? rows[i].time : null }));
    cursor = Math.max(0, rows.findIndex((r) => r.time == null));
    if (cursor < 0) cursor = 0;
    step = "sync";
  }

  function tap() {
    if (!rows.length || !playingThis) return;
    rows[cursor].time = Math.round(player.position);
    if (cursor < rows.length - 1) cursor++;
    const el = list?.querySelector<HTMLElement>(`[data-i="${cursor}"]`);
    if (list && el) list.scrollTo({ top: el.offsetTop - list.clientHeight / 2 });
  }

  function nudge(i: number, ms: number) {
    const r = rows[i];
    if (r.time == null) return;
    r.time = Math.max(0, r.time + ms);
  }

  function key(e: KeyboardEvent) {
    const target = e.target as HTMLElement | null;
    if (step !== "sync" || target?.closest("input, textarea, select")) return;
    if (e.key === "Enter") {
      // A focused button handles Enter itself.
      if (target?.closest("button")) return;
      e.preventDefault();
      e.stopPropagation();
      tap();
    } else if (e.key === "Backspace" || e.key === "ArrowUp") {
      e.preventDefault();
      e.stopPropagation();
      cursor = Math.max(0, cursor - 1);
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      e.stopPropagation();
      cursor = Math.min(rows.length - 1, cursor + 1);
    }
  }

  const stamp = (ms: number) => {
    const m = Math.floor(ms / 60000);
    const s = Math.floor((ms % 60000) / 1000);
    const cs = Math.floor((ms % 1000) / 10);
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}.${String(cs).padStart(2, "0")}`;
  };

  /** LRC text. Lines without a time take the one before, so none are lost. */
  function lrc(): string {
    const synced = rows.some((r) => r.time != null);
    if (!synced) return rows.map((r) => r.text).join("\n") + "\n";
    const tr = player.track?.id === id ? player.track : null;
    const head = tr ? [`[ar:${tr.artist}]`, `[ti:${tr.title}]`, `[al:${tr.album}]`] : [];
    let last = 0;
    const body = rows.map((r) => {
      last = r.time ?? last;
      return `[${stamp(last)}]${r.text}`;
    });
    return [...head, "[re:Yorify]", ...body].join("\n") + "\n";
  }

  async function save() {
    saving = true;
    try {
      const where = await api.saveLyrics(id, lrc());
      toast(where === "file" ? t("lyricsEdit.savedFile") : t("lyricsEdit.savedApp"));
      lyricsChanged();
      modal.lyrics = null;
    } catch (e) {
      toast(String(e));
    } finally {
      saving = false;
    }
  }
</script>

<!-- In the capture phase, so the editor's keys win over the app's shortcuts wherever focus is. -->
<svelte:window onkeydowncapture={key} />
<div>
  <Modal title={t("lyricsEdit.title")} wide onclose={() => (modal.lyrics = null)}>
    <div class="steps" role="tablist">
      <button role="tab" aria-selected={step === "text"} class:on={step === "text"} onclick={() => (step = "text")}>1. {t("lyricsEdit.words")}</button>
      <button role="tab" aria-selected={step === "sync"} class:on={step === "sync"} onclick={toSync}>2. {t("lyricsEdit.sync")}</button>
    </div>

    {#if step === "text"}
      <p class="hint">{t("lyricsEdit.wordsText")}</p>
      <textarea class="words" bind:value={text} dir="auto" spellcheck="false" aria-label={t("lyricsEdit.words")}></textarea>
    {:else}
      <p class="hint">{playingThis ? t("lyricsEdit.syncText") : t("lyricsEdit.playFirst")}</p>
      <div class="bar" dir="ltr">
        <button class="icon-btn" aria-label={player.s.playing ? t("action.pause") : t("action.play")} disabled={!playingThis} onclick={player.toggle}>
          <Icon name={player.s.playing ? "pause" : "play"} size={18} />
        </button>
        <span class="now tabular">{time(player.position)}</span>
        <button class="btn primary" disabled={!playingThis} onclick={tap}>{t("lyricsEdit.tap")} <kbd>↵</kbd></button>
      </div>
      <ol class="rows" bind:this={list}>
        {#each rows as r, i}
          <li class:cur={i === cursor} data-i={i}>
            <button
              class="time tabular"
              dir="ltr"
              disabled={r.time == null || !playingThis}
              aria-label={t("lyricsEdit.playFrom")}
              onclick={() => r.time != null && player.seek(r.time)}>{r.time == null ? "--:--.--" : stamp(r.time)}</button
            >
            <span class="nudge" dir="ltr">
              <button class="icon-btn sm" aria-label={t("lyricsEdit.earlier")} disabled={r.time == null} onclick={() => nudge(i, -100)}>−</button>
              <button class="icon-btn sm" aria-label={t("lyricsEdit.later")} disabled={r.time == null} onclick={() => nudge(i, 100)}>+</button>
            </span>
            <button class="txt ellipsis" onclick={() => (cursor = i)}><bdi>{r.text || "♪"}</bdi></button>
          </li>
        {/each}
      </ol>
    {/if}

    {#snippet footer()}
      <button class="btn" onclick={() => (modal.lyrics = null)}>{t("action.cancel")}</button>
      {#if step === "text"}
        <button class="btn" disabled={!text.trim() || saving} onclick={() => { rows = text.split(/\r?\n/).map((s) => ({ text: s.trim(), time: null })); save(); }}>{t("lyricsEdit.saveUnsynced")}</button>
        <button class="btn primary" disabled={!text.trim()} onclick={toSync}>{t("lyricsEdit.next")}</button>
      {:else}
        <button class="btn primary" disabled={saving || !rows.length} onclick={save}>{t("action.save")}</button>
      {/if}
    {/snippet}
  </Modal>
</div>

<style>
  .steps {
    display: flex;
    gap: 8px;
    margin-bottom: 8px;
  }
  .steps button {
    height: 32px;
    padding: 0 14px;
    border-radius: 16px;
    background: var(--bg-active);
    color: var(--text-2);
    font-size: 13px;
    font-weight: 600;
  }
  .steps button.on {
    background: var(--accent);
    color: var(--on-accent);
  }
  .hint {
    margin: 8px 0;
    font-size: 13px;
    color: var(--text-2);
  }
  .words {
    width: 100%;
    height: 340px;
    padding: 12px;
    resize: vertical;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg-active);
    color: var(--text);
    font-family: inherit;
    font-size: 14px;
    line-height: 1.6;
  }
  .words:focus {
    outline: none;
    border-color: var(--accent);
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 8px;
  }
  .now {
    min-width: 48px;
    color: var(--text-2);
  }
  kbd {
    margin-inline-start: 6px;
    font-family: inherit;
    opacity: 0.7;
  }
  .rows {
    position: relative;
    list-style: none;
    margin: 0;
    padding: 4px;
    max-height: 320px;
    overflow: auto;
    border-radius: var(--radius-sm);
    background: var(--bg-active);
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 2px 8px;
    border-radius: 6px;
  }
  li.cur {
    background: var(--bg-hover);
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .time {
    width: 76px;
    font-size: 13px;
    color: var(--text-2);
    text-align: start;
  }
  .nudge {
    display: flex;
  }
  .icon-btn.sm {
    width: 24px;
    height: 24px;
    font-size: 15px;
  }
  .txt {
    flex: 1;
    min-width: 0;
    text-align: start;
    padding: 6px 0;
  }
</style>
