import type { Command, Coord } from '$lib/contract';
import type { PointerEventData, ToolCtx, ToolHandler, ShapePreview } from './types.js';
import { mapPointerToCoord } from './viewMapping.js';

/**
 * Rectangle shape tool.
 *
 * Drag to define the bounding rectangle. `ctx.brush.filled` selects outline
 * vs. solid fill. Commits draw_rect on pointer up.
 * Endpoints passed unchanged to backend (M-03 determinism contract).
 */
export class RectTool implements ToolHandler {
  #from: Coord | null = null;
  #preview: ShapePreview | null = null;

  onPointerDown(ev: PointerEventData, ctx: ToolCtx): Command[] {
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!at) return [];
    this.#from = at;
    this.#preview = { kind: 'rect', from: at, to: at, color: ctx.color, filled: ctx.brush.filled ?? false };
    return [];
  }

  onPointerMove(ev: PointerEventData, ctx: ToolCtx): Command[] {
    if (!this.#from) return [];
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!at) return [];
    this.#preview = { kind: 'rect', from: this.#from, to: at, color: ctx.color, filled: ctx.brush.filled ?? false };
    return [];
  }

  onPointerUp(ev: PointerEventData, ctx: ToolCtx): Command[] {
    const from = this.#from;
    this.#from = null;
    this.#preview = null;
    if (!from) return [];
    const to = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!to) return [];
    return [{
      type: 'draw_rect',
      layer_id: ctx.layer_id ?? null,
      layer_name: null,
      from,
      to,
      color: ctx.color,
      filled: ctx.brush.filled ?? false,
    }];
  }

  getPreview(): ShapePreview | null {
    return this.#preview;
  }

  cancel(): void {
    this.#from = null;
    this.#preview = null;
  }
}
