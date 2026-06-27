/**
 * Pure helpers for building palette Commands and managing palette state.
 * All functions are side-effect-free so they are unit-testable without DOM.
 */

import type { Color, Command, PaletteInfo } from '$lib/contract';
import type { FileIntent, FileIntentFormat } from './types';

// ---------------------------------------------------------------------------
// Reorder
// ---------------------------------------------------------------------------

/**
 * Produce a new colors array with the entry at `from` moved to `to`.
 * Returns the input unchanged when indices are equal or out of range.
 * Pure — does not mutate the input array.
 */
export function reorderPalette(
  colors: [number, number, number, number][],
  from: number,
  to: number,
): [number, number, number, number][] {
  if (
    from === to ||
    from < 0 || to < 0 ||
    from >= colors.length || to >= colors.length
  ) {
    return colors;
  }
  const result = [...colors];
  const [item] = result.splice(from, 1);
  result.splice(to, 0, item);
  return result;
}

/**
 * Build the `RemapPalette.mapping` array for a single move operation.
 * `mapping[oldIndex] = newIndex` for every entry in the palette.
 *
 * This tells the engine how to re-map existing pixel references when the
 * palette slot order changes.
 */
export function buildReorderMapping(paletteSize: number, from: number, to: number): number[] {
  const mapping = Array.from({ length: paletteSize }, (_, i) => i);
  if (from === to) return mapping;
  if (from < to) {
    // items between (from, to] shift down by one
    mapping[from] = to;
    for (let i = from + 1; i <= to; i++) mapping[i] = i - 1;
  } else {
    // items between [to, from) shift up by one
    mapping[from] = to;
    for (let i = to; i < from; i++) mapping[i] = i + 1;
  }
  return mapping;
}

// ---------------------------------------------------------------------------
// Command builders — typed against the contract's discriminated union
// ---------------------------------------------------------------------------

export function buildSetPaletteCmd(
  palette: PaletteInfo,
  newColors: [number, number, number, number][],
): Extract<Command, { type: 'set_palette' }> {
  return { type: 'set_palette', palette: { ...palette, colors: newColors } };
}

export function buildSetColorIndexCmd(
  index: number,
  color: Color,
): Extract<Command, { type: 'set_color_index' }> {
  return { type: 'set_color_index', index, color };
}

export function buildRemapPaletteCmd(
  mapping: number[],
): Extract<Command, { type: 'remap_palette' }> {
  return { type: 'remap_palette', mapping };
}

// ---------------------------------------------------------------------------
// File-intent factory
// ---------------------------------------------------------------------------

export function buildFileIntent(
  kind: 'import_palette' | 'export_palette',
  format: FileIntentFormat,
): FileIntent {
  return { kind, format };
}
