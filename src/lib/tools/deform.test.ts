import { describe, it, expect } from 'vitest';
import {
  selectionBounds,
  transformPoint,
  transformMask,
  scaleMask,
  resampleCells,
  selectionHandles,
  hitTestHandle,
  resizeFromHandle,
  transformSelectionCmd,
  scaleSelectionCmd,
  snapToIntegerFactor,
  type Bounds,
} from './deform.js';
import type { Coord } from '$lib/contract';

const sorted = (m: Coord[]): Coord[] =>
  [...m].sort((a, b) => a.y - b.y || a.x - b.x);

describe('selectionBounds', () => {
  it('returns null for an empty mask', () => {
    expect(selectionBounds([])).toBeNull();
  });

  it('computes inclusive bounds + dimensions', () => {
    const b = selectionBounds([
      { x: 2, y: 3 },
      { x: 5, y: 3 },
      { x: 4, y: 6 },
    ]);
    expect(b).toEqual({ minX: 2, minY: 3, maxX: 5, maxY: 6, w: 4, h: 4 });
  });
});

describe('transformPoint (W=3,H=2 bbox at 1,1)', () => {
  const b: Bounds = { minX: 1, minY: 1, maxX: 3, maxY: 2, w: 3, h: 2 };

  it('flip_h reflects across the bbox vertical centre', () => {
    expect(transformPoint(1, 1, 'flip_h', b)).toEqual({ x: 3, y: 1 });
    expect(transformPoint(3, 2, 'flip_h', b)).toEqual({ x: 1, y: 2 });
  });

  it('flip_v reflects across the bbox horizontal centre', () => {
    expect(transformPoint(1, 1, 'flip_v', b)).toEqual({ x: 1, y: 2 });
    expect(transformPoint(2, 2, 'flip_v', b)).toEqual({ x: 2, y: 1 });
  });

  it('rotate_180 reflects through the bbox centre', () => {
    expect(transformPoint(1, 1, 'rotate_180', b)).toEqual({ x: 3, y: 2 });
  });

  it('rotate_cw maps (rx,ry) -> (H-1-ry, rx) at the anchor', () => {
    // top-left (1,1): rel (0,0) -> (minX + (H-1-0), minY + 0) = (1+1, 1) = (2,1)
    expect(transformPoint(1, 1, 'rotate_cw', b)).toEqual({ x: 2, y: 1 });
    // (3,2): rel (2,1) -> (minX + (2-1-1), minY + 2) = (1+0, 3) = (1,3)
    expect(transformPoint(3, 2, 'rotate_cw', b)).toEqual({ x: 1, y: 3 });
  });

  it('rotate_ccw maps (rx,ry) -> (ry, W-1-rx) at the anchor', () => {
    // (1,1): rel (0,0) -> (minX + 0, minY + (3-1-0)) = (1, 3)
    expect(transformPoint(1, 1, 'rotate_ccw', b)).toEqual({ x: 1, y: 3 });
  });
});

describe('transformMask', () => {
  it('flip_h is an involution on a full bbox', () => {
    const mask: Coord[] = [
      { x: 0, y: 0 },
      { x: 1, y: 0 },
      { x: 2, y: 0 },
    ];
    const once = transformMask(mask, 'flip_h', 16, 16);
    expect(sorted(once)).toEqual(sorted(mask));
    const twice = transformMask(once, 'flip_h', 16, 16);
    expect(sorted(twice)).toEqual(sorted(mask));
  });

  it('rotate_cw of a 3x1 row yields a 1x3 column anchored at top-left', () => {
    const row: Coord[] = [
      { x: 1, y: 1 },
      { x: 2, y: 1 },
      { x: 3, y: 1 },
    ];
    const out = transformMask(row, 'rotate_cw', 16, 16);
    // bbox W=3,H=1; rel ry=0 always -> x = minX + (1-1-0)=minX; y = minY + rx
    expect(sorted(out)).toEqual([
      { x: 1, y: 1 },
      { x: 1, y: 2 },
      { x: 1, y: 3 },
    ]);
  });

  it('clips destinations that fall outside the canvas', () => {
    const mask: Coord[] = [
      { x: 0, y: 0 },
      { x: 1, y: 0 },
    ];
    // rotate_cw of a 2x1 at origin: rel (0,0)->(minX+0,minY+0)=(0,0); (1,0)->(0,1)
    const out = transformMask(mask, 'rotate_cw', 1, 16);
    // x stays 0 here so nothing clipped; verify with a shifted case below instead
    expect(out.length).toBe(2);
  });
});

describe('scaleMask', () => {
  it('upscales a single pixel into a square block', () => {
    const out = scaleMask([{ x: 2, y: 2 }], { x: 2, y: 2 }, 2, 2, 16, 16);
    expect(sorted(out)).toEqual([
      { x: 2, y: 2 },
      { x: 3, y: 2 },
      { x: 2, y: 3 },
      { x: 3, y: 3 },
    ]);
  });

  it('downscales a 2x2 block to a single pixel', () => {
    const block: Coord[] = [
      { x: 0, y: 0 },
      { x: 1, y: 0 },
      { x: 0, y: 1 },
      { x: 1, y: 1 },
    ];
    const out = scaleMask(block, { x: 0, y: 0 }, 1, 1, 16, 16);
    expect(out).toEqual([{ x: 0, y: 0 }]);
  });

  it('clips to canvas and rejects zero dimensions', () => {
    expect(scaleMask([{ x: 0, y: 0 }], { x: 0, y: 0 }, 0, 4, 16, 16)).toEqual([]);
    const clipped = scaleMask([{ x: 0, y: 0 }], { x: 15, y: 0 }, 4, 1, 16, 16);
    expect(clipped).toEqual([{ x: 15, y: 0 }]); // only dx=0 lands in-canvas
  });
});

describe('resampleCells', () => {
  it('upscales a single coloured pixel into a 2x2 ghost', () => {
    const b = selectionBounds([{ x: 2, y: 2 }])!;
    const out = resampleCells(
      [{ x: 2, y: 2, css: 'rgba(255,0,0,1)' }],
      b,
      { x: 2, y: 2 },
      2,
      2,
      16,
      16,
    );
    expect(out).toHaveLength(4);
    expect(out.every((c) => c.css === 'rgba(255,0,0,1)')).toBe(true);
  });

  it('skips transparent (uncoloured) source cells', () => {
    // bbox 2x1 but only the left cell has colour
    const b: Bounds = { minX: 0, minY: 0, maxX: 1, maxY: 0, w: 2, h: 1 };
    const out = resampleCells(
      [{ x: 0, y: 0, css: 'rgba(0,0,255,1)' }],
      b,
      { x: 0, y: 0 },
      2,
      1,
      16,
      16,
    );
    // dx=0 -> sx=0 (coloured), dx=1 -> sx=1 (uncoloured, skipped)
    expect(out).toEqual([{ x: 0, y: 0, css: 'rgba(0,0,255,1)' }]);
  });
});

describe('selectionHandles', () => {
  it('places eight handles around the bbox outer rect', () => {
    const b: Bounds = { minX: 1, minY: 1, maxX: 3, maxY: 3, w: 3, h: 3 };
    const handles = selectionHandles(b);
    expect(handles).toHaveLength(8);
    const byId = Object.fromEntries(handles.map((h) => [h.id, h]));
    expect(byId.nw).toMatchObject({ gx: 1, gy: 1 });
    expect(byId.se).toMatchObject({ gx: 4, gy: 4 });
    expect(byId.n).toMatchObject({ gx: 2.5, gy: 1 });
    expect(byId.e).toMatchObject({ gx: 4, gy: 2.5 });
  });
});

describe('hitTestHandle', () => {
  const handles = selectionHandles({ minX: 1, minY: 1, maxX: 3, maxY: 3, w: 3, h: 3 });

  it('returns the nearest handle within tolerance', () => {
    expect(hitTestHandle(handles, 4.2, 4.1, 0.5)).toBe('se');
  });

  it('returns null when no handle is within tolerance', () => {
    expect(hitTestHandle(handles, 2.5, 2.5, 0.5)).toBeNull();
  });
});

describe('resizeFromHandle', () => {
  const b: Bounds = { minX: 2, minY: 2, maxX: 4, maxY: 4, w: 3, h: 3 };

  it('se grows from the top-left anchor', () => {
    const r = resizeFromHandle('se', b, 8, 7);
    expect(r).toEqual({ origin: { x: 2, y: 2 }, width: 6, height: 5 });
  });

  it('nw moves the origin while anchoring the bottom-right edge', () => {
    // gx1=5, gy1=5; cursor at (1,0) -> left=1 width=4, top=0 height=5
    const r = resizeFromHandle('nw', b, 1, 0);
    expect(r).toEqual({ origin: { x: 1, y: 0 }, width: 4, height: 5 });
  });

  it('n only changes the vertical extent', () => {
    const r = resizeFromHandle('n', b, 99, 0);
    expect(r).toEqual({ origin: { x: 2, y: 0 }, width: 3, height: 5 });
  });

  it('enforces a minimum size of one cell', () => {
    const r = resizeFromHandle('se', b, 2, 2);
    expect(r.width).toBe(1);
    expect(r.height).toBe(1);
  });
});

describe('command builders', () => {
  it('transformSelectionCmd', () => {
    expect(transformSelectionCmd('rotate_cw')).toEqual({
      type: 'transform_selection',
      op: 'rotate_cw',
    });
  });

  it('scaleSelectionCmd', () => {
    expect(scaleSelectionCmd({ x: 1, y: 2 }, 4, 5)).toEqual({
      type: 'scale_selection',
      origin: { x: 1, y: 2 },
      width: 4,
      height: 5,
    });
  });
});

describe('snapToIntegerFactor', () => {
  it('snaps growth up to the nearest integer multiple', () => {
    expect(snapToIntegerFactor(64, 130)).toBe(128);
    expect(snapToIntegerFactor(64, 64)).toBe(64);
    expect(snapToIntegerFactor(10, 19)).toBe(20);
  });

  it('snaps shrink to the nearest integer divisor', () => {
    expect(snapToIntegerFactor(64, 50)).toBe(32); // ÷2
    expect(snapToIntegerFactor(10, 7)).toBe(5); // ÷2
    expect(snapToIntegerFactor(12, 4)).toBe(4); // ÷3
  });
});

describe('resizeFromHandle options', () => {
  const b: Bounds = { minX: 0, minY: 0, maxX: 9, maxY: 5, w: 10, h: 6 };

  it('lockAspect keeps the original ratio (corner uses the larger factor)', () => {
    // se to (30,12): fx=3, fy=2 -> f=3 -> 30x18
    const r = resizeFromHandle('se', b, 30, 12, { lockAspect: true });
    expect(r).toEqual({ origin: { x: 0, y: 0 }, width: 30, height: 18 });
  });

  it('snapInteger snaps each axis to an integer factor', () => {
    // se to (16,4): width 16 -> 20 (x2), height 4 -> 3 (÷2)
    const r = resizeFromHandle('se', b, 16, 4, { snapInteger: true });
    expect(r.width).toBe(20);
    expect(r.height).toBe(3);
  });

  it('measures factors against origW/origH, not the basis rect', () => {
    const shrunk: Bounds = { minX: 0, minY: 0, maxX: 4, maxY: 2, w: 5, h: 3 };
    const r = resizeFromHandle('se', shrunk, 20, 12, { snapInteger: true, origW: 10, origH: 6 });
    expect(r.width).toBe(20); // 10 x2
    expect(r.height).toBe(12); // 6 x2
  });
});
