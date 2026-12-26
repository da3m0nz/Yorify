<script lang="ts">
  import { covers } from "../lib/covers.svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, type TagChoice, type TagEdit, type TagFields } from "../lib/api";
  import { t, type Key } from "../lib/i18n.svelte";
  import { library, modal, nav, player, toast } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import BulkTagger from "./BulkTagger.svelte";
  import AlbumLookup from "./AlbumLookup.svelte";

  let { ids }: { ids: number[] } = $props();

  type Field = "title" | "artist" | "album" | "album_artist" | "genre" | "year" | "track" | "disc" | "composer" | "bpm" | "key" | "comment" | "lyrics";
  const FIELDS: Field[] = ["title", "artist", "album", "album_artist", "genre", "composer", "year", "track", "disc", "bpm", "key", "comment", "lyrics"];
  const SHORT = new Set<Field>(["year", "track", "disc", "bpm", "key"]);
  const NUMERIC = new Set<Field>(["year", "track", "disc", "bpm"]);
  const blank = () => Object.fromEntries(FIELDS.map((f) => [f, ""])) as Record<Field, string>;

  let rows = $state<TagFields[]>([]);
  // Current text per field; `mixed` fields stay untouched unless edited.
  let values = $state<Record<Field, string>>(blank());
  let mixed = $state<Record<Field, boolean>>(Object.fromEntries(FIELDS.map((f) => [f, false])) as Record<Field, boolean>);
  let touched = $state<Set<Field>>(new Set());
  let cover = $state<string | null>(null);
  let saving = $state(false);
  let canUndo = $state(false);
  const many = $derived(rows.length > 1);

  // Fill from file names.
  let fillOpen = $state(false);
  let pattern = $state(localStorage.getItem("fillPattern") || "{track} - {artist} - {title}");
  // Batch changes and whole-album lookup.
  let bulkOpen = $state(false);
  let albumOpen = $state(false);
  // Custom fields: name → value (mixed when the songs differ); edited ones are saved.
  let customs = $state<{ name: string; value: string; mixed: boolean }[]>([]);
  let customTouched = $state<Set<string>>(new Set());
  let newField = $state("");
  // Online lookup.
  let choices = $state<TagChoice[] | null>(null);
  let searching = $state(false);

  $effect(() => {
    api.tagFields(ids).then((r) => {
      rows = r;
      for (const f of FIELDS) {
        const vals = new Set(r.map((x) => (x[f] ?? "").toString()));
        mixed[f] = vals.size > 1;
        values[f] = vals.size === 1 ? [...vals][0] : "";
      }
      const names = [...new Set(r.flatMap((x) => x.custom.map(([k]) => k.toUpperCase())))].sort();
      customs = names.map((name) => {
        const vals = new Set(r.map((x) => x.custom.find(([k]) => k.toUpperCase() === name)?.[1] ?? ""));
        return { name, value: vals.size === 1 ? [...vals][0] : "", mixed: vals.size > 1 };
      });
    });
    api.canUndoTags().then((u) => (canUndo = u));
  });

  function set(f: Field, v: string) {
    values[f] = v;
    touched = new Set(touched).add(f);
  }

  async function chooseCover() {
    const p = await open({ multiple: false, filters: [{ name: "Image", extensions: ["jpg", "jpeg", "png", "webp"] }] });
    if (typeof p === "string") cover = p;
  }

  async function after(r: { saved: number; failed: [string, string][] }) {
    if (r.saved) toast(t("tags.saved", { n: r.saved }));
    if (r.failed.length) toast(t("tags.failed", { n: r.failed.length, why: r.failed[0][1] }));
    if (cover) covers.epoch++;
    library.version++;
    const fresh = await api.tracks(ids);
    if (player.track) {
      const now = fresh.find((tr) => tr.id === player.track!.id);
      if (now) player.track = now;
    }
    // A new album name or artist moves the songs to another album: follow them.
    const cur = nav.current;
    const moved = new Set(fresh.map((tr) => tr.album_id));
    if (cur.name === "album" && moved.size === 1 && !moved.has(cur.id)) nav.replace({ name: "album", id: fresh[0].album_id });
    modal.tags = null;
  }

  async function save() {
    saving = true;
    const edit: TagEdit = {};
    for (const f of FIELDS) {
      // Untouched fields keep each file's own value.
      edit[f] = touched.has(f) ? values[f] : null;
    }
    if (customTouched.size) edit.custom = customs.filter((c) => customTouched.has(c.name)).map((c) => [c.name, c.value]);
    try {
      await after(await api.editTags(ids, edit, cover));
    } finally {
      saving = false;
    }
  }

  function setCustom(name: string, value: string) {
    const c = customs.find((x) => x.name === name);
    if (c) c.value = value;
    customTouched = new Set(customTouched).add(name);
  }

  function addField() {
    const name = newField.trim().toUpperCase().replace(/[^A-Z0-9_ ]/g, "");
    if (!name || customs.some((c) => c.name === name)) return;
    customs.push({ name, value: "", mixed: false });
    newField = "";
  }

  async function applyEach(edits: [number, TagEdit][]) {
    if (!edits.length) return;
    saving = true;
    try {
      await after(await api.editTagsEach(edits));
    } finally {
      saving = false;
    }
  }

  async function applyAlbum(edits: [number, TagEdit][], coverPath: string | null) {
    if (!edits.length) return;
    saving = true;
    try {
      const r = await api.editTagsEach(edits);
      if (coverPath) {
        await api.editTags(edits.map((e) => e[0]), {}, coverPath);
        cover = coverPath;
      }
      await after(r);
    } finally {
      saving = false;
    }
  }

  async function undo() {
    saving = true;
    try {
      const r = await api.undoTags();
      toast(t("tags.undone", { n: r.saved }));
      library.version++;
      covers.epoch++;
      modal.tags = null;
    } finally {
      saving = false;
    }
  }

  // ---- fill from file names
  const TOKENS = ["track", "disc", "artist", "title", "album", "album_artist", "year", "genre"] as const;
  const stem = (p: string) => p.split(/[\\/]/).pop()!.replace(/\.[^.]+$/, "");

  /** Matches a file name against a pattern like "{track} - {artist} - {title}". */
  function parse(name: string, pat: string): Partial<Record<Field, string>> | null {
    const keys: Field[] = [];
    const re = pat
      .split(/(\{[a-z_]+\})/)
      .map((part) => {
        const m = part.match(/^\{([a-z_]+)\}$/);
        if (m && (TOKENS as readonly string[]).includes(m[1])) {
          keys.push(m[1] as Field);
          return m[1] === "track" || m[1] === "disc" || m[1] === "year" ? "(\\d+)" : "(.+?)";
        }
        return part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      })
      .join("");
    const m = name.match(new RegExp(`^\\s*${re}\\s*$`));
    if (!m) return null;
    const out: Partial<Record<Field, string>> = {};
    keys.forEach((k, i) => (out[k] = k === "track" || k === "disc" ? String(Number(m[i + 1])) : m[i + 1].trim()));
    return out;
  }
  const preview = $derived(rows.slice(0, 200).map((r) => ({ name: stem(r.path), got: parse(stem(r.path), pattern) })));
  const fillable = $derived(preview.filter((p) => p.got).length);

  async function fill() {
    localStorage.setItem("fillPattern", pattern);
    const edits: [number, TagEdit][] = [];
    for (const r of rows) {
      const got = parse(stem(r.path), pattern);
      if (got && r.editable) edits.push([r.id, got as TagEdit]);
    }
    if (!edits.length) return;
    saving = true;
    try {
      await after(await api.editTagsEach(edits));
    } finally {
      saving = false;
    }
  }

  // ---- online lookup
  async function lookup() {
    searching = true;
    try {
      byPrint = false;
      choices = await api.findTags(values.title || (rows[0] ? stem(rows[0].path) : ""), values.artist, values.album);
    } catch (e) {
      toast(String(e));
    } finally {
      searching = false;
    }
  }
  // ---- by sound (AcoustID)
  let identifying = $state(false);
  let byPrint = $state(false);
  async function identify() {
    identifying = true;
    try {
      choices = await api.identifyTrack(ids[0]);
      byPrint = true;
    } catch (e) {
      toast(String(e));
    } finally {
      identifying = false;
    }
  }

  function pick(c: TagChoice) {
    const take: [Field, string | number | null][] = [
      ["title", c.title],
      ["artist", c.artist],
      ["album", c.album],
      ["album_artist", c.album_artist],
      ["year", c.year],
      ["track", c.track],
      ["disc", c.disc],
      ["genre", c.genre],
    ];
    for (const [f, v] of take) if (v != null && v !== "" && !(many && (f === "title" || f === "track"))) set(f, String(v));
    choices = null;
  }

  const hasDsd = $derived(rows.some((r) => !r.editable));
</script>

<Modal title={many ? t("tags.titleMany", { n: rows.length }) : t("tags.title")} wide={fillOpen || bulkOpen || albumOpen || !!choices} onclose={() => (modal.tags = null)}>
  <div class="tools">
    <button class="btn" disabled={searching} onclick={lookup}><Icon name="search" size={15} /> {searching ? t("tags.searching") : t("tags.findOnline")}</button>
    {#if !many}
      <button class="btn" disabled={identifying} onclick={identify}><Icon name="fingerprint" size={15} /> {identifying ? t("tags.identifying") : t("tags.identify")}</button>
    {/if}
    <button class="btn" aria-pressed={fillOpen} onclick={() => (fillOpen = !fillOpen)}>{t("tags.fromNames")}</button>
    {#if many}
      <button class="btn" aria-pressed={bulkOpen} onclick={() => (bulkOpen = !bulkOpen)}>{t("bulk.button")}</button>
      <button class="btn" aria-pressed={albumOpen} onclick={() => (albumOpen = !albumOpen)}>{t("album.button")}</button>
    {/if}
  </div>

  {#if bulkOpen}
    <BulkTagger {rows} busy={saving} onapply={applyEach} />
  {/if}
  {#if albumOpen}
    <AlbumLookup {rows} album={values.album || rows[0]?.album || ""} artist={values.album_artist || values.artist || rows[0]?.artist || ""} busy={saving} onapply={applyAlbum} />
  {/if}

  {#if choices}
    <div class="choices">
      {#if choices.length}
        <p class="note">{t("tags.pick")}</p>
        <ul>
          {#each choices as c}
            <li>
              <button onclick={() => pick(c)}>
                <span class="ellipsis"><b><bdi>{c.title}</bdi></b> · <bdi>{c.artist}</bdi></span>
                <span class="sub ellipsis"><bdi>{c.album || "—"}</bdi>{c.year ? ` · ${String(c.year)}` : ""}{c.track ? ` · #${String(c.track)}` : ""}{c.genre ? ` · ${c.genre}` : ""}</span>
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="note">{t("tags.noMatch")}</p>
      {/if}
      <p class="credit">{byPrint ? t("tags.acoustidCredit") : t("tags.mbCredit")}</p>
    </div>
  {/if}

  {#if fillOpen}
    <div class="fill">
      <label class="wide">
        <span>{t("tags.pattern")}</span>
        <input dir="ltr" bind:value={pattern} spellcheck="false" />
      </label>
      <p class="note">{t("tags.patternHint")}</p>
      <ul class="preview">
        {#each preview.slice(0, 6) as p}
          <li class:bad={!p.got}>
            <span class="ellipsis" dir="auto">{p.name}</span>
            <span class="ellipsis sub" dir="auto">{p.got ? Object.entries(p.got).map(([k, v]) => `${t(`tags.f.${k}` as Key)}: ${v}`).join(" · ") : t("tags.noFit")}</span>
          </li>
        {/each}
      </ul>
      <button class="btn primary" disabled={!fillable || saving} onclick={fill}>{t("tags.fillN", { n: fillable })}</button>
    </div>
  {/if}

  <form class="grid" onsubmit={(e) => { e.preventDefault(); save(); }}>
    {#each FIELDS as f}
      {#if !(many && (f === "title" || f === "lyrics"))}
        <label class:short={SHORT.has(f)} class:half={f === "genre" || f === "composer"}>
          <span>{t(`tags.f.${f}` as Key)}</span>
          {#if f === "lyrics" || f === "comment"}
            <textarea dir="auto" rows={f === "lyrics" ? 5 : 2} value={values[f]} placeholder={mixed[f] ? t("tags.mixed") : ""} oninput={(e) => set(f, (e.target as HTMLTextAreaElement).value)}></textarea>
          {:else}
            <input
              dir="auto"
              inputmode={NUMERIC.has(f) ? "numeric" : undefined}
              value={values[f]}
              placeholder={mixed[f] ? t("tags.mixed") : ""}
              oninput={(e) => {
                const el = e.target as HTMLInputElement;
                // Numbers only (BPM may have a decimal point).
                if (NUMERIC.has(f)) el.value = el.value.replace(f === "bpm" ? /[^0-9.]/g : /[^0-9]/g, "");
                set(f, el.value);
              }}
            />
          {/if}
        </label>
      {/if}
    {/each}
    {#each customs as c (c.name)}
      <label class="half">
        <span dir="ltr">{c.name}</span>
        <input dir="auto" value={c.value} placeholder={c.mixed ? t("tags.mixed") : ""} oninput={(e) => setCustom(c.name, (e.target as HTMLInputElement).value)} />
      </label>
    {/each}
    <div class="add-field">
      <input dir="ltr" bind:value={newField} placeholder={t("tags.newField")} aria-label={t("tags.newField")} spellcheck="false"
        onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); addField(); } }} />
      <button type="button" class="btn" disabled={!newField.trim()} onclick={addField}>{t("tags.addField")}</button>
    </div>
    <div class="cover-row">
      <span>{t("tags.cover")}</span>
      <button type="button" class="btn" onclick={chooseCover}><Icon name="folder" size={16} /> {t("tags.chooseCover")}</button>
      {#if cover}<span class="file ellipsis" dir="ltr">{cover.split(/[\\/]/).pop()}</span>{/if}
    </div>
    {#if hasDsd}<p class="note">{t("tags.dsd")}</p>{/if}
    <button type="submit" hidden>save</button>
  </form>
  {#snippet footer()}
    {#if canUndo}<button class="btn undo" disabled={saving} onclick={undo}>{t("tags.undo")}</button>{/if}
    <button class="btn" onclick={() => (modal.tags = null)}>{t("action.cancel")}</button>
    <button class="btn primary" disabled={saving || (!touched.size && !customTouched.size && !cover)} onclick={save}>{t("action.save")}</button>
  {/snippet}
</Modal>

<style>
  .add-field {
    grid-column: span 10;
    display: flex;
    gap: 8px;
  }
  .add-field input {
    flex: 1;
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 16px;
  }
  .tools .btn[aria-pressed="true"] {
    box-shadow: inset 0 0 0 1.5px var(--accent);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(10, 1fr);
    gap: 12px;
  }
  label {
    grid-column: span 10;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text-2);
  }
  label.half {
    grid-column: span 5;
  }
  label.short {
    grid-column: span 2;
  }
  input,
  textarea {
    min-height: 36px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    background: var(--bg);
    border: 1px solid var(--border);
    outline: none;
    color: var(--text);
    font: inherit;
  }
  textarea {
    padding: 8px 12px;
    resize: vertical;
  }
  input:focus,
  textarea:focus {
    border-color: var(--accent);
  }
  input::placeholder,
  textarea::placeholder {
    color: var(--text-3);
    font-style: italic;
  }
  .cover-row {
    grid-column: span 10;
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text-2);
  }
  .file {
    color: var(--text);
    min-width: 0;
  }
  .note {
    grid-column: span 10;
    margin: 0 0 8px;
    font-size: 12px;
    color: var(--text-3);
  }
  .choices,
  .fill {
    margin-bottom: 16px;
    padding: 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-active);
  }
  .choices ul,
  .preview {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 220px;
    overflow: auto;
  }
  .choices button {
    display: flex;
    flex-direction: column;
    width: 100%;
    padding: 8px;
    border-radius: 6px;
    text-align: start;
  }
  .choices button:hover {
    background: var(--bg-hover);
  }
  .sub {
    font-size: 12px;
    color: var(--text-2);
  }
  .credit {
    margin: 8px 0 0;
    font-size: 11px;
    color: var(--text-3);
  }
  .fill .wide {
    margin-bottom: 8px;
  }
  .preview li {
    display: flex;
    flex-direction: column;
    padding: 4px 0;
    font-size: 13px;
  }
  .preview li.bad .sub {
    color: var(--danger, #b04028);
  }
  .fill .btn {
    margin-top: 8px;
  }
  .undo {
    margin-inline-end: auto;
  }
</style>
