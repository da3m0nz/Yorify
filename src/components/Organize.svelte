<script lang="ts">
  import { api, type Move } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { library, modal, player, toast } from "../lib/state.svelte";
  import Modal from "./Modal.svelte";

  let { ids }: { ids: number[] } = $props();

  const PRESETS = [
    "{albumartist}/{album}/{track} {title}",
    "{albumartist}/{year} - {album}/{disc}-{track} {title}",
    "{artist}/{album}/{track} - {title}",
    "{genre}/{albumartist}/{album}/{track} {title}",
  ];

  let pattern = $state(localStorage.getItem("organizePattern") || PRESETS[0]);
  let plan = $state<Move[] | null>(null);
  let busy = $state(false);
  let timer: ReturnType<typeof setTimeout>;

  // Preview a moment after typing stops.
  $effect(() => {
    const p = pattern;
    clearTimeout(timer);
    timer = setTimeout(() => {
      api.organizePreview(ids, p).then((m) => {
        if (p === pattern) plan = m;
      });
    }, 250);
    return () => clearTimeout(timer);
  });

  const moves = $derived(plan?.filter((m) => m.status === "move") ?? []);
  const conflicts = $derived(plan?.filter((m) => m.status === "conflict").length ?? 0);
  const skipped = $derived(plan?.filter((m) => m.status === "skip").length ?? 0);

  /** The part of a path that changes, so long library paths don't crowd the list. */
  function tail(from: string, to: string): [string, string] {
    let i = 0;
    while (i < from.length && i < to.length && from[i] === to[i]) i++;
    const cut = Math.max(from.lastIndexOf("/", i - 1), from.lastIndexOf("\\", i - 1)) + 1;
    return [from.slice(cut), to.slice(cut)];
  }

  async function apply() {
    busy = true;
    localStorage.setItem("organizePattern", pattern);
    try {
      const r = await api.organizeApply(ids, pattern);
      toast(t("organize.done", { n: r.moved }));
      if (r.failed.length) toast(t("organize.failed", { n: r.failed.length, why: r.failed[0][1] }));
      library.version++;
      if (player.track) {
        const [fresh] = await api.tracks([player.track.id]);
        if (fresh) player.track = fresh;
      }
      modal.organize = null;
    } finally {
      busy = false;
    }
  }
</script>

<Modal title={t("organize.title")} wide onclose={() => (modal.organize = null)}>
  <label class="field">
    <span>{t("organize.pattern")}</span>
    <input class="input" bind:value={pattern} list="organize-presets" dir="ltr" spellcheck="false" />
    <datalist id="organize-presets">
      {#each PRESETS as p}<option value={p}></option>{/each}
    </datalist>
  </label>
  <p class="hint">{t("organize.tokens")}</p>

  <div class="summary" role="status">
    {#if plan === null}
      <p>…</p>
    {:else}
      <p>{moves.length ? t("organize.moves", { n: moves.length }) : t("organize.nothing")}</p>
      {#if conflicts}<p class="hint">{t("organize.conflicts", { n: conflicts })}</p>{/if}
      {#if skipped}<p class="hint">{t("organize.skipped", { n: skipped })}</p>{/if}
    {/if}
  </div>

  {#if moves.length}
    <ul class="moves" dir="ltr">
      {#each moves.slice(0, 200) as m (m.id)}
        {@const [a, b] = tail(m.from, m.to)}
        <li>
          <span class="from ellipsis" title={m.from}><bdi>{a}</bdi></span>
          <span class="arrow" aria-hidden="true">→</span>
          <span class="to ellipsis" title={m.to}><bdi>{b}</bdi></span>
        </li>
      {/each}
    </ul>
  {/if}
  <p class="hint">{t("organize.note")}</p>

  {#snippet footer()}
    <button class="btn" onclick={() => (modal.organize = null)}>{t("action.cancel")}</button>
    <button class="btn primary" disabled={busy || !moves.length} onclick={apply}>{t("organize.apply")}</button>
  {/snippet}
</Modal>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 13px;
    color: var(--text-2);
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
    margin: 8px 0 0;
    font-size: 13px;
    color: var(--text-2);
  }
  .summary {
    margin-top: 16px;
  }
  .summary p {
    margin: 0 0 4px;
  }
  .moves {
    list-style: none;
    margin: 8px 0 0;
    padding: 8px 12px;
    max-height: 260px;
    overflow: auto;
    border-radius: var(--radius-sm);
    background: var(--bg-active);
    font-size: 12px;
  }
  .moves li {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    gap: 8px;
    padding: 4px 0;
  }
  .from {
    color: var(--text-2);
  }
  .arrow {
    color: var(--text-3);
  }
</style>
