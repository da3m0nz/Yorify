<script lang="ts">
  import { api, EQ_BANDS, type EqPreset, type EqSettings, type FxSettings } from "../lib/api";
  import { t, type Key } from "../lib/i18n.svelte";
  import SidePanel from "./SidePanel.svelte";
  import VSlider from "./VSlider.svelte";
  import CorrectionPanel from "./CorrectionPanel.svelte";

  let eq = $state<EqSettings | null>(null);
  let presets = $state<EqPreset[]>([]);

  api.eq().then((s) => (eq = s));

  let fx = $state<FxSettings | null>(null);
  api.fx().then((s) => (fx = s));
  let fxTimer: ReturnType<typeof setTimeout> | null = null;
  function pushFx() {
    if (fxTimer) return;
    fxTimer = setTimeout(() => {
      fxTimer = null;
      if (fx) api.setFx($state.snapshot(fx));
    }, 40);
  }
  type Amount = "reverb" | "echo" | "chorus" | "flanger" | "enhancer";
  const AMOUNTS: Amount[] = ["reverb", "echo", "chorus", "flanger", "enhancer"];
  function resetFx() {
    if (!fx) return;
    Object.assign(fx, { reverb: 0, echo: 0, echo_ms: 300, chorus: 0, flanger: 0, bass: 0, enhancer: 0, voice_remover: false, pitch: 0 });
    pushFx();
  }
  api.eqPresets().then((p) => (presets = p));

  // Send changes at most every 40 ms while dragging; the engine applies them live.
  let timer: ReturnType<typeof setTimeout> | null = null;
  function push() {
    if (timer) return;
    timer = setTimeout(() => {
      timer = null;
      if (eq) api.setEq($state.snapshot(eq));
    }, 40);
  }

  function setBand(i: number, v: number) {
    if (!eq) return;
    eq.gains[i] = v;
    eq.preset = presets.find((p) => p.gains.every((g, k) => g === eq!.gains[k]))?.id ?? "custom";
    push();
  }
  function applyPreset(id: string) {
    const p = presets.find((p) => p.id === id);
    if (!eq || !p) return;
    eq.gains = [...p.gains];
    eq.preset = id;
    if (!eq.enabled && id !== "flat") eq.enabled = true;
    push();
  }

  const label = (hz: number) => String(hz >= 1000 ? `${hz / 1000}k` : `${hz}`);

  // Frequency response of the peaking filters, drawn as a curve (same maths as the engine).
  const W = 288,
    H = 72,
    FS = 48000;
  const curve = $derived.by(() => {
    if (!eq) return "";
    const pts: string[] = [];
    const maxBoost = Math.max(0, ...eq.gains);
    for (let x = 0; x <= W; x += 3) {
      const f = 20 * Math.pow(1000, x / W); // 20 Hz .. 20 kHz, log scale
      let db = eq.enabled ? eq.preamp - maxBoost : 0;
      if (eq.enabled)
        eq.gains.forEach((g, i) => {
          if (g === 0) return;
          const A = Math.pow(10, g / 40),
            w0 = (2 * Math.PI * EQ_BANDS[i]) / FS,
            alpha = Math.sin(w0) / (2 * 1.41),
            cos = Math.cos(w0);
          const b = [1 + alpha * A, -2 * cos, 1 - alpha * A],
            a = [1 + alpha / A, -2 * cos, 1 - alpha / A];
          const w = (2 * Math.PI * f) / FS;
          const mag = (c: number[]) => {
            const re = c[0] + c[1] * Math.cos(w) + c[2] * Math.cos(2 * w);
            const im = -(c[1] * Math.sin(w) + c[2] * Math.sin(2 * w));
            return Math.hypot(re, im);
          };
          db += 20 * Math.log10(mag(b) / mag(a));
        });
      const y = H / 2 - (Math.max(-18, Math.min(18, db)) / 18) * (H / 2 - 4);
      pts.push(`${x},${y.toFixed(1)}`);
    }
    return "M" + pts.join("L");
  });
</script>

<SidePanel title={t("player.equalizer")}>
  {#snippet actions()}
    {#if eq}
      <label class="switch">
        <input
          type="checkbox"
          role="switch"
          bind:checked={eq.enabled}
          onchange={push}
          aria-label={t("player.equalizer")}
        />
        <span class="track"><span class="knob"></span></span>
        <span class="switch-label">{t("eq.on")}</span>
      </label>
    {/if}
  {/snippet}
  <div class="scroll">
  {#if eq}
    <div class="eq">
      <label class="row">
        <span>{t("eq.preset")}</span>
        <select class="select" value={eq.preset} onchange={(e) => applyPreset((e.target as HTMLSelectElement).value)}>
          {#each presets as p}
            <option value={p.id}>{t(`eq.preset.${p.id}` as Key)}</option>
          {/each}
          {#if eq.preset === "custom"}<option value="custom">{t("eq.custom")}</option>{/if}
        </select>
      </label>

      <svg class="curve" class:off={!eq.enabled} viewBox="0 0 {W} {H}" aria-hidden="true">
        <line x1="0" x2={W} y1={H / 2} y2={H / 2} />
        <path d={curve} />
      </svg>

      <!-- Frequency runs low to high, left to right, in every language. -->
      <div class="bands" dir="ltr">
        {#each EQ_BANDS as hz, i}
          <div class="band">
            <span class="db tabular">{String((eq.gains[i] > 0 ? "+" : "") + Math.round(eq.gains[i]))}</span>
            <div class="slot">
              <VSlider value={eq.gains[i]} label={`${label(hz)} Hz`} disabled={!eq.enabled} oninput={(v) => setBand(i, v)} />
            </div>
            <span class="hz">{label(hz)}</span>
          </div>
        {/each}
      </div>

      <div class="row preamp">
        <span>{t("eq.preamp")}</span>
        <input
          dir="ltr"
          type="range"
          min="-12"
          max="12"
          step="0.5"
          bind:value={eq.preamp}
          oninput={push}
          disabled={!eq.enabled}
          aria-label={t("eq.preamp")}
        />
        <span class="tabular val">{String((eq.preamp > 0 ? "+" : "") + eq.preamp.toFixed(1))} dB</span>
      </div>

      <div class="foot">
        <button class="btn" onclick={() => { if (eq) { eq.preamp = 0; applyPreset("flat"); } }}>{t("eq.reset")}</button>
      </div>
      <p class="note">{t("eq.headroom")}</p>
    </div>
  {/if}
  <CorrectionPanel />
  {#if fx}
    <div class="eq fx">
      <div class="row head">
        <h3>{t("fx.title")}</h3>
        <label class="switch">
          <input type="checkbox" role="switch" bind:checked={fx.enabled} onchange={pushFx} aria-label={t("fx.title")} />
          <span class="track"><span class="knob"></span></span>
          <span class="switch-label">{t("eq.on")}</span>
        </label>
      </div>
      {#each AMOUNTS as k}
        <label class="row fxrow">
          <span>{t(`fx.${k}`)}</span>
          <input dir="ltr" type="range" min="0" max="100" step="1" disabled={!fx.enabled}
            value={Math.round(fx[k] * 100)}
            oninput={(e) => { fx![k] = +(e.target as HTMLInputElement).value / 100; pushFx(); }} />
          <span class="tabular val">{String(Math.round(fx[k] * 100))}%</span>
        </label>
        {#if k === "echo" && fx.echo > 0}
          <label class="row fxrow sub">
            <span>{t("fx.echoDelay")}</span>
            <input dir="ltr" type="range" min="50" max="1500" step="10" disabled={!fx.enabled} bind:value={fx.echo_ms} oninput={pushFx} />
            <span class="tabular val">{String(Math.round(fx.echo_ms))} ms</span>
          </label>
        {/if}
      {/each}
      <label class="row fxrow">
        <span>{t("fx.bass")}</span>
        <input dir="ltr" type="range" min="0" max="12" step="0.5" disabled={!fx.enabled} bind:value={fx.bass} oninput={pushFx} />
        <span class="tabular val">{String("+" + fx.bass.toFixed(1))} dB</span>
      </label>
      <label class="row fxrow">
        <span>{t("fx.pitch")}</span>
        <input dir="ltr" type="range" min="-12" max="12" step="1" disabled={!fx.enabled} bind:value={fx.pitch} oninput={pushFx} />
        <span class="tabular val">{String((fx.pitch > 0 ? "+" : "") + fx.pitch)}</span>
      </label>
      <label class="row fxrow">
        <span>{t("fx.voiceRemover")}</span>
        <input type="checkbox" class="toggle" disabled={!fx.enabled} bind:checked={fx.voice_remover} onchange={pushFx} />
      </label>
      <p class="note">{t("fx.note")}</p>
      <div class="foot">
        <button class="btn" onclick={resetFx}>{t("eq.reset")}</button>
      </div>
    </div>
  {/if}
  </div>
</SidePanel>

<style>
  /* One scrolling area for the equalizer, correction and effects. */
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .eq {
    padding: 8px 24px 24px;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    font-weight: 500;
  }
  .fx {
    border-top: 1px solid var(--border);
    padding-top: 16px;
  }
  .fx h3 {
    margin: 0;
    font-size: 15px;
  }
  .fxrow {
    margin-top: 12px;
    font-weight: 400;
    font-size: 13px;
  }
  .fxrow > span:first-child {
    width: 96px;
    flex-shrink: 0;
  }
  .fxrow.sub > span:first-child {
    color: var(--text-2);
    padding-inline-start: 12px;
  }
  .fxrow input[type="range"] {
    flex: 1;
    min-width: 0;
    accent-color: var(--accent);
  }
  .curve {
    display: block;
    width: 100%;
    height: 72px;
    margin: 16px 0 8px;
  }
  .curve line {
    stroke: var(--border);
    stroke-width: 1;
  }
  .curve path {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2.5;
    stroke-linejoin: round;
  }
  .curve.off path {
    stroke: var(--text-3);
  }
  .bands {
    display: grid;
    grid-template-columns: repeat(10, 1fr);
    height: 220px;
  }
  .band {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .slot {
    flex: 1;
    min-height: 0;
  }
  .db,
  .hz {
    font-size: 10.5px;
    color: var(--text-3);
  }
  .hz {
    color: var(--text-2);
    font-weight: 600;
  }
  .preamp {
    margin-top: 24px;
  }
  .preamp input {
    flex: 1;
    accent-color: var(--accent);
  }
  .val {
    width: 64px;
    text-align: end;
    color: var(--text-2);
    font-size: 12px;
  }
  .foot {
    margin-top: 24px;
  }
  .note {
    margin-top: 16px;
    font-size: 12px;
    color: var(--text-3);
  }
  /* On/off switch (native checkbox underneath for keyboard and screen readers). */
  .switch {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    margin-inline-end: 4px;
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
  .switch input:focus-visible + .track {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .switch-label {
    font-size: 13px;
    color: var(--text-2);
  }
</style>
