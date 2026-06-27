import type { Command, Coord } from '$lib/contract';
import type { PointerEventData, ToolCtx, ToolHandler } from './types.js';
import { mapPointerToCoord } from './viewMapping.js';

export type SelectMode = 'rect' | 'lasso' | 'magic_wand';

/**
 * Selection tool supporting three modes:
 *
 * - rect: drag to select a rectangular region → select_region { from, to }
 * - lasso: trace a freehand path → select_region using the bounding box of the path
 * - magic_wand: single click → select_region { from == to } (flood-fill seed for backend)
 *
 * After a successful selection, the tool exposes moveSelection / copySelection /
 * paste / deleteSelection helpers that produce the corresponding Commands.
 * Emitting from an empty selection (no prior successful select_region) returns []
 * without a command, satisfying the "empty selection → UI error, no command" contract.
 */
export class SelectTool implements ToolHandler {
  #mode: SelectMode;
  #from: Coord | null = null;
  #lassoPath: Coord[] = [];
  #hasSelection = false;

  constructor(mode: SelectMode = 'rect') {
    this.#mode = mode;
  }

  get hasSelection(): boolean {
    return this.#hasSelection;
  }

  setMode(mode: SelectMode): void {
    this.#mode = mode;
    this.#from = null;
    this.#lassoPath = [];
  }

  onPointerDown(ev: PointerEventData, ctx: ToolCtx): Command[] {
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!at) return [];

    if (this.#mode === 'magic_wand') {
      // Single-pixel seed; backend interprets from==to as a flood-fill seed.
      this.#hasSelection = true;
      return [{ type: 'select_region', layer: ctx.layer ?? null, from: at, to: at }];
    }

    this.#from = at;
    if (this.#mode === 'lasso') this.#lassoPath = [at];
    return [];
  }

  onPointerMove(ev: PointerEventData, ctx: ToolCtx): Command[] {
    if (!this.#from) return [];
    if (this.#mode !== 'lasso') return [];
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (at) this.#lassoPath.push(at);
    return [];
  }

  onPointerUp(ev: PointerEventData, ctx: ToolCtx): Command[] {
    if (!this.#from) return [];

    const from = this.#from;
    this.#from = null;

    if (this.#mode === 'lasso' && this.#lassoPath.length > 0) {
      const xs = this.#lassoPath.map((p) => p.x);
      const ys = this.#lassoPath.map((p) => p.y);
      const resolvedFrom: Coord = { x: Math.min(...xs), y: Math.min(...ys) };
      const resolvedTo: Coord   = { x: Math.max(...xs), y: Math.max(...ys) };
      this.#lassoPath = [];
      this.#hasSelection = true;
      return [{ type: 'select_region', layer: ctx.layer ?? null, from: resolvedFrom, to: resolvedTo }];
    }

    const to = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!to) return [];
    this.#hasSelection = true;
    return [{ type: 'select_region', layer: ctx.layer ?? null, from, to }];
  }

  cancel(): void {
    this.#from = null;
    this.#lassoPath = [];
  }

  // --- Post-selection operations ---

  /** Move the current selection by delta. No-op (returns []) when nothing selected. */
  moveSelection(delta: Coord): Command[] {
    if (!this.#hasSelection) return [];
    return [{ type: 'move_selection', dx: delta.x, dy: delta.y }];
  }

  /** Copy the current selection. No-op when nothing selected. */
  copySelection(): Command[] {
    if (!this.#hasSelection) return [];
    return [{ type: 'copy' }];
  }

  /** Paste at the given canvas coordinate. Always valid (no selection needed). */
  paste(at: Coord, layer: number | null): Command[] {
    return [{ type: 'paste', at, layer: layer ?? null }];
  }

  /** Delete the current selection. No-op when nothing selected. */
  deleteSelection(): Command[] {
    if (!this.#hasSelection) return [];
    this.#hasSelection = false;
    return [{ type: 'delete_selection' }];
  }
}
