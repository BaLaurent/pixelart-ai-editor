<script lang="ts">
  /**
   * Horizontal splitter handle drawn on a dock panel's bottom edge.
   * Dragging it resizes `panel` against the next expanded panel (the filler
   * absorbs the change when it is the lower neighbour). Arrow keys nudge for
   * keyboard accessibility.
   */
  import {
    nextExpanded,
    fillerPanel,
    applyResize,
    type PanelKey,
  } from '$lib/store/layout.svelte.js';

  interface Props {
    /** The panel directly above this handle. */
    panel: PanelKey;
  }

  const { panel }: Props = $props();

  let dragging = $state(false);

  function slotHeight(key: PanelKey): number {
    const el = document.querySelector<HTMLElement>(`.sidebar-right [data-panel="${key}"]`);
    return el?.offsetHeight ?? 0;
  }

  function onPointerDown(e: PointerEvent): void {
    const belowKey = nextExpanded(panel);
    if (!belowKey) return;
    e.preventDefault();

    const belowIsFiller = belowKey === fillerPanel();
    const abovePx0 = slotHeight(panel);
    const belowPx0 = slotHeight(belowKey);
    const startY = e.clientY;
    dragging = true;

    const onMove = (ev: PointerEvent): void => {
      applyResize(panel, belowKey, belowIsFiller, abovePx0, belowPx0, ev.clientY - startY);
    };
    const onUp = (): void => {
      dragging = false;
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  }

  function onKeyDown(e: KeyboardEvent): void {
    const belowKey = nextExpanded(panel);
    if (!belowKey) return;
    let dir = 0;
    if (e.key === 'ArrowUp') dir = -1;
    else if (e.key === 'ArrowDown') dir = 1;
    else return;
    e.preventDefault();
    const step = (e.shiftKey ? 24 : 8) * dir;
    applyResize(
      panel,
      belowKey,
      belowKey === fillerPanel(),
      slotHeight(panel),
      slotHeight(belowKey),
      step,
    );
  }
</script>

<button
  type="button"
  class="dock-resizer"
  class:dragging
  aria-label="Resize panel"
  onpointerdown={onPointerDown}
  onkeydown={onKeyDown}
></button>

<style>
  .dock-resizer {
    flex: 0 0 6px;
    height: 6px;
    width: 100%;
    margin: -3px 0;
    padding: 0;
    border: 0;
    appearance: none;
    position: relative;
    z-index: 5;
    cursor: row-resize;
    background: transparent;
    touch-action: none;
  }

  /* The visible rule, highlighted on hover / drag. */
  .dock-resizer::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    top: 50%;
    height: 2px;
    transform: translateY(-50%);
    background: transparent;
    transition: background 0.1s ease;
  }

  .dock-resizer:hover::after,
  .dock-resizer.dragging::after {
    background: var(--focus-ring, #5b9dd9);
  }

  .dock-resizer:focus-visible {
    outline: 1px solid var(--focus-ring, #5b9dd9);
    outline-offset: -2px;
  }
</style>
