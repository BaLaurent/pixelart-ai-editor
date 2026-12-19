import type { Command, Coord } from '$lib/contract';
import type { PointerEventData, ToolCtx, ToolHandler } from './types.js';
import { mapPointerToCanvas } from './viewMapping.js';
import { bresenhamLine } from './bresenham.js';
import { getBrushPixels } from './brushShape.js';

/**
 * Pencil tool — freehand drawing.
 *
 * Accumulates all stroke pixels during a pointer-down → move* → up sequence.
 * On pointer up, emits a single set_pixels command (one stroke = one undo step).
 * Bresenham interpolation fills gaps when the pointer moves faster than events fire.
 * Duplicate coordinates keep the last-written color.
 */
export class PencilTool implements ToolHandler {
  #active = false;
  /** Key = "x,y"; stores the final color at each canvas position. */
  #stroke = new Map<string, { at: Coord; color: string }>();
  /** Append-only first-seen coord order, returned by reference for the live preview. */
  #order: Coord[] = [];
  #lastCoord: Coord | null = null;

  onPointerDown(ev: PointerEventData, ctx: ToolCtx): Command[] {
    const at = mapPointerToCanvas(ev.clientX, ev.clientY, ctx.view);
    this.#active = true;
    this.#stroke.clear();
    this.#order = [];
    this.#lastCoord = at;
    this.#paint(at, ctx);
    return [];
  }

  onPointerMove(ev: PointerEventData, ctx: ToolCtx): Command[] {
    if (!this.#active) return [];
    // Track the true (unclamped) pointer path so an excursion outside the frame
    // and back follows the real cursor; #paint clips out-of-bounds pixels.
    const at = mapPointerToCanvas(ev.clientX, ev.clientY, ctx.view);
    if (this.#lastCoord) {
      for (const p of bresenhamLine(this.#lastCoord, at)) {
        this.#paint(p, ctx);
      }
    }
    this.#lastCoord = at;
    return [];
  }

  onPointerUp(_ev: PointerEventData, ctx: ToolCtx): Command[] {
    if (!this.#active) return [];
    this.#active = false;
    const pixels = [...this.#stroke.values()];
    this.#stroke.clear();
    this.#lastCoord = null;
    if (pixels.length === 0) return [];
    return [{ type: 'set_pixels', layer_id: ctx.layer_id ?? null, layer_name: null, pixels }];
  }

  getStrokePreview(): { pixels: Coord[] } | null {
    return this.#active ? { pixels: this.#order } : null;
  }

  cancel(): void {
    this.#active = false;
    this.#stroke.clear();
    this.#order = [];
    this.#lastCoord = null;
  }

  #paint(center: Coord, ctx: ToolCtx): void {
    for (const p of getBrushPixels(center, ctx.brush, ctx.view.canvasWidth, ctx.view.canvasHeight)) {
      const k = `${p.x},${p.y}`;
      if (!this.#stroke.has(k)) this.#order.push(p);
      this.#stroke.set(k, { at: p, color: ctx.color });
    }
  }
}
