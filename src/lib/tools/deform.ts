/**
 * Pure geometry + command builders for selection deformation (flip / rotate /
 * scale). These mirror the backend ops in `drawkov-core` exactly so the live
 * overlay preview matches the committed result:
 *
 *   - flip / rotate: forward-map every selected pixel, anchored at the selection
 *     bounding-box top-left, clipped to the canvas.
 *   - scale: nearest-neighbour backward-map of the bbox content into a
 *     `width`×`height` destination rectangle at `origin`.
 *
 * Everything here is side-effect free and unit-tested independently of Svelte
 * or any canvas context.
 */

import type { Command, Coord, TransformOp } from '$lib/contract';

/** Inclusive integer bounding box of a pixel set, plus its cell dimensions. */
export interface Bounds {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
  /** Width in cells (maxX - minX + 1). */
  w: number;
  /** Height in cells (maxY - minY + 1). */
  h: number;
}

/** A single document pixel filled with a resolved CSS colour (preview ghost). */
export interface Cell {
  x: number;
  y: number;
  css: string;
}

/** The eight resize handles around a selection's bounding box. */
export type HandleId = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w';

/** A handle anchored at a grid-corner coordinate (`gx`/`gy` may be fractional). */
export interface Handle {
  id: HandleId;
  gx: number;
  gy: number;
}

/** Inclusive bounding box of `mask`, or null when empty. */
export function selectionBounds(mask: Coord[]): Bounds | null {
  if (mask.length === 0) return null;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const p of mask) {
    if (p.x < minX) minX = p.x;
    if (p.y < minY) minY = p.y;
    if (p.x > maxX) maxX = p.x;
    if (p.y > maxY) maxY = p.y;
  }
  return { minX, minY, maxX, maxY, w: maxX - minX + 1, h: maxY - minY + 1 };
}

/**
 * Forward-map one pixel under `op`, anchored at the bbox top-left. Used both to
 * build a preview mask and (with colour) the committed footprint.
 */
export function transformPoint(x: number, y: number, op: TransformOp, b: Bounds): Coord {
  const rx = x - b.minX;
  const ry = y - b.minY;
  switch (op) {
    case 'flip_h':
      return { x: b.minX + (b.w - 1 - rx), y };
    case 'flip_v':
      return { x, y: b.minY + (b.h - 1 - ry) };
    case 'rotate_180':
      return { x: b.minX + (b.w - 1 - rx), y: b.minY + (b.h - 1 - ry) };
    case 'rotate_cw':
      return { x: b.minX + (b.h - 1 - ry), y: b.minY + rx };
    case 'rotate_ccw':
      return { x: b.minX + ry, y: b.minY + (b.w - 1 - rx) };
  }
}

function inCanvas(x: number, y: number, canvasW: number, canvasH: number): boolean {
  return x >= 0 && y >= 0 && x < canvasW && y < canvasH;
}

/** New selection mask after a flip / rotate (clipped + de-duplicated). */
export function transformMask(
  mask: Coord[],
  op: TransformOp,
  canvasW: number,
  canvasH: number,
): Coord[] {
  const b = selectionBounds(mask);
  if (!b) return [];
  const seen = new Set<string>();
  const out: Coord[] = [];
  for (const p of mask) {
    const d = transformPoint(p.x, p.y, op, b);
    if (!inCanvas(d.x, d.y, canvasW, canvasH)) continue;
    const k = `${d.x},${d.y}`;
    if (seen.has(k)) continue;
    seen.add(k);
    out.push(d);
  }
  return out;
}

/**
 * New selection mask after a nearest-neighbour scale of `mask`'s bbox into a
 * `width`×`height` rectangle at `origin` (clipped to canvas).
 */
export function scaleMask(
  mask: Coord[],
  origin: Coord,
  width: number,
  height: number,
  canvasW: number,
  canvasH: number,
): Coord[] {
  const b = selectionBounds(mask);
  if (!b || width <= 0 || height <= 0) return [];
  const member = new Set(mask.map((p) => `${p.x},${p.y}`));
  const out: Coord[] = [];
  for (let dy = 0; dy < height; dy++) {
    const sy = Math.floor((dy * b.h) / height);
    for (let dx = 0; dx < width; dx++) {
      const sx = Math.floor((dx * b.w) / width);
      if (!member.has(`${b.minX + sx},${b.minY + sy}`)) continue;
      const x = origin.x + dx;
      const y = origin.y + dy;
      if (inCanvas(x, y, canvasW, canvasH)) out.push({ x, y });
    }
  }
  return out;
}

/**
 * Resampled colour cells for the live scale preview. `cells` are the lifted
 * source colours (non-transparent selected pixels); `b` is the FULL selection
 * bbox (so scale factors match the backend even with transparent pixels).
 */
export function resampleCells(
  cells: Cell[],
  b: Bounds,
  origin: Coord,
  width: number,
  height: number,
  canvasW: number,
  canvasH: number,
): Cell[] {
  if (width <= 0 || height <= 0) return [];
  const lut = new Map<string, string>();
  for (const c of cells) lut.set(`${c.x},${c.y}`, c.css);
  const out: Cell[] = [];
  for (let dy = 0; dy < height; dy++) {
    const sy = Math.floor((dy * b.h) / height);
    for (let dx = 0; dx < width; dx++) {
      const sx = Math.floor((dx * b.w) / width);
      const css = lut.get(`${b.minX + sx},${b.minY + sy}`);
      if (css === undefined) continue;
      const x = origin.x + dx;
      const y = origin.y + dy;
      if (inCanvas(x, y, canvasW, canvasH)) out.push({ x, y, css });
    }
  }
  return out;
}

/** The eight bbox handles at their grid-corner / edge-midpoint coordinates. */
export function selectionHandles(b: Bounds): Handle[] {
  const gx0 = b.minX;
  const gy0 = b.minY;
  const gx1 = b.maxX + 1;
  const gy1 = b.maxY + 1;
  const cx = (gx0 + gx1) / 2;
  const cy = (gy0 + gy1) / 2;
  return [
    { id: 'nw', gx: gx0, gy: gy0 },
    { id: 'n', gx: cx, gy: gy0 },
    { id: 'ne', gx: gx1, gy: gy0 },
    { id: 'e', gx: gx1, gy: cy },
    { id: 'se', gx: gx1, gy: gy1 },
    { id: 's', gx: cx, gy: gy1 },
    { id: 'sw', gx: gx0, gy: gy1 },
    { id: 'w', gx: gx0, gy: cy },
  ];
}

/** Nearest handle within `tol` grid units of `(gx, gy)`, or null. */
export function hitTestHandle(
  handles: Handle[],
  gx: number,
  gy: number,
  tol: number,
): HandleId | null {
  let best: HandleId | null = null;
  let bestD = tol * tol;
  for (const h of handles) {
    const ddx = h.gx - gx;
    const ddy = h.gy - gy;
    const d = ddx * ddx + ddy * ddy;
    if (d <= bestD) {
      bestD = d;
      best = h.id;
    }
  }
  return best;
}

/** Options for `resizeFromHandle`: aspect-ratio lock + integer-factor snapping. */
export interface ResizeOptions {
  /** Constrain to the original aspect ratio (uniform scale). */
  lockAspect?: boolean;
  /** Snap each axis to the nearest integer up-factor (×k) or down-divisor (÷k). */
  snapInteger?: boolean;
  /** Original width to measure factors / aspect against (defaults to `b.w`). */
  origW?: number;
  /** Original height to measure factors / aspect against (defaults to `b.h`). */
  origH?: number;
}

/**
 * Snap `dest` so its ratio to `orig` is a clean integer factor: `orig × k` when
 * growing, `round(orig / k)` (k ≥ 2) when shrinking. Keeps scaled pixel art on
 * the grid — lossless integer upscale, regular integer downscale.
 */
export function snapToIntegerFactor(orig: number, dest: number): number {
  if (orig <= 0) return Math.max(1, Math.round(dest));
  if (dest >= orig) return orig * Math.max(1, Math.round(dest / orig));
  return Math.max(1, Math.round(orig / Math.max(2, Math.round(orig / dest))));
}

/**
 * Destination rectangle when dragging `id` to grid-corner `(cursorGX, cursorGY)`.
 * The opposite edge(s) stay anchored; edges the handle doesn't control keep the
 * original extent. Minimum size is 1 cell. `opts` can lock the aspect ratio or
 * snap to integer factors (both measured against `origW`/`origH`, defaulting to
 * `b`'s size). Callers should clamp the cursor to the canvas.
 */
export function resizeFromHandle(
  id: HandleId,
  b: Bounds,
  cursorGX: number,
  cursorGY: number,
  opts: ResizeOptions = {},
): { origin: Coord; width: number; height: number } {
  const gx0 = b.minX;
  const gy0 = b.minY;
  const gx1 = b.maxX + 1;
  const gy1 = b.maxY + 1;
  const origW = opts.origW ?? b.w;
  const origH = opts.origH ?? b.h;

  const controlsLeft = id === 'nw' || id === 'w' || id === 'sw';
  const controlsRight = id === 'ne' || id === 'e' || id === 'se';
  const controlsTop = id === 'nw' || id === 'n' || id === 'ne';
  const controlsBottom = id === 'sw' || id === 's' || id === 'se';

  let width = b.w;
  let height = b.h;
  if (controlsRight) width = Math.max(1, Math.round(cursorGX) - gx0);
  else if (controlsLeft) width = Math.max(1, gx1 - Math.min(gx1 - 1, Math.round(cursorGX)));
  if (controlsBottom) height = Math.max(1, Math.round(cursorGY) - gy0);
  else if (controlsTop) height = Math.max(1, gy1 - Math.min(gy1 - 1, Math.round(cursorGY)));

  if (opts.lockAspect && origW > 0 && origH > 0) {
    const horiz = controlsLeft || controlsRight;
    const vert = controlsTop || controlsBottom;
    const fx = width / origW;
    const fy = height / origH;
    const f = horiz && vert ? Math.max(fx, fy) : horiz ? fx : fy;
    width = Math.max(1, Math.round(origW * f));
    height = Math.max(1, Math.round(origH * f));
  }
  if (opts.snapInteger) {
    width = snapToIntegerFactor(origW, width);
    height = snapToIntegerFactor(origH, height);
  }

  const left = controlsLeft ? gx1 - width : gx0;
  const top = controlsTop ? gy1 - height : gy0;
  return { origin: { x: left, y: top }, width, height };
}

/** Build a `transform_selection` command for `op`. */
export function transformSelectionCmd(op: TransformOp): Command {
  return { type: 'transform_selection', op };
}

/** Build a `scale_selection` command. */
export function scaleSelectionCmd(origin: Coord, width: number, height: number): Command {
  return { type: 'scale_selection', origin, width, height };
}
