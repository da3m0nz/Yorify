<script lang="ts">
  // "Play on": this computer, a Chromecast or other Cast device, or (on a Mac)
  // an AirPlay speaker through the system's sound output, which Yorify follows.
  import { api, type CastDevice } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { openUrl } from "../lib/open";
  import { player, toast } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  let { size = 18 }: { size?: number } = $props();

  let open = $state(false);
  let devices = $state<CastDevice[]>([]);
  let looking = $state(false);
  let connecting = $state<string | null>(null);
  let mac = $state(false);
  api.platform().then((p) => (mac = p === "macos"));
  let root: HTMLDivElement;

  async function look() {
    looking = true;
    try {
      devices = await api.castDevices();
    } finally {
      looking = false;
    }
  }

  function toggle() {
    open = !open;
    if (open) look();
  }

  async function pick(d: CastDevice | null) {
    if (!d) {
      await api.castStop();
      open = false;
      return;
    }
    connecting = d.host;
    try {
      await api.castStart(d);
      toast(t("cast.playingOn", { name: d.name }));
      open = false;
    } catch (e) {
      toast(t("cast.failed", { error: String(e) }));
    } finally {
      connecting = null;
    }
  }

  const icon = (d: CastDevice) => (/tv|shield|display|hub/i.test(`${d.model} ${d.name}`) ? "tv" : "speaker");

  function outside(e: PointerEvent) {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }
</script>

<svelte:window onpointerdown={outside} onkeydown={(e) => open && e.key === "Escape" && (open = false)} />

<div class="cast" bind:this={root}>
  <button
    class="icon-btn"
    class:on={!!player.s.casting}
    aria-label={player.s.casting ? t("cast.playingOn", { name: player.s.casting }) : t("cast.title")}
    title={player.s.casting ? t("cast.playingOn", { name: player.s.casting }) : t("cast.title")}
    aria-expanded={open}
    aria-haspopup="dialog"
    onclick={toggle}
  >
    <Icon name="cast" {size} />
  </button>
  {#if open}
    <div class="pop" role="dialog" aria-label={t("cast.title")}>
      <div class="head">{t("cast.title")}</div>
      <button class="dev" class:sel={!player.s.casting} onclick={() => pick(null)}>
        <Icon name="computer" size={18} />
        <span class="name">{t("cast.thisComputer")}</span>
        {#if !player.s.casting}<Icon name="check" size={16} />{/if}
      </button>
      {#each devices as d (d.host + d.port)}
        <button class="dev" class:sel={player.s.casting === d.name} disabled={connecting != null} onclick={() => pick(d)}>
          <Icon name={icon(d)} size={18} />
          <span class="name">
            <bdi>{d.name}</bdi>
            {#if d.model}<small><bdi>{d.model}</bdi></small>{/if}
          </span>
          {#if connecting === d.host}<span class="spin" aria-label={t("cast.connecting")}></span>
          {:else if player.s.casting === d.name}<Icon name="check" size={16} />{/if}
        </button>
      {/each}
      {#if looking}
        <div class="note" role="status"><span class="spin"></span> {t("cast.looking")}</div>
      {:else if !devices.length}
        <div class="note">{t("cast.none")}</div>
      {/if}
      {#if mac}
        <div class="sep"></div>
        <button class="dev" onclick={() => openUrl("x-apple.systempreferences:com.apple.Sound-Settings.extension")}>
          <Icon name="airplay" size={18} />
          <span class="name">
            {t("cast.airplay")}
            <small>{t("cast.airplayText")}</small>
          </span>
        </button>
      {/if}
      <button class="again" disabled={looking} onclick={look}>{t("cast.again")}</button>
    </div>
  {/if}
</div>

<style>
  .cast {
    position: relative;
  }
  .pop {
    position: absolute;
    bottom: calc(100% + 8px);
    right: -8px;
    z-index: var(--z-menu, 50);
    width: 300px;
    padding: 8px;
    border-radius: 12px;
    background: var(--bg-elev);
    box-shadow: var(--shadow), inset 0 0 0 1px var(--border);
    animation: pop 0.14s ease-out;
  }
  :global(.top) .pop,
  :global(header) .pop {
    bottom: auto;
    top: calc(100% + 8px);
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pop {
      animation: none;
    }
  }
  .head {
    padding: 4px 8px 8px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--text-3);
  }
  .dev {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 40px;
    padding: 4px 8px;
    border-radius: 8px;
    text-align: start;
    color: var(--text);
  }
  .dev:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .dev.sel {
    color: var(--accent-text);
  }
  .name {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    font-weight: 500;
  }
  .name small {
    font-size: 12px;
    font-weight: 400;
    color: var(--text-3);
  }
  .note {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px;
    font-size: 13px;
    color: var(--text-3);
  }
  .sep {
    height: 1px;
    margin: 4px 8px;
    background: var(--border);
  }
  .again {
    width: 100%;
    margin-top: 4px;
    padding: 8px;
    border-radius: 8px;
    font-size: 13px;
    color: var(--accent-text);
    font-weight: 500;
  }
  .again:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .spin {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid var(--border);
    border-top-color: var(--text-2);
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
