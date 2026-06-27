import type { Coord } from '$lib/contract';

/**
 * Bresenham line algorithm.
 *
 * Returns every integer pixel coordinate on the segment from `from` to `to`
 * (both endpoints inclusive). Used by pencil / eraser to fill in gaps when
 * the pointer moves faster than events fire.
 */
export function bresenhamLine(from: Coord, to: Coord): Coord[] {
  const result: Coord[] = [];
  let x0 = from.x;
  let y0 = from.y;
  const x1 = to.x;
  const y1 = to.y;

  const dx = Math.abs(x1 - x0);
  const dy = Math.abs(y1 - y0);
  const sx = x0 < x1 ? 1 : -1;
  const sy = y0 < y1 ? 1 : -1;
  let err = dx - dy;

  for (;;) {
    result.push({ x: x0, y: y0 });
    if (x0 === x1 && y0 === y1) break;
    const e2 = 2 * err;
    if (e2 > -dy) { err -= dy; x0 += sx; }
    if (e2 < dx) { err += dx; y0 += sy; }
  }

  return result;
}
