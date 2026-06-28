import type { Coord } from '$lib/contract';

/**
 * Pure builders that turn a select-tool gesture into the set of selected canvas
 * pixels. The result is sent to the backend (`select_region` / `select_mask`)
 * and mirrored in the selection store so the overlay can outline the true shape.
 *
 * All builders clip to `[0,w) × [0,h)`.
 */

/** Filled axis-aligned rectangle between two inclusive corners. */
export function rectMask(from: Coord, to: Coord, w: number, h: number): Coord[] {
  const xMin = Math.max(0, Math.min(from.x, to.x));
  const yMin = Math.max(0, Math.min(from.y, to.y));
  const xMax = Math.min(w - 1, Math.max(from.x, to.x));
  const yMax = Math.min(h - 1, Math.max(from.y, to.y));
  const out: Coord[] = [];
  for (let y = yMin; y <= yMax; y++) {
    for (let x = xMin; x <= xMax; x++) out.push({ x, y });
  }
  return out;
}

/**
 * Filled polygon enclosed by the traced lasso `path` (implicitly closed).
 * Even-odd scanline fill sampled at pixel centres; polygon vertices are always
 * included so a degenerate (thin) path still selects something.
 */
export function lassoMask(path: Coord[], w: number, h: number): Coord[] {
  const keyed = new Map<string, Coord>();
  const add = (x: number, y: number) => {
    if (x >= 0 && y >= 0 && x < w && y < h) keyed.set(`${x},${y}`, { x, y });
  };
  for (const p of path) add(p.x, p.y);
  if (path.length < 3) return [...keyed.values()];

  let yMin = Infinity;
  let yMax = -Infinity;
  for (const p of path) {
    yMin = Math.min(yMin, p.y);
    yMax = Math.max(yMax, p.y);
  }
  const n = path.length;
  const y0 = Math.max(0, Math.ceil(yMin));
  const y1 = Math.min(h - 1, Math.floor(yMax));
  for (let y = y0; y <= y1; y++) {
    const yc = y + 0.5;
    const xs: number[] = [];
    for (let i = 0; i < n; i++) {
      const a = path[i];
      const b = path[(i + 1) % n];
      // Edge crosses the scanline (half-open to avoid double-counting vertices).
      if ((a.y <= yc && b.y > yc) || (b.y <= yc && a.y > yc)) {
        xs.push(a.x + ((yc - a.y) / (b.y - a.y)) * (b.x - a.x));
      }
    }
    xs.sort((p, q) => p - q);
    for (let k = 0; k + 1 < xs.length; k += 2) {
      const xStart = Math.max(0, Math.ceil(xs[k] - 0.5));
      const xEnd = Math.min(w - 1, Math.floor(xs[k + 1] - 0.5));
      for (let x = xStart; x <= xEnd; x++) add(x, y);
    }
  }
  return [...keyed.values()];
}

/**
 * Contiguous region of identical colour reachable from `seed` (4-connectivity).
 * `colorAt` returns a comparable packed colour for a canvas pixel.
 */
export function wandMask(
  seed: Coord,
  colorAt: (x: number, y: number) => number,
  w: number,
  h: number,
): Coord[] {
  if (seed.x < 0 || seed.y < 0 || seed.x >= w || seed.y >= h) return [];
  const target = colorAt(seed.x, seed.y);
  const out: Coord[] = [];
  const seen = new Set<string>([`${seed.x},${seed.y}`]);
  const stack: Coord[] = [seed];
  while (stack.length > 0) {
    const p = stack.pop() as Coord;
    if (colorAt(p.x, p.y) !== target) continue;
    out.push(p);
    const neighbors: Coord[] = [
      { x: p.x + 1, y: p.y },
      { x: p.x - 1, y: p.y },
      { x: p.x, y: p.y + 1 },
      { x: p.x, y: p.y - 1 },
    ];
    for (const nb of neighbors) {
      if (nb.x < 0 || nb.y < 0 || nb.x >= w || nb.y >= h) continue;
      const k = `${nb.x},${nb.y}`;
      if (seen.has(k)) continue;
      seen.add(k);
      stack.push(nb);
    }
  }
  return out;
}
