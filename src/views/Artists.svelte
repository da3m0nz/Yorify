<script lang="ts">
  import { api, type Artist } from "../lib/api";
  import { count, name, t } from "../lib/i18n.svelte";
  import { library, nav } from "../lib/state.svelte";
  import Cover from "../components/Cover.svelte";
  import VirtualGrid from "../components/VirtualGrid.svelte";

  let artists = $state<Artist[]>([]);
  $effect(() => {
    library.version;
    api.artists().then((a) => (artists = a));
  });
</script>

<VirtualGrid items={artists} key={(a) => a.name} min={150} extra={48}>
  {#snippet header()}
    <div class="page-head">
      <div>
        <h1>{t("nav.artists")}</h1>
        <div class="sub">{count(artists.length, "artist")}</div>
      </div>
    </div>
  {/snippet}
  {#snippet item(a)}
    <button class="artist" onclick={() => nav.go({ name: "artist", artist: a.name })}>
      <Cover id={a.cover_album_id} has={a.cover_album_id != null} title={a.name} round shadow />
      <div class="name ellipsis"><bdi>{name(a.name)}</bdi></div>
      <div class="count">{count(a.album_count, "album")}</div>
    </button>
  {/snippet}
</VirtualGrid>

<style>
  .artist {
    width: 100%;
    text-align: center;
  }
  .artist :global(.cover) {
    transition: transform 0.15s ease-out;
  }
  .artist:hover :global(.cover) {
    transform: scale(1.03);
  }
  .name {
    margin-top: 10px;
    font-weight: 600;
  }
  .count {
    font-size: 13px;
    color: var(--text-2);
  }
</style>
