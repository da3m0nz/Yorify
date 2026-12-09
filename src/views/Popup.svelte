<script lang="ts">
  // The small window that shows a new song while Yorify is in the background
  // (made by popup.rs). Clicking it brings Yorify forward.
  import { invoke } from "@tauri-apps/api/core";
  import { api } from "../lib/api";
  import { coverUrl } from "../lib/covers.svelte";
  import { name, t } from "../lib/i18n.svelte";
  import { player } from "../lib/state.svelte";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";

  const tr = $derived(player.track);

  function open() {
    invoke("popup_hide");
    api.showMain();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="popup"
  onmouseenter={() => invoke("popup_hold", { hold: true })}
  onmouseleave={() => invoke("popup_hold", { hold: false })}
>
  {#if tr}
    <div class="bg" aria-hidden="true">
      {#if tr.has_cover}{#key tr.album_id}<img src={coverUrl(tr.album_id)} alt="" />{/key}{/if}
    </div>
    <button class="main" onclick={open} aria-label={t("popup.open")}>
      <Cover id={tr.album_id} has={tr.has_cover} title={tr.album} size="56px" radius="8px" />
      <span class="text">
        <span class="label">{t("popup.nowPlaying")}</span>
        <span class="title" dir="auto">{tr.title}</span>
        <span class="artist" dir="auto">{name(tr.artist)}</span>
      </span>
    </button>
    <button class="icon-btn next" aria-label={t("player.next")} title={t("player.next")} onclick={() => player.next()}>
      <Icon name="next" size={18} />
    </button>
  {/if}
</div>

<style>
  :global(html:has(.popup)),
  :global(body:has(.popup)) {
    background: transparent;
    overflow: hidden;
  }
  .popup {
    position: relative;
    height: 84px;
    overflow: hidden;
    border-radius: 14px;
    isolation: isolate;
    display: flex;
    align-items: center;
    padding: 0 12px 0 14px;
    gap: 4px;
    color: var(--text);
    background: var(--bg);
    box-shadow: inset 0 0 0 1px var(--border);
    user-select: none;
    animation: slide 0.32s cubic-bezier(0.2, 0.8, 0.2, 1) both;
  }
  @keyframes slide {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .popup {
      animation: none;
    }
  }
  .bg {
    position: absolute;
    inset: 0;
    z-index: -1;
    background: var(--art, var(--bg));
  }
  .bg img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transform: scale(1.6);
    filter: blur(40px) saturate(1.4);
    opacity: 0.85;
  }
  .bg::after {
    content: "";
    position: absolute;
    inset: 0;
    background: color-mix(in srgb, var(--bg) 60%, transparent);
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    text-align: start;
    background: none;
    border: 0;
    padding: 0;
    color: inherit;
    cursor: pointer;
  }
  .text {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .label {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--text-3);
  }
  .title {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .artist {
    font-size: 13px;
    color: var(--text-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .next {
    flex-shrink: 0;
  }
</style>
