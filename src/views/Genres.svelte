<script lang="ts">
  import { api, type Group } from "../lib/api";
  import { count, digits, t, sep } from "../lib/i18n.svelte";
  import { library, nav } from "../lib/state.svelte";
  import Cover from "../components/Cover.svelte";

  let genres = $state<Group[]>([]);
  let decades = $state<Group[]>([]);
  $effect(() => {
    library.version;
    api.groups().then((g) => {
      genres = g.genres;
      decades = g.decades;
    });
  });
</script>

<div class="page">
  <div class="page-head"><div><h1>{t("nav.genres")}</h1></div></div>
  <div class="grid">
    {#each genres as g (g.key)}
      <button class="tile" onclick={() => nav.go({ name: "group", kind: "genre", key: g.key })}>
        <Cover id={g.cover_album_id} has={g.cover_album_id != null} size="56px" radius="8px" />
        <span class="txt">
          <span class="name ellipsis"><bdi>{g.key}</bdi></span>
          <span class="sub">{count(g.album_count, "album")}{sep()}{count(g.track_count, "song")}</span>
        </span>
      </button>
    {/each}
  </div>
  {#if decades.length}
    <h2 class="section-title">{t("genres.decades")}</h2>
    <div class="grid">
      {#each decades as d (d.key)}
        <button class="tile" onclick={() => nav.go({ name: "group", kind: "decade", key: d.key })}>
          <Cover id={d.cover_album_id} has={d.cover_album_id != null} size="56px" radius="8px" />
          <span class="txt">
            <span class="name">{t("genres.decade", { d: digits(d.key) })}</span>
            <span class="sub">{count(d.album_count, "album")}</span>
          </span>
        </button>
      {/each}
    </div>
  {/if}
  <div style="height:48px"></div>
</div>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 12px;
    padding: 0 32px;
  }
  .tile {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px;
    border-radius: var(--radius);
    background: var(--bg-hover);
    text-align: start;
    min-width: 0;
    transition: background-color 0.12s ease-out;
  }
  .tile:hover {
    background: var(--bg-active);
  }
  .txt {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .name {
    font-weight: 600;
  }
  .sub {
    font-size: 12px;
    color: var(--text-2);
  }
</style>
