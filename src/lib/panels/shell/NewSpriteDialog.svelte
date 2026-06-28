<script lang="ts">
  import type { ColorMode } from '$lib/contract';

  interface Props {
    open: boolean;
    onCreate: (width: number, height: number, mode: ColorMode) => void;
    onCancel: () => void;
  }

  let { open, onCreate, onCancel }: Props = $props();

  let width = $state(32);
  let height = $state(32);
  let mode = $state<ColorMode>('rgba');

  const PRESETS = [16, 32, 64, 128, 256];

  const valid = $derived(
    Number.isFinite(width) && Number.isFinite(height) &&
    width >= 1 && width <= 4096 && height >= 1 && height <= 4096,
  );

  function applyPreset(n: number): void { width = n; height = n; }

  function create(): void {
    if (!valid) return;
    onCreate(Math.round(width), Math.round(height), mode);
  }

  function onKey(e: KeyboardEvent): void {
    if (e.key === 'Escape') { e.preventDefault(); onCancel(); }
    else if (e.key === 'Enter') { e.preventDefault(); create(); }
  }
</script>

{#if open}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="backdrop"
    role="dialog"
    aria-modal="true"
    aria-label="New sprite"
    tabindex="-1"
    onkeydown={onKey}
  >
    <div class="dialog">
      <header class="dlg-head">New Sprite</header>

      <div class="dlg-body">
        <div class="presets">
          {#each PRESETS as p}
            <button
              class="preset"
              class:active={width === p && height === p}
              onclick={() => applyPreset(p)}
            >{p}</button>
          {/each}
        </div>

        <div class="row">
          <label class="field">
            <span>Width</span>
            <!-- svelte-ignore a11y_autofocus -->
            <input type="number" min="1" max="4096" bind:value={width} autofocus />
          </label>
          <label class="field">
            <span>Height</span>
            <input type="number" min="1" max="4096" bind:value={height} />
          </label>
        </div>

        <label class="field">
          <span>Color mode</span>
          <select bind:value={mode}>
            <option value="rgba">RGBA</option>
            <option value="indexed">Indexed</option>
          </select>
        </label>
      </div>

      <footer class="dlg-foot">
        <button class="btn" onclick={onCancel}>Cancel</button>
        <button class="btn primary" disabled={!valid} onclick={create}>Create</button>
      </footer>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.55);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 1200;
  }

  .dialog {
    width: 280px;
    background: var(--panel-bg, #26262b);
    border: 1px solid var(--border, #141417);
    border-radius: 6px;
    box-shadow: 0 12px 48px rgba(0, 0, 0, 0.5);
    overflow: hidden;
  }

  .dlg-head {
    height: var(--header-h, 27px);
    display: flex;
    align-items: center;
    padding: 0 12px;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text, #d2d2d7);
    background: linear-gradient(var(--header-bg-2, #3a3a42), var(--header-bg, #323239));
    border-bottom: 1px solid var(--border, #141417);
  }

  .dlg-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 14px;
  }

  .presets { display: flex; gap: 5px; }

  .preset {
    flex: 1;
    padding: 5px 0;
    font-size: 11px;
    font-family: var(--font-mono, monospace);
    color: var(--btn-fg, #d2d2d7);
    background: var(--btn-bg, #36363d);
    border: 1px solid var(--border-soft, #3b3b44);
    border-radius: 3px;
    cursor: pointer;
  }
  .preset:hover { background: var(--btn-hover, #43434c); }
  .preset.active {
    background: var(--accent-strong, #3471b0);
    border-color: var(--accent, #5293d6);
    color: #fff;
  }

  .row { display: flex; gap: 10px; }

  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
    font-size: 10px;
    color: var(--label-fg, #9a9aa2);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  .field input,
  .field select {
    background: var(--input-bg, #161619);
    color: var(--input-fg, #e6e6ea);
    border: 1px solid var(--input-border, #45454e);
    border-radius: 3px;
    padding: 5px 7px;
    font-size: 13px;
    font-family: var(--font-mono, monospace);
  }
  .field input:focus,
  .field select:focus {
    outline: 2px solid var(--focus-ring, #5b9dd9);
    outline-offset: -1px;
  }

  .dlg-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 14px;
    border-top: 1px solid var(--border, #141417);
    background: var(--bg-app, #1c1c1f);
  }

  .btn {
    padding: 6px 16px;
    font-size: 12px;
    color: var(--btn-fg, #d2d2d7);
    background: var(--btn-bg, #36363d);
    border: 1px solid var(--border-soft, #3b3b44);
    border-radius: 3px;
    cursor: pointer;
  }
  .btn:hover { background: var(--btn-hover, #43434c); }
  .btn.primary {
    background: var(--accent-strong, #3471b0);
    border-color: var(--accent, #5293d6);
    color: #fff;
  }
  .btn.primary:hover { background: var(--accent, #5293d6); }
  .btn:disabled { opacity: 0.45; cursor: default; }
</style>
