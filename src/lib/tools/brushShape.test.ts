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

  it('checkerboard inverse hits the opposite parity', () => {
    const center = { x: 16, y: 16 };
    const inverted = getBrushPixels(center, brush({ pattern: 'checkerboard', invert: true }), W, H);
    expect(inverted.length).toBeGreaterThan(0);
    for (const { x, y } of inverted) expect((x + y) % 2).toBe(1);
  });
});
