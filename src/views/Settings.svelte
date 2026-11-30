<script lang="ts" module>
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "../lib/api";
  import { library } from "../lib/state.svelte";

  export async function addFolder() {
    const picked = await open({ directory: true, multiple: true });
    const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
    for (const p of paths) await api.addFolder(p);
    if (paths.length) {
      library.hasFolders = true;
      library.scan = { phase: "discover", done: 0, total: 0 };
      folderVersion.v++;
    }
  }
  export const folderVersion = $state({ v: 0 });
</script>

<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import type { Stats } from "../lib/api";
  import { bytes, longDuration } from "../lib/format";
  import { digits, i18n, num, setLang, t } from "../lib/i18n.svelte";
  import { confirmAction, player } from "../lib/state.svelte";
  import { setTheme, theme, type ThemePref } from "../lib/theme.svelte";
  import Icon from "../components/Icon.svelte";

  let folders = $state<string[]>([]);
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

  const themes: ThemePref[] = ["system", "light", "dark"];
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
          <button class="icon-btn" aria-label="{t('action.remove')}: {f}" onclick={() => remove(f)}><Icon name="trash" size={16} /></button>
        </div>
      {:else}
        <p class="hint">{t("settings.noFolders")}</p>
      {/each}
    </div>
    <div class="row">
      <button class="btn primary" onclick={addFolder}><Icon name="plus" size={16} /> {t("settings.addFolder")}</button>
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
        {t("settings.lastScan", { found: s.found, read: s.updated, removed: s.removed, secs: digits((s.millis / 1000).toFixed(1)) })}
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
    </section>
  {/if}

  <section>
    <h2>{t("settings.appearance")}</h2>
    <div class="setting">
      <span id="theme-label">{t("settings.theme")}</span>
      <div class="segmented" role="group" aria-labelledby="theme-label">
        {#each themes as th}
          <button aria-pressed={theme.pref === th} onclick={() => setTheme(th)}>{t(`settings.theme.${th}`)}</button>
        {/each}
      </div>
    </div>
    <div class="setting">
      <span id="lang-label">{t("settings.language")}</span>
      <div class="segmented" role="group" aria-labelledby="lang-label">
        <button aria-pressed={i18n.lang === "en"} onclick={() => setLang("en")} lang="en">English</button>
        <button aria-pressed={i18n.lang === "fa"} onclick={() => setLang("fa")} lang="fa">فارسی</button>
      </div>
    </div>
  </section>

  <section>
    <h2>{t("settings.playback")}</h2>
    <p class="hint">
      {t("settings.playbackText")}
      {#if player.s.output_rate}{t("settings.currentRate", { rate: player.s.output_rate / 1000 })}{/if}
    </p>
    <p class="hint">{t("settings.mediaKeys")}</p>
  </section>

  <section>
    <h2>{t("settings.shortcuts")}</h2>
    <dl class="keys">
      <dt><kbd>Space</kbd></dt><dd>{t("key.playPause")}</dd>
      <dt><kbd>⌘/Ctrl</kbd> <kbd>→</kbd> <kbd>←</kbd></dt><dd>{t("key.nextPrev")}</dd>
      <dt><kbd>⇧</kbd> <kbd>→</kbd> <kbd>←</kbd></dt><dd>{t("key.seek")}</dd>
      <dt><kbd>⌘/Ctrl</kbd> <kbd>↑</kbd> <kbd>↓</kbd></dt><dd>{t("key.volume")}</dd>
      <dt><kbd>⌘/Ctrl</kbd> <kbd>F</kbd></dt><dd>{t("key.search")}</dd>
    </dl>
  </section>

  <section>
    <h2>{t("settings.about")}</h2>
    <p class="hint">{t("settings.aboutText", { version: digits(version) })}</p>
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
  .folder span {
    flex: 1;
    color: var(--text);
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
  .setting {
    display: flex;
    align-items: center;
    justify-content: space-between;
    max-width: 520px;
    padding: 8px 0;
    font-weight: 500;
  }
  .keys {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 8px 24px;
    margin: 8px 0 0;
    color: var(--text-2);
    font-size: 13px;
  }
  .keys dt {
    direction: ltr;
    text-align: start;
  }
  .keys dd {
    margin: 0;
  }
  kbd {
    display: inline-block;
    min-width: 24px;
    padding: 1px 6px;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--bg-elev);
    font-family: inherit;
    font-size: 12px;
    text-align: center;
    color: var(--text);
  }
</style>
