<script lang="ts">
  import { api, type Album } from "../lib/api";
  import { count, digits, t } from "../lib/i18n.svelte";
  import { library, player } from "../lib/state.svelte";
  import AlbumCard from "../components/AlbumCard.svelte";
  import Icon from "../components/Icon.svelte";

  let { kind, key }: { kind: "genre" | "decade"; key: string } = $props();
  let albums = $state<Album[]>([]);
  $effect(() => {
    library.version;
    api.groupAlbums(kind, key).then((a) => (albums = a));
  });

  async function shuffle() {
    const all = await Promise.all(albums.map((a) => api.album(a.id)));
    player.playTracks(all.flatMap((d) => d?.tracks ?? []), 0, true);
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1 dir="auto">{kind === "decade" ? t("genres.decade", { d: digits(key) }) : key}</h1>
      <div class="sub">{count(albums.length, "album")}</div>
    </div>
    {#if albums.length}
      <button class="btn primary" onclick={shuffle}><Icon name="shuffle" size={16} /> {t("action.shuffle")}</button>
    {/if}
  </div>
  <div class="grid">
    {#each albums as a (a.id)}<AlbumCard album={a} />{/each}
  </div>
  <div style="height:48px"></div>
</div>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: 24px;
    padding: 0 32px;
  }
</style>
