<script lang="ts">
  import type { Color } from '$lib/contract';
  import { parseColor } from '$lib/color/convert';

  // ---------------------------------------------------------------------------
  // Props
  // ---------------------------------------------------------------------------

  type Props = {
    /** Up to 16 recent colors, most-recent first, in `#rrggbbaa` format. */
    recents: Color[];
    /** Called when the user clicks a swatch. The parent is responsible for
     *  calling `pushRecent` and updating the `recents` prop. */
    onColorPick: (color: Color) => void;
  };

  let { recents, onColorPick }: Props = $props();

  function swatchStyle(c: Color): string {
    const rgba = parseColor(c);
    if (!rgba) return 'background:#888;';
    return `background:rgba(${rgba.r},${rgba.g},${rgba.b},${rgba.a / 255});`;
  }
</script>

<div class="recent-colors" aria-label="Recent colors">
  {#if recents.length === 0}
    <span class="empty">No recent colors</span>
  {:else}
    {#each recents as color, i}
      <button
        class="swatch"
        aria-label={`Recent color ${i + 1}: ${color}`}
        title={color}
        style={swatchStyle(color)}
        onclick={() => onColorPick(color)}
      ></button>
    {/each}
  {/if}
</div>

<style>
  .recent-colors {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
    padding: 6px;
    background: var(--panel-bg, #2a2a2a);
  }

  .swatch {
    width: 18px;
    height: 18px;
    border: 1px solid rgba(255, 255, 255, 0.15);
    border-radius: 3px;
    cursor: pointer;
    padding: 0;
    /* Checkerboard behind alpha */
    background-image: linear-gradient(45deg, #555 25%, transparent 25%),
                      linear-gradient(-45deg, #555 25%, transparent 25%),
                      linear-gradient(45deg, transparent 75%, #555 75%),
                      linear-gradient(-45deg, transparent 75%, #555 75%);
    background-size: 6px 6px;
    background-position: 0 0, 0 3px, 3px -3px, -3px 0px;
    position: relative;
  }

  .swatch::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: inherit;
  }

  .swatch:hover {
    border-color: rgba(255, 255, 255, 0.5);
  }

  .empty {
    font-size: 11px;
    color: var(--panel-fg-dim, #888);
  }
</style>
