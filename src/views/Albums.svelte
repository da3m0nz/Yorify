<script lang="ts">
  import { api, type Album, type AlbumSort } from "../lib/api";
  import { count, t } from "../lib/i18n.svelte";
  import { library } from "../lib/state.svelte";
  import AlbumCard from "../components/AlbumCard.svelte";
  import VirtualGrid from "../components/VirtualGrid.svelte";

  let albums = $state<Album[]>([]);
  let sort = $state<AlbumSort>((localStorage.getItem("albumSort") as AlbumSort) || "title");

  $effect(() => {
    library.version;
    localStorage.setItem("albumSort", sort);
    api.albums(sort).then((a) => (albums = a));
  });
</script>

<VirtualGrid items={albums} key={(a) => a.id}>
  {#snippet header()}
    <div class="page-head">
      <div>
        <h1>{t("nav.albums")}</h1>
        <div class="sub">{count(albums.length, "album")}</div>
      </div>
      <select class="select" bind:value={sort} aria-label={t("sort.label")}>
        <option value="title">{t("sort.title")}</option>
        <option value="artist">{t("sort.artist")}</option>
        <option value="year">{t("sort.year")}</option>
        <option value="recent">{t("sort.recent")}</option>
      </select>
    </div>
  {/snippet}
  {#snippet item(a)}
    <AlbumCard album={a} />
  {/snippet}
</VirtualGrid>
