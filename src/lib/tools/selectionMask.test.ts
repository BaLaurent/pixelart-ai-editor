import { describe, it, expect } from 'vitest';
import { rectMask, lassoMask, wandMask, unionMasks, subtractMasks } from './selectionMask.js';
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

  it('tolerance matches near-but-not-equal colours within per-channel distance', () => {
    const pack = (r: number, g: number, b: number, a: number) =>
      ((r << 24) | (g << 16) | (b << 8) | a) >>> 0;
    const target = pack(100, 100, 100, 255);
    const near = pack(110, 100, 100, 255); // red channel +10
    const far = pack(200, 100, 100, 255); // red channel +100
    // Column 0 = target, column 1 = near, column 2 = far.
    const colorAt = (x: number) => (x === 0 ? target : x === 1 ? near : far);
    const m = wandMask({ x: 0, y: 0 }, colorAt, 3, 2, { tolerance: 20 });
    const k = keys(m);
    expect(k.has('1,0')).toBe(true); // near is within tolerance
    expect(k.has('2,0')).toBe(false); // far exceeds tolerance
  });

  it('contiguous:false selects all matching pixels including disjoint islands', () => {
    // Two separated columns of colour 1 (0 and 3), the rest colour 2.
    const colorAt = (x: number) => (x === 0 || x === 3 ? 1 : 2);
    const flood = wandMask({ x: 0, y: 0 }, colorAt, 4, 2);
    expect(keys(flood).has('3,0')).toBe(false); // flood stops at the gap
    const all = wandMask({ x: 0, y: 0 }, colorAt, 4, 2, { contiguous: false });
    const k = keys(all);
    expect(k.has('0,0')).toBe(true);
    expect(k.has('3,1')).toBe(true); // disjoint island included
    expect(k.has('1,0')).toBe(false); // non-matching colour excluded
  });

  it('contact follows diagonal contact (8-connectivity) that the 4-conn flood misses', () => {
    // A diagonal chain of colour 1: (0,0),(1,1),(2,2); everything else colour 2.
    // Pixels touch only at corners, so 4-connectivity stops at the seed.
    const colorAt = (x: number, y: number) => (x === y ? 1 : 2);
    const flood = wandMask({ x: 0, y: 0 }, colorAt, 3, 3);
    expect(flood.length).toBe(1); // only the seed; corners are not 4-connected
    const contact = wandMask({ x: 0, y: 0 }, colorAt, 3, 3, { contact: true });
    const k = keys(contact);
    expect(k.has('1,1')).toBe(true); // diagonal neighbour reached
    expect(k.has('2,2')).toBe(true); // full diagonal chain selected
    expect(k.has('1,0')).toBe(false); // off-diagonal colour excluded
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

describe('unionMasks', () => {
  it('merges two masks and deduplicates overlaps', () => {
    const a = [{ x: 0, y: 0 }, { x: 1, y: 0 }];
    const b = [{ x: 1, y: 0 }, { x: 2, y: 0 }];
    const m = unionMasks(a, b);
    expect(keys(m)).toEqual(new Set(['0,0', '1,0', '2,0']));
    expect(m.length).toBe(3); // overlap (1,0) counted once
  });

  it('union with an empty mask returns the other mask', () => {
    const a = [{ x: 5, y: 5 }];
    expect(keys(unionMasks(a, []))).toEqual(new Set(['5,5']));
    expect(keys(unionMasks([], a))).toEqual(new Set(['5,5']));
  });
});

describe('subtractMasks', () => {
  it('removes every pixel of b from a', () => {
    const a = [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 2, y: 0 }];
    const b = [{ x: 1, y: 0 }];
    expect(keys(subtractMasks(a, b))).toEqual(new Set(['0,0', '2,0']));
  });

  it('subtracting a superset yields an empty mask', () => {
    const a = [{ x: 0, y: 0 }, { x: 1, y: 0 }];
    const b = [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 9, y: 9 }];
    expect(subtractMasks(a, b)).toEqual([]);
  });
});
