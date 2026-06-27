import { describe, it, expect } from 'vitest';
import { bresenhamLine } from './bresenham.js';

describe('bresenhamLine', () => {
  it('single point', () => {
    expect(bresenhamLine({ x: 3, y: 3 }, { x: 3, y: 3 })).toEqual([{ x: 3, y: 3 }]);
  });

  it('horizontal segment', () => {
    const pts = bresenhamLine({ x: 0, y: 0 }, { x: 3, y: 0 });
    expect(pts).toEqual([
      { x: 0, y: 0 },
      { x: 1, y: 0 },
      { x: 2, y: 0 },
      { x: 3, y: 0 },
    ]);
  });

  it('vertical segment', () => {
    const pts = bresenhamLine({ x: 2, y: 0 }, { x: 2, y: 3 });
    expect(pts).toEqual([
      { x: 2, y: 0 },
      { x: 2, y: 1 },
      { x: 2, y: 2 },
      { x: 2, y: 3 },
    ]);
  });

  it('diagonal segment', () => {
    const pts = bresenhamLine({ x: 0, y: 0 }, { x: 3, y: 3 });
    expect(pts).toEqual([
      { x: 0, y: 0 },
      { x: 1, y: 1 },
      { x: 2, y: 2 },
      { x: 3, y: 3 },
    ]);
  });

  it('includes both endpoints', () => {
    const pts = bresenhamLine({ x: 1, y: 2 }, { x: 5, y: 4 });
    expect(pts[0]).toEqual({ x: 1, y: 2 });
    expect(pts[pts.length - 1]).toEqual({ x: 5, y: 4 });
  });

  it('reverse direction', () => {
    const fwd = bresenhamLine({ x: 0, y: 0 }, { x: 4, y: 0 });
    const rev = bresenhamLine({ x: 4, y: 0 }, { x: 0, y: 0 });
    expect(rev).toEqual([...fwd].reverse());
  });
});
