<script lang="ts">
  // First run: your name, your music folder, and whether its folders are playlists.
  import { api } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { library, modal } from "../lib/state.svelte";
  import { addFolder } from "../views/Settings.svelte";
  import appIcon from "../assets/icon.png";
  import Icon from "./Icon.svelte";

  let step = $state(0);
  let userName = $state("");
  let folders = $state<string[]>([]);
  let asPlaylists = $state(false);
  let busy = $state(false);

  const folderName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

  async function choose() {
    const picked = await addFolder();
    if (picked.length) folders = [...folders, ...picked.filter((p) => !folders.includes(p))];
  }

  async function finish() {
    busy = true;
    try {
      const s = await api.appSettings();
      await api.setAppSettings({ ...s, user_name: userName.trim(), onboarded: true });
      if (asPlaylists) {
        for (const f of folders) await api.setPlaylistFolder(f, true);
        await library.loadFolderLists();
      }
      library.version++;
    } finally {
      busy = false;
      modal.onboarding = false;
    }
  }

  async function skip() {
    const s = await api.appSettings();
    await api.setAppSettings({ ...s, onboarded: true });
    modal.onboarding = false;
  }
</script>

<div class="backdrop">
  <div class="card" role="dialog" aria-modal="true" aria-labelledby="ob-title">
    <img class="logo" src={appIcon} alt="" width="72" height="72" />
    {#if step === 0}
      <h2 id="ob-title">{t("onboard.welcome")}</h2>
      <p>{t("onboard.welcomeText")}</p>
      <label class="field">
        <span>{t("onboard.name")}</span>
        <!-- svelte-ignore a11y_autofocus -->
        <input
          bind:value={userName}
          maxlength="40"
          autocomplete="given-name"
          placeholder={t("settings.namePlaceholder")}
          autofocus
          onkeydown={(e) => e.key === "Enter" && (step = 1)}
        />
      </label>
      <div class="actions">
        <button class="btn" onclick={skip}>{t("onboard.skip")}</button>
        <button class="btn primary" onclick={() => (step = 1)}>{t("onboard.next")}</button>
      </div>
    {:else}
      <h2 id="ob-title">{t("onboard.music")}</h2>
      <p>{t("onboard.musicText")}</p>
      {#if folders.length}
        <ul class="folders">
          {#each folders as f}<li><Icon name="folder" size={16} /> <bdi>{folderName(f)}</bdi></li>{/each}
        </ul>
      {/if}
      <button class="btn" onclick={choose}><Icon name="plus" size={16} /> {folders.length ? t("onboard.another") : t("onboard.choose")}</button>
      {#if folders.length}
        <label class="check">
          <input type="checkbox" class="toggle" bind:checked={asPlaylists} />
          <span>
            <b>{t("onboard.playlists")}</b>
            <small>{t("onboard.playlistsText")}</small>
          </span>
        </label>
      {/if}
      <div class="actions">
        <button class="btn" onclick={() => (step = 0)}>{t("nav.back")}</button>
        <button class="btn primary" disabled={busy} onclick={finish}>{folders.length ? t("onboard.done") : t("onboard.later")}</button>
      </div>
    {/if}
    <div class="dots" aria-hidden="true"><span class:on={step === 0}></span><span class:on={step === 1}></span></div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: var(--z-dialog);
    display: grid;
    place-items: center;
    background: var(--scrim);
  }
  .card {
    width: min(480px, calc(100vw - 48px));
    padding: 40px 40px 24px;
    border-radius: 20px;
    background: var(--bg-elev);
    box-shadow: var(--shadow), inset 0 0 0 1px var(--border);
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 16px;
    animation: rise 0.25s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .card {
      animation: none;
    }
  }
  .logo {
    border-radius: 16px;
  }
  h2 {
    margin: 0;
    font-size: 24px;
  }
  p {
    margin: 0;
    color: var(--text-2);
    line-height: 1.5;
  }
  .field {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 8px;
    text-align: start;
    font-weight: 500;
  }
  .field input {
    height: 40px;
    padding: 0 12px;
    border-radius: 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    outline: none;
    font: inherit;
    font-weight: 400;
  }
  .field input:focus {
    border-color: var(--accent);
  }
  .folders {
    width: 100%;
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .folders li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-radius: 8px;
    background: var(--bg-active);
    text-align: start;
  }
  .check {
    width: 100%;
    display: flex;
    align-items: flex-start;
    gap: 12px;
    text-align: start;
    cursor: pointer;
  }
  .check span {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .check small {
    color: var(--text-2);
    font-size: 13px;
    line-height: 1.4;
  }
  .actions {
    width: 100%;
    display: flex;
    justify-content: space-between;
    margin-top: 8px;
  }
  .dots {
    display: flex;
    gap: 6px;
  }
  .dots span {
    width: 6px;
    height: 6px;
    border-radius: 3px;
    background: var(--border);
  }
  .dots span.on {
    background: var(--text-2);
  }
</style>
