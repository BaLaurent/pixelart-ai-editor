import type { Coord } from '$lib/contract';
import type { ShapePreview } from './types.js';

/**
 * Rasterise a live {@link ShapePreview} into the exact set of document pixels
 * the backend will paint when the gesture commits.
 *
 * These ports mirror the Rust core rasterisers in
 * `drawkov-core/src/ops/shapes.rs` byte-for-byte (same Bresenham boundary
 * rules, same midpoint-ellipse, same filled-ellipse scanline) so the overlay
 * preview lands on precisely the pixels that `draw_line` / `draw_rect` /
 * `draw_ellipse` / `draw_curve` will write. Pixels outside the canvas are
 * clipped, matching the backend's silent out-of-bounds skip.
 */
export function rasterizeShapePreview(
  preview: ShapePreview,
  width: number,
  height: number,
): Coord[] {
  let raw: Coord[];
  switch (preview.kind) {
    case 'line':
      raw = preview.from && preview.to ? bresenham(preview.from, preview.to) : [];
      break;
    case 'rect':
      raw =
        preview.from && preview.to
          ? rectRaster(preview.from, preview.to, preview.filled)
          : [];
      break;
    case 'ellipse':
      raw =
        preview.center && preview.rx !== undefined && preview.ry !== undefined
          ? ellipseRaster(preview.center, preview.rx, preview.ry, preview.filled)
          : [];
      break;
    case 'curve':
      raw = preview.points ? curveRaster(preview.points) : [];
      break;
  }
  return raw.filter((p) => p.x >= 0 && p.y >= 0 && p.x < width && p.y < height);
}

/**
 * Bresenham line — exact port of `bresenham_line` in shapes.rs.
 * The `>=`/`<=` error tests differ from the freehand `bresenhamLine` helper
 * (strict comparisons); the backend uses these, so the preview must too.
 */
function bresenham(from: Coord, to: Coord): Coord[] {
  const pts: Coord[] = [];
  let x0 = from.x;
  let y0 = from.y;
  const x1 = to.x;
  const y1 = to.y;
  const dx = Math.abs(x1 - x0);
  const dy = -Math.abs(y1 - y0);
  const sx = x0 < x1 ? 1 : -1;
  const sy = y0 < y1 ? 1 : -1;
  let err = dx + dy;
  for (;;) {
    pts.push({ x: x0, y: y0 });
    if (x0 === x1 && y0 === y1) break;
    const e2 = 2 * err;
    if (e2 >= dy) {
      err += dy;
      x0 += sx;
    }
    if (e2 <= dx) {
      err += dx;
      y0 += sy;
    }
  }
  return pts;
}

function rectRaster(from: Coord, to: Coord, filled: boolean): Coord[] {
  const xMin = Math.min(from.x, to.x);
  const yMin = Math.min(from.y, to.y);
  const xMax = Math.max(from.x, to.x);
  const yMax = Math.max(from.y, to.y);

  const unique = new Map<string, Coord>();
  const add = (x: number, y: number) => unique.set(`${x},${y}`, { x, y });

  if (filled) {
    for (let y = yMin; y <= yMax; y++) {
      for (let x = xMin; x <= xMax; x++) add(x, y);
    }
  } else {
    for (let x = xMin; x <= xMax; x++) {
      add(x, yMin);
      add(x, yMax);
    }
    for (let y = yMin; y <= yMax; y++) {
      add(xMin, y);
      add(xMax, y);
    }
  }
  return [...unique.values()];
}

function ellipseRaster(center: Coord, rx: number, ry: number, filled: boolean): Coord[] {
  const cx = center.x;
  const cy = center.y;
  const unique = new Map<string, Coord>();
  const add = (x: number, y: number) => unique.set(`${x},${y}`, { x, y });

  if (rx === 0 && ry === 0) {
    add(cx, cy);
  } else if (rx === 0) {
    for (let dy = -ry; dy <= ry; dy++) add(cx, cy + dy);
  } else if (ry === 0) {
    for (let dx = -rx; dx <= rx; dx++) add(cx + dx, cy);
  } else if (filled) {
    const rx2 = rx * rx;
    const ry2 = ry * ry;
    for (let dy = -ry; dy <= ry; dy++) {
      const ratio = 1 - (dy * dy) / (ry * ry);
      if (ratio < 0) continue;
      const xExt = Math.trunc(rx * Math.sqrt(ratio));
      for (let dx = -xExt; dx <= xExt; dx++) {
        if (dx * dx * ry2 + dy * dy * rx2 <= rx2 * ry2) add(cx + dx, cy + dy);
      }
    }
  } else {
    for (const [px, py] of midpointEllipse(cx, cy, rx, ry)) add(px, py);
  }
  return [...unique.values()];
}

/** Midpoint ellipse outline — exact port of `midpoint_ellipse` in shapes.rs. */
function midpointEllipse(cx: number, cy: number, rx: number, ry: number): Array<[number, number]> {
  const pts: Array<[number, number]> = [];
  const rx2 = rx * rx;
  const ry2 = ry * ry;
  const twoRx2 = 2 * rx2;
  const twoRy2 = 2 * ry2;

  let x = 0;
  let y = ry;
  let px = 0;
  let py = twoRx2 * y;

  const plot4 = () => {
    pts.push([cx + x, cy + y]);
    pts.push([cx - x, cy + y]);
    pts.push([cx + x, cy - y]);
    pts.push([cx - x, cy - y]);
  };

  plot4();

  // Region 1: |slope| < 1
  let p = ry2 - rx2 * ry + Math.trunc((rx2 + 2) / 4);
  while (px < py) {
    x += 1;
    px += twoRy2;
    if (p < 0) {
      p += ry2 + px;
    } else {
      y -= 1;
      py -= twoRx2;
      p += ry2 + px - py;
    }
    plot4();
  }

  // Region 2: |slope| > 1
  let p2 = Math.round((ry * (x + 0.5)) ** 2 + (rx * (y - 1)) ** 2 - (rx * ry) ** 2);
  while (y > 0) {
    y -= 1;
    py -= twoRx2;
    if (p2 > 0) {
      p2 += rx2 - py;
    } else {
      x += 1;
      px += twoRy2;
      p2 += rx2 - py + px;
    }
    plot4();
  }
  return pts;
}

function curveRaster(points: Coord[]): Coord[] {
  const unique = new Map<string, Coord>();
  for (let i = 0; i + 1 < points.length; i++) {
    for (const p of bresenham(points[i], points[i + 1])) {
      unique.set(`${p.x},${p.y}`, p);
    }
  }
  return [...unique.values()];
}
