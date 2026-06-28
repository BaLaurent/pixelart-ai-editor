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
 * Region of matching colour selected from `seed`.
 *
 * `colorAt` returns a packed RGBA colour for a canvas pixel. By default the
 * selection is the contiguous region of identical colour reachable from `seed`
 * (4-connectivity). `opts.tolerance` widens the match to colours within a
 * per-channel max distance; `opts.contact` extends the flood to diagonal
 * (corner) neighbours (8-connectivity); `opts.contiguous === false` selects
 * every matching pixel on the layer instead of flood-filling from the seed.
 */
export function wandMask(
  seed: Coord,
  colorAt: (x: number, y: number) => number,
  w: number,
  h: number,
  opts?: { tolerance?: number; contiguous?: boolean; contact?: boolean },
): Coord[] {
  if (seed.x < 0 || seed.y < 0 || seed.x >= w || seed.y >= h) return [];
  const target = colorAt(seed.x, seed.y);
  const tolerance = opts?.tolerance ?? 0;
  const contiguous = opts?.contiguous !== false;

  const matches = (c: number): boolean => {
    if (!tolerance) return c === target;
    const dr = Math.abs(((c >>> 24) & 0xff) - ((target >>> 24) & 0xff));
    const dg = Math.abs(((c >>> 16) & 0xff) - ((target >>> 16) & 0xff));
    const db = Math.abs(((c >>> 8) & 0xff) - ((target >>> 8) & 0xff));
    const da = Math.abs((c & 0xff) - (target & 0xff));
    return Math.max(dr, dg, db, da) <= tolerance;
  };

  const out: Coord[] = [];

  if (!contiguous) {
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        if (matches(colorAt(x, y))) out.push({ x, y });
      }
    }
    return out;
  }

  const seen = new Set<string>([`${seed.x},${seed.y}`]);
  const stack: Coord[] = [seed];
  while (stack.length > 0) {
    const p = stack.pop() as Coord;
    if (!matches(colorAt(p.x, p.y))) continue;
    out.push(p);
    const neighbors: Coord[] = [
      { x: p.x + 1, y: p.y },
      { x: p.x - 1, y: p.y },
      { x: p.x, y: p.y + 1 },
      { x: p.x, y: p.y - 1 },
    ];
    if (opts?.contact) {
      neighbors.push(
        { x: p.x + 1, y: p.y + 1 },
        { x: p.x + 1, y: p.y - 1 },
        { x: p.x - 1, y: p.y + 1 },
        { x: p.x - 1, y: p.y - 1 },
      );
    }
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

/** Union of two pixel masks, deduplicated by coordinate. */
export function unionMasks(a: Coord[], b: Coord[]): Coord[] {
  const keyed = new Map<string, Coord>();
  for (const p of a) keyed.set(`${p.x},${p.y}`, p);
  for (const p of b) keyed.set(`${p.x},${p.y}`, p);
  return [...keyed.values()];
}

/** Pixels of `a` with every pixel of `b` removed. */
export function subtractMasks(a: Coord[], b: Coord[]): Coord[] {
  const remove = new Set(b.map((p) => `${p.x},${p.y}`));
  return a.filter((p) => !remove.has(`${p.x},${p.y}`));
}
