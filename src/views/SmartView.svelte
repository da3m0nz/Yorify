<script lang="ts">
  import { api, type Track } from "../lib/api";
  import { longDuration } from "../lib/format";
  import { count, t, type Key, sep } from "../lib/i18n.svelte";
  import { library, player } from "../lib/state.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackList from "../components/TrackList.svelte";

  let { id }: { id: string } = $props();
  let tracks = $state<Track[]>([]);
  $effect(() => {
    library.version;
    api.smart(id).then((tr) => (tracks = tr));
  });
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>{t(`smart.${id}` as Key)}</h1>
      <div class="sub"><bdi>{count(tracks.length, "song")}</bdi>{sep()}<bdi>{longDuration(tracks.reduce((n, x) => n + x.duration_ms, 0))}</bdi></div>
    </div>
    {#if tracks.length}
      <div class="row">
        <button class="btn primary" onclick={() => player.playTracks(tracks)}><Icon name="play" size={16} /> {t("action.play")}</button>
        <button class="btn" onclick={() => player.playTracks(tracks, 0, true)}><Icon name="shuffle" size={16} /> {t("action.shuffle")}</button>
      </div>
    {/if}
  </div>
  {#if tracks.length}
    <TrackList {tracks} showCover />
  {:else}
    <div class="empty"><p>{t("smart.empty")}</p></div>
  {/if}
  <div style="height:48px"></div>
</div>

<style>
  .row {
    display: flex;
    gap: 8px;
  }
</style>
