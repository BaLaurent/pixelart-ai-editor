import type { Command, Coord } from '$lib/contract';
import type { PointerEventData, ToolCtx, ToolHandler, ShapePreview } from './types.js';
import { mapPointerToCoord } from './viewMapping.js';

/**
 * Bezier curve tool.
 *
 * Click to place control points (min 2, max 4).
 * After MAX_POINTS the curve is committed automatically.
 * Clicking the same pixel twice (same canvas coord) after >= 2 points commits early —
 * this is position-based, not time-based, so it is deterministic in tests.
 * Pointer move updates a live preview showing the tentative next point.
 * Cancel (Escape) resets all pending points.
 *
 * Commits a draw_curve command carrying all accumulated points.
 * Points are passed unchanged to the backend (M-03 determinism contract).
 */
const MIN_POINTS = 2;
const MAX_POINTS = 4;

export class CurveTool implements ToolHandler {
  #points: Coord[] = [];
  #preview: ShapePreview | null = null;
  /** Last successfully added canvas coordinate, used to detect same-position double-click. */
  #lastAdded: Coord | null = null;

  onPointerDown(ev: PointerEventData, ctx: ToolCtx): Command[] {
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!at) return [];

    // Same canvas pixel clicked twice with >= MIN_POINTS already placed → early commit.
    const samePosition = this.#lastAdded !== null
      && at.x === this.#lastAdded.x
      && at.y === this.#lastAdded.y
      && this.#points.length >= MIN_POINTS;

    if (samePosition) {
      return this.#commit(ctx);
    }

    this.#points.push(at);
    this.#lastAdded = at;
    this.#preview = { kind: 'curve', points: [...this.#points], color: ctx.color, filled: false };

    if (this.#points.length >= MAX_POINTS) {
      return this.#commit(ctx);
    }
    return [];
  }

  onPointerMove(ev: PointerEventData, ctx: ToolCtx): Command[] {
    if (this.#points.length === 0) return [];
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!at) return [];
    // Preview: current committed points + tentative endpoint
    this.#preview = {
      kind: 'curve',
      points: [...this.#points, at],
      color: ctx.color,
      filled: false,
    };
    return [];
  }

  onPointerUp(_ev: PointerEventData, _ctx: ToolCtx): Command[] {
    // Points are collected on down; up is a no-op.
    return [];
  }

  getPreview(): ShapePreview | null {
    return this.#preview;
  }

  cancel(): void {
    this.#points = [];
    this.#preview = null;
    this.#lastAdded = null;
  }

  #commit(ctx: ToolCtx): Command[] {
    const points = this.#points;
    this.#points = [];
    this.#preview = null;
    if (points.length < MIN_POINTS) return [];
    return [{ type: 'draw_curve', layer_id: ctx.layer_id ?? null, layer_name: null, points, color: ctx.color }];
  }
}
