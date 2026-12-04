<script lang="ts">
  import { api, type Rule, type Rules } from "../lib/api";
  import { count, t, type Key } from "../lib/i18n.svelte";
  import { library, modal, nav, toast } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  /** A playlist id, or 0 for a new smart playlist. */
  let { id }: { id: number } = $props();

  type Kind = "text" | "number" | "date";
  const FIELDS: { id: string; kind: Kind }[] = [
    { id: "artist", kind: "text" },
    { id: "album_artist", kind: "text" },
    { id: "album", kind: "text" },
    { id: "title", kind: "text" },
    { id: "genre", kind: "text" },
    { id: "format", kind: "text" },
    { id: "path", kind: "text" },
    { id: "year", kind: "number" },
    { id: "rating", kind: "number" },
    { id: "plays", kind: "number" },
    { id: "length", kind: "number" },
    { id: "bitrate", kind: "number" },
    { id: "sample_rate", kind: "number" },
    { id: "bit_depth", kind: "number" },
    { id: "favorite", kind: "number" },
    { id: "added", kind: "date" },
    { id: "played", kind: "date" },
  ];
  const OPS: Record<Kind, string[]> = {
    text: ["contains", "not_contains", "is", "is_not", "starts"],
    number: ["is", "is_not", "gt", "gte", "lt", "lte"],
    date: ["within", "not_within"],
  };
  const ORDERS = ["artist", "album", "title", "year", "added", "played", "most-played", "rating", "random"];

  const kindOf = (f: string) => FIELDS.find((x) => x.id === f)?.kind ?? "text";
  const pl = $derived(library.playlists.find((p) => p.id === id));

  let name = $state(t("smart.newName"));
  let rules = $state<Rules>({ all: true, rules: [{ field: "genre", op: "contains", value: "" }], order: "artist", limit: 0 });
  let matches = $state<number | null>(null);

  $effect(() => {
    if (id)
      api.playlistRules(id).then((r) => {
        if (r) rules = r;
      });
  });
  $effect(() => {
    if (pl) name = pl.name;
  });

  // Count matching songs while editing.
  let timer: ReturnType<typeof setTimeout>;
  $effect(() => {
    const snap = $state.snapshot(rules);
    clearTimeout(timer);
    timer = setTimeout(() => api.previewRules(snap).then((x) => (matches = x.length)), 250);
  });

  function setField(r: Rule, f: string) {
    const k = kindOf(f);
    if (kindOf(r.field) !== k) {
      r.op = OPS[k][0];
      r.value = k === "date" ? "30" : "";
    }
    r.field = f;
  }

  async function save() {
    const n = name.trim() || t("smart.newName");
    const snap = $state.snapshot(rules);
    if (id) {
      await api.setPlaylistRules(id, snap);
      if (pl && pl.name !== n) await api.renamePlaylist(id, n);
      library.version++;
    } else {
      const newId = await api.createSmartPlaylist(n, snap);
      nav.go({ name: "playlist", id: newId });
    }
    await library.loadPlaylists();
    toast(t("toast.saved"));
    modal.smart = null;
  }
</script>

<Modal title={id ? t("smart.edit") : t("smart.new")} wide onclose={() => (modal.smart = null)}>
  <label class="field">
    <span>{t("smart.name")}</span>
    <input class="input" bind:value={name} dir="auto" />
  </label>

  <div class="match">
    <span>{t("smart.match")}</span>
    <div class="segmented" role="group">
      <button aria-pressed={rules.all} onclick={() => (rules.all = true)}>{t("smart.all")}</button>
      <button aria-pressed={!rules.all} onclick={() => (rules.all = false)}>{t("smart.any")}</button>
    </div>
  </div>

  <ul class="rules">
    {#each rules.rules as r, i}
      <li>
        <select class="select" value={r.field} onchange={(e) => setField(r, (e.target as HTMLSelectElement).value)} aria-label={t("smart.field")}>
          {#each FIELDS as f}<option value={f.id}>{t(`rule.${f.id}` as Key)}</option>{/each}
        </select>
        <select class="select" bind:value={r.op} aria-label={t("smart.condition")}>
          {#each OPS[kindOf(r.field)] as o}<option value={o}>{t(`op.${o}` as Key)}</option>{/each}
        </select>
        <input
          class="input value"
          bind:value={r.value}
          dir="auto"
          inputmode={kindOf(r.field) === "text" ? "text" : "decimal"}
          aria-label={t("smart.value")}
        />
        {#if kindOf(r.field) === "date"}<span class="unit">{t("smart.days")}</span>{/if}
        {#if r.field === "length"}<span class="unit">{t("smart.minutes")}</span>{/if}
        <button class="icon-btn" aria-label={t("action.remove")} onclick={() => rules.rules.splice(i, 1)}><Icon name="close" size={16} /></button>
      </li>
    {/each}
  </ul>
  <button class="btn" onclick={() => rules.rules.push({ field: "artist", op: "contains", value: "" })}><Icon name="plus" size={16} /> {t("smart.addRule")}</button>

  <div class="row">
    <label class="field inline">
      <span>{t("smart.order")}</span>
      <select class="select" bind:value={rules.order}>
        {#each ORDERS as o}<option value={o}>{t(`order.${o}` as Key)}</option>{/each}
      </select>
    </label>
    <label class="field inline">
      <span>{t("smart.limit")}</span>
      <input class="input num" type="number" min="0" max="10000" bind:value={rules.limit} />
    </label>
  </div>
  <p class="hint" role="status">{matches == null ? "" : count(matches, "song")}{rules.limit ? "" : ` · ${t("smart.noLimit")}`}</p>

  {#snippet footer()}
    <button class="btn" onclick={() => (modal.smart = null)}>{t("action.cancel")}</button>
    <button class="btn primary" onclick={save}>{t("action.save")}</button>
  {/snippet}
</Modal>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 16px;
    font-size: 13px;
    color: var(--text-2);
  }
  .field.inline {
    flex-direction: row;
    align-items: center;
    margin: 0;
  }
  .input {
    height: 32px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg-active);
    color: var(--text);
    font-family: inherit;
    font-size: 14px;
  }
  .input:focus {
    outline: none;
    border-color: var(--accent);
  }
  .match {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 13px;
    color: var(--text-2);
  }
  .rules {
    list-style: none;
    margin: 12px 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .rules li {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .value {
    flex: 1;
    min-width: 0;
  }
  .num {
    width: 96px;
  }
  .unit {
    font-size: 13px;
    color: var(--text-2);
  }
  .row {
    display: flex;
    gap: 24px;
    margin-top: 16px;
  }
  .hint {
    margin: 12px 0 0;
    font-size: 13px;
    color: var(--text-2);
  }
</style>
