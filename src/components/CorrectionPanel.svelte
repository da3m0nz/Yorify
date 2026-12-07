<script lang="ts">
  // Headphone correction (AutoEQ profiles) and convolution with an impulse
  // response, shown in the equalizer panel under the bands.
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, type CorrectionSettings, type Headphone, type Parametric } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { toast } from "../lib/state.svelte";

  let c = $state<CorrectionSettings | null>(null);
  api.correction().then((s) => (c = s));

  let saving: Promise<void> = Promise.resolve();
  let timer: ReturnType<typeof setTimeout> | null = null;
  function push(now = false) {
    if (timer) clearTimeout(timer);
    timer = setTimeout(
      () => {
        timer = null;
        if (!c) return;
        const snap = $state.snapshot(c);
        saving = saving.then(() =>
          api.setCorrection(snap).catch((e) => {
            toast(String(e));
            if (c) c.convolution_on = false;
          }),
        );
      },
      now ? 0 : 60,
    );
  }

  // ---- headphones
  let list = $state<Headphone[] | null>(null);
  let loading = $state(false);
  let query = $state("");
  let busy = $state(false);
  function loadList() {
    if (list || loading) return;
    loading = true;
    api
      .autoeqList()
      .then((l) => (list = l))
      .catch((e) => toast(String(e)))
      .finally(() => (loading = false));
  }
  const matches = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!list || !q) return [];
    const words = q.split(/\s+/);
    return list.filter((h) => words.every((w) => h.name.toLowerCase().includes(w))).slice(0, 40);
  });
  function apply(p: Parametric, name: string) {
    if (!c) return;
    c.preamp = p.preamp;
    c.filters = p.filters;
    c.headphone = name;
    c.headphone_on = true;
    push(true);
  }
  async function choose(h: Headphone) {
    busy = true;
    try {
      apply(await api.autoeqProfile(h), `${h.name} (${h.source})`);
      query = "";
    } catch (e) {
      toast(String(e));
    } finally {
      busy = false;
    }
  }
  async function fromFile() {
    const path = await open({ multiple: false, filters: [{ name: "Parametric EQ", extensions: ["txt"] }] });
    if (typeof path !== "string") return;
    try {
      apply(await api.importParametric(path), path.split(/[\\/]/).pop()!.replace(/\.txt$/i, ""));
    } catch (e) {
      toast(String(e));
    }
  }

  // The correction curve, 20 Hz to 20 kHz.
  const W = 288,
    H = 64,
    STEPS = 96;
  const freqs = Array.from({ length: STEPS + 1 }, (_, i) => 20 * Math.pow(1000, i / STEPS));
  let curve = $state("");
  $effect(() => {
    if (!c || !c.filters.length) return void (curve = "");
    api.correctionCurve(c.preamp, $state.snapshot(c.filters), freqs).then((db) => {
      curve =
        "M" +
        db
          .map((d, i) => {
            const y = H / 2 - (Math.max(-18, Math.min(18, d)) / 18) * (H / 2 - 4);
            return `${((i / STEPS) * W).toFixed(1)},${y.toFixed(1)}`;
          })
          .join("L");
    });
  });

  // ---- convolution
  async function chooseIr() {
    const path = await open({ multiple: false, filters: [{ name: "Impulse response", extensions: ["wav", "flac"] }] });
    if (typeof path !== "string" || !c) return;
    c.ir_path = path;
    c.convolution_on = true;
    push(true);
  }
  const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;
</script>

{#if c}
  <section class="sec" aria-labelledby="hp-title">
    <div class="row head">
      <h3 id="hp-title">{t("hp.title")}</h3>
      <label class="switch">
        <input type="checkbox" role="switch" bind:checked={c.headphone_on} disabled={!c.filters.length} onchange={() => push(true)} aria-label={t("hp.title")} />
        <span class="track"><span class="knob"></span></span>
      </label>
    </div>
    <p class="text">{t("hp.text")}</p>
    {#if c.filters.length}
      <div class="chosen">
        <div class="name" dir="auto">{c.headphone}</div>
        <div class="sub tabular">{t("hp.filters", { n: c.filters.length, db: c.preamp.toFixed(1) })}</div>
        {#if curve}
          <svg class="curve" class:off={!c.headphone_on} viewBox="0 0 {W} {H}" aria-hidden="true">
            <line x1="0" x2={W} y1={H / 2} y2={H / 2} />
            <path d={curve} />
          </svg>
        {/if}
      </div>
    {:else}
      <p class="none">{t("hp.none")}</p>
    {/if}
    <input
      class="search"
      type="search"
      placeholder={t("hp.search")}
      aria-label={t("hp.search")}
      bind:value={query}
      onfocus={loadList}
      disabled={busy}
      spellcheck="false"
    />
    {#if query.trim()}
      <div class="results" role="listbox" aria-label={t("hp.search")}>
        {#if loading}
          <div class="hint">{t("hp.loading")}</div>
        {:else if !matches.length}
          <div class="hint">{t("hp.noMatch")}</div>
        {:else}
          {#each matches as h (h.path)}
            <button role="option" aria-selected="false" onclick={() => choose(h)}>
              <span class="hname" dir="auto">{h.name}</span>
              <span class="src">{h.source}</span>
            </button>
          {/each}
        {/if}
      </div>
    {/if}
    <div class="foot">
      <button class="btn" onclick={fromFile}>{t("hp.fromFile")}</button>
    </div>
    <p class="note">{t("hp.credit")}</p>
  </section>

  <section class="sec" aria-labelledby="conv-title">
    <div class="row head">
      <h3 id="conv-title">{t("conv.title")}</h3>
      <label class="switch">
        <input type="checkbox" role="switch" bind:checked={c.convolution_on} disabled={!c.ir_path} onchange={() => push(true)} aria-label={t("conv.title")} />
        <span class="track"><span class="knob"></span></span>
      </label>
    </div>
    <p class="text">{t("conv.text")}</p>
    <div class="file">
      <span class="fname" dir="auto" title={c.ir_path}>{c.ir_path ? fileName(c.ir_path) : t("conv.none")}</span>
      <button class="btn" onclick={chooseIr}>{t("conv.choose")}</button>
    </div>
    <label class="row slider">
      <span>{t("conv.mix")}</span>
      <input dir="ltr" type="range" min="0" max="100" step="1" disabled={!c.convolution_on}
        value={Math.round(c.ir_mix * 100)}
        oninput={(e) => { c!.ir_mix = +(e.target as HTMLInputElement).value / 100; push(); }} />
      <span class="tabular val">{Math.round(c.ir_mix * 100)}%</span>
    </label>
    <label class="row slider">
      <span>{t("conv.level")}</span>
      <input dir="ltr" type="range" min="-24" max="12" step="0.5" disabled={!c.convolution_on} bind:value={c.ir_gain} oninput={() => push()} />
      <span class="tabular val">{(c.ir_gain > 0 ? "+" : "") + c.ir_gain.toFixed(1)} dB</span>
    </label>
    <p class="note">{t("conv.note")}</p>
  </section>
{/if}

<style>
  .sec {
    border-top: 1px solid var(--border);
    padding: 16px 24px 24px;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  h3 {
    margin: 0;
    font-size: 15px;
  }
  .text {
    margin: 6px 0 12px;
    font-size: 13px;
    color: var(--text-2);
  }
  .chosen {
    padding: 12px;
    border-radius: 12px;
    background: var(--bg-hover);
  }
  .name {
    font-weight: 600;
    font-size: 13px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sub {
    font-size: 12px;
    color: var(--text-2);
    margin-top: 2px;
  }
  .none {
    font-size: 13px;
    color: var(--text-3);
    margin: 0;
  }
  .curve {
    display: block;
    width: 100%;
    height: 64px;
    margin-top: 8px;
  }
  .curve line {
    stroke: var(--border);
  }
  .curve path {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    stroke-linejoin: round;
  }
  .curve.off path {
    stroke: var(--text-3);
  }
  .search {
    width: 100%;
    height: 36px;
    margin-top: 12px;
    padding: 0 12px;
    border-radius: 8px;
    background: var(--bg);
    border: 1px solid var(--border);
    outline: none;
  }
  .search:focus {
    border-color: var(--accent);
  }
  .results {
    margin-top: 8px;
    max-height: 240px;
    overflow-y: auto;
    border-radius: 8px;
    border: 1px solid var(--border);
  }
  .results button {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    width: 100%;
    padding: 8px 12px;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }
  .results button:hover,
  .results button:focus-visible {
    background: var(--bg-hover);
    outline: none;
  }
  .hname {
    font-size: 13px;
    font-weight: 500;
  }
  .src {
    font-size: 11.5px;
    color: var(--text-3);
  }
  .hint {
    padding: 12px;
    font-size: 13px;
    color: var(--text-3);
  }
  .file {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .fname {
    flex: 1;
    min-width: 0;
    font-size: 13px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-2);
  }
  .slider {
    margin-top: 12px;
    font-size: 13px;
  }
  .slider > span:first-child {
    width: 64px;
    flex-shrink: 0;
  }
  .slider input {
    flex: 1;
    min-width: 0;
    accent-color: var(--accent);
  }
  .val {
    width: 64px;
    text-align: end;
    color: var(--text-2);
    font-size: 12px;
  }
  .foot {
    margin-top: 12px;
  }
  .note {
    margin-top: 12px;
    font-size: 12px;
    color: var(--text-3);
  }
  .switch {
    position: relative;
    display: inline-flex;
    align-items: center;
    cursor: pointer;
  }
  .switch input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
  }
  .track {
    width: 36px;
    height: 22px;
    border-radius: 11px;
    background: var(--bg-active);
    padding: 2px;
    transition: background-color 0.15s ease-out;
  }
  .knob {
    display: block;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.3);
    transition: transform 0.15s ease-out;
  }
  .switch input:checked + .track {
    background: var(--accent);
  }
  .switch input:checked + .track .knob {
    transform: translateX(14px);
  }
  .switch input:disabled + .track {
    opacity: 0.5;
  }
  .switch input:focus-visible + .track {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
