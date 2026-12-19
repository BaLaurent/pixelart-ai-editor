import { describe, it, expect } from 'vitest';
import {
  applySymmetry,
  mirrorPixelsX,
  mirrorPixelsY,
  rotatePixels90CW,
} from './transform.js';
import type { SymmetryMode } from './transform.js';

const W = 8;
const H = 8;

describe('applySymmetry', () => {
  it('mode=none returns only the original coord', () => {
    const result = applySymmetry({ x: 2, y: 3 }, 'none', W, H);
    expect(result).toEqual([{ x: 2, y: 3 }]);
  });

  it('mode=x returns original + horizontally mirrored', () => {
    const result = applySymmetry({ x: 2, y: 3 }, 'x', W, H);
    // mirror x: W-1-2 = 5
    expect(result).toEqual([{ x: 2, y: 3 }, { x: 5, y: 3 }]);
  });

  it('mode=y returns original + vertically mirrored', () => {
    const result = applySymmetry({ x: 2, y: 3 }, 'y', W, H);
    // mirror y: H-1-3 = 4
    expect(result).toEqual([{ x: 2, y: 3 }, { x: 2, y: 4 }]);
  });

  it('mode=both returns all four symmetric coords', () => {
    const result = applySymmetry({ x: 2, y: 3 }, 'both', W, H);
    expect(result).toHaveLength(4);
    expect(result).toContainEqual({ x: 2, y: 3 });
    expect(result).toContainEqual({ x: 5, y: 3 }); // mirror x
    expect(result).toContainEqual({ x: 2, y: 4 }); // mirror y
    expect(result).toContainEqual({ x: 5, y: 4 }); // mirror both
  });

  it('center pixel of an even canvas mirrors to itself (deduplication is caller responsibility)', () => {
    // For W=8: center is conceptually at 3.5; pixel (3,3) mirrors to (4,3)
    const result = applySymmetry({ x: 3, y: 3 }, 'x' as SymmetryMode, 8, 8);
    expect(result).toContainEqual({ x: 3, y: 3 });
    expect(result).toContainEqual({ x: 4, y: 3 });
  });

  it('all returned coords are within canvas bounds', () => {
    for (const mode of ['none', 'x', 'y', 'both'] as SymmetryMode[]) {
      const result = applySymmetry({ x: 0, y: 0 }, mode, W, H);
      for (const c of result) {
        expect(c.x).toBeGreaterThanOrEqual(0);
        expect(c.x).toBeLessThan(W);
        expect(c.y).toBeGreaterThanOrEqual(0);
        expect(c.y).toBeLessThan(H);
      }
    }
  });
});

describe('mirrorPixelsX', () => {
  it('emits set_pixels command', () => {
    const cmd = mirrorPixelsX([{ at: { x: 2, y: 3 }, color: '#fff' }], W, null);
    expect(cmd.type).toBe('set_pixels');
  });

  it('mirrors x coordinate: W-1-x', () => {
    const cmd = mirrorPixelsX([{ at: { x: 2, y: 3 }, color: '#fff' }], W, null);
    if (cmd.type === 'set_pixels') {
      expect(cmd.pixels[0].at).toEqual({ x: 5, y: 3 });
    }
  });

  it('preserves y and color', () => {
    const cmd = mirrorPixelsX([{ at: { x: 1, y: 4 }, color: '#aabbcc' }], W, null);
    if (cmd.type === 'set_pixels') {
      expect(cmd.pixels[0].at.y).toBe(4);
      expect(cmd.pixels[0].color).toBe('#aabbcc');
    }
  });

  it('respects layer', () => {
    const cmd = mirrorPixelsX([{ at: { x: 0, y: 0 }, color: '#fff' }], W, 'L2');
    if (cmd.type === 'set_pixels') expect(cmd.layer_id).toBe('L2');
  });
});

describe('mirrorPixelsY', () => {
  it('mirrors y coordinate: H-1-y', () => {
    const cmd = mirrorPixelsY([{ at: { x: 2, y: 3 }, color: '#fff' }], H, null);
    if (cmd.type === 'set_pixels') {
      expect(cmd.pixels[0].at).toEqual({ x: 2, y: 4 });
    }
  });

  it('preserves x and color', () => {
    const cmd = mirrorPixelsY([{ at: { x: 5, y: 1 }, color: '#112233' }], H, null);
    if (cmd.type === 'set_pixels') {
      expect(cmd.pixels[0].at.x).toBe(5);
      expect(cmd.pixels[0].color).toBe('#112233');
    }
  });
});

describe('rotatePixels90CW', () => {
  it('emits set_pixels command', () => {
    const cmd = rotatePixels90CW([{ at: { x: 0, y: 0 }, color: '#fff' }], W, H, null);
    expect(cmd.type).toBe('set_pixels');
  });

  it('90° CW: (x,y) → (W-1-y, x)', () => {
    // (0,0) → (W-1-0, 0) = (7,0)
    const cmd = rotatePixels90CW([{ at: { x: 0, y: 0 }, color: '#fff' }], W, H, null);
    if (cmd.type === 'set_pixels') {
      expect(cmd.pixels[0].at).toEqual({ x: 7, y: 0 });
    }
  });

  it('corner (W-1, 0) rotates to (W-1, W-1)', () => {
    // (7,0) → (W-1-0, 7) = (7,7)
    const cmd = rotatePixels90CW([{ at: { x: 7, y: 0 }, color: '#fff' }], W, H, null);
    if (cmd.type === 'set_pixels') {
      expect(cmd.pixels[0].at).toEqual({ x: 7, y: 7 });
    }
  });

  it('respects layer', () => {
    const cmd = rotatePixels90CW([{ at: { x: 0, y: 0 }, color: '#fff' }], W, H, 'L3');
    if (cmd.type === 'set_pixels') expect(cmd.layer_id).toBe('L3');
  });

  it('four 90° rotations return to origin', () => {
    const pixel = { at: { x: 2, y: 1 }, color: '#f00' };
    let pixels = [pixel];
    for (let i = 0; i < 4; i++) {
      const cmd = rotatePixels90CW(pixels, W, H, null);
      if (cmd.type === 'set_pixels') pixels = cmd.pixels;
    }
    expect(pixels[0].at).toEqual(pixel.at);
  });
});
