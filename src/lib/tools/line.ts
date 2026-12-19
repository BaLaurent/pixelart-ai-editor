import type { Command, Coord } from '$lib/contract';
import type { PointerEventData, ToolCtx, ToolHandler, ShapePreview } from './types.js';
import { mapPointerToCoord } from './viewMapping.js';

/**
 * Line shape tool.
 *
 * Drag from start to end. Local preview updates on every move.
 * Commits a draw_line command on pointer up.
 * Endpoints are passed unchanged to the backend (M-03 determinism contract).
 */
export class LineTool implements ToolHandler {
  #from: Coord | null = null;
  #preview: ShapePreview | null = null;

  onPointerDown(ev: PointerEventData, ctx: ToolCtx): Command[] {
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!at) return [];
    this.#from = at;
    this.#preview = { kind: 'line', from: at, to: at, color: ctx.color, filled: false };
    return [];
  }

  onPointerMove(ev: PointerEventData, ctx: ToolCtx): Command[] {
    if (!this.#from) return [];
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!at) return [];
    this.#preview = { kind: 'line', from: this.#from, to: at, color: ctx.color, filled: false };
    return [];
  }

  onPointerUp(ev: PointerEventData, ctx: ToolCtx): Command[] {
    const from = this.#from;
    this.#from = null;
    this.#preview = null;
    if (!from) return [];
    const to = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!to) return [];
    return [{ type: 'draw_line', layer_id: ctx.layer_id ?? null, layer_name: null, from, to, color: ctx.color }];
  }

  getPreview(): ShapePreview | null {
    return this.#preview;
  }

  cancel(): void {
    this.#from = null;
    this.#preview = null;
  }
}
