<script lang="ts">
  // Changes many songs at once, each from its own tags: find and replace,
  // change case, build a field from others, number the tracks, remove a field.
  import type { TagEdit, TagFields } from "../lib/api";
  import { t, type Key } from "../lib/i18n.svelte";

  let { rows, busy, onapply }: { rows: TagFields[]; busy: boolean; onapply: (edits: [number, TagEdit][]) => void } = $props();

  type Op = "replace" | "case" | "format" | "number" | "remove";
  const OPS: Op[] = ["replace", "case", "format", "number", "remove"];
  const TEXT = ["title", "artist", "album", "album_artist", "genre", "composer", "comment"] as const;
  const ALL = [...TEXT, "year", "track", "disc"] as const;
  type Field = (typeof ALL)[number];
  const CASES = ["title", "upper", "lower", "sentence"] as const;

  let op = $state<Op>("replace");
  let field = $state<string>("title");
  let find = $state("");
  let replaceWith = $state("");
  let matchCase = $state(false);
  let caseMode = $state<(typeof CASES)[number]>("title");
  let pattern = $state("{artist} - {title}");
  let start = $state(1);
  let custom = $state("");

  const fileName = (p: string) => p.split(/[\\/]/).pop()!.replace(/\.[^.]+$/, "");

  function value(r: TagFields, f: string): string {
    if (f === "filename") return fileName(r.path);
    if ((ALL as readonly string[]).includes(f)) return String(r[f as Field] ?? "");
    return r.custom.find(([k]) => k.toUpperCase() === f.toUpperCase())?.[1] ?? "";
  }

  function titleCase(s: string) {
    // Small words stay small inside a title; the first and last word are capitalized.
    const small = new Set(["a", "an", "and", "as", "at", "but", "by", "for", "in", "of", "on", "or", "the", "to", "vs", "via"]);
    const words = s.toLowerCase().split(/(\s+|-|\/|\()/);
    let seen = 0;
    const count = words.filter((w) => /\p{L}/u.test(w)).length;
    return words
      .map((w) => {
        if (!/\p{L}/u.test(w)) return w;
        seen++;
        if (seen > 1 && seen < count && small.has(w)) return w;
        return w.charAt(0).toUpperCase() + w.slice(1);
      })
      .join("");
  }

  function changeCase(s: string): string {
    if (caseMode === "upper") return s.toUpperCase();
    if (caseMode === "lower") return s.toLowerCase();
    if (caseMode === "sentence") return s.charAt(0).toUpperCase() + s.slice(1).toLowerCase();
    return titleCase(s);
  }

  function escape(s: string) {
    return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  }

  /** The new value of the target field for one song, or null when it doesn't change. */
  function after(r: TagFields, i: number): { f: string; before: string; now: string } | null {
    const f = op === "remove" && custom.trim() ? custom.trim().toUpperCase() : field;
    const before = value(r, f);
    let now = before;
    if (op === "replace") {
      if (!find) return null;
      now = before.replace(new RegExp(escape(find), matchCase ? "g" : "gi"), replaceWith);
    } else if (op === "case") now = changeCase(before);
    else if (op === "format") now = pattern.replace(/\{([a-z_]+)\}/g, (_, k) => value(r, k)).trim();
    else if (op === "number") now = String(start + i);
    else if (op === "remove") now = "";
    return now === before ? null : { f, before, now };
  }

  const editable = $derived(rows.filter((r) => r.editable));
  const changes = $derived(editable.map((r, i) => ({ r, c: after(r, i) })).filter((x) => x.c));

  function apply() {
    const edits: [number, TagEdit][] = changes.map(({ r, c }) => {
      const e: TagEdit = {};
      if ((ALL as readonly string[]).includes(c!.f)) (e as Record<string, string>)[c!.f] = c!.now;
      else e.custom = [[c!.f, c!.now]];
      return [r.id, e];
    });
    onapply(edits);
  }

  const fieldName = (f: string) => ((ALL as readonly string[]).includes(f) ? t(`tags.f.${f}` as Key) : f);
</script>

<div class="bulk">
  <div class="ops" role="radiogroup" aria-label={t("bulk.what")}>
    {#each OPS as o}
      <button role="radio" aria-checked={op === o} class:on={op === o} onclick={() => (op = o)}>{t(`bulk.op.${o}` as Key)}</button>
    {/each}
  </div>

  <div class="form">
    {#if op !== "number"}
      <label>
        <span>{t("bulk.field")}</span>
        <select bind:value={field}>
          {#each op === "replace" || op === "case" ? TEXT : ALL as f}<option value={f}>{fieldName(f)}</option>{/each}
        </select>
      </label>
    {/if}
    {#if op === "replace"}
      <label><span>{t("bulk.find")}</span><input dir="auto" bind:value={find} /></label>
      <label><span>{t("bulk.replaceWith")}</span><input dir="auto" bind:value={replaceWith} /></label>
      <label class="check"><input type="checkbox" bind:checked={matchCase} /> {t("bulk.matchCase")}</label>
    {:else if op === "case"}
      <label>
        <span>{t("bulk.case")}</span>
        <select bind:value={caseMode}>
          {#each CASES as c}<option value={c}>{t(`bulk.case.${c}` as Key)}</option>{/each}
        </select>
      </label>
    {:else if op === "format"}
      <label class="wide">
        <span>{t("bulk.pattern")}</span>
        <input dir="ltr" bind:value={pattern} spellcheck="false" />
      </label>
      <p class="note">{t("bulk.patternHint")}</p>
    {:else if op === "number"}
      <label><span>{t("bulk.start")}</span><input type="number" min="0" bind:value={start} /></label>
      <p class="note">{t("bulk.numberHint")}</p>
    {:else if op === "remove"}
      <label><span>{t("bulk.orCustom")}</span><input dir="ltr" bind:value={custom} placeholder="MOOD" spellcheck="false" /></label>
    {/if}
  </div>

  <ul class="preview">
    {#each changes.slice(0, 6) as { r, c }}
      <li>
        <span class="ellipsis name" dir="auto">{fileName(r.path)}</span>
        <span class="ellipsis" dir="auto"><s>{c!.before || "—"}</s> → <b>{c!.now || t("bulk.removed")}</b></span>
      </li>
    {/each}
    {#if !changes.length}<li class="none">{t("bulk.nothing")}</li>{/if}
  </ul>
  <button class="btn primary" disabled={!changes.length || busy} onclick={apply}>{t("bulk.apply", { n: changes.length })}</button>
</div>

<style>
  .bulk {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-bottom: 20px;
    padding: 16px;
    border-radius: var(--radius);
    background: var(--bg-hover);
  }
  .ops {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .ops button {
    height: 28px;
    padding: 0 12px;
    border-radius: 14px;
    font-size: 13px;
    color: var(--text-2);
  }
  .ops button.on {
    background: var(--accent);
    color: var(--on-accent);
  }
  .form {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    align-items: flex-end;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
    color: var(--text-2);
  }
  label.wide {
    flex: 1 1 100%;
  }
  label.check {
    flex-direction: row;
    align-items: center;
    gap: 6px;
    height: 36px;
  }
  input:not([type="checkbox"]),
  select {
    min-height: 36px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    background: var(--bg);
    border: 1px solid var(--border);
    color: var(--text);
    font: inherit;
  }
  input[type="number"] {
    width: 96px;
  }
  .note {
    margin: 0;
    font-size: 12px;
    color: var(--text-3);
  }
  .preview {
    list-style: none;
    margin: 0;
    padding: 0;
    font-size: 13px;
  }
  .preview li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.6fr);
    gap: 12px;
    padding: 3px 0;
  }
  .preview .name {
    color: var(--text-2);
  }
  .preview s {
    color: var(--text-3);
  }
  .none {
    color: var(--text-3);
  }
  .btn {
    align-self: flex-start;
  }
</style>
