<script lang="ts">
  import type { OnionSettings } from './types.js';

  interface Props {
    settings: OnionSettings;
    /** Called whenever any onion setting changes. */
    onChange: (settings: OnionSettings) => void;
  }

  let { settings, onChange }: Props = $props();

  function patch(delta: Partial<OnionSettings>) {
    onChange({ ...settings, ...delta });
  }
</script>

<div class="onion-controls" role="group" aria-label="Onion skin controls">
  <div class="onion-header">
    <label class="toggle-label">
      <input
        type="checkbox"
        checked={settings.enabled}
        onchange={(e) => patch({ enabled: (e.target as HTMLInputElement).checked })}
        aria-label="Enable onion skin"
      />
      <span class="section-label">Onion</span>
    </label>
  </div>

  {#if settings.enabled}
    <div class="onion-fields">
      <label class="field-row">
        <span class="field-name">Prev</span>
        <input
          type="number"
          class="onion-num"
          value={settings.prevFrames}
          min="0"
          max="8"
          aria-label="Previous frames"
          onchange={(e) => patch({ prevFrames: Number((e.target as HTMLInputElement).value) })}
        />
      </label>

      <label class="field-row">
        <span class="field-name">Next</span>
        <input
          type="number"
          class="onion-num"
          value={settings.nextFrames}
          min="0"
          max="8"
          aria-label="Next frames"
          onchange={(e) => patch({ nextFrames: Number((e.target as HTMLInputElement).value) })}
        />
      </label>

      <label class="field-row">
        <span class="field-name">Opacity</span>
        <input
          type="range"
          class="onion-opacity"
          value={settings.opacity}
          min="0"
          max="1"
          step="0.05"
          aria-label="Onion opacity"
          oninput={(e) => patch({ opacity: Number((e.target as HTMLInputElement).value) })}
        />
        <span class="opacity-pct">{Math.round(settings.opacity * 100)}%</span>
      </label>
    </div>
  {/if}
</div>

<style>
  .onion-controls {
    padding: 6px 8px;
    border-left: 1px solid var(--border-soft, #3b3b44);
    min-width: 160px;
  }

  .onion-header { display: flex; align-items: center; }

  .toggle-label {
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    user-select: none;
  }

  .toggle-label input[type="checkbox"] {
    accent-color: var(--accent, #5293d6);
    cursor: pointer;
  }

  .section-label {
    font-size: 10px;
    font-weight: 700;
    color: var(--text-muted, #8a8a93);
    text-transform: uppercase;
    letter-spacing: 0.09em;
  }

  .onion-fields {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 6px;
    padding-left: 2px;
  }

  .field-row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
  }

  .field-name {
    color: var(--text-muted, #8a8a93);
    min-width: 40px;
  }

  .onion-num {
    width: 40px;
    background: var(--input-bg, #161619);
    color: var(--input-fg, #e6e6ea);
    border: 1px solid var(--input-border, #45454e);
    border-radius: 2px;
    padding: 1px 4px;
    font-size: 11px;
    font-family: var(--font-mono, monospace);
    text-align: center;
    appearance: textfield;
  }
  .onion-num::-webkit-inner-spin-button,
  .onion-num::-webkit-outer-spin-button { appearance: none; }
  .onion-num:focus { outline: none; border-color: var(--focus-ring, #5b9dd9); }

  .onion-opacity {
    flex: 1;
    accent-color: var(--accent, #5293d6);
    min-width: 0;
  }

  .opacity-pct {
    color: var(--text-muted, #8a8a93);
    font-family: var(--font-mono, monospace);
    font-size: 10px;
    min-width: 32px;
    text-align: right;
  }
</style>
