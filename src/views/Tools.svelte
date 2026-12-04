<script lang="ts">
  import { api, type Track } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { confirmAction, library, openOrganize, toast } from "../lib/state.svelte";
  import TrackList from "../components/TrackList.svelte";

  let dups = $state<Track[][] | null>(null);
  let missing = $state<Track[] | null>(null);
  let checkingDups = $state(false);
  let checkingMissing = $state(false);

  async function findDups() {
    checkingDups = true;
    try {
      dups = await api.duplicates();
    } finally {
      checkingDups = false;
    }
  }

  async function findMissing() {
    checkingMissing = true;
    try {
      missing = await api.missing();
    } finally {
      checkingMissing = false;
    }
  }

  async function remove(tracks: Track[]) {
    if (!(await confirmAction(tracks.length > 1 ? t("tools.removeAll") : t("tools.remove"), t("tools.removeText")))) return;
    await api.removeTracks(tracks.map((x) => x.id));
    toast(t("tools.removed", { n: tracks.length }));
    library.version++;
    if (missing) missing = missing.filter((m) => !tracks.some((x) => x.id === m.id));
    if (dups) dups = dups.map((g) => g.filter((m) => !tracks.some((x) => x.id === m.id))).filter((g) => g.length > 1);
  }

  async function renameAll() {
    openOrganize(await api.trackIds("title"));
  }

  const extra = (tr: Track) => [{ label: t("tools.remove"), danger: true, action: () => remove([tr]) }];
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>{t("tools.title")}</h1>
      <div class="sub">{t("tools.text")}</div>
    </div>
  </div>

  <section>
    <div class="head">
      <div>
        <h2>{t("tools.duplicates")}</h2>
        <p class="hint">{t("tools.duplicatesText")}</p>
      </div>
      <button class="btn" disabled={checkingDups} onclick={findDups}>{checkingDups ? t("tools.checking") : t("tools.check")}</button>
    </div>
    {#if dups && !dups.length}
      <p class="ok" role="status">{t("tools.noDuplicates")}</p>
    {:else if dups}
      {#each dups as group}
        <div class="group">
          <TrackList tracks={group} showCover extraMenu={(i) => extra(group[i])} />
        </div>
      {/each}
    {/if}
  </section>

  <section>
    <div class="head">
      <div>
        <h2>{t("tools.missing")}</h2>
        <p class="hint">{t("tools.missingText")}</p>
      </div>
      <div class="actions">
        {#if missing?.length}<button class="btn" onclick={() => missing && remove(missing)}>{t("tools.removeAll")}</button>{/if}
        <button class="btn" disabled={checkingMissing} onclick={findMissing}>{checkingMissing ? t("tools.checking") : t("tools.check")}</button>
      </div>
    </div>
    {#if missing && !missing.length}
      <p class="ok" role="status">{t("tools.noMissing")}</p>
    {:else if missing}
      <ul class="paths" dir="ltr">
        {#each missing.slice(0, 500) as m (m.id)}
          <li class="ellipsis" title={m.path}><bdi>{m.path}</bdi></li>
        {/each}
      </ul>
    {/if}
  </section>

  <section>
    <div class="head">
      <div>
        <h2>{t("tools.autoRate")}</h2>
        <p class="hint">{t("tools.autoRateText")}</p>
      </div>
      <button class="btn" onclick={async () => { const n = await api.autoRate(); library.version++; toast(t("tools.autoRated", { n })); }}>{t("tools.autoRateRun")}</button>
    </div>
  </section>

  <section>
    <div class="head">
      <div>
        <h2>{t("tools.rename")}</h2>
        <p class="hint">{t("tools.renameText")}</p>
      </div>
      <button class="btn" onclick={renameAll}>{t("tools.renameAll")}</button>
    </div>
  </section>
</div>

<style>
  section {
    margin: 0 32px 40px;
    max-width: 960px;
  }
  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    margin-bottom: 12px;
  }
  h2 {
    margin: 0 0 4px;
    font-size: 20px;
    font-weight: 700;
  }
  .hint {
    margin: 0;
    font-size: 13px;
    color: var(--text-2);
  }
  .actions {
    display: flex;
    gap: 8px;
    flex-shrink: 0;
  }
  .ok {
    color: var(--text-2);
  }
  .group {
    margin: 0 -20px 16px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--border);
  }
  .paths {
    list-style: none;
    margin: 0;
    padding: 8px 12px;
    max-height: 320px;
    overflow: auto;
    border-radius: var(--radius-sm);
    background: var(--bg-active);
    font-size: 12px;
    color: var(--text-2);
  }
  .paths li {
    padding: 3px 0;
  }
</style>
