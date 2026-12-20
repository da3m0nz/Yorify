<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import type { ConvertFormat, ConvertOptions } from "../lib/api";
  import { count, t } from "../lib/i18n.svelte";
  import { modal, startConvert } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  let { ids }: { ids: number[] } = $props();

  type Hint = "convert.hintV0" | "convert.hint320" | "convert.hint192" | "convert.hintFlac" | "convert.hintWav" | "convert.hintOpus" | "convert.hintOgg" | "convert.hintExternal" | "convert.hintCopy";
  const FORMATS: { id: ConvertFormat; label: string; hint: Hint }[] = [
    { id: "mp3-v0", label: "MP3 V0", hint: "convert.hintV0" },
    { id: "mp3-320", label: "MP3 320", hint: "convert.hint320" },
    { id: "mp3-192", label: "MP3 192", hint: "convert.hint192" },
    { id: "flac", label: "FLAC", hint: "convert.hintFlac" },
    { id: "wav", label: "WAV", hint: "convert.hintWav" },
    { id: "opus", label: "Opus", hint: "convert.hintOpus" },
    { id: "ogg", label: "OGG", hint: "convert.hintOgg" },
    { id: "external", label: t("convert.other"), hint: "convert.hintExternal" },
    { id: "copy", label: t("convert.copy"), hint: "convert.hintCopy" },
  ];
  const saved: Partial<ConvertOptions> = JSON.parse(localStorage.getItem("convertOptions") || "{}");
  let options = $state<ConvertOptions>({
    normalize: saved.normalize ?? false,
    merge: false,
    command: saved.command ?? "ffmpeg -i {in} -c:a aac -b:a 256k {out}",
    ext: saved.ext ?? "m4a",
  });

  let format = $state<ConvertFormat>((localStorage.getItem("convertFormat") as ConvertFormat) || "mp3-v0");
  let dest = $state(localStorage.getItem("convertDest") || "");
  let pattern = $state(localStorage.getItem("convertPattern") || "{albumartist}/{album}/{track} {title}");
  const hint = $derived(FORMATS.find((f) => f.id === format)!.hint);
  const externalOk = $derived(format !== "external" || (options.command.includes("{in}") && options.command.includes("{out}") && !!options.ext.trim()));

  async function pick() {
    const d = await open({ directory: true, multiple: false, defaultPath: dest || undefined });
    if (typeof d === "string") dest = d;
  }

  function go() {
    localStorage.setItem("convertFormat", format);
    localStorage.setItem("convertDest", dest);
    localStorage.setItem("convertPattern", pattern);
    localStorage.setItem("convertOptions", JSON.stringify({ normalize: options.normalize, command: options.command, ext: options.ext }));
    const o = $state.snapshot(options);
    if (format === "copy") Object.assign(o, { normalize: false, merge: false });
    startConvert(ids, format, dest, pattern, o);
    modal.convert = null;
  }
</script>

<Modal title={t(format === "copy" ? "convert.copyTitle" : "convert.title", { n: count(ids.length, "song") })} onclose={() => (modal.convert = null)}>
  <div class="field">
    <span id="fmt-label">{t("convert.format")}</span>
    <div class="segmented" role="group" aria-labelledby="fmt-label">
      {#each FORMATS as f}
        <button aria-pressed={format === f.id} onclick={() => (format = f.id)}>{f.label}</button>
      {/each}
    </div>
    <p class="hint">{t(hint)}</p>
  </div>

  {#if format === "external"}
    <label class="field">
      <span>{t("convert.command")}</span>
      <input class="input" bind:value={options.command} dir="ltr" spellcheck="false" />
    </label>
    <label class="field short">
      <span>{t("convert.ext")}</span>
      <input class="input" bind:value={options.ext} dir="ltr" spellcheck="false" />
    </label>
  {/if}

  {#if format !== "copy"}
  <label class="check">
    <input type="checkbox" class="toggle" bind:checked={options.normalize} />
    <span>{t("convert.normalize")}</span>
  </label>
  <p class="hint">{t("convert.normalizeText")}</p>
  {/if}
  {#if ids.length > 1 && format !== "copy"}
    <label class="check">
      <input type="checkbox" class="toggle" bind:checked={options.merge} />
      <span>{t("convert.merge")}</span>
    </label>
    <p class="hint">{t("convert.mergeText")}</p>
  {/if}

  <div class="field">
    <span>{t("convert.folder")}</span>
    <div class="row">
      <span class="path ellipsis" dir="ltr" title={dest}>{dest || t("convert.noFolder")}</span>
      <button class="btn" onclick={pick}><Icon name="folder" size={16} /> {t("convert.choose")}</button>
    </div>
  </div>

  {#if !(options.merge && ids.length > 1 && format !== "copy")}
    <label class="field">
      <span>{t("organize.pattern")}</span>
      <input class="input" bind:value={pattern} dir="ltr" spellcheck="false" />
    </label>
    <p class="hint">{t("organize.tokens")}</p>
  {/if}
  <p class="hint">{t("convert.note")}</p>

  {#snippet footer()}
    <button class="btn" onclick={() => (modal.convert = null)}>{t("action.cancel")}</button>
    <button class="btn primary" disabled={!dest || !pattern.trim() || !externalOk} onclick={go}>{t(format === "copy" ? "convert.copy" : "convert.start")}</button>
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
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .path {
    flex: 1;
    min-width: 0;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-active);
    color: var(--text);
  }
  .input {
    height: 36px;
    padding: 0 12px;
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
  .hint {
    margin: 0 0 8px;
    font-size: 13px;
    color: var(--text-2);
  }
  .segmented {
    align-self: flex-start;
    flex-wrap: wrap;
  }
  .field.short .input {
    width: 120px;
  }
  .check {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 4px;
    font-size: 14px;
  }
</style>
