<script lang="ts">
  import { covers } from "../lib/covers.svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, type TagEdit, type TagFields } from "../lib/api";
  import { t, type Key } from "../lib/i18n.svelte";
  import { library, modal, nav, player, toast } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  let { ids }: { ids: number[] } = $props();

  type Field = "title" | "artist" | "album" | "album_artist" | "genre" | "year" | "track" | "disc";
  const FIELDS: Field[] = ["title", "artist", "album", "album_artist", "genre", "year", "track", "disc"];

  let rows = $state<TagFields[]>([]);
  // Current text per field; `mixed` fields stay untouched unless edited.
  let values = $state<Record<Field, string>>({ title: "", artist: "", album: "", album_artist: "", genre: "", year: "", track: "", disc: "" });
  let mixed = $state<Record<Field, boolean>>({ title: false, artist: false, album: false, album_artist: false, genre: false, year: false, track: false, disc: false });
  let touched = $state<Set<Field>>(new Set());
  let cover = $state<string | null>(null);
  let saving = $state(false);
  const many = $derived(rows.length > 1);

  $effect(() => {
    api.tagFields(ids).then((r) => {
      rows = r;
      for (const f of FIELDS) {
        const vals = new Set(r.map((x) => (x[f] ?? "").toString()));
        mixed[f] = vals.size > 1;
        values[f] = vals.size === 1 ? [...vals][0] : "";
      }
    });
  });

  async function chooseCover() {
    const p = await open({ multiple: false, filters: [{ name: "Image", extensions: ["jpg", "jpeg", "png", "webp"] }] });
    if (typeof p === "string") cover = p;
  }

  async function save() {
    saving = true;
    const edit: TagEdit = {};
    for (const f of FIELDS) {
      // Untouched fields keep each file's own value.
      edit[f] = touched.has(f) ? values[f] : null;
    }
    try {
      const r = await api.editTags(ids, edit, cover);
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
    } finally {
      saving = false;
    }
  }

  const hasDsd = $derived(rows.some((r) => !r.editable));
</script>

<Modal title={many ? t("tags.titleMany", { n: rows.length }) : t("tags.title")} onclose={() => (modal.tags = null)}>
  <form class="grid" onsubmit={(e) => { e.preventDefault(); save(); }}>
    {#each FIELDS as f}
      {#if !(many && f === "title")}
        <label class:short={f === "year" || f === "track" || f === "disc"}>
          <span>{t(`tags.f.${f}` as Key)}</span>
          <input
            dir="auto"
            inputmode={f === "year" || f === "track" || f === "disc" ? "numeric" : undefined}
            value={values[f]}
            placeholder={mixed[f] ? t("tags.mixed") : ""}
            oninput={(e) => {
              values[f] = (e.target as HTMLInputElement).value;
              touched = new Set(touched).add(f);
            }}
          />
        </label>
      {/if}
    {/each}
    <div class="cover-row">
      <span>{t("tags.cover")}</span>
      <button type="button" class="btn" onclick={chooseCover}><Icon name="folder" size={16} /> {t("tags.chooseCover")}</button>
      {#if cover}<span class="file ellipsis" dir="ltr">{cover.split(/[\\/]/).pop()}</span>{/if}
    </div>
    {#if hasDsd}<p class="note">{t("tags.dsd")}</p>{/if}
    <button type="submit" hidden>save</button>
  </form>
  {#snippet footer()}
    <button class="btn" onclick={() => (modal.tags = null)}>{t("action.cancel")}</button>
    <button class="btn primary" disabled={saving || (!touched.size && !cover)} onclick={save}>{t("action.save")}</button>
  {/snippet}
</Modal>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 12px 12px;
  }
  label {
    grid-column: span 6;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text-2);
  }
  label.short {
    grid-column: span 2;
  }
  input {
    height: 36px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    background: var(--bg);
    border: 1px solid var(--border);
    outline: none;
    color: var(--text);
  }
  input:focus {
    border-color: var(--accent);
  }
  input::placeholder {
    color: var(--text-3);
    font-style: italic;
  }
  .cover-row {
    grid-column: span 6;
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
    grid-column: span 6;
    margin: 0;
    font-size: 12px;
    color: var(--text-3);
  }
</style>
