<script lang="ts">
  // An audio CD: its songs (named from MusicBrainz, or by hand), playing them,
  // and ripping them to FLAC checked against AccurateRip.
  import { listen } from "@tauri-apps/api/event";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, type AppSettings, type CdDisc, type CdDrive, type RippedTrack } from "../lib/api";
  import { time } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { library, player, toast } from "../lib/state.svelte";
  import Icon from "../components/Icon.svelte";

  let drives = $state<CdDrive[]>([]);
  let device = $state(localStorage.getItem("cdDevice") ?? "");
  let disc = $state<CdDisc | null>(null);
  let reading = $state(false);
  let error = $state<string | null>(null);
  let edited = $state(false);
  let app = $state<AppSettings | null>(null);
  api.appSettings().then((a) => (app = a));

  api.cdDrives().then((d) => {
    drives = d;
    if (!d.some((x) => x.device === device)) device = d[0]?.device ?? "";
    if (device) read();
  });

  async function read() {
    if (!device) return;
    localStorage.setItem("cdDevice", device);
    reading = true;
    error = null;
    results = null;
    try {
      disc = await api.cdOpen(device);
      edited = false;
      library.version++;
    } catch (e) {
      disc = null;
      error = String(e);
    } finally {
      reading = false;
    }
  }

  async function saveNames() {
    if (!disc) return;
    try {
      disc.tracks = await api.cdRename(disc.device, $state.snapshot(disc.info));
      edited = false;
      library.version++;
    } catch (e) {
      toast(String(e));
    }
  }

  const play = (i = 0) => disc && player.playIds(disc.tracks.map((x) => x.id), i);

  // ---- ripping
  let folder = $state(localStorage.getItem("ripFolder") ?? "");
  let ripping = $state(false);
  let progress = $state({ done: 0, total: 0, fraction: 0 });
  let results = $state<RippedTrack[] | null>(null);
  $effect(() => {
    const off = listen<{ done: number; total: number; fraction: number }>("cd-rip", (e) => (progress = e.payload));
    return () => void off.then((f) => f());
  });
  async function chooseFolder() {
    const dir = await open({ directory: true, multiple: false });
    if (typeof dir !== "string") return;
    folder = dir;
    localStorage.setItem("ripFolder", dir);
  }
  async function rip() {
    if (!disc) return;
    if (!folder) await chooseFolder();
    if (!folder) return;
    if (edited) await saveNames();
    ripping = true;
    results = null;
    progress = { done: 0, total: disc.tracks.length, fraction: 0 };
    try {
      results = await api.cdRip(disc.device, $state.snapshot(disc.info), folder);
    } catch (e) {
      toast(String(e));
    } finally {
      ripping = false;
    }
  }
  const saveOffset = () => app && api.setAppSettings($state.snapshot(app));
  const overall = $derived(progress.total ? (progress.done + progress.fraction) / progress.total : 0);

  function verdict(r: RippedTrack): { text: string; tone: "ok" | "bad" | "plain" } {
    if (r.accurate == null) return { text: t("cd.arUnknown"), tone: "plain" };
    if (r.accurate > 0) return { text: t("cd.arOk", { n: r.accurate }), tone: "ok" };
    return { text: t("cd.arDiffers"), tone: "bad" };
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>{t("cd.title")}</h1>
      <div class="sub">{t("cd.text")}</div>
    </div>
    <div class="head-tools">
      {#if drives.length > 1}
        <select class="select" bind:value={device} onchange={read} aria-label={t("cd.drive")}>
          {#each drives as d (d.device)}<option value={d.device}>{d.name}</option>{/each}
        </select>
      {/if}
      <button class="btn" disabled={reading || !device} onclick={read}><Icon name="refresh" size={15} /> {t("cd.read")}</button>
    </div>
  </div>

  {#if !drives.length}
    <p class="empty">{t("cd.noDrive")}</p>
  {:else if reading}
    <p class="empty" role="status">{t("cd.reading")}</p>
  {:else if error}
    <p class="empty" role="alert">{error}</p>
  {:else if disc}
    <section class="disc">
      <div class="art" aria-hidden="true"><Icon name="disc" size={48} /></div>
      <div class="names">
        <input class="album" dir="auto" bind:value={disc.info.album} oninput={() => (edited = true)} aria-label={t("cd.album")} spellcheck="false" />
        <input class="artist" dir="auto" bind:value={disc.info.artist} oninput={() => (edited = true)} aria-label={t("cd.artist")} spellcheck="false" />
        <div class="meta tabular">
          {t("cd.songs", { n: disc.tracks.length })} · {time(disc.tracks.reduce((s, x) => s + x.seconds, 0) * 1000)}
          {#if !disc.known}{" · "}{t("cd.unknown")}{/if}
        </div>
        <div class="actions">
          <button class="btn primary" onclick={() => play(0)}><Icon name="play" size={15} /> {t("action.play")}</button>
          <button class="btn" disabled={ripping} onclick={rip}><Icon name="download" size={15} /> {t("cd.rip")}</button>
          {#if edited}<button class="btn" onclick={saveNames}>{t("cd.saveNames")}</button>{/if}
        </div>
      </div>
    </section>

    <ol class="tracks">
      {#each disc.tracks as tr, i (tr.number)}
        <li class:playing={player.s.track_id === tr.id}>
          <button class="num tabular" aria-label={t("action.play")} onclick={() => play(i)}>
            <span class="n">{tr.number}</span><span class="p"><Icon name="play" size={14} /></span>
          </button>
          {#if disc.info.tracks[i]}
            <input dir="auto" bind:value={disc.info.tracks[i][0]} oninput={() => (edited = true)} aria-label={t("cd.songTitle", { n: tr.number })} spellcheck="false" />
          {:else}
            <span class="plain">{t("cd.track", { n: tr.number })}</span>
          {/if}
          <span class="len tabular">{time(tr.seconds * 1000)}</span>
        </li>
      {/each}
    </ol>

    <section class="rip">
      <h2>{t("cd.ripTitle")}</h2>
      <div class="row">
        <span class="label">{t("cd.folder")}</span>
        <span class="path" dir="auto" title={folder}>{folder || t("cd.noFolder")}</span>
        <button class="btn" onclick={chooseFolder}>{t("cd.choose")}</button>
      </div>
      {#if app}
        <label class="row">
          <span class="label">{t("cd.offset")}</span>
          <input class="offset tabular" type="number" min="-3000" max="3000" step="1" bind:value={app.cd_offset} onchange={saveOffset} />
          <span class="hint">{t("cd.offsetHint")}</span>
        </label>
      {/if}
      {#if ripping}
        <div class="bar" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(overall * 100)} aria-label={t("cd.ripping")}>
          <div style="transform:scaleX({overall})"></div>
        </div>
        <div class="status tabular">
          {t("cd.rippingTrack", { n: Math.min(progress.done + 1, progress.total), total: progress.total })}
          <button class="btn" onclick={() => api.cdRipCancel()}>{t("action.cancel")}</button>
        </div>
      {/if}
      {#if results}
        <ul class="results" aria-label={t("cd.results")}>
          {#each results as r (r.number)}
            {@const v = verdict(r)}
            <li>
              <span class="tabular n">{r.number}</span>
              <span class="file" dir="auto" title={r.file}>{r.file.split(/[\\/]/).pop()}</span>
              <span class="badge {v.tone}">{v.text}</span>
              {#if r.bad_sectors}<span class="badge bad">{t("cd.bad", { n: r.bad_sectors })}</span>{/if}
            </li>
          {/each}
        </ul>
      {/if}
      <p class="hint">{t("cd.ripNote")}</p>
    </section>
  {/if}
</div>

<style>
  .head-tools {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .empty {
    padding: 0 32px;
    color: var(--text-2);
  }
  .disc {
    display: flex;
    gap: 24px;
    padding: 0 32px 24px;
    align-items: center;
  }
  .art {
    width: 160px;
    height: 160px;
    flex-shrink: 0;
    border-radius: var(--radius-lg, 16px);
    display: grid;
    place-items: center;
    color: var(--text-3);
    background: var(--bg-hover);
  }
  .names {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .names input,
  .tracks input {
    border: 1px solid transparent;
    border-radius: 6px;
    background: none;
    color: inherit;
    font: inherit;
    padding: 2px 6px;
    margin-inline-start: -7px;
    outline: none;
    min-width: 0;
  }
  .names input:hover,
  .tracks input:hover {
    border-color: var(--border);
  }
  .names input:focus,
  .tracks input:focus {
    border-color: var(--accent);
    background: var(--bg);
  }
  .album {
    font-size: 26px;
    font-weight: 700;
  }
  .artist {
    font-size: 17px;
    color: var(--text-2) !important;
  }
  .meta {
    font-size: 13px;
    color: var(--text-3);
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-top: 12px;
  }
  .tracks {
    list-style: none;
    margin: 0;
    padding: 0 24px;
  }
  .tracks li {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 44px;
    padding: 0 8px;
    border-radius: 8px;
  }
  .tracks li:hover {
    background: var(--bg-hover);
  }
  .tracks li.playing {
    color: var(--accent-text, var(--accent));
  }
  .tracks input {
    flex: 1;
  }
  .plain {
    flex: 1;
  }
  .num {
    width: 28px;
    height: 28px;
    border: 0;
    background: none;
    color: var(--text-3);
    cursor: pointer;
    display: grid;
    place-items: center;
    border-radius: 50%;
  }
  .num .p {
    display: none;
    color: var(--text);
  }
  .tracks li:hover .num .n {
    display: none;
  }
  .tracks li:hover .num .p,
  .num:focus-visible .p {
    display: grid;
  }
  .num:focus-visible .n {
    display: none;
  }
  .len {
    color: var(--text-3);
    font-size: 13px;
  }
  .rip {
    margin: 32px;
    padding-top: 24px;
    border-top: 1px solid var(--border);
  }
  .rip h2 {
    font-size: 20px;
    margin: 0 0 16px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 12px;
  }
  .label {
    width: 120px;
    flex-shrink: 0;
    font-weight: 500;
  }
  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-2);
  }
  .offset {
    width: 88px;
    height: 32px;
    padding: 0 8px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--bg);
    color: inherit;
  }
  .hint {
    color: var(--text-3);
    font-size: 12px;
  }
  .bar {
    height: 6px;
    border-radius: 3px;
    background: var(--bg-active);
    overflow: hidden;
    margin-top: 8px;
  }
  .bar div {
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform 0.2s ease-out;
  }
  .status {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 8px 0 12px;
    font-size: 13px;
    color: var(--text-2);
  }
  .results {
    list-style: none;
    padding: 0;
    margin: 12px 0;
  }
  .results li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 6px 0;
    font-size: 13px;
  }
  .results .n {
    width: 24px;
    color: var(--text-3);
  }
  .results .file {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .badge {
    font-size: 11.5px;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--bg-active);
    color: var(--text-2);
    white-space: nowrap;
  }
  .badge.ok {
    background: color-mix(in srgb, #4f8a5b 18%, transparent);
    color: #3d6f48;
  }
  .badge.bad {
    background: color-mix(in srgb, #e2664c 18%, transparent);
    color: #b04028;
  }
  :global(:root[data-theme="dark"]) .badge.ok {
    color: #8fc79b;
  }
  :global(:root[data-theme="dark"]) .badge.bad {
    color: #f29a86;
  }
  @media (prefers-reduced-motion: reduce) {
    .bar div {
      transition: none;
    }
  }
</style>
