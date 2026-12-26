<script lang="ts">
  import { api, type Lyrics } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { lyricsState, modal, player, toast } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  // `editable`: false where the lyrics editor can't open (the mini player).
  let { big = false, editable = true }: { big?: boolean; editable?: boolean } = $props();

  let lyrics = $state<Lyrics | null>(null);
  let loading = $state(false);
  let searching = $state(false);
  let notFound = $state(false);
  let loadedFor = -1;
  let loadedVersion = 0;
  let scroller = $state<HTMLDivElement>();
  let userScrollUntil = 0;

  $effect(() => {
    const id = player.s.track_id;
    const v = lyricsState.version;
    if (id == null || (id === loadedFor && v === loadedVersion)) return;
    loadedFor = id;
    loadedVersion = v;
    loading = true;
    notFound = false;
    lyrics = null;
    api.lyrics(id).then((l) => {
      if (loadedFor !== id) return;
      lyrics = l;
      loading = false;
      scroller?.scrollTo({ top: 0 });
    });
  });

  async function searchOnline() {
    const id = player.s.track_id;
    if (id == null) return;
    searching = true;
    notFound = false;
    try {
      const l = await api.findLyricsOnline(id);
      if (loadedFor !== id) return;
      lyrics = l;
      notFound = !l;
    } catch {
      notFound = true;
    } finally {
      searching = false;
    }
  }

  // The line being sung: the last one whose time has come (shown slightly early).
  const active = $derived.by(() => {
    if (!lyrics?.synced) return -1;
    const pos = player.position + 250;
    let lo = 0,
      hi = lyrics.lines.length - 1,
      ans = -1;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      if ((lyrics.lines[mid].time_ms ?? 0) <= pos) {
        ans = mid;
        lo = mid + 1;
      } else hi = mid - 1;
    }
    return ans;
  });

  // Choosing lines to copy or put on a share card.
  let picking = $state(false);
  let picked = $state<number[]>([]);
  const MAX_SHARE = 6;
  function pick(i: number) {
    picked = picked.includes(i) ? picked.filter((x) => x !== i) : [...picked, i].sort((a, b) => a - b);
  }
  function stopPicking() {
    picking = false;
    picked = [];
  }
  const pickedText = () => picked.map((i) => lyrics?.lines[i]?.text ?? "").filter((l) => l.trim());
  async function copyLines() {
    await navigator.clipboard.writeText(pickedText().join("\n")).catch(() => {});
    toast(t("lyrics.copied"));
    stopPicking();
  }
  function shareLines() {
    const id = player.s.track_id;
    if (id != null) modal.share = { trackId: id, lines: pickedText().slice(0, MAX_SHARE) };
    stopPicking();
  }
  // A new song ends the choice.
  // (player.s is replaced on every update, so compare the id itself.)
  let pickedFor: number | null = null;
  $effect(() => {
    const id = player.s.track_id;
    if (id !== pickedFor) {
      pickedFor = id;
      stopPicking();
    }
  });

  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

  // Keep the active line in view, unless the listener is scrolling by hand.
  $effect(() => {
    const i = active;
    if (i < 0 || !scroller || performance.now() < userScrollUntil) return;
    const el = scroller.querySelector<HTMLElement>(`[data-i="${i}"]`);
    if (!el) return;
    // Scroll only the lyrics, never the page around them.
    const top = el.offsetTop - scroller.clientHeight / 2 + el.clientHeight / 2;
    scroller.scrollTo({ top, behavior: reduceMotion.matches ? "auto" : "smooth" });
  });

  const sourceLabel = (s: Lyrics["source"]) =>
    s === "file"
      ? t("lyrics.fromFile")
      : s === "online"
        ? t("lyrics.fromOnline")
        : s === "edited"
          ? t("lyrics.fromEdited")
          : t("lyrics.fromTags");
</script>

{#if !player.s.track_id}
  <div class="empty-l"><p>{t("player.nothing")}</p></div>
{:else if loading}
  <div class="empty-l"><p>{t("lyrics.loading")}</p></div>
{:else if !lyrics}
  <div class="empty-l">
    <Icon name="lyrics" size={32} stroke={1.5} />
    <h3>{t("lyrics.none")}</h3>
    <p>{t("lyrics.noneText")}</p>
    <button class="btn primary find" disabled={searching} onclick={searchOnline}>
      <Icon name="search" size={16} />
      {searching ? t("lyrics.searching") : t("lyrics.findOnline")}
    </button>
    {#if notFound}<p class="note" role="status">{t("lyrics.notFound")}</p>{/if}
    {#if editable}<button class="btn write" onclick={() => (modal.lyrics = player.s.track_id)}>
      <Icon name="lyrics" size={16} />
      {t("lyricsEdit.write")}
    </button>{/if}
  </div>
{:else}
  {#if picking}
    <div class="picker" role="toolbar" aria-label={t("lyrics.choose")}>
      <span class="count tabular">{picked.length ? t("lyrics.chosen", { n: picked.length }) : t("lyrics.chooseHint")}</span>
      <button class="btn" disabled={!picked.length} onclick={copyLines}>{t("lyrics.copy")}</button>
      <button class="btn primary" disabled={!picked.length || picked.length > MAX_SHARE} title={picked.length > MAX_SHARE ? t("lyrics.tooMany", { n: MAX_SHARE }) : ""} onclick={shareLines}>
        {t("lyrics.share")}
      </button>
      <button class="icon-btn" aria-label={t("action.cancel")} onclick={stopPicking}><Icon name="close" size={16} /></button>
    </div>
  {/if}
  <div
    class="scroll"
    class:picking
    class:synced={lyrics.synced}
    class:big
    bind:this={scroller}
    onwheel={() => (userScrollUntil = performance.now() + 4000)}
    dir="auto"
  >
    {#each lyrics.lines as line, i}
      {#if lyrics.synced}
        <button
          class="line"
          class:active={i === active}
          class:past={i < active}
          class:picked={picked.includes(i)}
          aria-pressed={picking ? picked.includes(i) : undefined}
          data-i={i}
          dir="auto"
          onclick={() => {
            if (picking) return pick(i);
            userScrollUntil = 0;
            if (line.time_ms != null) player.seek(line.time_ms);
          }}>{line.text || "♪"}</button
        >
      {:else if picking}
        <button class="plain pickable" class:picked={picked.includes(i)} aria-pressed={picked.includes(i)} dir="auto" onclick={() => pick(i)}>{line.text || " "}</button>
      {:else}
        <p class="plain" dir="auto">{line.text || " "}</p>
      {/if}
    {/each}
    <p class="source">
      {sourceLabel(lyrics.source)}{#if editable}{" · "}<button class="edit" onclick={() => (modal.lyrics = player.s.track_id)}>{t("lyricsEdit.edit")}</button
        >{#if !picking}{" · "}<button class="edit" onclick={() => (picking = true)}>{t("lyrics.choose")}</button>{/if}{/if}
    </p>
  </div>
{/if}

<style>
  .scroll {
    position: relative;
    flex: 1;
    height: 100%;
    overflow-y: auto;
    padding: 8px 24px 40%;
  }
  .scroll.synced {
    padding-top: 30%;
  }
  .line {
    display: block;
    width: 100%;
    text-align: start;
    padding: 6px 8px;
    margin: 0 -8px;
    border-radius: var(--radius-sm);
    font-size: 21px;
    font-weight: 700;
    line-height: 1.3;
    /* Caption colour keeps upcoming lines readable (WCAG AA on paper and on ink). */
    color: var(--text-3);
    transition: color 0.2s ease-out, opacity 0.2s ease-out;
  }
  .big .line {
    font-size: 30px;
    padding: 8px 8px;
  }
  .line.past {
    opacity: 0.75;
  }
  .line.active {
    color: var(--text);
    opacity: 1;
  }
  .line:hover {
    background: var(--bg-hover);
    opacity: 1;
  }
  .plain {
    margin: 0;
    font-size: 16px;
    line-height: 1.7;
    color: var(--text);
  }
  .big .plain {
    font-size: 20px;
  }
  .write {
    margin-top: 8px;
  }
  .picker {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 16px;
    border-bottom: 1px solid var(--border);
  }
  .picker .count {
    flex: 1;
    font-size: 13px;
    color: var(--text-2);
  }
  .pickable {
    display: block;
    width: 100%;
    text-align: start;
    padding: 0 8px;
    margin: 0 -8px;
    border-radius: var(--radius-sm);
  }
  .picking .line.active,
  .picking .line {
    color: var(--text-3);
  }
  .picking .line.picked,
  .pickable.picked {
    color: var(--text);
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }
  .edit {
    color: var(--accent-text);
    font-weight: 600;
  }
  .source {
    margin-top: 32px;
    font-size: 12px;
    color: var(--text-3);
  }
  .empty-l {
    padding: 48px 24px;
    text-align: center;
    color: var(--text-2);
  }
  .empty-l h3 {
    color: var(--text);
    margin: 16px 0 8px;
    font-size: 16px;
  }
  .empty-l p {
    margin: 0;
    font-size: 13px;
  }
  .find {
    margin-top: 16px;
  }
  .note {
    margin-top: 8px !important;
  }
</style>
