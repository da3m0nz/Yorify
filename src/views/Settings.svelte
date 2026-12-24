<script lang="ts" module>
  import { open } from "@tauri-apps/plugin-dialog";
  import { invoke } from "@tauri-apps/api/core";
  import { api } from "../lib/api";
  import { library } from "../lib/state.svelte";

  /** Asks for music folders and adds them; returns the chosen paths. */
  export async function addFolder(asPlaylists = false): Promise<string[]> {
    const picked = await open({ directory: true, multiple: true });
    const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
    for (const p of paths) {
      await api.addFolder(p);
      // Each folder inside it shows under Playlists (filled in as the scan finds songs).
      if (asPlaylists) await api.setPlaylistFolder(p, true);
    }
    if (asPlaylists && paths.length) await library.loadFolderLists();
    if (paths.length) {
      library.hasFolders = true;
      library.scan = { phase: "discover", done: 0, total: 0 };
      folderVersion.v++;
    }
    return paths;
  }
  export const folderVersion = $state({ v: 0 });
</script>

<script lang="ts">
  import KeyEditor from "../components/KeyEditor.svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "../lib/open";
  import type { AnalysisStatus, ImportSummary, AppSettings, AudioSettings, Devices, RgMode, Stats } from "../lib/api";
  import { bytes, longDuration } from "../lib/format";
  import { num, t } from "../lib/i18n.svelte";
  import { checkForUpdate, confirmAction, toast, restartToUpdate, nav, player, prefs, RELEASES_URL, setWave, updates } from "../lib/state.svelte";
  import Slider from "../components/Slider.svelte";
  import { layout, setPlayerPlace, setSidebar } from "../lib/layout.svelte";
  import { setArtAccent, setMode, setStyle, theme } from "../lib/theme.svelte";
  import { miniPrefs, setMiniFade } from "../lib/mini.svelte";
  import { loadSkins, setSkin, skins } from "../lib/skins.svelte";
  import Icon from "../components/Icon.svelte";
  import { createBackup, rememberInterface, restoreBackup } from "../lib/backup";
  import { deleteProfile, loadProfiles, newProfile, profiles, renameProfile, switchProfile } from "../lib/profiles.svelte";

  let folders = $state<string[]>([]);
  let addAsPlaylists = $state(localStorage.getItem("addAsPlaylists") === "1");
  let stats = $state<Stats | null>(null);
  let version = $state("");
  getVersion().then((v) => (version = v));

  $effect(() => {
    folderVersion.v;
    library.version;
    api.folders().then((f) => (folders = f));
    api.stats().then((s) => (stats = s));
  });

  async function remove(path: string) {
    if (!(await confirmAction(t("settings.removeFolderTitle"), t("settings.removeFolderText", { path }), t("action.remove")))) return;
    await api.removeFolder(path);
    folders = folders.filter((f) => f !== path);
    library.hasFolders = folders.length > 0;
  }

  loadSkins();
  let tintNow = $state(localStorage.getItem("tintNow") !== "0");

  // ---- audio
  let audio = $state<AudioSettings | null>(null);
  let devices = $state<Devices | null>(null);
  let pending = $state(0);
  let measuring = $state<{ done: number; total: number } | null>(null);
  api.audio().then((a) => (audio = a));
  api.devices().then((d) => (devices = d));
  api.loudnessPending().then((n) => (pending = n));
  const saveAudio = () => audio && api.setAudio($state.snapshot(audio));
  const rgModes: RgMode[] = ["off", "track", "album", "auto", "peak"];
  const RATES = [44100, 48000, 88200, 96000, 176400, 192000];

  $effect(() => {
    const a = listen<{ done: number; total: number }>("loudness-progress", (e) => (measuring = e.payload));
    const b = listen<number>("loudness-done", () => {
      measuring = null;
      api.loudnessPending().then((n) => (pending = n));
    });
    return () => {
      a.then((f) => f());
      b.then((f) => f());
    };
  });

  // ---- song analysis (tempo, key, energy) for radio, mixes and AutoMix
  let songAnalysis = $state<AnalysisStatus | null>(null);
  let analysisNow = $state<{ done: number; total: number } | null>(null);
  api.analysisStatus().then((s) => (songAnalysis = s));
  $effect(() => {
    const a = listen<{ done: number; total: number }>("analysis-progress", (e) => (analysisNow = e.payload));
    const b = listen<number>("analysis-done", () => {
      analysisNow = null;
      api.analysisStatus().then((s) => (songAnalysis = s));
    });
    return () => {
      a.then((f) => f());
      b.then((f) => f());
    };
  });

  // ---- importing from Spotify and Apple Music
  let importing = $state(false);
  let imported = $state<ImportSummary | null>(null);
  async function importListening() {
    const picked = await open({
      multiple: true,
      filters: [{ name: t("import.files"), extensions: ["zip", "json", "csv", "xml"] }],
    });
    const paths = Array.isArray(picked) ? picked : typeof picked === "string" ? [picked] : [];
    if (!paths.length) return;
    importing = true;
    try {
      imported = await api.importListening(paths);
      await library.loadPlaylists();
    } catch (e) {
      toast(String(e));
    } finally {
      importing = false;
    }
  }

  // ---- app behavior
  let app = $state<AppSettings | null>(null);
  api.appSettings().then((a) => (app = a));
  const saveApp = () => app && api.setAppSettings($state.snapshot(app));
  // Automatic backups keep the interface's choices as they are now.
  rememberInterface();
  loadProfiles();
  async function chooseBackupDir(on: boolean) {
    if (!app) return;
    if (!on) {
      app.auto_backup_dir = null;
    } else {
      const dir = await open({ directory: true, multiple: false });
      if (typeof dir !== "string") return;
      app.auto_backup_dir = dir;
    }
    saveApp();
  }
  let autostart = $state(false);
  api.autostartEnabled().then((a) => (autostart = a));
  async function setAutostart(on: boolean) {
    try {
      await api.setAutostart(on);
      autostart = on;
    } catch (e) {
      autostart = !on;
      toast(String(e));
    }
  }
  let discordOk = $state(false);
  // A key built into Yorify: the user's own key is optional then.
  let acoustidBuiltIn = $state(false);
  api.acoustidBuiltIn().then((b) => (acoustidBuiltIn = b));
  api.discordAvailable().then((d) => (discordOk = d));
  let platform = $state("");
  let ffmpeg = $state(false);
  api.ffmpegFound().then((f) => (ffmpeg = f));
  api.platform().then((p) => (platform = p));

  // ---- Last.fm
  let lastfm = $state<{ available: boolean; user: string | null } | null>(null);
  let lastfmWaiting = $state(false);
  let lastfmError = $state("");
  api.lastfm().then((l) => (lastfm = l));
  async function lastfmConnect() {
    lastfmError = "";
    try {
      await openUrl(await api.lastfmBegin());
      lastfmWaiting = true;
    } catch (e) {
      lastfmError = String(e);
    }
  }
  async function lastfmConfirm() {
    lastfmError = "";
    try {
      const user = await api.lastfmComplete();
      lastfm = { available: true, user };
      lastfmWaiting = false;
    } catch (e) {
      lastfmError = String(e);
    }
  }
</script>

<div class="page">
  <div class="page-head"><div><h1>{t("settings.title")}</h1></div></div>

  <section>
    <h2>{t("settings.folders")}</h2>
    <p class="hint">{t("settings.foldersHint")}</p>
    <div class="folders">
      {#each folders as f (f)}
        <div class="folder">
          <Icon name="folder" size={18} />
          <span class="ellipsis" dir="ltr" title={f}>{f}</span>
          <label class="as-pl" title={t("settings.asPlaylistsText")}>
            <input type="checkbox" class="toggle" checked={library.playlistFolders.includes(f)} onchange={() => library.togglePlaylistFolder(f)} />
            <span>{t("settings.asPlaylists")}</span>
          </label>
          <button class="icon-btn" aria-label="{t('action.remove')}: {f}" onclick={() => remove(f)}><Icon name="trash" size={16} /></button>
        </div>
      {:else}
        <p class="hint">{t("settings.noFolders")}</p>
      {/each}
    </div>
    <div class="row">
      <button class="btn primary" onclick={() => addFolder(addAsPlaylists)}><Icon name="plus" size={16} /> {t("settings.addFolder")}</button>
      <label class="add-pl">
        <input type="checkbox" bind:checked={addAsPlaylists} onchange={() => localStorage.setItem("addAsPlaylists", addAsPlaylists ? "1" : "0")} />
        <span>{t("settings.addAsPlaylists")}</span>
      </label>
      <button
        class="btn"
        disabled={!!library.scan || !folders.length}
        onclick={() => {
          library.scan = { phase: "discover", done: 0, total: 0 };
          api.scan();
        }}
      >
        <Icon name="refresh" size={16} />
        {library.scan ? t("settings.scanning") : t("settings.rescan")}
      </button>
    </div>
    {#if library.lastScan}
      {@const s = library.lastScan}
      <p class="hint">
        {t("settings.lastScan", { found: s.found, read: s.updated, removed: s.removed, secs: String((s.millis / 1000).toFixed(1)) })}
        {#if s.errors}{t("settings.unreadable", { n: s.errors })}{/if}
      </p>
    {/if}
  </section>

  {#if stats}
    <section>
      <h2>{t("settings.library")}</h2>
      <div class="stats">
        <div><b class="tabular">{num(stats.tracks)}</b><span>{t("nav.songs")}</span></div>
        <div><b class="tabular">{num(stats.albums)}</b><span>{t("nav.albums")}</span></div>
        <div><b class="tabular">{num(stats.artists)}</b><span>{t("nav.artists")}</span></div>
        <div><b>{longDuration(stats.duration_ms)}</b><span>{t("settings.ofMusic")}</span></div>
        <div><b>{bytes(stats.size_bytes)}</b><span>{t("settings.onDisk")}</span></div>
      </div>
      <div class="setting tools-row">
        <span class="hint">{t("tools.text")}</span>
        <button class="btn" onclick={() => nav.go({ name: "tools" })}>{t("tools.open")}</button>
      </div>
      <p class="hint">{ffmpeg ? t("settings.ffmpegFound") : t("settings.ffmpegMissing")}</p>
    </section>
  {/if}

  {#if profiles.p}
    <section>
      <h2>{t("profiles.title")}</h2>
      <p class="hint">{t("profiles.text")}</p>
      <ul class="profiles">
        {#each profiles.p.list as p (p.id)}
          <li>
            <Icon name="folder" size={16} />
            <span class="pname ellipsis"><bdi>{p.name}</bdi></span>
            {#if p.id === profiles.p.current}
              <span class="badge">{t("profiles.current")}</span>
            {:else}
              <button class="btn" onclick={() => switchProfile(p.id)}>{t("profiles.switch")}</button>
            {/if}
            <button class="icon-btn" aria-label={t("action.rename")} title={t("action.rename")} onclick={() => renameProfile(p.id, p.name)}>
              <Icon name="pencil" size={16} />
            </button>
            {#if p.id !== "main" && p.id !== profiles.p.current}
              <button class="icon-btn" aria-label={t("action.delete")} title={t("action.delete")} onclick={() => deleteProfile(p.id, p.name)}>
                <Icon name="trash" size={16} />
              </button>
            {/if}
          </li>
        {/each}
      </ul>
      <div class="row"><button class="btn" onclick={newProfile}><Icon name="plus" size={16} />{t("profiles.newButton")}</button></div>
    </section>
  {/if}

  <section>
    <h2>{t("backup.title")}</h2>
    <p class="hint">{t("backup.text")}</p>
    <div class="row">
      <button class="btn" onclick={createBackup}>{t("backup.create")}</button>
      <button class="btn" onclick={restoreBackup}>{t("backup.restore")}</button>
    </div>
    {#if app}
      <label class="setting">
        <span>{t("backup.auto")}</span>
        <input type="checkbox" class="toggle" checked={!!app.auto_backup_dir} onchange={(e) => chooseBackupDir((e.target as HTMLInputElement).checked)} />
      </label>
      {#if app.auto_backup_dir}
        <div class="setting tools-row">
          <span class="hint path" dir="ltr">{app.auto_backup_dir}</span>
          <button class="btn" onclick={() => chooseBackupDir(true)}>{t("backup.change")}</button>
        </div>
        <p class="hint">{t("backup.autoText")}</p>
      {/if}
    {/if}
  </section>

  <section>
    <h2>{t("import.title")}</h2>
    <p class="hint">{t("import.text")}</p>
    <ul class="hint import-list">
      <li>{t("import.spotify")}</li>
      <li>{t("import.apple")}</li>
    </ul>
    <div class="row">
      <button class="btn" disabled={importing} onclick={importListening}><Icon name="import" size={16} /> {importing ? t("import.working") : t("import.choose")}</button>
    </div>
    {#if imported}
      <div class="import-result" role="status">
        <p>{t("import.result", { songs: imported.matched, likes: imported.likes, plays: imported.plays })}</p>
        {#if imported.counts}<p class="hint">{t("import.counts", { n: imported.counts })}</p>{/if}
        {#if imported.playlists.length}<p class="hint">{t("import.playlists", { names: imported.playlists.join(", ") })}</p>{/if}
        {#if imported.skipped.length}<p class="hint">{t("import.skipped", { names: imported.skipped.join(", ") })}</p>{/if}
        {#if imported.missing_total}
          <details>
            <summary>{t("import.missing", { n: imported.missing_total })}</summary>
            <ul class="missing">
              {#each imported.missing as [artist, title], i (i)}
                <li><bdi>{title}</bdi> · <bdi class="hint">{artist}</bdi></li>
              {/each}
            </ul>
            {#if imported.missing_total > imported.missing.length}<p class="hint">{t("import.more", { n: imported.missing_total - imported.missing.length })}</p>{/if}
          </details>
        {/if}
      </div>
    {/if}
  </section>

  <section>
    <h2>{t("settings.appearance")}</h2>
    <div class="setting">
      <span id="style-label">{t("settings.style")}</span>
      <div class="segmented" role="group" aria-labelledby="style-label">
        {#each ["default", "glass"] as const as st}
          <button aria-pressed={theme.style === st} onclick={() => setStyle(st)}>{t(`settings.style.${st}`)}</button>
        {/each}
      </div>
    </div>
    <p class="hint">{t("settings.styleText")}</p>
    <div class="setting">
      <span id="theme-label">{t("settings.theme")}</span>
      <div class="segmented" role="group" aria-labelledby="theme-label">
        {#each ["system", "light", "dark"] as const as m}
          <button aria-pressed={theme.mode === m} onclick={() => setMode(m)}>{t(`settings.theme.${m}`)}</button>
        {/each}
      </div>
    </div>
    <label class="setting">
      <span>{t("settings.artAccent")}</span>
      <input type="checkbox" class="toggle" checked={theme.artAccent} onchange={(e) => setArtAccent((e.target as HTMLInputElement).checked)} />
    </label>
    <p class="hint">{t("settings.artAccentText")}</p>
    <div class="setting">
      <span>{t("settings.skin")}</span>
      <div class="row">
        <select class="select" value={skins.current} onchange={(e) => setSkin((e.target as HTMLSelectElement).value)} aria-label={t("settings.skin")}>
          <option value="">{t("settings.skinDefault")}</option>
          {#each skins.list as s}<option value={s.id}>{s.name}{s.author ? ` — ${s.author}` : ""}</option>{/each}
        </select>
        <button class="btn" onclick={() => api.openSkinsFolder()}>{t("settings.skinFolder")}</button>
        <button class="icon-btn" aria-label={t("settings.skinReload")} title={t("settings.skinReload")} onclick={loadSkins}><Icon name="refresh" size={16} /></button>
      </div>
    </div>
    <p class="hint">{t("settings.skinText")}</p>
    {#each skins.problems as [file, why]}
      <p class="hint error-text"><bdi>{file}</bdi>: <bdi>{why}</bdi></p>
    {/each}
    <label class="setting">
      <span>{t("settings.tintNow")}</span>
      <input
        type="checkbox"
        class="toggle"
        checked={tintNow}
        onchange={(e) => {
          tintNow = (e.target as HTMLInputElement).checked;
          localStorage.setItem("tintNow", tintNow ? "1" : "0");
        }}
      />
    </label>
    <label class="setting">
      <span>{t("settings.wave")}</span>
      <input type="checkbox" class="toggle" checked={prefs.wave} onchange={(e) => setWave((e.target as HTMLInputElement).checked)} />
    </label>
  </section>

  <section>
    <h2>{t("layout.title")}</h2>
    <div class="setting">
      <span id="place-label">{t("layout.player")}</span>
      <div class="segmented" role="group" aria-labelledby="place-label">
        {#each ["top", "bottom", "floating"] as const as p}
          <button aria-pressed={layout.player === p} onclick={() => setPlayerPlace(p)}>{t(`layout.player.${p}`)}</button>
        {/each}
      </div>
    </div>
    <p class="hint">{t("layout.playerText")}</p>
    <div class="setting">
      <span id="sb-label">{t("layout.sidebar")}</span>
      <div class="segmented" role="group" aria-labelledby="sb-label">
        {#each ["full", "icons", "auto"] as const as m}
          <button aria-pressed={layout.sidebar === m} onclick={() => setSidebar(m)}>{t(`layout.${m}`)}</button>
        {/each}
      </div>
    </div>
    <p class="hint">{t("layout.sidebarText")}</p>
  </section>

  <section>
    <h2>{t("settings.output")}</h2>
    <p class="hint">
      {t("settings.playbackText")}
      {#if player.s.output_rate}{t("settings.currentRate", { rate: player.s.output_rate / 1000 })}{/if}
    </p>
    {#if audio && devices}
      <label class="setting">
        <span>{t("settings.device")}</span>
        <select
          class="select wide"
          value={audio.device ?? ""}
          onchange={(e) => {
            audio!.device = (e.target as HTMLSelectElement).value || null;
            saveAudio();
          }}
        >
          <option value="">{t("settings.systemDefault")}{devices.default && devices.default !== "default" ? ` (${devices.default})` : ""}</option>
          {#each devices.devices as d}<option value={d}>{d}</option>{/each}
        </select>
      </label>
      <label class="setting">
        <span>{t("settings.dop")}</span>
        <input type="checkbox" class="toggle" bind:checked={audio.dop} onchange={saveAudio} />
      </label>
      <p class="hint">{t("settings.dopText")}</p>
      {#if devices.exclusive_supported}
        <label class="setting">
          <span>{t("settings.exclusive")}</span>
          <input type="checkbox" class="toggle" bind:checked={audio.exclusive} onchange={saveAudio} />
        </label>
        <p class="hint">{t("settings.exclusiveText")}</p>
      {/if}
    {/if}
    <p class="hint">{t("settings.mediaKeys")}</p>
  </section>

  {#if audio}
    <section>
      <h2>{t("settings.replaygain")}</h2>
      <p class="hint">{t("settings.rgText")}</p>
      <div class="setting">
        <span id="rg-label">{t("settings.replaygain")}</span>
        <div class="segmented" role="group" aria-labelledby="rg-label">
          {#each rgModes as m}
            <button aria-pressed={audio.replaygain === m} onclick={() => { audio!.replaygain = m; saveAudio(); }}>{t(`rg.${m}`)}</button>
          {/each}
        </div>
      </div>
      {#if audio.replaygain !== "off"}
        <div class="setting">
          <span>{t("settings.rgPreamp")}</span>
          <div class="slider-row" dir="ltr">
            <Slider
              label={t("settings.rgPreamp")}
              value={audio.rg_preamp + 12}
              max={24}
              step={0.5}
              valueText="{audio.rg_preamp} dB"
              oninput={(v) => (audio!.rg_preamp = Math.round((v - 12) * 2) / 2)}
              onchange={saveAudio}
            />
            <span class="val tabular">{String((audio.rg_preamp > 0 ? "+" : "") + audio.rg_preamp.toFixed(1))} dB</span>
          </div>
        </div>
      {/if}
      {#if measuring}
        <div class="setting">
          <span role="status">{t("settings.analyzing", { done: measuring.done, total: measuring.total })}</span>
          <button class="btn" onclick={() => api.cancelLoudness()}>{t("action.stop")}</button>
        </div>
      {:else if pending > 0}
        <p class="hint">{t("settings.analyzeText", { n: pending })}</p>
        <button class="btn" onclick={() => { measuring = { done: 0, total: pending }; api.analyzeLoudness(); }}>{t("settings.analyze")}</button>
      {:else}
        <p class="hint">{t("settings.analyzeDone")}</p>
      {/if}
    </section>

    <section>
      <h2>{t("settings.crossfade")}</h2>
      <p class="hint">{t("settings.crossfadeText")}</p>
      <div class="setting">
        <span>{t("settings.crossfade")}</span>
        <div class="slider-row" dir="ltr">
          <Slider
            label={t("settings.crossfade")}
            value={audio.crossfade}
            max={12}
            step={1}
            valueText={audio.crossfade ? t("settings.seconds", { n: audio.crossfade }) : t("settings.off")}
            oninput={(v) => (audio!.crossfade = Math.round(v))}
            onchange={saveAudio}
          />
          <span class="val tabular">{audio.crossfade ? t("settings.seconds", { n: audio.crossfade }) : t("settings.off")}</span>
        </div>
      </div>
      <label class="setting">
        <span>{t("settings.automix")}</span>
        <input type="checkbox" class="toggle" bind:checked={audio.automix} onchange={saveAudio} />
      </label>
      <p class="hint">{t("settings.automixText")}</p>
    </section>
    <section>
      <h2>{t("settings.sound")}</h2>
      <div class="setting">
        <span>{t("settings.speed")}</span>
        <div class="slider-row" dir="ltr">
          <Slider
            label={t("settings.speed")}
            value={audio.speed - 0.5}
            max={1.5}
            step={0.05}
            valueText="{audio.speed.toFixed(2)}×"
            oninput={(v) => (audio!.speed = Math.round((v + 0.5) * 20) / 20)}
            onchange={saveAudio}
          />
          <span class="val tabular">{num(audio.speed)}×</span>
        </div>
      </div>
      <p class="hint">{t("settings.speedText")}</p>
      <div class="setting">
        <span>{t("settings.balance")}</span>
        <div class="slider-row" dir="ltr">
          <span class="lr">{t("settings.left")}</span>
          <Slider
            label={t("settings.balance")}
            value={audio.balance + 1}
            max={2}
            step={0.05}
            valueText={audio.balance === 0 ? "0" : `${audio.balance < 0 ? t("settings.left") : t("settings.right")} ${Math.round(Math.abs(audio.balance) * 100)}%`}
            oninput={(v) => {
              const b = Math.round((v - 1) * 20) / 20;
              audio!.balance = Math.abs(b) < 0.05 ? 0 : b;
            }}
            onchange={saveAudio}
          />
          <span class="lr">{t("settings.right")}</span>
        </div>
      </div>
      <label class="setting">
        <span>{t("settings.mono")}</span>
        <input type="checkbox" class="toggle" bind:checked={audio.mono} onchange={saveAudio} />
      </label>
      <p class="hint">{t("settings.monoText")}</p>
      <div class="setting">
        <span id="cf-label">{t("settings.crossfeed")}</span>
        <div class="segmented" role="group" aria-labelledby="cf-label">
          {#each ["off", "light", "strong"] as const as c}
            <button aria-pressed={audio.crossfeed === c} onclick={() => { audio!.crossfeed = c; saveAudio(); }}>{t(`crossfeed.${c}`)}</button>
          {/each}
        </div>
      </div>
      <p class="hint">{t("settings.crossfeedText")}</p>
      <label class="setting">
        <span>{t("settings.rememberLong")}</span>
        <input type="checkbox" class="toggle" bind:checked={audio.remember_long} onchange={saveAudio} />
      </label>
      <p class="hint">{t("settings.rememberLongText")}</p>
    </section>

    <section>
      <h2>{t("settings.transitions")}</h2>
      <div class="setting">
        <span id="shuffle-label">{t("settings.shuffleBy")}</span>
        <div class="segmented" role="group" aria-labelledby="shuffle-label">
          {#each ["songs", "albums", "folders"] as const as k}
            <button aria-pressed={audio.shuffle_by === k} onclick={() => ((audio!.shuffle_by = k), saveAudio())}>{t(`settings.shuffleBy.${k}`)}</button>
          {/each}
        </div>
      </div>
      <p class="hint">{t("settings.shuffleByText")}</p>
      <label class="setting">
        <span>{t("settings.fadeTransport")}</span>
        <input type="checkbox" class="toggle" bind:checked={audio.fade_transport} onchange={saveAudio} />
      </label>
      <p class="hint">{t("settings.fadeTransportText")}</p>
      <div class="setting">
        <span>{t("settings.gap")}</span>
        <div class="slider-row" dir="ltr">
          <Slider
            label={t("settings.gap")}
            value={audio.gap_ms / 100}
            max={50}
            step={1}
            valueText={audio.gap_ms ? t("settings.seconds", { n: audio.gap_ms / 1000 }) : t("settings.off")}
            oninput={(v) => (audio!.gap_ms = Math.round(v) * 100)}
            onchange={saveAudio}
          />
          <span class="val tabular">{audio.gap_ms ? t("settings.seconds", { n: num(audio.gap_ms / 1000) }) : t("settings.off")}</span>
        </div>
      </div>
      <p class="hint">{t("settings.gapText")}</p>
      <label class="setting">
        <span>{t("settings.trimSilence")}</span>
        <input type="checkbox" class="toggle" bind:checked={audio.trim_silence} onchange={saveAudio} />
      </label>
      <p class="hint">{t("settings.trimSilenceText")}</p>
    </section>

    <section>
      <h2>{t("settings.processing")}</h2>
      <label class="setting">
        <span>{t("settings.downmix")}</span>
        <input type="checkbox" class="toggle" bind:checked={audio.downmix} onchange={saveAudio} />
      </label>
      <p class="hint">{t("settings.downmixText")}</p>
      <label class="setting">
        <span>{t("settings.upmix")}</span>
        <select
          class="select"
          value={String(audio.upmix ?? 0)}
          onchange={(e) => {
            audio!.upmix = +(e.target as HTMLSelectElement).value;
            saveAudio();
          }}
        >
          <option value="0">{t("settings.upmixOff")}</option>
          <option value="6">5.1</option>
          <option value="8">7.1</option>
        </select>
      </label>
      <p class="hint">{audio.exclusive && audio.upmix ? t("settings.upmixExclusive") : t("settings.upmixText")}</p>
      <label class="setting">
        <span>{t("settings.outputRate")}</span>
        <select
          class="select"
          value={audio.output_rate ?? ""}
          onchange={(e) => {
            const v = (e.target as HTMLSelectElement).value;
            audio!.output_rate = v ? +v : null;
            saveAudio();
          }}
        >
          <option value="">{t("settings.outputRateOriginal")}</option>
          {#each RATES as r}<option value={r}>{String(num(r / 1000))} kHz</option>{/each}
        </select>
      </label>
      <p class="hint">{t("settings.outputRateText")}</p>
    </section>
  {/if}

  {#if app}
    <section>
      <h2>{t("settings.you")}</h2>
      <label class="setting">
        <span>{t("settings.name")}</span>
        <input
          class="namefield"
          type="text"
          maxlength="40"
          autocomplete="given-name"
          placeholder={t("settings.namePlaceholder")}
          bind:value={app.user_name}
          onchange={saveApp}
        />
      </label>
      <p class="hint">{t("settings.nameText")}</p>
    </section>

    <section>
      <h2>{t("settings.behavior")}</h2>
      <label class="setting">
        <span>{t("settings.openAtLogin")}</span>
        <input type="checkbox" class="toggle" checked={autostart} onchange={(e) => setAutostart(e.currentTarget.checked)} />
      </label>
      <label class="setting" class:off={!autostart}>
        <span>{t("settings.startInTray")}</span>
        <input type="checkbox" class="toggle" disabled={!autostart} bind:checked={app.start_in_tray} onchange={saveApp} />
      </label>
      <p class="hint">{t("settings.startInTrayText")}</p>
      <label class="setting">
        <span>{t("settings.popup")}</span>
        <input type="checkbox" class="toggle" bind:checked={app.popup} onchange={saveApp} />
      </label>
      <p class="hint">{t("settings.popupText")}</p>
      {#if app.popup}
        <div class="setting">
          <span>{t("settings.popupSeconds")}</span>
          <div class="slider-row" dir="ltr">
            <Slider
              label={t("settings.popupSeconds")}
              value={app.popup_seconds - 1}
              max={9}
              step={1}
              valueText={t("settings.seconds", { n: app.popup_seconds })}
              oninput={(v) => (app!.popup_seconds = Math.round(v) + 1)}
              onchange={saveApp}
            />
            <span class="val tabular">{t("settings.seconds", { n: app.popup_seconds })}</span>
          </div>
        </div>
        <div class="setting">
          <span>{t("settings.popupSize")}</span>
          <div class="slider-row" dir="ltr">
            <Slider
              label={t("settings.popupSize")}
              value={app.popup_scale - 0.8}
              max={0.8}
              step={0.1}
              valueText="{Math.round(app.popup_scale * 100)}%"
              oninput={(v) => (app!.popup_scale = Math.round((v + 0.8) * 10) / 10)}
              onchange={async () => { await saveApp(); invoke("popup_preview"); }}
            />
            <span class="val tabular">{Math.round(app.popup_scale * 100)}%</span>
          </div>
        </div>
        <div class="setting">
          <span>{t("settings.popupOpacity")}</span>
          <div class="slider-row" dir="ltr">
            <Slider
              label={t("settings.popupOpacity")}
              value={app.popup_opacity - 0.3}
              max={0.7}
              step={0.05}
              valueText="{Math.round(app.popup_opacity * 100)}%"
              oninput={(v) => (app!.popup_opacity = Math.round((v + 0.3) * 20) / 20)}
              onchange={async () => { await saveApp(); invoke("popup_preview"); }}
            />
            <span class="val tabular">{Math.round(app.popup_opacity * 100)}%</span>
          </div>
        </div>
        <p class="hint">{t("settings.popupMoveText")}</p>
        <div class="row">
          <button class="btn" onclick={() => invoke("popup_preview")}>{t("settings.popupPreview")}</button>
          <button class="btn" onclick={() => invoke("popup_reset")}>{t("settings.popupReset")}</button>
        </div>
      {/if}
      <label class="setting">
        <span>{t("settings.edgeBar")}</span>
        <select class="select" bind:value={app.edge_bar} onchange={saveApp}>
          <option value="off">{t("settings.off")}</option>
          <option value="bottom">{t("settings.edgeBottom")}</option>
          <option value="left">{t("settings.edgeLeft")}</option>
          <option value="right">{t("settings.edgeRight")}</option>
        </select>
      </label>
      <p class="hint">{t("settings.edgeBarText")}</p>
      <label class="setting">
        <span>{t("settings.closeToTray")}</span>
        <input type="checkbox" class="toggle" bind:checked={app.close_to_tray} onchange={saveApp} />
      </label>
      <p class="hint">{t("settings.closeToTrayText")}</p>
      <label class="setting">
        <span>{t("settings.globalShortcuts")}</span>
        <input type="checkbox" class="toggle" bind:checked={app.global_shortcuts} onchange={saveApp} />
      </label>
      <div class="setting">
        <span id="fade-label">{t("settings.miniFade")}</span>
        <div class="segmented" role="group" aria-labelledby="fade-label">
          {#each ["off", "controls", "player"] as const as f}
            <button aria-pressed={miniPrefs.fade === f} onclick={() => setMiniFade(f)}>{t(`settings.miniFade.${f}`)}</button>
          {/each}
        </div>
      </div>
      <p class="hint">{t("settings.miniFadeText")}</p>
      <label class="setting">
        <span>{t("settings.miniHidesMain")}</span>
        <input type="checkbox" class="toggle" bind:checked={app.mini_hides_main} onchange={saveApp} />
      </label>
      <p class="hint">{t("settings.miniHidesMainText")}</p>
      <label class="setting">
        <span>{t("settings.hdcd")}</span>
        <input type="checkbox" class="toggle" bind:checked={app.hdcd} onchange={saveApp} />
      </label>
      <p class="hint">{t("settings.hdcdText")}</p>
    </section>
  {/if}

  <section>
    <h2>{t("settings.shortcuts")}</h2>
    {#if app}<KeyEditor bind:app />{/if}
  </section>

  {#if app}
    <section>
      <h2>{t("settings.radio")}</h2>
      <label class="setting">
        <span>{t("settings.autoplay")}</span>
        <input type="checkbox" class="toggle" bind:checked={app.autoplay} onchange={saveApp} />
      </label>
      <p class="hint">{t("settings.autoplayText")}</p>
      <label class="setting">
        <span>{t("settings.artistOnline")}</span>
        <input type="checkbox" class="toggle" bind:checked={app.artist_online} onchange={saveApp} />
      </label>
      <p class="hint">{t("settings.artistOnlineText")}</p>
      <label class="setting">
        <span>{t("settings.newReleases")}</span>
        <input type="checkbox" class="toggle" bind:checked={app.new_releases} onchange={() => { saveApp(); if (app?.new_releases) api.checkNewReleases(true); }} />
      </label>
      <p class="hint">{t("settings.newReleasesText")}</p>
      <label class="setting">
        <span>{t("settings.analyzeSongs")}</span>
        <input
          type="checkbox"
          class="toggle"
          bind:checked={app.analyze_songs}
          onchange={() => {
            saveApp();
            if (app?.analyze_songs) api.startAnalysis();
            else api.cancelAnalysis();
          }}
        />
      </label>
      <p class="hint">{t("settings.analyzeSongsText")}</p>
      <div class="setting">
        <span role="status" class="tabular">
          {#if analysisNow}{t("settings.analyzingSongs", { done: analysisNow.done, total: analysisNow.total })}
          {:else if songAnalysis}{t("settings.songsAnalyzed", { done: songAnalysis.analyzed, total: songAnalysis.total })}{/if}
        </span>
        {#if analysisNow || songAnalysis?.running}
          <button class="btn" onclick={() => api.cancelAnalysis()}>{t("action.stop")}</button>
        {:else}
          <div class="row">
            {#if songAnalysis && songAnalysis.analyzed < songAnalysis.total}
              <button class="btn" onclick={() => { analysisNow = { done: 0, total: songAnalysis!.total - songAnalysis!.analyzed }; api.startAnalysis(); }}>{t("settings.analyzeNow")}</button>
            {/if}
            <button class="btn" onclick={() => { analysisNow = { done: 0, total: songAnalysis?.total ?? 0 }; api.startAnalysis(true); }}>{t("settings.analyzeAgain")}</button>
          </div>
        {/if}
      </div>
    </section>
  {/if}

  <section>
    <h2>{t("settings.updates")}</h2>
    <div class="setting">
      <span role="status">
        {#if updates.s.kind === "checking"}{t("update.checking")}
        {:else if updates.s.kind === "none"}{t("update.none")}
        {:else if updates.s.kind === "available"}{t("update.available", { version: String(updates.s.version) })}
        {:else if updates.s.kind === "ready"}{t("update.ready", { version: updates.s.version })}
        {:else if updates.s.kind === "installing"}{t("update.installing")}
        {:else if updates.s.kind === "error"}{t("update.error")}
        {:else}{t("settings.aboutText", { version: String(version) })}{/if}
      </span>
      {#if updates.s.kind === "ready"}
        <button class="btn primary" onclick={restartToUpdate}>{t("update.restart")}</button>
      {:else if updates.s.kind === "available"}
        {#if updates.s.install}
          <button class="btn primary" onclick={() => updates.s.kind === "available" && updates.s.install?.()}>{t("update.install")}</button>
        {:else}
          <button class="btn primary" onclick={() => openUrl(RELEASES_URL)}>{t("update.download")}</button>
        {/if}
      {:else}
        <button class="btn" disabled={updates.s.kind === "checking" || updates.s.kind === "installing"} onclick={() => checkForUpdate()}>{t("update.check")}</button>
      {/if}
    </div>
    {#if app}
      <label class="setting">
        <span>{t("update.auto")}</span>
        <input type="checkbox" class="toggle" bind:checked={app.auto_update} onchange={saveApp} />
      </label>
      <p class="hint">{t("update.autoText")}</p>
    {/if}
  </section>

  {#if lastfm}
    <section>
      <h2>{t("settings.lastfm")}</h2>
      {#if !lastfm.available}
        <p class="hint">{t("lastfm.unavailable")}</p>
      {:else if lastfm.user}
        <div class="setting">
          <span>{t("lastfm.connected", { user: lastfm.user })}</span>
          <button class="btn" onclick={async () => { await api.lastfmLogout(); lastfm = { available: true, user: null }; }}>{t("lastfm.disconnect")}</button>
        </div>
      {:else}
        <p class="hint">{lastfmWaiting ? t("lastfm.waiting") : t("lastfm.text")}</p>
        <div class="row">
          <button class="btn" class:primary={!lastfmWaiting} onclick={lastfmConnect}>{t("lastfm.connect")}</button>
          {#if lastfmWaiting}<button class="btn primary" onclick={lastfmConfirm}>{t("lastfm.confirm")}</button>{/if}
        </div>
      {/if}
      {#if lastfmError}<p class="hint error-text" role="alert">{lastfmError}</p>{/if}
    </section>
  {/if}

  {#if app}
    <section>
      <h2>{t("discord.title")}</h2>
      <label class="setting">
        <span>{t("discord.show")}</span>
        <input type="checkbox" class="toggle" disabled={!discordOk} bind:checked={app.discord} onchange={saveApp} />
      </label>
      <p class="hint">{discordOk ? t("discord.text") : t("discord.unavailable")}</p>
    </section>

    <section>
      <h2>{t("acoustid.title")}</h2>
      <p class="hint">{acoustidBuiltIn ? t("acoustid.textBuiltIn") : t("acoustid.text")}</p>
      <label class="setting">
        <span>{t("acoustid.key")}</span>
        <input class="keyfield" dir="ltr" spellcheck="false" autocomplete="off" placeholder={acoustidBuiltIn ? t("acoustid.optional") : ""}
          bind:value={app.acoustid_key} onchange={saveApp} />
      </label>
    </section>
  {/if}

  <section>
    <h2>{t("settings.about")}</h2>
    <p class="hint">{t("settings.aboutText", { version: String(version) })}</p>
    <p class="hint">{t("settings.logText")}</p>
    <button class="btn" onclick={() => api.openLogFolder()}>{t("settings.logFolder")}</button>
  </section>
  <div style="height:48px"></div>
</div>

<style>
  section {
    padding: 8px 32px 24px;
    max-width: 840px;
  }
  h2 {
    margin: 8px 0 8px;
    font-size: 17px;
  }
  .import-list {
    margin: 0 0 12px;
    padding-inline-start: 20px;
  }
  .import-list li + li {
    margin-top: 4px;
  }
  .import-result {
    margin-top: 16px;
    padding: 12px 16px;
    border-radius: var(--radius);
    background: var(--bg-hover);
  }
  .import-result p {
    margin: 0 0 4px;
  }
  .import-result summary {
    cursor: pointer;
    margin-top: 8px;
    font-weight: 600;
  }
  .missing {
    max-height: 240px;
    overflow: auto;
    margin: 8px 0 0;
    padding-inline-start: 20px;
  }
  .hint {
    color: var(--text-2);
    font-size: 13px;
    margin: 4px 0 16px;
    white-space: pre-line;
  }
  .folders {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 16px;
  }
  .folder {
    display: flex;
    align-items: center;
    gap: 12px;
    padding-block: 4px;
    padding-inline: 16px 4px;
    border-radius: var(--radius);
    background: var(--bg-hover);
    color: var(--text-2);
  }
  .folder > span {
    flex: 1;
    color: var(--text);
  }
  .as-pl,
  .add-pl {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--text-2);
    white-space: nowrap;
    cursor: pointer;
  }
  .add-pl {
    font-size: 13px;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 8px;
  }
  .stats div {
    display: flex;
    flex-direction: column;
    padding: 16px;
    border-radius: var(--radius);
    background: var(--bg-hover);
  }
  .stats b {
    font-size: 20px;
  }
  .stats span {
    color: var(--text-2);
    font-size: 13px;
  }
  .setting.off {
    color: var(--text-3);
  }
  .setting.off input {
    opacity: 0.45;
  }
  .setting {
    display: flex;
    align-items: center;
    justify-content: space-between;
    max-width: 520px;
    padding: 8px 0;
    font-weight: 500;
  }
  .wide {
    max-width: 300px;
  }
  .slider-row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 280px;
  }
  .slider-row :global(.slider) {
    flex: 1;
  }
  .val {
    min-width: 64px;
    font-size: 13px;
    color: var(--text-2);
    text-align: end;
  }
  .setting :global(.btn) {
    white-space: nowrap;
    flex-shrink: 0;
  }
  .lr {
    font-size: 12px;
    color: var(--text-3);
  }
  .error-text {
    color: var(--danger);
  }
  /* On/off switch on a native checkbox (keyboard and screen readers work as usual). */
  .toggle {
    appearance: none;
    -webkit-appearance: none;
    position: relative;
    width: 40px;
    height: 24px;
    border-radius: 12px;
    background: var(--bg-active);
    cursor: pointer;
    transition: background-color 0.15s ease-out;
    flex-shrink: 0;
  }
  .toggle::after {
    content: "";
    position: absolute;
    top: 2px;
    inset-inline-start: 2px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.3);
    transition: transform 0.15s ease-out;
  }
  .toggle:checked {
    background: var(--accent);
  }
  .toggle:checked::after {
    transform: translateX(16px);
  }
  /* The explanation takes the room; the button keeps its one line. */
  .tools-row {
    gap: 24px;
  }
  .tools-row .hint {
    flex: 1;
    margin: 0;
  }
  .tools-row .btn {
    flex-shrink: 0;
    white-space: nowrap;
  }
  .path {
    overflow-wrap: anywhere;
  }
  .profiles {
    list-style: none;
    margin: 0 0 8px;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .profiles li {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    padding: 0 8px 0 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-hover);
    color: var(--text-2);
  }
  .pname {
    flex: 1;
    min-width: 0;
    color: var(--text);
    font-weight: 500;
  }
  .keyfield {
    width: 260px;
    height: 34px;
    padding: 0 12px;
    border-radius: 8px;
    background: var(--bg);
    border: 1px solid var(--border);
    outline: none;
    font-family: ui-monospace, monospace;
    font-size: 12px;
  }
  .namefield {
    width: 220px;
    height: 34px;
    padding: 0 12px;
    border-radius: 8px;
    background: var(--bg);
    border: 1px solid var(--border);
    outline: none;
    font: inherit;
    font-weight: 400;
  }
  .namefield:focus,
  .keyfield:focus {
    border-color: var(--accent);
  }
</style>
