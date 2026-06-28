import { describe, it, expect } from 'vitest';
import { rectMask, lassoMask, wandMask } from './selectionMask.js';
import type { Coord } from '$lib/contract';

const keys = (arr: Coord[]) => new Set(arr.map((p) => `${p.x},${p.y}`));

describe('rectMask', () => {
  it('fills the inclusive rectangle', () => {
    const m = rectMask({ x: 1, y: 1 }, { x: 2, y: 3 }, 16, 16);
    expect(m.length).toBe(6);
    expect(keys(m)).toEqual(new Set(['1,1', '2,1', '1,2', '2,2', '1,3', '2,3']));
  });

  it('normalises reversed corners and clips to the canvas', () => {
    // Corners (3,3)→(1,1) on a 2×2 canvas: only (1,1) is in-bounds and in-rect.
    const m = rectMask({ x: 3, y: 3 }, { x: 1, y: 1 }, 2, 2);
    expect(keys(m)).toEqual(new Set(['1,1']));
  });
});

describe('wandMask', () => {
  it('floods the contiguous same-colour region (4-connectivity)', () => {
    // Left two columns colour A, right two colour B.
    const colorAt = (x: number) => (x < 2 ? 1 : 2);
    const m = wandMask({ x: 0, y: 0 }, colorAt, 4, 4);
    expect(m.length).toBe(8); // columns 0 and 1, all 4 rows
    expect(keys(m).has('1,3')).toBe(true);
    expect(keys(m).has('2,0')).toBe(false);
  });

  it('returns nothing for an out-of-bounds seed', () => {
    expect(wandMask({ x: -1, y: 0 }, () => 0, 4, 4)).toEqual([]);
  });
});

describe('lassoMask', () => {
  it('fills the polygon interior (triangle)', () => {
    const m = lassoMask([{ x: 0, y: 0 }, { x: 4, y: 0 }, { x: 0, y: 4 }], 8, 8);
    const k = keys(m);
    expect(k.has('0,0')).toBe(true); // vertex
    expect(k.has('1,1')).toBe(true); // inside
    expect(k.has('3,3')).toBe(false); // beyond the hypotenuse
    expect(m.length).toBeGreaterThan(3);
  });

  it('degenerate path (<3 points) returns the clipped traced points', () => {
    const m = lassoMask([{ x: 1, y: 1 }, { x: 2, y: 2 }], 8, 8);
    expect(keys(m)).toEqual(new Set(['1,1', '2,2']));
  });
});
