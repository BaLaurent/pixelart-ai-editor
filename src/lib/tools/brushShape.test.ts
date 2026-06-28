import { describe, it, expect } from 'vitest';
import { getBrushPixels } from './brushShape.js';
import type { BrushSettings } from './types.js';

const W = 32;
const H = 32;

function brush(over: Partial<BrushSettings>): BrushSettings {
  return { size: 4, dithering: true, pattern: null, invert: false, ...over };
}

function key({ x, y }: { x: number; y: number }): string {
  return `${x},${y}`;
}

describe('getBrushPixels dithering invert', () => {
  it('invert paints exactly the cells the non-inverted pattern skips', () => {
    const center = { x: 16, y: 16 };
    for (const pattern of ['checkerboard', 'dots', 'horizontal', 'vertical', 'diagonal_down', 'diagonal_up'] as const) {
      const normal = getBrushPixels(center, brush({ pattern, invert: false }), W, H);
      const inverted = getBrushPixels(center, brush({ pattern, invert: true }), W, H);
      const all = getBrushPixels(center, brush({ dithering: false, pattern }), W, H);

      const normalSet = new Set(normal.map(key));
      const invertedSet = new Set(inverted.map(key));

      // No overlap between a pattern and its inverse.
      for (const k of invertedSet) expect(normalSet.has(k)).toBe(false);

      // Together they reconstruct the full (unfiltered) brush footprint.
      const union = new Set([...normalSet, ...invertedSet]);
      const allSet = new Set(all.map(key));
      expect(union).toEqual(allSet);
    }
  });

  it('checkerboard inverse hits the opposite parity at spacing 1', () => {
    const center = { x: 16, y: 16 };
    const inverted = getBrushPixels(center, brush({ pattern: 'checkerboard', invert: true, patternSpacing: 1 }), W, H);
    expect(inverted.length).toBeGreaterThan(0);
    for (const { x, y } of inverted) expect((x + y) % 2).toBe(1);
  });
});

describe('getBrushPixels pattern spacing/thickness', () => {
  const center = { x: 16, y: 16 };

  it('default spacing/thickness reproduce the legacy line periods', () => {
    for (const { y } of getBrushPixels(center, brush({ pattern: 'horizontal' }), W, H)) {
      expect(y % 2).toBe(0);
    }
    for (const { x } of getBrushPixels(center, brush({ pattern: 'vertical' }), W, H)) {
      expect(x % 2).toBe(0);
    }
  });

  it('spacing sets the line period', () => {
    const pixels = getBrushPixels(center, brush({ pattern: 'horizontal', patternSpacing: 4, patternThickness: 1 }), W, H);
    expect(pixels.length).toBeGreaterThan(0);
    for (const { y } of pixels) expect(((y % 4) + 4) % 4).toBe(0);
  });

  it('thickness widens each band', () => {
    const pixels = getBrushPixels(center, brush({ pattern: 'horizontal', patternSpacing: 4, patternThickness: 2 }), W, H);
    expect(pixels.length).toBeGreaterThan(0);
    for (const { y } of pixels) expect(((y % 4) + 4) % 4).toBeLessThan(2);
  });

  it('larger spacing paints fewer pixels for line patterns', () => {
    const dense = getBrushPixels(center, brush({ pattern: 'horizontal', patternSpacing: 2, patternThickness: 1 }), W, H);
    const sparse = getBrushPixels(center, brush({ pattern: 'horizontal', patternSpacing: 6, patternThickness: 1 }), W, H);
    expect(sparse.length).toBeLessThan(dense.length);
  });

  it('thickness >= spacing fills the whole footprint (clamped)', () => {
    const full = getBrushPixels(center, brush({ dithering: false, pattern: 'horizontal' }), W, H);
    const solid = getBrushPixels(center, brush({ pattern: 'horizontal', patternSpacing: 3, patternThickness: 99 }), W, H);
    expect(solid.length).toBe(full.length);
  });

  it('dots require both axes to fall on the band', () => {
    const pixels = getBrushPixels(center, brush({ pattern: 'dots', patternSpacing: 3, patternThickness: 1 }), W, H);
    expect(pixels.length).toBeGreaterThan(0);
    for (const { x, y } of pixels) {
      expect(x % 3).toBe(0);
      expect(y % 3).toBe(0);
    }
  });
});
