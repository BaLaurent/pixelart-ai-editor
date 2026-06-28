<script lang="ts">
  import type { TransformOp } from '$lib/contract';

  interface Props {
    /** Whether a selection is currently active (controls available). */
    active: boolean;
    /** Current selection bounding-box width in canvas pixels (0 when none). */
    width: number;
    /** Current selection bounding-box height in canvas pixels (0 when none). */
    height: number;
    /** Apply a flip / rotate to the active selection. */
    onTransform: (op: TransformOp) => void;
    /** Resample the active selection to `width`×`height` (anchored at its top-left). */
    onScale: (width: number, height: number) => void;
    /** Whether integer-factor (pixel-perfect) snapping is enabled. */
    integerSnap: boolean;
    /** Toggle integer-factor snapping. */
    onIntegerSnapChange: (value: boolean) => void;
  }

  const { active, width, height, onTransform, onScale, integerSnap, onIntegerSnapChange }: Props = $props();

  const FLIPS: Array<{ op: TransformOp; label: string; glyph: string }> = [
    { op: 'flip_h', label: 'Flip Horizontal', glyph: '↔' },
    { op: 'flip_v', label: 'Flip Vertical', glyph: '↕' },
  ];

  const ROTATES: Array<{ op: TransformOp; label: string; glyph: string }> = [
    { op: 'rotate_ccw', label: 'Rotate 90° counter-clockwise', glyph: '↺' },
    { op: 'rotate_cw', label: 'Rotate 90° clockwise', glyph: '↻' },
    { op: 'rotate_180', label: 'Rotate 180°', glyph: '⤧' },
  ];

  // Editable scale fields, re-seeded whenever the live selection size changes
  // (e.g. after a commit) so they always reflect the current bbox.
  let scaleW = $state(0);
  let scaleH = $state(0);
  $effect(() => {
    scaleW = width;
    scaleH = height;
  });

  const scaleDirty = $derived(
    Math.max(1, Math.round(scaleW)) !== width || Math.max(1, Math.round(scaleH)) !== height,
  );

  function applyScale(): void {
    const w = Math.max(1, Math.round(scaleW));
    const h = Math.max(1, Math.round(scaleH));
    onScale(w, h);
  }

  function onScaleKey(e: KeyboardEvent): void {
    if (e.key === 'Enter') {
      e.preventDefault();
      applyScale();
    }
  }
</script>

<section class="brush-settings" aria-label="Transform">
  <div class="opt-head">Transform</div>

  <div class="opt-body">
    {#if !active}
      <p class="opt-empty">Select a region to transform it.</p>
    {:else}
      <div class="field stacked">
        <span class="field-label">Flip</span>
        <div class="xform-row" role="group" aria-label="Flip">
          {#each FLIPS as f}
            <button
              type="button"
              class="xform-btn"
              aria-label={f.label}
              title={f.label}
              onclick={() => onTransform(f.op)}
            >
              <span class="xform-glyph" aria-hidden="true">{f.glyph}</span>
            </button>
          {/each}
        </div>
      </div>

      <div class="field stacked">
        <span class="field-label">Rotate</span>
        <div class="xform-row" role="group" aria-label="Rotate">
          {#each ROTATES as r}
            <button
              type="button"
              class="xform-btn"
              aria-label={r.label}
              title={r.label}
              onclick={() => onTransform(r.op)}
            >
              <span class="xform-glyph" aria-hidden="true">{r.glyph}</span>
            </button>
          {/each}
        </div>
      </div>

      <div class="field stacked">
        <span class="field-row">
          <span class="field-label">Scale</span>
          <output class="field-value" aria-live="polite">{width}×{height}</output>
        </span>
        <div class="scale-row">
          <label class="scale-field">
            <span class="scale-cap">W</span>
            <input
              type="number"
              min="1"
              bind:value={scaleW}
              onkeydown={onScaleKey}
              aria-label="Scale width in pixels"
            />
          </label>
          <label class="scale-field">
            <span class="scale-cap">H</span>
            <input
              type="number"
              min="1"
              bind:value={scaleH}
              onkeydown={onScaleKey}
              aria-label="Scale height in pixels"
            />
          </label>
          <button
            type="button"
            class="apply-btn"
            disabled={!scaleDirty}
            onclick={applyScale}
          >
            Apply
          </button>
        </div>
        <label class="snap-row">
          <input
            type="checkbox"
            checked={integerSnap}
            onchange={(e) => onIntegerSnapChange((e.target as HTMLInputElement).checked)}
            aria-label="Pixel-perfect (integer) scaling"
          />
          <span class="scale-cap">Pixel-perfect (integer factors)</span>
        </label>
        <p class="opt-empty">Drag the handles on the canvas; hold Shift to keep the ratio.</p>
      </div>
    {/if}
  </div>
</section>

<style>
  .brush-settings {
    display: flex;
    flex-direction: column;
    color: var(--panel-fg, #d2d2d7);
    background: var(--panel-bg, #26262b);
    border-top: 1px solid var(--border, #141417);
  }

  .opt-head {
    height: var(--header-h, 27px);
    display: flex;
    align-items: center;
    padding: 0 8px;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--text-muted, #8a8a93);
    background: linear-gradient(var(--header-bg-2, #3a3a42), var(--header-bg, #323239));
    border-bottom: 1px solid var(--border, #141417);
  }

  .opt-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 9px 8px;
  }

  .opt-empty {
    margin: 0;
    padding: 2px 0;
    font-size: 11px;
    color: var(--text-muted, #8a8a93);
  }

  .field { display: flex; gap: 6px; }
  .field.stacked { flex-direction: column; align-items: stretch; gap: 4px; }

  .field-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .field-label {
    font-size: 10px;
    color: var(--label-fg, #9a9aa2);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .field-value {
    font-size: 11px;
    color: var(--value-fg, #e2e2e6);
    font-family: var(--font-mono, monospace);
  }

  .xform-row {
    display: flex;
    gap: 2px;
  }

  .xform-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 34px;
    height: 30px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 4px;
    background: var(--toolbar-hover, #31313a);
    color: var(--toolbar-fg, #c4c4cb);
    cursor: pointer;
    transition: background 0.1s, border-color 0.1s, color 0.1s;
  }

  .xform-btn:hover {
    border-color: var(--accent, #5293d6);
    color: var(--text, #d2d2d7);
  }

  .xform-btn:focus-visible {
    outline: 2px solid var(--focus-ring, #5b9dd9);
    outline-offset: 1px;
  }

  .xform-glyph {
    font-size: 16px;
    line-height: 1;
  }

  .scale-row {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .scale-field {
    display: flex;
    align-items: center;
    gap: 3px;
    flex: 1;
  }

  .scale-cap {
    font-size: 10px;
    color: var(--label-fg, #9a9aa2);
  }

  .scale-field input {
    width: 100%;
    min-width: 0;
    padding: 2px 4px;
    font-size: 11px;
    font-family: var(--font-mono, monospace);
    color: var(--value-fg, #e2e2e6);
    background: var(--input-bg, #1c1c20);
    border: 1px solid var(--toolbar-hover-border, #45454e);
    border-radius: 3px;
  }

  .scale-field input:focus-visible {
    outline: none;
    border-color: var(--accent, #5293d6);
  }

  .apply-btn {
    padding: 3px 9px;
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: #fff;
    background: var(--toolbar-active-bg, #3471b0);
    border: 1px solid var(--toolbar-active-border, #5b9dd9);
    border-radius: 4px;
    cursor: pointer;
    transition: background 0.1s, border-color 0.1s, opacity 0.1s;
  }

  .apply-btn:hover:not(:disabled) {
    background: var(--accent, #5293d6);
  }

  .apply-btn:disabled {
    cursor: not-allowed;
    opacity: 0.4;
  }

  .apply-btn:focus-visible {
    outline: 2px solid var(--focus-ring, #5b9dd9);
    outline-offset: 1px;
  }

  .snap-row {
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
  }

  .snap-row input[type='checkbox'] {
    width: 14px;
    height: 14px;
    accent-color: var(--accent, #5293d6);
    cursor: pointer;
    flex-shrink: 0;
  }
</style>
