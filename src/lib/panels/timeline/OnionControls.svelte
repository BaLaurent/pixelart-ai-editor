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
    padding: 5px 8px;
    border-top: 1px solid #2e2e2e;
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

  .section-label {
    font-size: 10px;
    color: #666;
    text-transform: uppercase;
    letter-spacing: 0.5px;
  }

  .onion-fields {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 5px;
    padding-left: 2px;
  }

  .field-row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
  }

  .field-name {
    color: #555;
    min-width: 40px;
  }

  .onion-num {
    width: 40px;
    background: #111;
    color: #ccc;
    border: 1px solid #3a3a3a;
    border-radius: 2px;
    padding: 1px 4px;
    font-size: 11px;
    text-align: center;
    appearance: textfield;
  }
  .onion-num::-webkit-inner-spin-button,
  .onion-num::-webkit-outer-spin-button { appearance: none; }

  .onion-opacity {
    flex: 1;
    accent-color: #4a90d9;
    min-width: 0;
  }

  .opacity-pct {
    color: #555;
    font-size: 10px;
    min-width: 32px;
    text-align: right;
  }
</style>
