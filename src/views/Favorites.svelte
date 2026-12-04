<script lang="ts">
  import { api, type Track } from "../lib/api";
  import { count, t } from "../lib/i18n.svelte";
  import { library, player } from "../lib/state.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackList from "../components/TrackList.svelte";

  let tracks = $state<Track[]>([]);
  $effect(() => {
    library.version;
    api.favorites().then((t) => (tracks = t));
  });
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>{t("nav.favorites")}</h1>
      <div class="sub">{count(tracks.length, "song")}</div>
    </div>
    {#if tracks.length}
      <button class="btn primary" onclick={() => player.playTracks(tracks, 0, true)}><Icon name="shuffle" size={16} /> {t("action.shuffle")}</button>
    {/if}
  </div>
  {#if tracks.length}
    <TrackList {tracks} showCover />
  {:else}
    <div class="empty">
      <Icon name="heart" size={36} />
      <h2>{t("fav.empty")}</h2>
      <p>{t("fav.emptyText")}</p>
    </div>
  {/if}
  <div style="height:48px"></div>
</div>
