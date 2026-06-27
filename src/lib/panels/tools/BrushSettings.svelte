<script lang="ts">
  import type { BrushSettings, BrushPattern } from '$lib/tools/types.js';

  interface Props {
    settings: BrushSettings;
    onSettingsChange: (s: BrushSettings) => void;
  }

  const { settings, onSettingsChange }: Props = $props();

  const PATTERNS: Array<{ value: BrushPattern | null; label: string }> = [
    { value: null,          label: 'Solid' },
    { value: 'checkerboard', label: 'Checkerboard' },
    { value: 'dots',        label: 'Dots' },
    { value: 'horizontal',  label: 'Horizontal' },
    { value: 'vertical',    label: 'Vertical' },
    { value: 'diagonal',    label: 'Diagonal' },
  ];

  function update(patch: Partial<BrushSettings>): void {
    onSettingsChange({ ...settings, ...patch });
  }

  function onSizeInput(e: Event): void {
    update({ size: parseInt((e.target as HTMLInputElement).value, 10) });
  }

  function onPatternChange(e: Event): void {
    const v = (e.target as HTMLSelectElement).value;
    update({ pattern: v === '' ? null : (v as BrushPattern) });
  }

  function onDitheringChange(e: Event): void {
    update({ dithering: (e.target as HTMLInputElement).checked });
  }
</script>

<section class="brush-settings" aria-label="Brush settings">
  <label class="field">
    <span class="field-label">Size</span>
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
    <output class="field-value" aria-live="polite">{settings.size}px</output>
  </label>

  <label class="field">
    <span class="field-label">Pattern</span>
    <select
      value={settings.pattern ?? ''}
      onchange={onPatternChange}
      aria-label="Brush pattern"
    >
      {#each PATTERNS as p}
        <option value={p.value ?? ''}>{p.label}</option>
      {/each}
    </select>
  </label>

  <label class="field checkbox">
    <input
      type="checkbox"
      checked={settings.dithering}
      onchange={onDitheringChange}
      aria-label="Enable dithering"
    />
    <span class="field-label">Dithering</span>
  </label>
</section>

<style>
  .brush-settings {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 10px 8px;
    font-size: 12px;
    color: var(--panel-fg, #ccc);
    background: var(--panel-bg, #2a2a2a);
  }

  .field {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: nowrap;
  }

  .field.checkbox {
    flex-direction: row;
  }

  .field-label {
    min-width: 56px;
    font-size: 11px;
    color: var(--label-fg, #aaa);
    flex-shrink: 0;
  }

  .field-value {
    min-width: 30px;
    font-size: 11px;
    text-align: right;
    color: var(--value-fg, #ddd);
    flex-shrink: 0;
  }

  input[type='range'] {
    flex: 1;
    min-width: 60px;
    accent-color: var(--accent, #1a5fa8);
    cursor: pointer;
  }

  select {
    flex: 1;
    background: var(--input-bg, #333);
    color: var(--input-fg, #ddd);
    border: 1px solid var(--input-border, #555);
    border-radius: 3px;
    padding: 3px 5px;
    font-size: 11px;
    cursor: pointer;
  }

  select:focus {
    outline: 2px solid var(--focus-ring, #4a9fe8);
    outline-offset: 1px;
  }

  input[type='checkbox'] {
    width: 14px;
    height: 14px;
    accent-color: var(--accent, #1a5fa8);
    cursor: pointer;
    flex-shrink: 0;
  }
</style>
