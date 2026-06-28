/**
 * Cursor / brush-preview overlay for the Drawkov canvas.
 *
 * This draws onto a transparent sibling `<canvas>` stacked on top of the main
 * render canvas.  It mirrors the renderer's device-space transform exactly
 * (see render/view.ts `pixelToScreen`):
 *
 *   screen (CSS px)   = docPx * zoom + pan
 *   backing-store px  = docPx * (zoom * dpr) + pan * dpr
 *
 * so cell size = `zoom * dpr` and the document origin sits at `pan * dpr`.
 * Everything here is drawn under the identity transform in backing-store pixels.
 *
 * Two responsibilities, both GIMP-like:
 *  1. Live stroke feedback — the pixels painted *so far* in the current stroke,
 *     filled immediately (the main canvas only repaints after the stroke
 *     commits on pointer-up).
 *  2. Brush cursor — a dashed silhouette of the brush footprint at the pointer
 *     plus a centre crosshair, so the user sees where paint will land.
 */

import type { Coord } from '$lib/contract';

/** A single axis-aligned edge on the integer document grid (corner coords). */
export interface Segment {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

/**
 * Outline (silhouette) of a set of document pixels: every cell edge that is
 * *not* shared with another occupied cell.  Shared interior edges are omitted,
 * so the result is the clean perimeter of the footprint.
 *
 * Pure — unit-tested independently of any canvas context.
 *   1 pixel            → 4 edges
 *   2 adjacent pixels  → 6 edges (the shared edge is dropped)
 */
export function footprintOutlineSegments(pixels: Coord[]): Segment[] {
  const occ = new Set<string>();
  for (const p of pixels) occ.add(`${p.x},${p.y}`);

  const segs: Segment[] = [];
  for (const p of pixels) {
    const { x, y } = p;
    if (!occ.has(`${x},${y - 1}`)) segs.push({ x1: x, y1: y, x2: x + 1, y2: y });         // top
    if (!occ.has(`${x},${y + 1}`)) segs.push({ x1: x, y1: y + 1, x2: x + 1, y2: y + 1 }); // bottom
    if (!occ.has(`${x - 1},${y}`)) segs.push({ x1: x, y1: y, x2: x, y2: y + 1 });         // left
    if (!occ.has(`${x + 1},${y}`)) segs.push({ x1: x + 1, y1: y, x2: x + 1, y2: y + 1 }); // right
  }
  return segs;
}

/** Live stroke being drawn this gesture (pixels already accumulated). */
export interface LiveStroke {
  pixels: Coord[];
  /** Resolved CSS fill (`rgba(...)`). Ignored when `erase` is true. */
  css: string;
  /** Eraser stroke → draw a translucent marker instead of an opaque fill. */
  erase: boolean;
}

/** A single document pixel filled with an explicit colour (move-tool ghost). */
export interface ColoredCell {
  x: number;
  y: number;
  /** Resolved CSS fill (`rgba(...)`). */
  css: string;
}

export interface OverlayInput {
  /** Backing-store dimensions of the overlay canvas (device px). */
  width: number;
  height: number;
  /** Device-pixel ratio (must match the renderer's). */
  dpr: number;
  /** View transform in CSS pixels (same values fed to the renderer). */
  zoom: number;
  panX: number;
  panY: number;
  /** Pixels painted so far in the active stroke, or null when idle. */
  stroke: LiveStroke | null;
  /** Brush footprint under the cursor (document pixels), or null. */
  footprint: Coord[] | null;
  /** Hovered document pixel for the crosshair, or null. */
  crosshair: Coord | null;
  /** Active rectangular selection marquee (committed or live), or null. */
  marquee: { from: Coord; to: Coord } | null;
  /** Live lasso path (canvas pixels) during a freehand select drag, or null. */
  lassoPath: Coord[] | null;
  /** Committed selection mask (canvas pixels) outlined as marching ants, or null. */
  selectionMask: Coord[] | null;
  /**
   * Full-colour cells painted at arbitrary document pixels — used by the move
   * tool to show the lifted selection content floating at its drag offset while
   * the source is cleared on the main canvas. Null when idle.
   */
  coloredCells: ColoredCell[] | null;
  /**
   * Resize-handle anchor points (grid-corner coordinates, may be fractional) for
   * the transform tool's selection bounding box. Null when not transforming.
   */
  transformHandles: Coord[] | null;
}

const STROKE_ERASE_FILL = 'rgba(255, 255, 255, 0.35)';
const OUTLINE_LIGHT = 'rgba(255, 255, 255, 0.9)';
const OUTLINE_DARK = 'rgba(0, 0, 0, 0.85)';

/**
 * Repaint the whole overlay from scratch.  Cheap: the overlay only ever holds
 * a brush cursor and the in-progress stroke, never the full document.
 */
export function renderOverlay(ctx: CanvasRenderingContext2D, input: OverlayInput): void {
  const { width, height, dpr, zoom, panX, panY } = input;

  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, width, height);
  ctx.imageSmoothingEnabled = false;

  const cell = zoom * dpr;
  if (cell <= 0) return;
  const ox = panX * dpr;
  const oy = panY * dpr;
  const devX = (gx: number) => ox + gx * cell;
  const devY = (gy: number) => oy + gy * cell;

  // 1. Live stroke fill — instant feedback before the commit lands.
  if (input.stroke && input.stroke.pixels.length > 0) {
    ctx.fillStyle = input.stroke.erase ? STROKE_ERASE_FILL : input.stroke.css;
    const span = Math.ceil(cell);
    for (const p of input.stroke.pixels) {
      ctx.fillRect(Math.round(devX(p.x)), Math.round(devY(p.y)), span, span);
    }
  }

  // 1b. Move-tool ghost — the lifted selection content floating at its offset.
  if (input.coloredCells && input.coloredCells.length > 0) {
    const span = Math.ceil(cell);
    for (const c of input.coloredCells) {
      ctx.fillStyle = c.css;
      ctx.fillRect(Math.round(devX(c.x)), Math.round(devY(c.y)), span, span);
    }
  }

  // 2. Brush footprint silhouette — dashed two-tone, visible on any background.
  if (input.footprint && input.footprint.length > 0) {
    drawOutline(ctx, footprintOutlineSegments(input.footprint), devX, devY);
  }

  // 3. Centre crosshair on the hovered pixel.
  if (input.crosshair) {
    drawCrosshair(ctx, devX(input.crosshair.x + 0.5), devY(input.crosshair.y + 0.5), dpr);
  }

  // 4. Selection marquee — marching ants around the active selection rect.
  if (input.marquee) {
    const { from, to } = input.marquee;
    const gx0 = Math.min(from.x, to.x);
    const gy0 = Math.min(from.y, to.y);
    const gx1 = Math.max(from.x, to.x) + 1;
    const gy1 = Math.max(from.y, to.y) + 1;
    const rect = new Path2D();
    rect.rect(
      Math.round(devX(gx0)),
      Math.round(devY(gy0)),
      Math.round(devX(gx1) - devX(gx0)),
      Math.round(devY(gy1) - devY(gy0)),
    );
    strokeMarchingAnts(ctx, rect);
  }

  // 5. Live lasso path — connected polyline through the traced pixel centres.
  if (input.lassoPath && input.lassoPath.length > 1) {
    const path = new Path2D();
    path.moveTo(devX(input.lassoPath[0].x + 0.5), devY(input.lassoPath[0].y + 0.5));
    for (let i = 1; i < input.lassoPath.length; i++) {
      path.lineTo(devX(input.lassoPath[i].x + 0.5), devY(input.lassoPath[i].y + 0.5));
    }
    strokeMarchingAnts(ctx, path);
  }

  // 6. Committed selection — marching-ants outline of the true mask shape.
  if (input.selectionMask && input.selectionMask.length > 0) {
    drawOutline(ctx, footprintOutlineSegments(input.selectionMask), devX, devY);
  }

  // 7. Transform handles — solid squares at the selection bbox corners/edges.
  if (input.transformHandles && input.transformHandles.length > 0) {
    drawHandles(ctx, input.transformHandles, devX, devY);
  }
}

function drawOutline(
  ctx: CanvasRenderingContext2D,
  segs: Segment[],
  devX: (g: number) => number,
  devY: (g: number) => number,
): void {
  if (segs.length === 0) return;

  const path = new Path2D();
  for (const s of segs) {
    path.moveTo(Math.round(devX(s.x1)), Math.round(devY(s.y1)));
    path.lineTo(Math.round(devX(s.x2)), Math.round(devY(s.y2)));
  }
  strokeMarchingAnts(ctx, path);
}

/** Solid resize handles (light square + dark border) at grid-corner points. */
function drawHandles(
  ctx: CanvasRenderingContext2D,
  handles: Coord[],
  devX: (g: number) => number,
  devY: (g: number) => number,
): void {
  const size = 7;
  const half = size / 2;
  ctx.setLineDash([]);
  for (const h of handles) {
    const x = Math.round(devX(h.x) - half);
    const y = Math.round(devY(h.y) - half);
    ctx.fillStyle = OUTLINE_LIGHT;
    ctx.fillRect(x, y, size, size);
    ctx.lineWidth = 1;
    ctx.strokeStyle = OUTLINE_DARK;
    ctx.strokeRect(x + 0.5, y + 0.5, size - 1, size - 1);
  }
}

/** Two-tone marching-ants stroke: light solid underlay + dark dashes on top. */
function strokeMarchingAnts(ctx: CanvasRenderingContext2D, path: Path2D): void {
  ctx.setLineDash([]);
  ctx.lineWidth = 2;
  ctx.strokeStyle = OUTLINE_LIGHT;
  ctx.stroke(path);

  ctx.setLineDash([4, 4]);
  ctx.lineWidth = 1;
  ctx.strokeStyle = OUTLINE_DARK;
  ctx.stroke(path);
  ctx.setLineDash([]);
}

function drawCrosshair(ctx: CanvasRenderingContext2D, cx: number, cy: number, dpr: number): void {
  const arm = 5 * dpr;
  const path = new Path2D();
  path.moveTo(cx - arm, cy);
  path.lineTo(cx + arm, cy);
  path.moveTo(cx, cy - arm);
  path.lineTo(cx, cy + arm);

  ctx.setLineDash([]);
  ctx.lineWidth = 3;
  ctx.strokeStyle = OUTLINE_LIGHT;
  ctx.stroke(path);
  ctx.lineWidth = 1;
  ctx.strokeStyle = OUTLINE_DARK;
  ctx.stroke(path);
}
