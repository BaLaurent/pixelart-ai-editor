import type { Command, Coord } from '$lib/contract';
import type { PointerEventData, ToolCtx, ToolHandler } from './types.js';
import { mapPointerToCoord } from './viewMapping.js';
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
  #coords = new Map<string, Coord>();
  #lastCoord: Coord | null = null;

  onPointerDown(ev: PointerEventData, ctx: ToolCtx): Command[] {
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!at) return [];
    this.#active = true;
    this.#seen.clear();
    this.#coords.clear();
    this.#lastCoord = at;
    this.#accumulate(at, ctx);
    return [];
  }

  onPointerMove(ev: PointerEventData, ctx: ToolCtx): Command[] {
    if (!this.#active) return [];
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!at) return [];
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
    const cmds: Command[] = [...this.#coords.values()].map((at) => ({
      type: 'erase' as const,
      layer: ctx.layer ?? null,
      at,
    }));
    this.#seen.clear();
    this.#coords.clear();
    this.#lastCoord = null;
    return cmds;
  }

  cancel(): void {
    this.#active = false;
    this.#seen.clear();
    this.#coords.clear();
    this.#lastCoord = null;
  }

  #accumulate(center: Coord, ctx: ToolCtx): void {
    for (const p of getBrushPixels(center, ctx.brush, ctx.view.canvasWidth, ctx.view.canvasHeight)) {
      const k = `${p.x},${p.y}`;
      if (!this.#seen.has(k)) {
        this.#seen.add(k);
        this.#coords.set(k, p);
      }
    }
  }
}
