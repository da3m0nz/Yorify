<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { api, type ScheduleTask } from "../lib/api";
  import { t, type Key } from "../lib/i18n.svelte";
  import { library, modal, toast } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  const TRIGGERS = ["time", "delay", "queue-end", "convert-end"];
  const ACTIONS = ["pause", "play", "quit", "sleep", "hibernate", "shutdown"];
  // Weekdays, Monday first.
  const DAYS = [1, 2, 3, 4, 5, 6, 0];

  let tasks = $state<ScheduleTask[]>([]);
  let dirty = $state(false);
  const load = () => api.schedule().then((x) => ((tasks = x), (dirty = false)));
  load();
  $effect(() => {
    const un = listen("schedule-changed", () => !dirty && load());
    return () => {
      un.then((f) => f());
    };
  });

  const blank = (): ScheduleTask => ({
    id: 0,
    enabled: true,
    trigger: "time",
    time: "07:00",
    days: [],
    minutes: 30,
    armed_at: null,
    action: "play",
    fade: true,
    playlist: null,
    volume: 0.6,
    ramp_secs: 60,
    last_run: null,
    wake: true,
  });
  // Waking from sleep works on Windows and macOS (wake.rs).
  const canWake = !navigator.userAgent.includes("Linux");

  function add(alarm: boolean) {
    const x = blank();
    if (!alarm) Object.assign(x, { trigger: "delay", action: "pause" });
    tasks.push(x);
    dirty = true;
  }

  async function save() {
    tasks = await api.setSchedule($state.snapshot(tasks));
    dirty = false;
    toast(t("toast.saved"));
  }

  function toggleDay(x: ScheduleTask, d: number) {
    x.days = x.days.includes(d) ? x.days.filter((y) => y !== d) : [...x.days, d];
    dirty = true;
  }

  function remaining(x: ScheduleTask): string {
    if (x.trigger !== "delay" || !x.armed_at || !x.enabled) return "";
    const left = Math.max(0, x.armed_at + x.minutes * 60 - Date.now() / 1000);
    return t("schedule.left", { n: Math.ceil(left / 60) });
  }
  let tick = $state(0);
  $effect(() => {
    const i = setInterval(() => tick++, 15000);
    return () => clearInterval(i);
  });
</script>

<Modal title={t("schedule.title")} wide onclose={() => (modal.schedule = false)}>
  <p class="hint">{t("schedule.text")}</p>
  {#if !tasks.length}
    <p class="empty">{t("schedule.empty")}</p>
  {/if}
  <ul>
    {#each tasks as x, i (i)}
      <li class:off={!x.enabled}>
        <div class="line">
          <input type="checkbox" class="toggle" bind:checked={x.enabled} onchange={() => (dirty = true)} aria-label={t("schedule.on")} />
          <select class="select" bind:value={x.trigger} onchange={() => (dirty = true)} aria-label={t("schedule.when")}>
            {#each TRIGGERS as k}<option value={k}>{t(`schedule.t.${k}` as Key)}</option>{/each}
          </select>
          {#if x.trigger === "time"}
            <input class="input time" type="time" dir="ltr" bind:value={x.time} oninput={() => (dirty = true)} aria-label={t("schedule.time")} />
          {:else if x.trigger === "delay"}
            <input class="input num" type="number" min="1" max="1440" bind:value={x.minutes} oninput={() => (dirty = true)} aria-label={t("schedule.minutes")} />
            <span class="unit">{t("smart.minutes")}</span>
          {/if}
          <Icon name="chev-right" size={14} />
          <select class="select" bind:value={x.action} onchange={() => (dirty = true)} aria-label={t("schedule.do")}>
            {#each ACTIONS as k}<option value={k}>{t(`schedule.a.${k}` as Key)}</option>{/each}
          </select>
          <span class="spacer"></span>
          {#key tick}<span class="left">{remaining(x)}</span>{/key}
          <button class="icon-btn" aria-label={t("action.remove")} onclick={() => (tasks.splice(i, 1), (dirty = true))}><Icon name="trash" size={16} /></button>
        </div>
        {#if x.trigger === "time"}
          <div class="line sub">
            <span class="label">{t("schedule.repeat")}</span>
            <div class="days" role="group" aria-label={t("schedule.repeat")}>
              {#each DAYS as d}
                <button aria-pressed={x.days.includes(d)} onclick={() => toggleDay(x, d)}>{t(`day.${d}` as Key)}</button>
              {/each}
            </div>
            {#if !x.days.length}<span class="unit">{t("schedule.once")}</span>{/if}
          </div>
        {/if}
        {#if x.action === "play"}
          <div class="line sub">
            <span class="label">{t("schedule.playlist")}</span>
            <select
              class="select"
              value={x.playlist ?? ""}
              onchange={(e) => {
                const v = (e.target as HTMLSelectElement).value;
                x.playlist = v ? +v : null;
                dirty = true;
              }}
            >
              <option value="">{t("schedule.queue")}</option>
              {#each library.playlists as p}<option value={p.id}>{p.name}</option>{/each}
            </select>
            <span class="label">{t("schedule.volume")}</span>
            <input dir="ltr" type="range" min="5" max="100" value={Math.round(x.volume * 100)} oninput={(e) => ((x.volume = +(e.target as HTMLInputElement).value / 100), (dirty = true))} aria-label={t("schedule.volume")} />
            <span class="unit tabular">{String(Math.round(x.volume * 100))}%</span>
            <label class="inline"><input type="checkbox" checked={x.ramp_secs > 0} onchange={(e) => ((x.ramp_secs = (e.target as HTMLInputElement).checked ? 60 : 0), (dirty = true))} /> {t("schedule.rise")}</label>
            {#if canWake && x.trigger === "time"}
              <label class="inline"><input type="checkbox" bind:checked={x.wake} onchange={() => (dirty = true)} /> {t("schedule.wake")}</label>
            {/if}
          </div>
        {:else}
          <div class="line sub">
            <label class="inline"><input type="checkbox" bind:checked={x.fade} onchange={() => (dirty = true)} /> {t("schedule.fade")}</label>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
  <div class="adds">
    <button class="btn" onclick={() => add(true)}><Icon name="clock" size={16} /> {t("schedule.addAlarm")}</button>
    <button class="btn" onclick={() => add(false)}><Icon name="plus" size={16} /> {t("schedule.addTask")}</button>
  </div>
  <p class="note">{t(canWake ? "schedule.noteWake" : "schedule.note")}</p>

  {#snippet footer()}
    <button class="btn" onclick={() => (modal.schedule = false)}>{t("action.close")}</button>
    <button class="btn primary" disabled={!dirty} onclick={save}>{t("action.save")}</button>
  {/snippet}
</Modal>

<style>
  .hint,
  .empty,
  .note {
    margin: 0 0 12px;
    font-size: 13px;
    color: var(--text-2);
  }
  .note {
    margin-top: 12px;
    color: var(--text-3);
    font-size: 12px;
  }
  ul {
    list-style: none;
    margin: 0 0 12px;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 420px;
    overflow: auto;
  }
  li {
    padding: 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-active);
  }
  li.off .line:first-child > :not(.toggle) {
    opacity: 0.6;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .line.sub {
    margin-top: 8px;
    padding-inline-start: 48px;
    font-size: 13px;
  }
  .label,
  .unit,
  .left {
    font-size: 13px;
    color: var(--text-2);
  }
  .spacer {
    flex: 1;
  }
  .input {
    height: 32px;
    padding: 0 8px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg);
    color: var(--text);
    font: inherit;
  }
  .num {
    width: 72px;
  }
  .days {
    display: flex;
    gap: 4px;
  }
  .days button {
    min-width: 32px;
    height: 28px;
    padding: 0 6px;
    border-radius: 14px;
    background: var(--bg);
    color: var(--text-2);
    font-size: 12px;
    font-weight: 600;
  }
  .days button[aria-pressed="true"] {
    background: var(--accent);
    color: var(--on-accent);
  }
  .inline {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  input[type="range"] {
    width: 120px;
    accent-color: var(--accent);
  }
  .adds {
    display: flex;
    gap: 8px;
  }
</style>
