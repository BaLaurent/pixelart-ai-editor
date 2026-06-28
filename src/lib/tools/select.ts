import type { Command, Coord } from '$lib/contract';
import type { PointerEventData, ToolCtx, ToolHandler, SelectionPreview } from './types.js';
import { mapPointerToCoord } from './viewMapping.js';

export type SelectMode = 'rect' | 'lasso' | 'magic_wand';

/** How a magic-wand gesture composes with the current selection. */
export type SelectCombine = 'replace' | 'add' | 'subtract';

/** Completed select-gesture geometry; the shell turns it into a pixel mask. */
export type SelectGesture =
  | { mode: 'rect'; from: Coord; to: Coord }
  | { mode: 'lasso'; path: Coord[] }
  | { mode: 'wand'; seed: Coord; combine: SelectCombine }
  | { mode: 'clear' };

/**
 * Selection tool — three modes:
 * - rect: drag a rectangle.
 * - lasso: trace a freehand path (filled to a polygon mask by the shell).
 * - magic_wand: click a seed (flood-filled to a contiguous-colour mask).
 *
 * The tool reports only the completed gesture via {@link takeSelectionResult};
 * the shell builds the actual pixel mask (it owns the pixel cache the wand needs)
 * and submits `select_region` / `select_mask`. {@link getSelectionPreview} drives
 * the live drag marquee.
 */
export class SelectTool implements ToolHandler {
  #mode: SelectMode;
  #from: Coord | null = null;
  #current: Coord | null = null;
  #lassoPath: Coord[] = [];
  #result: SelectGesture | null = null;

  constructor(mode: SelectMode = 'rect') {
    this.#mode = mode;
  }

  setMode(mode: SelectMode): void {
    this.#mode = mode;
    this.#from = null;
    this.#current = null;
    this.#lassoPath = [];
  }

  onPointerDown(ev: PointerEventData, ctx: ToolCtx): Command[] {
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!at) {
      // Pointer down outside the canvas → deselect everything.
      this.#result = { mode: 'clear' };
      return [];
    }
    if (this.#mode === 'magic_wand') {
      const combine: SelectCombine = ev.shiftKey ? 'add' : ev.ctrlKey ? 'subtract' : 'replace';
      this.#result = { mode: 'wand', seed: at, combine };
      return [];
    }
    this.#from = at;
    this.#current = at;
    if (this.#mode === 'lasso') this.#lassoPath = [at];
    return [];
  }

  onPointerMove(ev: PointerEventData, ctx: ToolCtx): Command[] {
    if (!this.#from) return [];
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (at) {
      this.#current = at;
      if (this.#mode === 'lasso') this.#lassoPath.push(at);
    }
    return [];
  }

  onPointerUp(ev: PointerEventData, ctx: ToolCtx): Command[] {
    if (!this.#from) return [];
    const from = this.#from;
    this.#from = null;

    if (this.#mode === 'lasso') {
      const path = this.#lassoPath;
      this.#lassoPath = [];
      if (path.length > 0) this.#result = { mode: 'lasso', path };
      return [];
    }

    const to = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view) ?? this.#current ?? from;
    this.#result = { mode: 'rect', from, to };
    return [];
  }

  /** Take the completed gesture geometry; cleared after read. */
  takeSelectionResult(): SelectGesture | null {
    const r = this.#result;
    this.#result = null;
    return r;
  }

  getSelectionPreview(): SelectionPreview | null {
    if (this.#from === null) return null;
    if (this.#mode === 'lasso') {
      return this.#lassoPath.length > 0 ? { path: [...this.#lassoPath] } : null;
    }
    return { rect: { from: this.#from, to: this.#current ?? this.#from } };
  }

  cancel(): void {
    this.#from = null;
    this.#current = null;
    this.#lassoPath = [];
    this.#result = null;
  }
}
