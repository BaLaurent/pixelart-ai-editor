<script lang="ts">
  import type { LayerInfo, Command } from '$lib/contract';
  import {
    groupedPanelLayers,
    buildNewLayerCmd,
    buildReorderLayerCmd,
    buildSetActiveLayerCmd,
    buildMergeLayerCmd,
    sortedAsc,
    layerBelow,
  } from './layers.js';
  import LayerRow from './LayerRow.svelte';

  interface Props {
    /** All layers for the document, any order. */
    layers: LayerInfo[];
    /**
     * z_order of the currently active layer, or null when none selected.
     * Pass null only when there are no layers.
     */
    activeLayer: number | null;
    onCommand: (cmd: Command) => void;
    /**
     * Fired when the user toggles layer visibility.
     * Contract gap: no CmdSetLayerVisible exists — FeShell must handle this
     * via a custom IPC call or optimistic UI until the contract is extended.
     */
    onVisibilityToggle: (zOrder: number, visible: boolean) => void;
    /**
     * Fired when the user toggles the layer lock.
     * Contract gap: no CmdSetLayerLocked exists — same note as above.
     */
    onLockToggle: (zOrder: number, locked: boolean) => void;
    /**
     * Fired when the user assigns a layer to a group (or removes from group).
     * Contract gap: no CmdAssignGroup command exists — FeShell handles this.
     */
    onAssignGroup: (layerZOrder: number, groupId: string | null) => void;
  }

  const {
    layers,
    activeLayer,
    onCommand,
    onVisibilityToggle,
    onLockToggle,
    onAssignGroup,
  }: Props = $props();

  // z_order of layer being dragged
  let draggingZOrder = $state<number | null>(null);

  // Derived: layers structured for panel display
  const sections = $derived(groupedPanelLayers(layers));

  // Derived: sorted ascending for merge-down check
  const sortedLayers = $derived(sortedAsc(layers));

  // Derived: layers that are group roots (for the group-assign dropdown)
  const groupRootIds = $derived(
    new Set<string>(layers.flatMap((l) => (l.group_id ? [l.group_id] : []))),
  );
  const groupLayers = $derived(layers.filter((l) => groupRootIds.has(l.id)));

  function handleDragStart(zOrder: number) {
    draggingZOrder = zOrder;
  }

  function handleDragOver(targetZOrder: number, event: DragEvent) {
    event.preventDefault();
  }

  function handleDrop(targetZOrder: number) {
    if (draggingZOrder !== null && draggingZOrder !== targetZOrder) {
      onCommand(buildReorderLayerCmd(draggingZOrder, targetZOrder));
    }
    draggingZOrder = null;
  }

  function addLayer() {
    // Insert above the active layer, or at top if no active layer
    onCommand(buildNewLayerCmd({ above: activeLayer }));
  }

  /**
   * Add a group: creates a new layer that will serve as the group container.
   * Other layers reference this layer's id via group_id.
   * Contract note: there is no CmdNewGroup — a regular NewLayer is used.
   */
  function addGroup() {
    onCommand(buildNewLayerCmd({ name: 'Group' }));
  }

  function flattenAll() {
    // Merge from top down to bottom, one by one.
    // Emit merge commands for all layers except the bottommost.
    const ordered = sortedAsc(layers);
    for (let i = ordered.length - 1; i > 0; i--) {
      onCommand(buildMergeLayerCmd(ordered[i].z_order));
    }
  }

  function isLayerActive(zOrder: number): boolean {
    return activeLayer === zOrder;
  }

  function canMerge(zOrder: number): boolean {
    return layerBelow(layers, zOrder) !== null;
  }
</script>

<div class="layers-panel">
  <!-- Panel toolbar -->
  <div class="panel-toolbar">
    <span class="panel-title">Layers</span>
    <div class="toolbar-actions">
      <button
        class="toolbar-btn"
        onclick={addLayer}
        title="New layer"
        aria-label="Add new layer"
      >
        + Layer
      </button>
      <button
        class="toolbar-btn"
        onclick={addGroup}
        title="New group folder"
        aria-label="Add new group"
      >
        📁 Group
      </button>
      <button
        class="toolbar-btn danger-btn"
        onclick={flattenAll}
        disabled={layers.length <= 1}
        title="Flatten all layers"
        aria-label="Flatten all layers"
      >
        ⊞ Flatten
      </button>
    </div>
  </div>

  <!-- Layer list -->
  <div class="layer-list" role="table" aria-label="Layers">
    {#if layers.length === 0}
      <div class="empty-state">No layers. Click "+ Layer" to add one.</div>
    {:else}
      {#each sections as section}
        {#if section.group !== null}
          <!-- Group folder header -->
          <LayerRow
            layer={section.group}
            isActive={isLayerActive(section.group.z_order)}
            isGroup={true}
            indent={0}
            {onCommand}
            {onVisibilityToggle}
            {onLockToggle}
            onDragStart={handleDragStart}
            onDragOver={handleDragOver}
            onDrop={handleDrop}
            canMergeDown={canMerge(section.group.z_order)}
            {groupLayers}
            {onAssignGroup}
          />
          <!-- Group children (indented) -->
          {#each section.members as child}
            <LayerRow
              layer={child}
              isActive={isLayerActive(child.z_order)}
              isGroup={false}
              indent={1}
              {onCommand}
              {onVisibilityToggle}
              {onLockToggle}
              onDragStart={handleDragStart}
              onDragOver={handleDragOver}
              onDrop={handleDrop}
              canMergeDown={canMerge(child.z_order)}
              {groupLayers}
              {onAssignGroup}
            />
          {/each}
        {:else}
          <!-- Ungrouped layer -->
          {#each section.members as layer}
            <LayerRow
              {layer}
              isActive={isLayerActive(layer.z_order)}
              isGroup={false}
              indent={0}
              {onCommand}
              {onVisibilityToggle}
              {onLockToggle}
              onDragStart={handleDragStart}
              onDragOver={handleDragOver}
              onDrop={handleDrop}
              canMergeDown={canMerge(layer.z_order)}
              {groupLayers}
              {onAssignGroup}
            />
          {/each}
        {/if}
      {/each}
    {/if}
  </div>
</div>

<style>
  .layers-panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--panel-bg, #1a1a1a);
    color: var(--text, #ddd);
    font-family: var(--font-ui, system-ui, sans-serif);
    font-size: 13px;
    overflow: hidden;
  }

  .panel-toolbar {
    display: flex;
    align-items: center;
    gap: 6px;
    height: var(--header-h, 27px);
    padding: 0 6px;
    background: linear-gradient(var(--header-bg-2, #3a3a42), var(--header-bg, #323239));
    border-bottom: 1px solid var(--border, #141417);
    flex-shrink: 0;
  }

  .panel-title {
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.09em;
    color: var(--text-muted, #8a8a93);
    flex: 1;
  }

  .toolbar-actions {
    display: flex;
    gap: 4px;
  }

  .toolbar-btn {
    background: var(--btn-bg, #36363d);
    border: 1px solid var(--border-soft, #3b3b44);
    color: var(--text, #d2d2d7);
    padding: 2px 7px;
    font-size: 10px;
    cursor: pointer;
    border-radius: 3px;
    white-space: nowrap;
  }

  .toolbar-btn:hover:not(:disabled) {
    background: var(--btn-hover, #3a3a3a);
  }

  .toolbar-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .danger-btn {
    color: var(--text-muted, #aaa);
  }

  .danger-btn:hover:not(:disabled) {
    color: var(--danger, #ff5555);
  }

  .layer-list {
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
  }

  .empty-state {
    padding: 16px;
    text-align: center;
    color: var(--text-muted, #666);
    font-size: 12px;
    font-style: italic;
  }
</style>
