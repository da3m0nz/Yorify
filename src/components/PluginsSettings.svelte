<script lang="ts">
  // Settings → Plugins: other YoRHa Software apps that run inside Yorify.
  import { api, type PluginInfo, type PluginLatest } from "../lib/api";
  import { bytes } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { closePlugin, loadPlugins, openPlugin, plugins, setInSidebar } from "../lib/plugins.svelte";
  import { confirmAction, toast } from "../lib/state.svelte";
  import yorhaFm from "../assets/yorha-fm.svg";

  const ICONS: Record<string, string> = { "yorha-fm": yorhaFm };

  let latest = $state<Record<string, PluginLatest | null>>({});
  let busy = $state<Record<string, boolean>>({});
  let errors = $state<Record<string, string>>({});

  loadPlugins().then(() => {
    for (const p of plugins.list) {
      api
        .pluginLatest(p.id)
        .then((l) => (latest[p.id] = l))
        .catch(() => (latest[p.id] = null));
    }
  });

  const newer = (a: string, b: string) => {
    const pa = a.split(".").map(Number);
    const pb = b.split(".").map(Number);
    for (let i = 0; i < 3; i++) if ((pa[i] || 0) !== (pb[i] || 0)) return (pa[i] || 0) > (pb[i] || 0);
    return false;
  };

  async function install(p: PluginInfo) {
    busy[p.id] = true;
    errors[p.id] = "";
    const updating = !!p.installed;
    try {
      // An update replaces the files: unload the frame first.
      if (updating) closePlugin(p.id);
      const m = await api.pluginInstall(p.id);
      await loadPlugins();
      toast(updating ? t("plugins.updated", { name: p.name, version: m.version }) : t("plugins.installed", { name: p.name }));
    } catch (e) {
      errors[p.id] = String(e);
    } finally {
      busy[p.id] = false;
    }
  }

  async function remove(p: PluginInfo) {
    if (!(await confirmAction(t("plugins.removeTitle", { name: p.name }), t("plugins.removeText"), t("plugins.remove")))) return;
    closePlugin(p.id);
    try {
      await api.pluginRemove(p.id);
    } catch (e) {
      errors[p.id] = String(e);
    }
    await loadPlugins();
  }
</script>

{#each plugins.list as p (p.id)}
    {@const l = latest[p.id]}
    <div class="plugin" class:missing={!p.installed}>
      <img class="icon" src={ICONS[p.id]} alt="" width="56" height="56" />
      <div class="info">
        <div class="name">
          {p.name}
          {#if p.installed}
            <span class="meta tabular">{p.installed} · {bytes(p.size)}</span>
          {:else if l}
            <span class="meta tabular">{l.version} · {bytes(l.size)}</span>
          {/if}
        </div>
        <p class="desc">{p.description}</p>
        {#if p.installed}
          <label class="sidebar-toggle">
            <input type="checkbox" class="toggle" checked={!plugins.hidden.includes(p.id)} onchange={(e) => setInSidebar(p.id, (e.target as HTMLInputElement).checked)} />
            <span>{t("plugins.inSidebar")}</span>
          </label>
        {:else}
          <p class="desc small">{t("plugins.note")}</p>
        {/if}
        {#if errors[p.id]}<p class="error" role="alert">{errors[p.id]}</p>{/if}
      </div>
      <div class="actions">
        {#if busy[p.id]}
          <span class="busy" role="status"><span class="spinner" aria-hidden="true"></span>{p.installed ? t("plugins.updating") : t("plugins.installing")}</span>
        {:else if p.installed}
          <button class="btn" onclick={() => openPlugin(p.id)}>{t("plugins.open")}</button>
          {#if l && newer(l.version, p.installed)}
            <button class="btn primary" onclick={() => install(p)}>{t("plugins.update", { version: l.version })}</button>
          {/if}
          <button class="btn danger" onclick={() => remove(p)}>{t("plugins.remove")}</button>
        {:else}
          <button class="btn primary" onclick={() => install(p)} disabled={l === null}>{t("plugins.install")}</button>
        {/if}
      </div>
    </div>
  {/each}

<style>
  .plugin {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-top: 12px;
    padding: 16px;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--bg-elev);
  }
  .plugin.missing {
    border-style: dashed;
    background: transparent;
  }
  .icon {
    flex: none;
    width: 56px;
    height: 56px;
    filter: drop-shadow(0 2px 6px rgb(0 0 0 / 0.18));
  }
  .info {
    flex: 1;
    min-width: 0;
  }
  .name {
    font-weight: 600;
    font-size: 15px;
  }
  .meta {
    margin-inline-start: 6px;
    font-weight: 500;
    font-size: 12px;
    color: var(--text-2);
  }
  .desc {
    margin: 2px 0 0;
    font-size: 13px;
    color: var(--text-2);
    text-wrap: pretty;
  }
  .desc.small {
    margin-top: 6px;
    font-size: 12px;
    color: var(--text-3);
  }
  .sidebar-toggle {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
    font-size: 13px;
  }
  .error {
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--danger, #b04028);
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: stretch;
    flex: none;
  }
  .btn.danger {
    color: var(--danger);
  }
  .busy {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--text-2);
  }
  .spinner {
    width: 14px;
    height: 14px;
    border: 2px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      rotate: 360deg;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation-duration: 2.4s;
    }
  }
</style>
