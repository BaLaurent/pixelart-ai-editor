import type { Command, Coord } from '$lib/contract';
import type { PointerEventData, ToolCtx, ToolHandler } from './types.js';
import { mapPointerToCanvas } from './viewMapping.js';
import { bresenhamLine } from './bresenham.js';
import { getBrushPixels } from './brushShape.js';

/**
 * Eraser tool.
 *
 * Accumulates unique canvas positions during the stroke (Bresenham-interpolated)
 * and emits one CmdErase per unique pixel on pointer up.
 *
 * The contract provides no batch-erase command; erasing is the semantics of
 * 'erase' type, distinct from SetPixels with transparent color.
 */
export class EraserTool implements ToolHandler {
  #active = false;
  #seen = new Set<string>();
  #order: Coord[] = [];
  #lastCoord: Coord | null = null;

  onPointerDown(ev: PointerEventData, ctx: ToolCtx): Command[] {
    const at = mapPointerToCanvas(ev.clientX, ev.clientY, ctx.view);
    this.#active = true;
    this.#seen.clear();
    this.#order = [];
    this.#lastCoord = at;
    this.#accumulate(at, ctx);
    return [];
  }

  onPointerMove(ev: PointerEventData, ctx: ToolCtx): Command[] {
    if (!this.#active) return [];
    // Track the true (unclamped) pointer path so an excursion outside the frame
    // and back follows the real cursor; #accumulate clips out-of-bounds pixels.
    const at = mapPointerToCanvas(ev.clientX, ev.clientY, ctx.view);
    if (this.#lastCoord) {
      for (const p of bresenhamLine(this.#lastCoord, at)) {
        this.#accumulate(p, ctx);
      }
    }
    this.#lastCoord = at;
    return [];
  }

  onPointerUp(_ev: PointerEventData, ctx: ToolCtx): Command[] {
    if (!this.#active) return [];
    this.#active = false;
    const cmds: Command[] = this.#order.map((at) => ({
      type: 'erase' as const,
      layer_id: ctx.layer_id ?? null,
      layer_name: null,
      at,
    }));
    this.#seen.clear();
    this.#order = [];
    this.#lastCoord = null;
    return cmds;
  }

  getStrokePreview(): { pixels: Coord[] } | null {
    return this.#active ? { pixels: this.#order } : null;
  }

  cancel(): void {
    this.#active = false;
    this.#seen.clear();
    this.#order = [];
    this.#lastCoord = null;
  }

  #accumulate(center: Coord, ctx: ToolCtx): void {
    for (const p of getBrushPixels(center, ctx.brush, ctx.view.canvasWidth, ctx.view.canvasHeight)) {
      const k = `${p.x},${p.y}`;
      if (!this.#seen.has(k)) {
        this.#seen.add(k);
        this.#order.push(p);
      }
    }
  }
}
