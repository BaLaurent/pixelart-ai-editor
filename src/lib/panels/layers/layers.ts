/**
 * Pure interaction logic for the Layers panel.
 * No DOM, no Svelte, no IPC — testable with plain vitest.
 */

import type {
  BlendMode,
  CmdNewLayer,
  CmdDeleteLayer,
  CmdRenameLayer,
  CmdReorderLayer,
  CmdSetActiveLayer,
  CmdSetLayerOpacity,
  CmdSetBlendMode,
  CmdMergeLayer,
  LayerInfo,
} from '$lib/contract';

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

export const BLEND_MODES: BlendMode[] = [
  'normal',
  'multiply',
  'screen',
  'overlay',
  'add',
  'subtract',
  'darken',
  'lighten',
];

export const BLEND_MODE_LABELS: Record<BlendMode, string> = {
  normal: 'Normal',
  multiply: 'Multiply',
  screen: 'Screen',
  overlay: 'Overlay',
  add: 'Add',
  subtract: 'Subtract',
  darken: 'Darken',
  lighten: 'Lighten',
};

// ---------------------------------------------------------------------------
// Ordering helpers
// ---------------------------------------------------------------------------

/**
 * Returns layers sorted ascending by z_order (bottom → top, rendering order).
 */
export function sortedAsc(layers: LayerInfo[]): LayerInfo[] {
  return [...layers].sort((a, b) => a.z_order - b.z_order);
}

/**
 * Returns layers sorted descending by z_order (top → bottom, panel display order).
 */
export function panelOrder(layers: LayerInfo[]): LayerInfo[] {
  return [...layers].sort((a, b) => b.z_order - a.z_order);
}

// ---------------------------------------------------------------------------
// Command builders
// ---------------------------------------------------------------------------

export function buildNewLayerCmd(opts?: { name?: string; above?: number | null }): CmdNewLayer {
  const cmd: CmdNewLayer = { type: 'new_layer' };
  if (opts?.name !== undefined) cmd.name = opts.name;
  if (opts?.above !== undefined) cmd.above = opts.above;
  return cmd;
}

export function buildDeleteLayerCmd(layerId: string): CmdDeleteLayer {
  return { type: 'delete_layer', layer_id: layerId };
}

export function buildRenameLayerCmd(layerId: string, name: string): CmdRenameLayer {
  return { type: 'rename_layer', layer_id: layerId, name };
}

/**
 * Builds a reorder command.
 * @param layerId  UUID of the layer being moved.
 * @param newZOrder  Target z_order position.
 */
export function buildReorderLayerCmd(layerId: string, newZOrder: number): CmdReorderLayer {
  return { type: 'reorder_layer', layer_id: layerId, z_order: newZOrder };
}

export function buildSetActiveLayerCmd(layerId: string): CmdSetActiveLayer {
  return { type: 'set_active_layer', layer_id: layerId };
}

// ---------------------------------------------------------------------------
// Opacity conversion
// ---------------------------------------------------------------------------

/**
 * Converts a 0–100 integer percentage to a 0.0–1.0 float for the wire format.
 */
export function pctToOpacity(pct: number): number {
  return Math.max(0, Math.min(1, pct / 100));
}

/**
 * Converts a 0.0–1.0 float to a 0–100 integer percentage for the slider.
 */
export function opacityToPct(opacity: number): number {
  return Math.round(Math.max(0, Math.min(1, opacity)) * 100);
}

export function buildSetOpacityCmd(layerId: string, pct: number): CmdSetLayerOpacity {
  return { type: 'set_layer_opacity', layer_id: layerId, opacity: pctToOpacity(pct) };
}

export function buildSetBlendModeCmd(layerId: string, mode: BlendMode): CmdSetBlendMode {
  return { type: 'set_blend_mode', layer_id: layerId, blend_mode: mode };
}

export function buildMergeLayerCmd(layerId: string): CmdMergeLayer {
  return { type: 'merge_layer', layer_id: layerId };
}

// ---------------------------------------------------------------------------
// Group / panel structure
// ---------------------------------------------------------------------------

export interface LayerSection {
  /** The group-root layer, or null for a top-level ungrouped layer rendered inline. */
  group: LayerInfo | null;
  /** Layers belonging to this section, in panel order (z_order desc). */
  members: LayerInfo[];
}

/**
 * Structures layers for panel display.
 *
 * A "group" in the model is any layer whose `id` is referenced by other layers'
 * `group_id`. Group-root layers are shown as folder headers; their children are
 * indented beneath them. Ungrouped layers appear as single-item sections.
 *
 * Only single-level groups are supported (nested groups collapse to the nearest parent).
 */
export function groupedPanelLayers(layers: LayerInfo[]): LayerSection[] {
  // Collect all ids that serve as group roots
  const groupRootIds = new Set<string>(
    layers.flatMap((l) => (l.group_id ? [l.group_id] : [])),
  );

  // Bucket children by their group_id
  const childrenOf = new Map<string, LayerInfo[]>();
  for (const id of groupRootIds) childrenOf.set(id, []);

  const topLevel: LayerInfo[] = [];

  for (const layer of panelOrder(layers)) {
    if (layer.group_id && childrenOf.has(layer.group_id)) {
      childrenOf.get(layer.group_id)!.push(layer);
    } else {
      topLevel.push(layer);
    }
  }

  // Build sections in panel order
  const sections: LayerSection[] = [];
  for (const layer of topLevel) {
    if (groupRootIds.has(layer.id)) {
      sections.push({ group: layer, members: childrenOf.get(layer.id) ?? [] });
    } else {
      sections.push({ group: null, members: [layer] });
    }
  }
  return sections;
}

/**
 * Calculates a new z_order when dragging a layer from `fromZOrder` to the
 * position immediately above `aboveZOrder`. Returns null if the move is a no-op.
 *
 * The backend is expected to renumber after applying the command.
 */
export function calcDropZOrder(
  layers: LayerInfo[],
  fromZOrder: number,
  aboveZOrder: number,
): number | null {
  if (fromZOrder === aboveZOrder) return null;
  // Target position is the z_order of the layer we want to land above
  // We use that z_order directly; the backend shifts others
  return aboveZOrder;
}

/**
 * Returns the layer immediately below the given z_order (for merge-down).
 * Returns null if the layer is already at the bottom.
 */
export function layerBelow(layers: LayerInfo[], zOrder: number): LayerInfo | null {
  const sorted = sortedAsc(layers);
  const idx = sorted.findIndex((l) => l.z_order === zOrder);
  if (idx <= 0) return null;
  return sorted[idx - 1];
}
