<script lang="ts">
  import { api, type Lyrics } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { player } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import SidePanel from "./SidePanel.svelte";

  let lyrics = $state<Lyrics | null>(null);
  let loading = $state(false);
  let loadedFor = -1;
  let scroller = $state<HTMLDivElement>();
  let userScrollUntil = 0;

  $effect(() => {
    const id = player.s.track_id;
    if (id == null || id === loadedFor) return;
    loadedFor = id;
    loading = true;
    lyrics = null;
    api.lyrics(id).then((l) => {
      if (loadedFor !== id) return;
      lyrics = l;
      loading = false;
      scroller?.scrollTo({ top: 0 });
    });
  });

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

  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

  // Keep the active line in view, unless the listener is scrolling by hand.
  $effect(() => {
    const i = active;
    if (i < 0 || !scroller || performance.now() < userScrollUntil) return;
    const el = scroller.querySelector<HTMLElement>(`[data-i="${i}"]`);
    el?.scrollIntoView({ block: "center", behavior: reduceMotion.matches ? "auto" : "smooth" });
  });
</script>

<SidePanel title={t("player.lyrics")}>
  {#if !player.s.track_id}
    <div class="empty-l"><p>{t("player.nothing")}</p></div>
  {:else if loading}
    <div class="empty-l"><p>{t("lyrics.loading")}</p></div>
  {:else if !lyrics}
    <div class="empty-l">
      <Icon name="lyrics" size={32} stroke={1.5} />
      <h3>{t("lyrics.none")}</h3>
      <p>{t("lyrics.noneText")}</p>
    </div>
  {:else}
    <div
      class="scroll"
      class:synced={lyrics.synced}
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
            data-i={i}
            dir="auto"
            onclick={() => {
              userScrollUntil = 0;
              if (line.time_ms != null) player.seek(line.time_ms);
            }}>{line.text || "♪"}</button
          >
        {:else}
          <p class="plain" dir="auto">{line.text || " "}</p>
        {/if}
      {/each}
      <p class="source">{lyrics.source === "file" ? t("lyrics.fromFile") : t("lyrics.fromTags")}</p>
    </div>
  {/if}
</SidePanel>

<style>
  .scroll {
    flex: 1;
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
</style>
