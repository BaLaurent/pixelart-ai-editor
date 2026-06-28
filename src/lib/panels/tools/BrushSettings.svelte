<script lang="ts">
  import type { BrushSettings, BrushPattern } from '$lib/tools/types.js';
  import { PATTERN_ICONS } from './patternIcons.js';

  interface Props {
    settings: BrushSettings;
    onSettingsChange: (s: BrushSettings) => void;
  }

  const { settings, onSettingsChange }: Props = $props();

  const PATTERNS: Array<{ value: BrushPattern | null; label: string; icon: string }> = [
    { value: null,           label: 'Solid',        icon: PATTERN_ICONS.solid },
    { value: 'checkerboard', label: 'Checkerboard', icon: PATTERN_ICONS.checkerboard },
    { value: 'dots',         label: 'Dots',         icon: PATTERN_ICONS.dots },
    { value: 'horizontal',   label: 'Horizontal',   icon: PATTERN_ICONS.horizontal },
    { value: 'vertical',     label: 'Vertical',     icon: PATTERN_ICONS.vertical },
    { value: 'diagonal_down', label: 'Diagonal ↘',  icon: PATTERN_ICONS.diagonal_down },
    { value: 'diagonal_up',   label: 'Diagonal ↗',  icon: PATTERN_ICONS.diagonal_up },
  ];

  function update(patch: Partial<BrushSettings>): void {
    onSettingsChange({ ...settings, ...patch });
  }

  function onSizeInput(e: Event): void {
    update({ size: parseInt((e.target as HTMLInputElement).value, 10) });
  }

  function selectPattern(value: BrushPattern | null): void {
    update({ pattern: value });
  }

  function onDitheringChange(e: Event): void {
    update({ dithering: (e.target as HTMLInputElement).checked });
  }

  function onInvertChange(e: Event): void {
    update({ invert: (e.target as HTMLInputElement).checked });
  }
</script>

<section class="brush-settings" aria-label="Tool options">
  <div class="opt-head">Tool Options</div>

  <div class="opt-body">
    <label class="field stacked">
      <span class="field-row">
        <span class="field-label">Size</span>
        <output class="field-value" aria-live="polite">{settings.size}px</output>
      </span>
      <input
        type="range"
        min="1"
        max="64"
        step="1"
        value={settings.size}
        oninput={onSizeInput}
        aria-label="Brush size"
        aria-valuemin={1}
        aria-valuemax={64}
        aria-valuenow={settings.size}
      />
    </label>

    <div class="field stacked">
      <span class="field-label">Pattern</span>
      <div class="pattern-grid" role="group" aria-label="Brush pattern">
        {#each PATTERNS as p}
          <button
            type="button"
            class="pattern-btn"
            class:active={(settings.pattern ?? null) === p.value}
            aria-pressed={(settings.pattern ?? null) === p.value}
            aria-label={p.label}
            title={p.label}
            onclick={() => selectPattern(p.value)}
          >
            <span class="pattern-icon" aria-hidden="true">{@html p.icon}</span>
          </button>
        {/each}
      </div>
    </div>

    <label class="field checkbox">
      <input
        type="checkbox"
        checked={settings.dithering}
        onchange={onDitheringChange}
        aria-label="Enable dithering"
      />
      <span class="field-label">Dithering</span>
    </label>

    <label class="field checkbox">
      <input
        type="checkbox"
        checked={settings.invert}
        onchange={onInvertChange}
        aria-label="Invert pattern"
      />
      <span class="field-label">Invert pattern</span>
    </label>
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

  .field { display: flex; gap: 6px; }
  .field.stacked { flex-direction: column; align-items: stretch; gap: 4px; }
  .field.checkbox { flex-direction: row; align-items: center; }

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

  input[type='range'] {
    width: 100%;
    accent-color: var(--accent, #5293d6);
    cursor: pointer;
  }

  .pattern-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
  }

  .pattern-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 4px;
    background: transparent;
    color: var(--toolbar-fg, #c4c4cb);
    cursor: pointer;
    transition: background 0.1s, border-color 0.1s, color 0.1s;
  }

  .pattern-btn:hover {
    background: var(--toolbar-hover, #31313a);
    border-color: var(--toolbar-hover-border, #45454e);
    color: var(--text, #d2d2d7);
  }

  .pattern-btn:focus-visible {
    outline: 2px solid var(--focus-ring, #5b9dd9);
    outline-offset: 1px;
  }

  .pattern-btn.active {
    background: var(--toolbar-active-bg, #3471b0);
    border-color: var(--toolbar-active-border, #5b9dd9);
    color: #fff;
  }

  .pattern-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
  }
  .pattern-icon :global(svg) { display: block; }

  input[type='checkbox'] {
    width: 14px;
    height: 14px;
    accent-color: var(--accent, #5293d6);
    cursor: pointer;
    flex-shrink: 0;
  }
</style>
