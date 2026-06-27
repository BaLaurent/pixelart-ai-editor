import type { Command, Coord } from '$lib/contract';
import type { PointerEventData, ToolCtx, ToolHandler, ShapePreview } from './types.js';
import { mapPointerToCoord } from './viewMapping.js';

/** Derives ellipse parameters from an axis-aligned drag bounding box. */
function toEllipseParams(from: Coord, to: Coord): { center: Coord; rx: number; ry: number } {
  return {
    center: {
      x: Math.round((from.x + to.x) / 2),
      y: Math.round((from.y + to.y) / 2),
    },
    rx: Math.max(Math.abs(to.x - from.x) >> 1, 1),
    ry: Math.max(Math.abs(to.y - from.y) >> 1, 1),
  };
}

/**
 * Ellipse shape tool.
 *
 * Drag defines a bounding rectangle; center and radii are derived from it.
 * `filled` selects outline vs. solid fill.
 * Commits draw_ellipse on pointer up.
 *
 * The derived center/rx/ry are passed unchanged to the backend (M-03 determinism).
 */
export class EllipseTool implements ToolHandler {
  readonly #filled: boolean;

  constructor(filled = false) {
    this.#filled = filled;
  }

  #from: Coord | null = null;
  #preview: ShapePreview | null = null;

  onPointerDown(ev: PointerEventData, ctx: ToolCtx): Command[] {
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!at) return [];
    this.#from = at;
    const { center, rx, ry } = toEllipseParams(at, at);
    this.#preview = { kind: 'ellipse', center, rx, ry, color: ctx.color, filled: this.#filled };
    return [];
  }

  onPointerMove(ev: PointerEventData, ctx: ToolCtx): Command[] {
    if (!this.#from) return [];
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!at) return [];
    const { center, rx, ry } = toEllipseParams(this.#from, at);
    this.#preview = { kind: 'ellipse', center, rx, ry, color: ctx.color, filled: this.#filled };
    return [];
  }

  onPointerUp(ev: PointerEventData, ctx: ToolCtx): Command[] {
    const from = this.#from;
    this.#from = null;
    this.#preview = null;
    if (!from) return [];
    const to = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!to) return [];
    const { center, rx, ry } = toEllipseParams(from, to);
    return [{
      type: 'draw_ellipse',
      layer: ctx.layer ?? null,
      center,
      rx,
      ry,
      color: ctx.color,
      filled: this.#filled,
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
