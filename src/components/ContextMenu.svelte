<script lang="ts">
  ;
  import { menu, type MenuItem } from "../lib/state.svelte";

  let el = $state<HTMLDivElement>();
  let pos = $state({ x: 0, y: 0 });
  let sub = $state<{ items: MenuItem[]; x: number; y: number } | null>(null);

  // Keep the menu inside the window.
  $effect(() => {
    if (!menu.open || !el) return;
    // offsetWidth/Height ignore the opening animation's scale.
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    pos = {
      x: Math.max(8, Math.min(menu.x, window.innerWidth - w - 8)),
      y: Math.max(8, Math.min(menu.y, window.innerHeight - h - 8)),
    };
    sub = null;
  });

  function close() {
    menu.open = false;
    sub = null;
  }
  function run(it: MenuItem) {
    close();
    it.action?.();
  }
  function openSub(e: MouseEvent, it: MenuItem) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const h = (it.submenu?.length ?? 0) * 32 + 12;
    const fitsRight = r.right + 204 < window.innerWidth;
    const fitsLeft = r.left - 204 > 0;
    const x = !fitsRight ? r.left - 204 : r.right + 4;
    sub = { items: it.submenu ?? [], x, y: Math.min(r.top - 6, window.innerHeight - h - 8) };
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && close()} onblur={close} />

{#if menu.open}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="backdrop" onclick={close} oncontextmenu={(e) => { e.preventDefault(); close(); }}></div>
  <div class="menu" bind:this={el} style="left:{pos.x}px;top:{pos.y}px;max-height:calc(100vh - 16px);overflow:auto" role="menu">
    {#each menu.items as it}
      {#if it.separator}
        <div class="sep"></div>
      {:else if it.submenu}
        <button class="mi has-sub" onmouseenter={(e) => openSub(e, it)} onclick={(e) => openSub(e, it)}>
          {it.label}<span class="chev">›</span>
        </button>
      {:else if it.checked != null}
        <button
          class="mi"
          role="menuitemcheckbox"
          aria-checked={it.checked}
          onmouseenter={() => (sub = null)}
          onclick={() => run(it)}
          ><span class="check" aria-hidden="true">{it.checked ? "✓" : ""}</span><span class="ellipsis"><bdi>{it.label}</bdi></span></button
        >
      {:else}
        <button class="mi" class:danger={it.danger} onmouseenter={() => (sub = null)} onclick={() => run(it)}>{it.label}</button>
      {/if}
    {/each}
  </div>
  {#if sub}
    <div class="menu" style="left:{sub.x}px;top:{sub.y}px;max-height:60vh;overflow:auto" role="menu">
      {#each sub.items as it}
        {#if it.separator}
          <div class="sep"></div>
        {:else}
          <button
            class="mi"
            role={it.checked != null ? "menuitemradio" : "menuitem"}
            aria-checked={it.checked ?? undefined}
            onclick={() => run(it)}
            ><span class="check" aria-hidden="true">{it.checked ? "✓" : ""}</span><span class="ellipsis"><bdi>{it.label}</bdi></span></button
          >
        {/if}
      {/each}
    </div>
  {/if}
{/if}

<style>
  .check + .ellipsis {
    flex: 1;
    text-align: start;
  }
  .check {
    display: inline-block;
    width: 16px;
    flex-shrink: 0;
    color: var(--accent-text);
  }
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: var(--z-menu);
  }
  .menu {
    position: fixed;
    z-index: var(--z-menu);
    min-width: 200px;
    max-width: 280px;
    padding: 5px;
    border-radius: 10px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    box-shadow: var(--shadow);
    animation: pop 0.12s ease-out;
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.97);
    }
  }
  .mi {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    height: 30px;
    padding: 0 10px;
    border-radius: 6px;
    text-align: start;
    font-size: 13px;
  }
  .mi:hover,
  .mi:focus-visible {
    background: var(--accent);
    color: var(--on-accent);
    outline: none;
  }
  .mi.danger {
    color: var(--danger);
  }
  .mi.danger:hover {
    color: #fff;
    background: var(--coral-deep);
  }
  .chev {
    font-size: 16px;
    opacity: 0.6;
  }
  .sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--border);
  }
</style>
