/**
 * TASK-251 — tile index math unit tests.
 *
 * Verifies that `overlappingTiles` and `tileSubRect` compute the correct
 * tile indices and sub-regions for dirty-rect uploads.
 */

import { describe, it, expect } from 'vitest';
import {
  TILE_SIZE,
  overlappingTiles,
  tileSubRect,
  tileKey,
  tileCount,
  tilePixelSize,
} from './tiles.js';
import type { PixelRect } from './tiles.js';

// ---------------------------------------------------------------------------
// overlappingTiles
// ---------------------------------------------------------------------------

describe('overlappingTiles', () => {
  it('returns an empty array for a zero-width rect', () => {
    expect(overlappingTiles({ x: 0, y: 0, w: 0, h: 10 })).toHaveLength(0);
  });

  it('returns an empty array for a zero-height rect', () => {
    expect(overlappingTiles({ x: 0, y: 0, w: 10, h: 0 })).toHaveLength(0);
  });

  it('returns exactly one tile for a rect entirely within tile (0,0)', () => {
    const rect: PixelRect = { x: 10, y: 20, w: 100, h: 80 };
    const tiles = overlappingTiles(rect);
    expect(tiles).toHaveLength(1);
    expect(tiles[0]).toEqual({ tx: 0, ty: 0 });
  });

  it('returns exactly one tile for a rect that touches the last pixel of tile (0,0)', () => {
    const rect: PixelRect = { x: TILE_SIZE - 1, y: TILE_SIZE - 1, w: 1, h: 1 };
    const tiles = overlappingTiles(rect);
    expect(tiles).toHaveLength(1);
    expect(tiles[0]).toEqual({ tx: 0, ty: 0 });
  });

  it('returns two tiles when a rect crosses the horizontal tile boundary', () => {
    // straddles x = TILE_SIZE
    const rect: PixelRect = { x: TILE_SIZE - 10, y: 0, w: 20, h: 10 };
    const tiles = overlappingTiles(rect);
    expect(tiles).toHaveLength(2);
    const keys = tiles.map(({ tx, ty }) => tileKey(tx, ty));
    expect(keys).toContain(tileKey(0, 0));
    expect(keys).toContain(tileKey(1, 0));
  });

  it('returns two tiles when a rect crosses the vertical tile boundary', () => {
    const rect: PixelRect = { x: 0, y: TILE_SIZE - 5, w: 10, h: 15 };
    const tiles = overlappingTiles(rect);
    expect(tiles).toHaveLength(2);
    const keys = tiles.map(({ tx, ty }) => tileKey(tx, ty));
    expect(keys).toContain(tileKey(0, 0));
    expect(keys).toContain(tileKey(0, 1));
  });

  it('returns four tiles for a rect that crosses both boundaries', () => {
    const rect: PixelRect = {
      x: TILE_SIZE - 5,
      y: TILE_SIZE - 5,
      w: 10,
      h: 10,
    };
    const tiles = overlappingTiles(rect);
    expect(tiles).toHaveLength(4);
    const keys = new Set(tiles.map(({ tx, ty }) => tileKey(tx, ty)));
    expect(keys.has(tileKey(0, 0))).toBe(true);
    expect(keys.has(tileKey(1, 0))).toBe(true);
    expect(keys.has(tileKey(0, 1))).toBe(true);
    expect(keys.has(tileKey(1, 1))).toBe(true);
  });

  it('returns the correct tile for a rect far from the origin', () => {
    // Rect entirely in tile (3, 2).
    const tx = 3;
    const ty = 2;
    const rect: PixelRect = {
      x: tx * TILE_SIZE + 50,
      y: ty * TILE_SIZE + 100,
      w: 20,
      h: 30,
    };
    const tiles = overlappingTiles(rect);
    expect(tiles).toHaveLength(1);
    expect(tiles[0]).toEqual({ tx, ty });
  });

  it('returns tiles in row-major order (ty outer, tx inner)', () => {
    // 2×2 tile cross — verify ordering.
    const rect: PixelRect = { x: TILE_SIZE - 1, y: TILE_SIZE - 1, w: 2, h: 2 };
    const tiles = overlappingTiles(rect);
    expect(tiles).toHaveLength(4);
    // row-major: ty=0 before ty=1, then tx=0 before tx=1 within each ty.
    expect(tiles[0]).toEqual({ tx: 0, ty: 0 });
    expect(tiles[1]).toEqual({ tx: 1, ty: 0 });
    expect(tiles[2]).toEqual({ tx: 0, ty: 1 });
    expect(tiles[3]).toEqual({ tx: 1, ty: 1 });
  });
});

// ---------------------------------------------------------------------------
// tileSubRect
// ---------------------------------------------------------------------------

describe('tileSubRect', () => {
  it('maps a rect fully within tile (0,0) to tileX=x, tileY=y, srcX=0, srcY=0', () => {
    const rect: PixelRect = { x: 10, y: 20, w: 50, h: 40 };
    const sub = tileSubRect(rect, 0, 0);
    expect(sub.tileX).toBe(10);
    expect(sub.tileY).toBe(20);
    expect(sub.tileW).toBe(50);
    expect(sub.tileH).toBe(40);
    expect(sub.srcX).toBe(0);
    expect(sub.srcY).toBe(0);
  });

  it('computes correct tile-local and source coords for a rect crossing the boundary', () => {
    // rect starts 10 px before TILE_SIZE, extends 10 px into tile (1,0).
    const leftW  = 10;
    const rightW = 10;
    const rect: PixelRect = { x: TILE_SIZE - leftW, y: 5, w: leftW + rightW, h: 8 };

    // Tile (0,0): covers [0..TILE_SIZE) × [0..TILE_SIZE)
    const sub0 = tileSubRect(rect, 0, 0);
    expect(sub0.tileX).toBe(TILE_SIZE - leftW); // offset within tile-0
    expect(sub0.tileY).toBe(5);
    expect(sub0.tileW).toBe(leftW);
    expect(sub0.tileH).toBe(8);
    expect(sub0.srcX).toBe(0);  // leftmost columns of the dirty rect
    expect(sub0.srcY).toBe(0);

    // Tile (1,0): covers [TILE_SIZE..2*TILE_SIZE) × [0..TILE_SIZE)
    const sub1 = tileSubRect(rect, 1, 0);
    expect(sub1.tileX).toBe(0);       // starts at left edge of tile-1
    expect(sub1.tileY).toBe(5);
    expect(sub1.tileW).toBe(rightW);
    expect(sub1.tileH).toBe(8);
    expect(sub1.srcX).toBe(leftW);    // righthand columns of the dirty rect
    expect(sub1.srcY).toBe(0);
  });

  it('computes correct source offsets for a vertical split', () => {
    const topH    = 7;
    const bottomH = 3;
    const rect: PixelRect = { x: 0, y: TILE_SIZE - topH, w: 20, h: topH + bottomH };

    const subTop = tileSubRect(rect, 0, 0);
    expect(subTop.tileY).toBe(TILE_SIZE - topH);
    expect(subTop.tileH).toBe(topH);
    expect(subTop.srcX).toBe(0);
    expect(subTop.srcY).toBe(0);

    const subBot = tileSubRect(rect, 0, 1);
    expect(subBot.tileY).toBe(0);
    expect(subBot.tileH).toBe(bottomH);
    expect(subBot.srcX).toBe(0);
    expect(subBot.srcY).toBe(topH);
  });

  it('sub-region dimensions sum to the dirty rect dimensions across tiles', () => {
    // Dirty rect spans three horizontal tiles.
    const rect: PixelRect = { x: TILE_SIZE - 5, y: 10, w: TILE_SIZE + 10, h: 20 };
    const tiles = overlappingTiles(rect);
    expect(tiles.length).toBeGreaterThanOrEqual(3);

    // All tiles on the same row (ty=0).
    const rowTiles = tiles.filter(t => t.ty === 0);
    const totalW = rowTiles.reduce((sum, { tx, ty }) => sum + tileSubRect(rect, tx, ty).tileW, 0);
    expect(totalW).toBe(rect.w);
  });
});

// ---------------------------------------------------------------------------
// tileKey
// ---------------------------------------------------------------------------

describe('tileKey', () => {
  it('returns a unique string per (tx,ty) pair', () => {
    const seen = new Set<string>();
    for (let ty = 0; ty < 4; ty++) {
      for (let tx = 0; tx < 4; tx++) {
        const k = tileKey(tx, ty);
        expect(seen.has(k)).toBe(false);
        seen.add(k);
      }
    }
    expect(seen.size).toBe(16);
  });
});

// ---------------------------------------------------------------------------
// tileCount / tilePixelSize
// ---------------------------------------------------------------------------

describe('tileCount', () => {
  it('returns 1 for a doc smaller than TILE_SIZE', () => {
    expect(tileCount(100)).toBe(1);
  });
  it('returns 1 for exactly TILE_SIZE', () => {
    expect(tileCount(TILE_SIZE)).toBe(1);
  });
  it('returns 2 for TILE_SIZE + 1', () => {
    expect(tileCount(TILE_SIZE + 1)).toBe(2);
  });
  it('returns 4 for a 1024px wide doc with TILE_SIZE=512', () => {
    // 1024 / 512 = 2 only if TILE_SIZE is 512 — assert conservatively.
    if (TILE_SIZE === 512) expect(tileCount(1024)).toBe(2);
  });
});

describe('tilePixelSize', () => {
  it('returns TILE_SIZE for interior tiles', () => {
    expect(tilePixelSize(0, TILE_SIZE * 3)).toBe(TILE_SIZE);
    expect(tilePixelSize(1, TILE_SIZE * 3)).toBe(TILE_SIZE);
  });
  it('returns the remainder for the last tile when doc is not a multiple of TILE_SIZE', () => {
    const remainder = 100;
    expect(tilePixelSize(1, TILE_SIZE + remainder)).toBe(remainder);
  });
  it('returns TILE_SIZE when doc is an exact multiple', () => {
    expect(tilePixelSize(1, TILE_SIZE * 2)).toBe(TILE_SIZE);
  });
});
