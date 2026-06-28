<script lang="ts">
  import type { Color, ColorMode, Command, PaletteInfo } from '$lib/contract';
  import {
    formatColor,
    parseColor,
    quadToRgba,
    rgbaToQuad,
    indexToHexColor,
  } from '$lib/color/convert';
  import {
    reorderPalette,
    buildReorderMapping,
    buildSetPaletteCmd,
    buildSetColorIndexCmd,
    buildRemapPaletteCmd,
    buildFileIntent,
    generatePiecewiseGradient,
  } from './palette-ops';
  import type { FileIntent } from './types';

  // ---------------------------------------------------------------------------
  // Props
  // ---------------------------------------------------------------------------

  type Props = {
    palette: PaletteInfo;
    colorMode: ColorMode;
    /** Active palette index in indexed mode (used to highlight the active swatch). */
    activeIndex?: number | undefined;
    /** The current foreground color (hex string); used by "Add" to add the active color. */
    activeColor?: Color;
    onCommand: (cmd: Command) => void;
    onFileIntent: (intent: FileIntent) => void;
    /** Emitted when a swatch is clicked to pick that color. */
    onColorPick: (color: Color) => void;
  };

  let {
    palette,
    colorMode,
    activeIndex = 0,
    activeColor = '#000000ff',
    onCommand,
    onFileIntent,
    onColorPick,
  }: Props = $props();

  // ---------------------------------------------------------------------------
  // Internal UI state
  // ---------------------------------------------------------------------------

  /** Index being edited (hex input visible). -1 = none. */
  let editingIndex = $state(-1);
  /** Current value of the hex edit input (updated via oninput on the field). */
  let editHex = $state('');

  /** Remap mode: show index-to-index reassignment UI. */
  let remapMode = $state(false);
  /**
   * In remap mode, `remapTargets[i]` is the target new index for old slot i.
   * Initialized to identity mapping when entering remap mode.
   */
  let remapTargets = $state<number[]>([]);

  /**
   * Gradient mode: user selects up to 3 stops (A, B, C) to generate a
   * piecewise gradient filling the entire palette.
   * -1 = current active color; >=0 = palette slot index; null = stop unused.
   */
  let gradientMode = $state(false);
  let gradientStopA = $state(-1);
  let gradientStopB = $state(0);
  let gradientStopC = $state<number | null>(null);

  // ---------------------------------------------------------------------------
  // Swatch click: pick color
  // ---------------------------------------------------------------------------

  function onSwatchClick(index: number) {
    if (editingIndex !== -1) return;

    onColorPick(
      colorMode === 'indexed'
        ? String(index)
        : indexToHexColor(index, palette.colors),
    );
  }

  // ---------------------------------------------------------------------------
  // Edit a swatch (double-click → hex text input)
  // ---------------------------------------------------------------------------

  function startEdit(index: number) {
    editingIndex = index;
    editHex = indexToHexColor(index, palette.colors);
  }

  function commitEdit() {
    const idx = editingIndex;
    if (idx < 0) return;
    editingIndex = -1;

    const rgba = parseColor(editHex);
    if (!rgba) return;

    const newColors = palette.colors.map((q, i) =>
      i === idx ? rgbaToQuad(rgba) : q,
    ) as [number, number, number, number][];

    onCommand(buildSetPaletteCmd(palette, newColors));

    if (colorMode === 'indexed') {
      onCommand(buildSetColorIndexCmd(idx, formatColor(rgba)));
    }
  }

  function cancelEdit() {
    editingIndex = -1;
  }

  // ---------------------------------------------------------------------------
  // Reorder: move up / move down
  // ---------------------------------------------------------------------------

  function moveUp(index: number) {
    if (index === 0) return;
    const newColors = reorderPalette(palette.colors, index, index - 1);
    onCommand(buildSetPaletteCmd(palette, newColors));
    onCommand(buildRemapPaletteCmd(buildReorderMapping(palette.colors.length, index, index - 1)));
  }

  function moveDown(index: number) {
    if (index >= palette.colors.length - 1) return;
    const newColors = reorderPalette(palette.colors, index, index + 1);
    onCommand(buildSetPaletteCmd(palette, newColors));
    onCommand(buildRemapPaletteCmd(buildReorderMapping(palette.colors.length, index, index + 1)));
  }

  // ---------------------------------------------------------------------------
  // Remap mode
  // ---------------------------------------------------------------------------

  function enterRemapMode() {
    remapTargets = palette.colors.map((_, i) => i);
    remapMode = true;
  }

  function commitRemap() {
    onCommand(buildRemapPaletteCmd(remapTargets));
    remapMode = false;
  }

  function cancelRemap() {
    remapMode = false;
  }

  // ---------------------------------------------------------------------------
  // Add / remove swatches
  // ---------------------------------------------------------------------------

  function addColor() {
    // Add the current active color (not hardcoded black).
    const parsed = parseColor(activeColor);
    const quad: [number, number, number, number] = parsed
      ? [parsed.r, parsed.g, parsed.b, parsed.a]
      : [0, 0, 0, 255];
    onCommand(buildSetPaletteCmd(
      palette,
      [...palette.colors, quad] as [number, number, number, number][],
    ));
  }

  function removeColor(index: number) {
    // No minimum guard — allow deleting down to an empty palette.
    onCommand(buildSetPaletteCmd(
      palette,
      palette.colors.filter((_, i) => i !== index) as [number, number, number, number][],
    ));
  }

  // ---------------------------------------------------------------------------
  // Import / export
  // ---------------------------------------------------------------------------

  function emitImport(format: 'pal' | 'gpl' | 'ase' | 'png') {
    onFileIntent(buildFileIntent('import_palette', format));
  }

  function emitExport(format: 'pal' | 'gpl' | 'ase' | 'png') {
    onFileIntent(buildFileIntent('export_palette', format));
  }

  // ---------------------------------------------------------------------------
  // Gradient mode — N-stop piecewise generator
  // ---------------------------------------------------------------------------

  function enterGradientMode() {
    gradientStopA = -1; // current color
    gradientStopB = colors.length > 0 ? 0 : -1;
    gradientStopC = null; // optional third stop, disabled by default
    gradientMode = true;
  }

  function cancelGradientMode() {
    gradientMode = false;
  }

  /** Resolve a stop source (-1 = current color, >=0 = palette index) to a quad. */
  function resolveStop(
    src: number,
    activeQuad: [number, number, number, number],
  ): [number, number, number, number] {
    if (src === -1) return activeQuad;
    return colors[src] ?? activeQuad;
  }

  function applyGradient() {
    const parsed = parseColor(activeColor);
    const activeQuad: [number, number, number, number] = parsed
      ? [parsed.r, parsed.g, parsed.b, parsed.a]
      : [0, 0, 0, 255];

    const stops: [number, number, number, number][] = [
      resolveStop(gradientStopA, activeQuad),
      resolveStop(gradientStopB, activeQuad),
    ];
    if (gradientStopC !== null) {
      stops.push(resolveStop(gradientStopC, activeQuad));
    }

    const newColors = generatePiecewiseGradient(stops, colors.length);
    if (newColors.length === 0) return; // empty palette or <2 stops resolved

    onCommand(buildSetPaletteCmd(palette, newColors));
    gradientMode = false;
  }

  let colors = $derived(palette.colors);
</script>

<div class="palette-panel">
  <!-- Header -->
  <div class="header">
    <span class="palette-name">{palette.name}</span>
    <span class="mode-badge">{colorMode === 'indexed' ? 'Indexed' : 'RGBA'}</span>
  </div>

  <!-- Remap mode UI -->
  {#if remapMode}
    <div class="remap-panel" aria-label="Remap palette">
      <p class="remap-hint">Assign new slot for each old index:</p>
      <div class="remap-rows">
        {#each colors as _quad, i}
          {@const hex = indexToHexColor(i, colors)}
          <div class="remap-row">
            <span class="remap-swatch" style={`background:${hex.slice(0, 7)};`}></span>
            <span class="remap-old" aria-label={`Old index ${i}`}>{i}</span>
            <span>→</span>
            <input
              class="remap-target"
              type="number"
              min="0"
              max={colors.length - 1}
              aria-label={`New index for old ${i}`}
              value={remapTargets[i] ?? i}
              onchange={(e) => {
                remapTargets[i] = parseInt((e.target as HTMLInputElement).value, 10) || 0;
              }}
            />
          </div>
        {/each}
      </div>
      <div class="remap-actions">
        <button onclick={commitRemap} aria-label="Apply remap">Apply</button>
        <button onclick={cancelRemap} aria-label="Cancel remap">Cancel</button>
      </div>
    </div>

  <!-- Gradient stop selection UI -->
  {:else if gradientMode}
    <div class="gradient-panel" aria-label="Gradient generator">
      <p class="remap-hint">Pick 2–3 stops to fill the palette as a gradient:</p>
      <div class="gradient-stops">
        <label class="gradient-stop-row">
          <span class="gradient-stop-label">Stop A</span>
          <select
            aria-label="Gradient stop A"
            value={gradientStopA}
            onchange={(e) => { gradientStopA = parseInt((e.target as HTMLSelectElement).value, 10); }}
          >
            <option value={-1}>Current color</option>
            {#each colors as _q, i}
              <option value={i}>Slot {i}</option>
            {/each}
          </select>
        </label>
        <label class="gradient-stop-row">
          <span class="gradient-stop-label">Stop B</span>
          <select
            aria-label="Gradient stop B"
            value={gradientStopB}
            onchange={(e) => { gradientStopB = parseInt((e.target as HTMLSelectElement).value, 10); }}
          >
            <option value={-1}>Current color</option>
            {#each colors as _q, i}
              <option value={i}>Slot {i}</option>
            {/each}
          </select>
        </label>
        <label class="gradient-stop-row">
          <span class="gradient-stop-label">Stop C</span>
          <select
            aria-label="Gradient stop C"
            value={gradientStopC ?? -2}
            onchange={(e) => {
              const v = parseInt((e.target as HTMLSelectElement).value, 10);
              gradientStopC = v === -2 ? null : v;
            }}
          >
            <option value={-2}>— none —</option>
            <option value={-1}>Current color</option>
            {#each colors as _q, i}
              <option value={i}>Slot {i}</option>
            {/each}
          </select>
        </label>
      </div>
      <div class="remap-actions">
        <button onclick={applyGradient} aria-label="Apply gradient">Apply</button>
        <button onclick={cancelGradientMode} aria-label="Cancel gradient">Cancel</button>
      </div>
    </div>

  {:else}
    <!-- Normal swatch list -->
    <div class="swatch-list" aria-label="Palette swatches">
      {#if colors.length === 0}
        <p class="empty-palette">No colors. Use "Add" to start your palette.</p>
      {:else}
        {#each colors as quad, i}
          {@const hex = indexToHexColor(i, colors)}
          <div
            class="swatch-row"
            class:active={colorMode === 'indexed' && i === activeIndex}
            aria-label={`Swatch ${i}`}
          >
            {#if editingIndex === i}
              <input
                class="edit-hex"
                type="text"
                aria-label={`Edit color ${i}`}
                value={editHex}
                oninput={(e) => { editHex = (e.target as HTMLInputElement).value; }}
                onkeydown={(e) => {
                  if (e.key === 'Enter') commitEdit();
                  else if (e.key === 'Escape') cancelEdit();
                }}
                onblur={commitEdit}
              />
            {:else}
              <button
                class="swatch-btn"
                aria-label={colorMode === 'indexed'
                  ? `Palette slot ${i}`
                  : `Color ${hex}`}
                style={`background:${hex.slice(0, 7)};opacity:${parseInt(hex.slice(7), 16) / 255};`}
                onclick={() => onSwatchClick(i)}
                ondblclick={() => startEdit(i)}
              ></button>
            {/if}

            {#if colorMode === 'indexed'}
              <span class="index-badge" aria-label={`Index ${i}`}>{i}</span>
            {/if}

            <button
              class="reorder-btn"
              aria-label={`Move swatch ${i} up`}
              disabled={i === 0}
              onclick={() => moveUp(i)}
            >▲</button>
            <button
              class="reorder-btn"
              aria-label={`Move swatch ${i} down`}
              disabled={i === colors.length - 1}
              onclick={() => moveDown(i)}
            >▼</button>

            <button
              class="remove-btn"
              aria-label={`Remove swatch ${i}`}
              onclick={() => removeColor(i)}
            >✕</button>
          </div>
        {/each}
      {/if}
    </div>

    <!-- Palette actions -->
    <div class="palette-actions">
      <button aria-label="Add color" onclick={addColor}>+ Add</button>
      <button aria-label="Remap palette" onclick={enterRemapMode}>Remap…</button>
      <button aria-label="Generate gradient" onclick={enterGradientMode}>Gradient</button>
    </div>

    <!-- Import / Export -->
    <details class="io-section">
      <summary>Import / Export</summary>
      <div class="io-grid">
        <span class="io-heading">Import</span>
        <button aria-label="Import PAL" onclick={() => emitImport('pal')}>PAL</button>
        <button aria-label="Import GPL" onclick={() => emitImport('gpl')}>GPL</button>
        <button aria-label="Import ASE" onclick={() => emitImport('ase')}>ASE</button>
        <button aria-label="Import PNG" onclick={() => emitImport('png')}>PNG</button>

        <span class="io-heading">Export</span>
        <button aria-label="Export PAL" onclick={() => emitExport('pal')}>PAL</button>
        <button aria-label="Export GPL" onclick={() => emitExport('gpl')}>GPL</button>
        <button aria-label="Export ASE" onclick={() => emitExport('ase')}>ASE</button>
        <button aria-label="Export PNG" onclick={() => emitExport('png')}>PNG</button>
      </div>
    </details>
  {/if}
</div>

<style>
  .palette-panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
    background: var(--panel-bg, #2a2a2a);
    color: var(--panel-fg, #e0e0e0);
    font-size: 12px;
  }

  .header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .palette-name { font-weight: 600; }

  .mode-badge {
    font-size: 10px;
    background: rgba(255,255,255,0.1);
    padding: 1px 5px;
    border-radius: 10px;
  }

  .swatch-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 280px;
    overflow-y: auto;
  }

  .swatch-row {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 2px 4px;
    border-radius: 4px;
  }

  .swatch-row.active {
    background: rgba(255, 255, 255, 0.1);
  }

  .swatch-btn {
    width: 22px;
    height: 22px;
    border: 1px solid rgba(255,255,255,0.2);
    border-radius: 3px;
    cursor: pointer;
    padding: 0;
    flex-shrink: 0;
  }

  .edit-hex {
    width: 90px;
    font-family: monospace;
    font-size: 11px;
    padding: 1px 4px;
    background: #1e1e1e;
    color: #e0e0e0;
    border: 1px solid rgba(255,255,255,0.3);
    border-radius: 3px;
  }

  .index-badge {
    font-family: monospace;
    font-size: 10px;
    color: var(--panel-fg-dim, #999);
    min-width: 20px;
    text-align: right;
  }

  .reorder-btn {
    font-size: 9px;
    padding: 1px 3px;
    background: rgba(255,255,255,0.08);
    color: #ccc;
    border: none;
    border-radius: 2px;
    cursor: pointer;
    line-height: 1;
  }

  .reorder-btn:disabled { opacity: 0.3; cursor: default; }

  .remove-btn {
    font-size: 10px;
    padding: 1px 4px;
    background: rgba(255, 80, 80, 0.15);
    color: #ff8080;
    border: none;
    border-radius: 2px;
    cursor: pointer;
    margin-left: auto;
  }

  .remove-btn:disabled { opacity: 0.3; cursor: default; }

  .palette-actions {
    display: flex;
    gap: 6px;
  }

  .palette-actions button,
  .io-grid button {
    padding: 3px 8px;
    background: rgba(255,255,255,0.08);
    color: var(--panel-fg, #e0e0e0);
    border: 1px solid rgba(255,255,255,0.1);
    border-radius: 4px;
    cursor: pointer;
    font-size: 11px;
  }

  .io-section summary {
    cursor: pointer;
    user-select: none;
    color: var(--panel-fg-dim, #999);
    font-size: 11px;
  }

  .io-grid {
    display: grid;
    grid-template-columns: auto repeat(4, 1fr);
    gap: 4px;
    margin-top: 6px;
    align-items: center;
  }

  .io-heading {
    font-size: 10px;
    color: var(--panel-fg-dim, #999);
    text-align: right;
  }

  .remap-panel {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .remap-hint { font-size: 11px; color: var(--panel-fg-dim, #999); margin: 0; }

  .remap-rows {
    display: flex;
    flex-direction: column;
    gap: 3px;
    max-height: 200px;
    overflow-y: auto;
  }

  .remap-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .remap-swatch {
    display: inline-block;
    width: 14px;
    height: 14px;
    border-radius: 2px;
    border: 1px solid rgba(255,255,255,0.2);
  }

  .remap-old {
    font-family: monospace;
    min-width: 24px;
    text-align: right;
    color: var(--panel-fg-dim, #999);
  }

  .remap-target {
    width: 48px;
    padding: 1px 4px;
    background: #1e1e1e;
    color: #e0e0e0;
    border: 1px solid rgba(255,255,255,0.2);
    border-radius: 3px;
    font-size: 11px;
  }

  .remap-actions {
    display: flex;
    gap: 6px;
  }

  .remap-actions button {
    padding: 3px 10px;
    border-radius: 4px;
    cursor: pointer;
    font-size: 11px;
    border: 1px solid rgba(255,255,255,0.1);
    background: rgba(255,255,255,0.08);
    color: var(--panel-fg, #e0e0e0);
  }

  /* Gradient mode */
  .gradient-panel {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .gradient-stops {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .gradient-stop-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .gradient-stop-label {
    font-size: 11px;
    min-width: 48px;
    color: var(--panel-fg-dim, #999);
  }

  .gradient-stop-row select {
    flex: 1;
    background: #1e1e1e;
    color: #e0e0e0;
    border: 1px solid rgba(255,255,255,0.2);
    border-radius: 3px;
    font-size: 11px;
    padding: 1px 4px;
  }

  /* Empty palette state */
  .empty-palette {
    font-size: 11px;
    color: var(--panel-fg-dim, #888);
    text-align: center;
    padding: 12px 4px;
    margin: 0;
  }
</style>
