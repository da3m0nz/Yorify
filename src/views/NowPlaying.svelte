<script lang="ts">
  import { api, coverUrl } from "../lib/api";
  import { isHiRes, quality } from "../lib/format";
  import { name, t } from "../lib/i18n.svelte";
  import { modal, nav, player, setRating } from "../lib/state.svelte";
  import Stars from "../components/Stars.svelte";
  import Spectrum from "../components/Spectrum.svelte";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";
  import LyricsView from "../components/LyricsView.svelte";

  const tr = $derived(player.track);
  // The album's own colour tints the page (Settings → Appearance can turn it off).
  let color = $state<string | null>(null);
  const tint = localStorage.getItem("tintNow") !== "0";
  $effect(() => {
    const id = tr?.album_id;
    if (!id || !tint) return void (color = null);
    api.album(id).then((d) => {
      if (player.track?.album_id === id) color = d?.album.color ?? null;
    });
  });
  let showSpectrum = $state(localStorage.getItem("spectrum") !== "0");
  function toggleSpectrum() {
    showSpectrum = !showSpectrum;
    localStorage.setItem("spectrum", showSpectrum ? "1" : "0");
  }
</script>

<div class="now" class:tinted={!!color} style={color ? `--c:${color}` : undefined}>
  {#if tr?.has_cover}
    <!-- The artwork, blurred, as a backdrop (static: never animated). -->
    <img class="backdrop" src={coverUrl(tr.album_id)} alt="" aria-hidden="true" />
  {/if}
  <div class="scrim"></div>
  <button class="icon-btn close" aria-label={t("action.close")} onclick={() => nav.back()}>
    <Icon name="chev-left" size={20} />
  </button>
  {#if tr}
    <div class="content">
      <div class="left">
        <Cover id={tr.album_id} has={tr.has_cover} title={tr.album} size="min(42vh, 420px)" radius="var(--radius-lg)" shadow />
        <h1 dir="auto">{tr.title}</h1>
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <p class="meta" dir="auto">
          <bdi class="link" onclick={() => nav.go({ name: "artist", artist: tr.artist })}>{name(tr.artist)}</bdi>
          <span aria-hidden="true">·</span>
          <bdi class="link" onclick={() => nav.go({ name: "album", id: tr.album_id })}>{name(tr.album)}</bdi>
        </p>
        <div class="facts">
          <Stars value={tr.rating} onchange={(n) => setRating([tr], n)} />
          {#if tr.codec}
            <span class="badge" class:hires={isHiRes(tr)}>{quality(tr)}</span>
          {/if}
          <button
            class="icon-btn sm"
            class:on={showSpectrum}
            aria-pressed={showSpectrum}
            aria-label={t("now.spectrum")}
            title={t("now.spectrum")}
            onclick={toggleSpectrum}><Icon name="gauge" size={16} /></button
          >
          <button
            class="icon-btn sm"
            aria-label={t("viz.open")}
            title={t("viz.open")}
            onclick={() => (modal.visualizer = true)}><Icon name="fullscreen" size={16} /></button
          >
          <button
            class="icon-btn sm"
            aria-label={t("share.song")}
            title={t("share.song")}
            onclick={() => (modal.share = { trackId: tr.id, lines: [] })}><Icon name="upload" size={16} /></button
          >
        </div>
        {#if showSpectrum && player.s.playing}
          <div class="spectrum"><Spectrum /></div>
        {/if}
      </div>
      <div class="right">
        <LyricsView big />
      </div>
    </div>
  {:else}
    <div class="content"><p class="nothing">{t("player.nothing")}</p></div>
  {/if}
</div>

<style>
  .spectrum {
    width: min(42vh, 420px);
    margin-top: 16px;
    color: var(--accent);
  }
  .icon-btn.sm {
    width: 28px;
    height: 28px;
  }
  .icon-btn.on {
    color: var(--accent-text);
  }
  .facts {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .now {
    position: relative;
    height: 100%;
    overflow: hidden;
    background: var(--bg);
  }
  .now.tinted {
    background: color-mix(in srgb, var(--c) 34%, var(--bg));
  }
  .now.tinted .scrim {
    background: color-mix(in srgb, color-mix(in srgb, var(--c) 30%, var(--bg)) 60%, transparent);
  }
  /* The spectrum takes the artwork's colour, kept readable against the page. */
  .now.tinted .spectrum {
    color: color-mix(in srgb, var(--c) 65%, var(--text));
  }
  .backdrop {
    position: absolute;
    inset: -10%;
    width: 120%;
    height: 120%;
    object-fit: cover;
    filter: blur(60px) saturate(1.3);
    opacity: 0.55;
  }
  .scrim {
    position: absolute;
    inset: 0;
    background: color-mix(in srgb, var(--bg) 55%, transparent);
  }
  .close {
    position: absolute;
    top: 40px;
    inset-inline-start: 24px;
    z-index: 2;
    background: var(--bg-hover);
  }
  .content {
    position: relative;
    z-index: 1;
    height: 100%;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.1fr);
    gap: 48px;
    padding: 72px 48px 24px;
  }
  .left {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    min-width: 0;
  }
  h1 {
    margin: 32px 0 8px;
    font-size: 28px;
    font-weight: 800;
    max-width: 100%;
  }
  .now h1 {
    text-align: center;
  }
  .meta {
    margin: 0 0 16px;
    font-size: 17px;
    color: var(--text-2);
  }
  .meta span {
    margin: 0 6px;
  }
  .right {
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .nothing {
    grid-column: 1 / -1;
    align-self: center;
    text-align: center;
    color: var(--text-2);
  }
</style>
