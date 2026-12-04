<script lang="ts">
  import { api } from "../lib/api";
  import { longDuration, time } from "../lib/format";
  import { i18n, name, t } from "../lib/i18n.svelte";
  import { drag, onDrop, player, startDrag } from "../lib/state.svelte";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";
  import NowBars from "./NowBars.svelte";
  import SidePanel from "./SidePanel.svelte";

  const idx = $derived(player.s.index);
  // Keep the DOM small for huge queues ("play all 60,000 songs").
  const upcoming = $derived(player.queue.slice(idx + 1, idx + 201));

  // Time left in the queue and the clock time it ends (speed included).
  const restMs = $derived(player.queue.slice(idx + 1).reduce((n, tr) => n + tr.duration_ms, 0));
  const leftMs = $derived((Math.max(0, (player.s.duration_ms || 0) - player.position) + restMs) / (player.s.speed || 1));
  const endsAt = $derived(
    new Date(Date.now() + leftMs).toLocaleTimeString(i18n.lang === "fa" ? "fa-IR" : undefined, { hour: "numeric", minute: "2-digit" }),
  );

  // Drag songs within "Up next" to change the order.
  $effect(() =>
    onDrop((target, p) => {
      if (p.from?.list !== "queue" || !target.startsWith("q:")) return;
      const to = Number(target.slice(2));
      const from = p.from.index;
      if (to !== from) api.moveInQueue(from, to > from ? to - 1 : to);
    }),
  );
</script>

<SidePanel title={t("player.queue")}>
  {#snippet actions()}
    {#if player.queue.length > idx + 1}
      <button class="clear" onclick={() => api.clearUpcoming()}>{t("action.clear")}</button>
    {/if}
  {/snippet}
  <div class="scroll">
    {#if player.queue[idx]}
      {@const tr = player.queue[idx]}
      <h3 class="label">{t("queue.nowPlaying")}</h3>
      <div class="item current">
        <Cover id={tr.album_id} has={tr.has_cover} size="40px" radius="6px" />
        <div class="meta">
          <div class="ti ellipsis"><bdi>{tr.title}</bdi></div>
          <div class="a ellipsis"><bdi>{name(tr.artist)}</bdi></div>
        </div>
        <NowBars playing={player.s.playing} />
      </div>
    {/if}
    {#if upcoming.length}
      <h3 class="label">{t("queue.upNext")}</h3>
      {#each upcoming as tr, i (tr.id + ":" + (idx + 1 + i))}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div
          class="item"
          class:drop-over={drag.active && drag.over === `q:${idx + 1 + i}`}
          data-drop="q:{idx + 1 + i}"
          ondblclick={() => api.jumpTo(idx + 1 + i)}
          onpointerdown={(e) => startDrag(e, { ids: [tr.id], label: tr.title, from: { list: "queue", index: idx + 1 + i } })}
        >
          <Cover id={tr.album_id} has={tr.has_cover} size="40px" radius="6px" />
          <div class="meta">
            <div class="ti ellipsis"><bdi>{tr.title}</bdi></div>
            <div class="a ellipsis"><bdi>{name(tr.artist)}</bdi></div>
          </div>
          <span class="d tabular">{time(tr.duration_ms)}</span>
          <button class="rm" aria-label={t("action.remove")} onclick={() => api.removeFromQueue(idx + 1 + i)}>
            <Icon name="close" size={14} />
          </button>
        </div>
      {/each}
      {#if player.queue.length > idx + 201}
        <p class="more">{t("queue.more", { n: player.queue.length - idx - 201 })}</p>
      {/if}
    {:else if player.queue.length}
      <p class="more">{t("queue.nothingNext")}</p>
    {:else}
      <p class="more">{t("queue.empty")}</p>
    {/if}
  </div>
  {#if player.queue[idx] && leftMs > 0}
    <footer class="ends" role="status">
      <Icon name="clock" size={14} />
      <span>{t("queue.endsAt", { left: longDuration(leftMs), time: endsAt })}</span>
    </footer>
  {/if}
</SidePanel>

<style>
  .ends {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 24px;
    border-top: 1px solid var(--border);
    font-size: 12px;
    color: var(--text-2);
  }
  .clear {
    font-size: 13px;
    color: var(--text-2);
    padding: 4px 8px;
    border-radius: 6px;
  }
  .clear:hover {
    color: var(--text);
    background: var(--bg-hover);
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
    padding: 0 8px 16px;
  }
  .label {
    margin: 0;
    padding: 16px 8px 8px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-3);
  }
  .item {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 6px 8px;
    border-radius: var(--radius-sm);
  }
  .item:hover {
    background: var(--bg-hover);
  }
  .item.drop-over {
    box-shadow: inset 0 2px 0 var(--accent);
  }
  .item.current .ti {
    color: var(--accent-text);
  }
  .meta {
    flex: 1;
    min-width: 0;
  }
  .ti {
    font-size: 13px;
    font-weight: 500;
  }
  .a,
  .d {
    font-size: 12px;
    color: var(--text-2);
  }
  .rm {
    display: none;
    color: var(--text-3);
    width: 24px;
    height: 24px;
    place-items: center;
  }
  .rm:hover {
    color: var(--text);
  }
  .item:hover .rm,
  .rm:focus-visible {
    display: grid;
  }
  .item:hover .d {
    display: none;
  }
  .more {
    padding: 16px 8px;
    margin: 0;
    color: var(--text-3);
    font-size: 13px;
  }
</style>
