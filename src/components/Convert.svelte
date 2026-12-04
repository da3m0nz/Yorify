<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import type { ConvertFormat } from "../lib/api";
  import { count, t } from "../lib/i18n.svelte";
  import { modal, startConvert } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  let { ids }: { ids: number[] } = $props();

  const FORMATS: { id: ConvertFormat; label: string; hint: "convert.hintV0" | "convert.hint320" | "convert.hint192" | "convert.hintFlac" | "convert.hintWav" }[] = [
    { id: "mp3-v0", label: "MP3 V0", hint: "convert.hintV0" },
    { id: "mp3-320", label: "MP3 320", hint: "convert.hint320" },
    { id: "mp3-192", label: "MP3 192", hint: "convert.hint192" },
    { id: "flac", label: "FLAC", hint: "convert.hintFlac" },
    { id: "wav", label: "WAV", hint: "convert.hintWav" },
  ];

  let format = $state<ConvertFormat>((localStorage.getItem("convertFormat") as ConvertFormat) || "mp3-v0");
  let dest = $state(localStorage.getItem("convertDest") || "");
  let pattern = $state(localStorage.getItem("convertPattern") || "{albumartist}/{album}/{track} {title}");
  const hint = $derived(FORMATS.find((f) => f.id === format)!.hint);

  async function pick() {
    const d = await open({ directory: true, multiple: false, defaultPath: dest || undefined });
    if (typeof d === "string") dest = d;
  }

  function go() {
    localStorage.setItem("convertFormat", format);
    localStorage.setItem("convertDest", dest);
    localStorage.setItem("convertPattern", pattern);
    startConvert(ids, format, dest, pattern);
    modal.convert = null;
  }
</script>

<Modal title={t("convert.title", { n: count(ids.length, "song") })} onclose={() => (modal.convert = null)}>
  <div class="field">
    <span id="fmt-label">{t("convert.format")}</span>
    <div class="segmented" role="group" aria-labelledby="fmt-label">
      {#each FORMATS as f}
        <button aria-pressed={format === f.id} onclick={() => (format = f.id)}>{f.label}</button>
      {/each}
    </div>
    <p class="hint">{t(hint)}</p>
  </div>

  <div class="field">
    <span>{t("convert.folder")}</span>
    <div class="row">
      <span class="path ellipsis" dir="ltr" title={dest}>{dest || t("convert.noFolder")}</span>
      <button class="btn" onclick={pick}><Icon name="folder" size={16} /> {t("convert.choose")}</button>
    </div>
  </div>

  <label class="field">
    <span>{t("organize.pattern")}</span>
    <input class="input" bind:value={pattern} dir="ltr" spellcheck="false" />
  </label>
  <p class="hint">{t("organize.tokens")}</p>
  <p class="hint">{t("convert.note")}</p>

  {#snippet footer()}
    <button class="btn" onclick={() => (modal.convert = null)}>{t("action.cancel")}</button>
    <button class="btn primary" disabled={!dest || !pattern.trim()} onclick={go}>{t("convert.start")}</button>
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
  }
</style>
