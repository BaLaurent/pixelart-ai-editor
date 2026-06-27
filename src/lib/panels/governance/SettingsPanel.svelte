<script lang="ts">
  // TASK-270 — Governance settings: port mode, autosave interval,
  //            feedback verbosity, default onion-skin, history limit.

  import { untrack } from 'svelte';
  import type { GovernanceSettings, PortMode, FeedbackVerbosity } from './types.js';

  interface Props {
    /** Current settings to display. */
    settings: GovernanceSettings;
    /** Called immediately on every field change with the full updated DTO. */
    onSettingsChange: (s: GovernanceSettings) => void;
  }

  let { settings, onSettingsChange }: Props = $props();

  // Local working copy; initialized once from props.
  let local = $state<GovernanceSettings>(untrack(() => ({ ...settings })));

  function emit(): void {
    onSettingsChange({ ...local });
  }
</script>

<section class="settings-panel" aria-label="Governance Settings">
  <h3 class="sp-title">Settings</h3>

  <div class="field-group">
    <!-- Port mode -->
    <div class="field-row">
      <label class="sp-label" for="sp-port-mode">Port Mode</label>
      <select
        id="sp-port-mode"
        class="sp-select"
        onchange={(e) => {
          local.port_mode = (e.currentTarget as HTMLSelectElement).value as PortMode;
          emit();
        }}
      >
        <option value="random" selected={local.port_mode === 'random'}>Random (ephemeral)</option>
        <option value="fixed" selected={local.port_mode === 'fixed'}>Fixed</option>
      </select>
    </div>

    <!-- Fixed port number -->
    <div class="field-row" class:field-row--disabled={local.port_mode !== 'fixed'}>
      <label class="sp-label" for="sp-port-fixed">Fixed Port</label>
      <input
        id="sp-port-fixed"
        type="number"
        class="sp-input sp-input--num"
        min="1024"
        max="65535"
        disabled={local.port_mode !== 'fixed'}
        value={local.port_fixed}
        onchange={(e) => {
          local.port_fixed = parseInt((e.currentTarget as HTMLInputElement).value, 10);
          emit();
        }}
      />
    </div>

    <!-- Autosave interval -->
    <div class="field-row">
      <label class="sp-label" for="sp-autosave">Autosave Interval (ms)</label>
      <input
        id="sp-autosave"
        type="number"
        class="sp-input sp-input--num"
        min="0"
        step="1000"
        value={local.autosave_interval_ms}
        onchange={(e) => {
          local.autosave_interval_ms = parseInt((e.currentTarget as HTMLInputElement).value, 10);
          emit();
        }}
      />
    </div>

    <!-- Feedback verbosity -->
    <div class="field-row">
      <label class="sp-label" for="sp-verbosity">Feedback Verbosity</label>
      <select
        id="sp-verbosity"
        class="sp-select"
        onchange={(e) => {
          local.feedback_verbosity = (e.currentTarget as HTMLSelectElement)
            .value as FeedbackVerbosity;
          emit();
        }}
      >
        <option value="region" selected={local.feedback_verbosity === 'region'}>
          Region (bounding box)
        </option>
        <option value="full" selected={local.feedback_verbosity === 'full'}>
          Full (entire canvas)
        </option>
        <option value="diff" selected={local.feedback_verbosity === 'diff'}>
          Diff (changed pixels only)
        </option>
      </select>
    </div>

    <!-- Default onion-skin -->
    <div class="field-row field-row--check">
      <input
        id="sp-onion"
        type="checkbox"
        class="sp-checkbox"
        checked={local.default_onion_skin}
        onchange={(e) => {
          local.default_onion_skin = (e.currentTarget as HTMLInputElement).checked;
          emit();
        }}
      />
      <label class="sp-label sp-label--check" for="sp-onion">Default Onion Skin</label>
    </div>

    <!-- History limit -->
    <div class="field-row">
      <label class="sp-label" for="sp-history">History Limit</label>
      <input
        id="sp-history"
        type="number"
        class="sp-input sp-input--num"
        min="1"
        max="10000"
        value={local.history_limit}
        onchange={(e) => {
          local.history_limit = parseInt((e.currentTarget as HTMLInputElement).value, 10);
          emit();
        }}
      />
    </div>
  </div>
</section>

<style>
  .settings-panel {
    padding: 0.75rem 1rem;
    background: #1a1a2e;
    border: 1px solid #2d2d4e;
    border-radius: 6px;
    color: #e0e0f0;
    font-family: inherit;
    font-size: 0.875rem;
  }

  .sp-title {
    margin: 0 0 0.75rem;
    font-size: 0.95rem;
    font-weight: 600;
    color: #c0c0e0;
  }

  .field-group {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .field-row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }

  .field-row--check {
    flex-direction: row-reverse;
    justify-content: flex-end;
    gap: 0.5rem;
  }

  .field-row--disabled {
    opacity: 0.45;
    pointer-events: none;
  }

  .sp-label {
    font-size: 0.82rem;
    color: #9090b0;
    white-space: nowrap;
    min-width: 11rem;
  }

  .sp-label--check {
    min-width: unset;
    cursor: pointer;
  }

  .sp-select {
    background: #1e1e36;
    border: 1px solid #3a3a6a;
    border-radius: 4px;
    color: #e0e0f0;
    padding: 0.25em 0.5em;
    font-size: 0.82rem;
    cursor: pointer;
    flex: 1;
    max-width: 18rem;
  }

  .sp-input {
    background: #1e1e36;
    border: 1px solid #3a3a6a;
    border-radius: 4px;
    color: #e0e0f0;
    padding: 0.25em 0.5em;
    font-size: 0.82rem;
  }

  .sp-input--num {
    width: 6rem;
  }

  .sp-checkbox {
    width: 1rem;
    height: 1rem;
    cursor: pointer;
    accent-color: #4a7aff;
  }
</style>
