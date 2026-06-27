<script lang="ts">
  import type { LayerInfo, Command, BlendMode } from '$lib/contract';
  import {
    BLEND_MODES,
    BLEND_MODE_LABELS,
    opacityToPct,
    buildRenameLayerCmd,
    buildSetActiveLayerCmd,
    buildSetOpacityCmd,
    buildSetBlendModeCmd,
    buildDeleteLayerCmd,
    buildMergeLayerCmd,
  } from './layers.js';

  interface Props {
    layer: LayerInfo;
    isActive: boolean;
    /** True when this row represents a group folder header. */
    isGroup?: boolean;
    /** Indent level for group children. */
    indent?: number;
    onCommand: (cmd: Command) => void;
    onVisibilityToggle: (zOrder: number, visible: boolean) => void;
    onLockToggle: (zOrder: number, locked: boolean) => void;
    onDragStart: (zOrder: number) => void;
    onDragOver: (zOrder: number, event: DragEvent) => void;
    onDrop: (targetZOrder: number) => void;
    /** Whether to show merge-down button (false for bottommost layer). */
    canMergeDown?: boolean;
    /** All available layers for group-assign dropdown. */
    groupLayers?: LayerInfo[];
    onAssignGroup: (layerZOrder: number, groupId: string | null) => void;
  }

  const {
    layer,
    isActive,
    isGroup = false,
    indent = 0,
    onCommand,
    onVisibilityToggle,
    onLockToggle,
    onDragStart,
    onDragOver,
    onDrop,
    canMergeDown = false,
    groupLayers = [],
    onAssignGroup,
  }: Props = $props();

  let editing = $state(false);
  let editName = $state('');
  let isDragOver = $state(false);
  let showControls = $state(false);

  function startEdit() {
    if (layer.locked) return;
    editName = layer.name;
    editing = true;
  }

  function commitRename() {
    editing = false;
    const trimmed = editName.trim();
    if (trimmed && trimmed !== layer.name) {
      onCommand(buildRenameLayerCmd(layer.z_order, trimmed));
    }
  }

  function cancelEdit() {
    editing = false;
  }

  function handleNameKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') commitRename();
    else if (e.key === 'Escape') cancelEdit();
  }

  function handleSelect() {
    onCommand(buildSetActiveLayerCmd(layer.z_order));
  }

  function handleOpacityInput(e: Event) {
    const pct = parseInt((e.target as HTMLInputElement).value, 10);
    onCommand(buildSetOpacityCmd(layer.z_order, pct));
  }

  function handleBlendModeChange(e: Event) {
    const mode = (e.target as HTMLSelectElement).value as BlendMode;
    onCommand(buildSetBlendModeCmd(layer.z_order, mode));
  }

  function handleDragStart(e: DragEvent) {
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = 'move';
      e.dataTransfer.setData('text/plain', String(layer.z_order));
    }
    onDragStart(layer.z_order);
  }

  function handleDragOver(e: DragEvent) {
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    isDragOver = true;
    onDragOver(layer.z_order, e);
  }

  function handleDragLeave() {
    isDragOver = false;
  }

  function handleDrop(e: DragEvent) {
    e.preventDefault();
    isDragOver = false;
    onDrop(layer.z_order);
  }

  function handleGroupAssign(e: Event) {
    const val = (e.target as HTMLSelectElement).value;
    onAssignGroup(layer.z_order, val === '' ? null : val);
  }
</script>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div
  class="layer-row"
  class:active={isActive}
  class:locked={layer.locked}
  class:drag-over={isDragOver}
  class:is-group={isGroup}
  style:padding-left="{indent * 16}px"
  role="row"
  draggable={!layer.locked}
  ondragstart={handleDragStart}
  ondragover={handleDragOver}
  ondragleave={handleDragLeave}
  ondrop={handleDrop}
  onmouseenter={() => (showControls = true)}
  onmouseleave={() => (showControls = false)}
>
  <!-- Visibility toggle -->
  <button
    class="icon-btn vis-btn"
    class:hidden={!layer.visible}
    aria-label={layer.visible ? 'Hide layer' : 'Show layer'}
    onclick={() => onVisibilityToggle(layer.z_order, !layer.visible)}
    title={layer.visible ? 'Hide layer' : 'Show layer'}
  >
    {layer.visible ? '👁' : '🚫'}
  </button>

  <!-- Group indicator / folder icon -->
  {#if isGroup}
    <span class="group-icon" aria-label="Group folder">📁</span>
  {/if}

  <!-- Layer name (double-click to rename) -->
  <div class="layer-name-cell" role="button" tabindex="0" onclick={handleSelect} onkeydown={(e) => e.key === 'Enter' && handleSelect()}>
    {#if editing}
      <!-- svelte-ignore a11y_autofocus -->
      <input
        class="name-input"
        type="text"
        bind:value={editName}
        autofocus
        onblur={commitRename}
        onkeydown={handleNameKeydown}
        onclick={(e) => e.stopPropagation()}
      />
    {:else}
      <span
        class="layer-name"
        class:faded={!layer.visible}
        role="button"
        tabindex="-1"
        ondblclick={startEdit}
        onkeydown={(e) => e.key === 'Enter' && startEdit()}
      >
        {layer.name}
      </span>
    {/if}
  </div>

  <!-- Lock toggle -->
  <button
    class="icon-btn lock-btn"
    class:is-locked={layer.locked}
    aria-label={layer.locked ? 'Unlock layer' : 'Lock layer'}
    onclick={() => onLockToggle(layer.z_order, !layer.locked)}
    title={layer.locked ? 'Locked — click to unlock' : 'Unlocked'}
  >
    {layer.locked ? '🔒' : '🔓'}
  </button>

  <!-- Expanded controls (shown on hover or always for active) -->
  {#if showControls || isActive}
    <div class="layer-controls">
      <!-- Opacity slider -->
      <label class="opacity-label">
        <span class="control-label">Opacity</span>
        <input
          class="opacity-slider"
          type="range"
          min="0"
          max="100"
          value={opacityToPct(layer.opacity)}
          disabled={layer.locked}
          oninput={handleOpacityInput}
          aria-label="Layer opacity"
          title="{opacityToPct(layer.opacity)}%"
        />
        <span class="opacity-value">{opacityToPct(layer.opacity)}%</span>
      </label>

      <!-- Blend mode select -->
      <label class="blend-label">
        <span class="control-label">Blend</span>
        <select
          class="blend-select"
          value={layer.blend_mode}
          disabled={layer.locked}
          onchange={handleBlendModeChange}
          aria-label="Blend mode"
        >
          {#each BLEND_MODES as mode}
            <option value={mode}>{BLEND_MODE_LABELS[mode]}</option>
          {/each}
        </select>
      </label>

      <!-- Group assign -->
      {#if groupLayers.length > 0}
        <label class="group-label">
          <span class="control-label">Group</span>
          <select
            class="group-select"
            value={layer.group_id ?? ''}
            onchange={handleGroupAssign}
            aria-label="Assign to group"
          >
            <option value="">None</option>
            {#each groupLayers as gl}
              {#if gl.id !== layer.id}
                <option value={gl.id}>{gl.name}</option>
              {/if}
            {/each}
          </select>
        </label>
      {/if}

      <!-- Merge down -->
      {#if canMergeDown && !layer.locked}
        <button
          class="action-btn"
          onclick={() => onCommand(buildMergeLayerCmd(layer.z_order))}
          title="Merge down"
        >
          ↓ Merge
        </button>
      {/if}

      <!-- Delete -->
      {#if !layer.locked}
        <button
          class="action-btn danger-btn"
          onclick={() => onCommand(buildDeleteLayerCmd(layer.z_order))}
          title="Delete layer"
        >
          🗑
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .layer-row {
    display: flex;
    flex-direction: column;
    padding: 4px 8px;
    border-bottom: 1px solid var(--border, #333);
    cursor: pointer;
    user-select: none;
    transition: background-color 0.1s;
    background: var(--row-bg, #1e1e1e);
  }

  .layer-row:hover {
    background: var(--row-hover, #2a2a2a);
  }

  .layer-row.active {
    background: var(--row-active, #2d4f7c);
  }

  .layer-row.drag-over {
    border-top: 2px solid var(--accent, #4a9eff);
  }

  .layer-row.is-group {
    background: var(--group-bg, #252525);
    font-weight: 600;
  }

  .layer-row.locked {
    opacity: 0.7;
  }

  .layer-name-cell {
    display: flex;
    align-items: center;
    flex: 1;
    min-width: 0;
    padding: 2px 4px;
  }

  .layer-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
    color: var(--text, #ddd);
    outline: none;
  }

  .layer-name.faded {
    opacity: 0.4;
  }

  .name-input {
    flex: 1;
    background: var(--input-bg, #111);
    color: var(--text, #ddd);
    border: 1px solid var(--accent, #4a9eff);
    padding: 1px 4px;
    font-size: 13px;
    outline: none;
  }

  /* Top row: visibility, name, lock */
  .layer-row > .vis-btn,
  .layer-row > .layer-name-cell,
  .layer-row > .lock-btn,
  .layer-row > .group-icon {
    display: inline-flex;
    align-items: center;
  }

  /* Reflow top row as flex row */
  .layer-row {
    flex-direction: row;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }

  .layer-controls {
    width: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 4px 0 2px;
  }

  .icon-btn {
    background: none;
    border: none;
    cursor: pointer;
    padding: 2px;
    font-size: 14px;
    line-height: 1;
    color: var(--text, #ddd);
    opacity: 0.7;
    transition: opacity 0.1s;
  }

  .icon-btn:hover {
    opacity: 1;
  }

  .icon-btn.hidden {
    opacity: 0.3;
  }

  .icon-btn.is-locked {
    opacity: 1;
    color: var(--warn, #f0a500);
  }

  .group-icon {
    font-size: 14px;
  }

  .opacity-label,
  .blend-label,
  .group-label {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--text-muted, #aaa);
  }

  .control-label {
    min-width: 36px;
    text-align: right;
  }

  .opacity-slider {
    width: 70px;
    accent-color: var(--accent, #4a9eff);
  }

  .opacity-value {
    min-width: 30px;
    text-align: left;
    font-size: 11px;
    color: var(--text, #ddd);
  }

  .blend-select,
  .group-select {
    background: var(--input-bg, #111);
    color: var(--text, #ddd);
    border: 1px solid var(--border, #444);
    padding: 1px 4px;
    font-size: 11px;
    cursor: pointer;
  }

  .action-btn {
    background: var(--btn-bg, #333);
    border: 1px solid var(--border, #444);
    color: var(--text, #ddd);
    padding: 2px 6px;
    font-size: 11px;
    cursor: pointer;
    border-radius: 2px;
  }

  .action-btn:hover {
    background: var(--btn-hover, #444);
  }

  .danger-btn {
    color: var(--danger, #ff5555);
    margin-left: auto;
  }
</style>
