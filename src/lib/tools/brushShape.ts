import type { Coord } from '$lib/contract';
import type { BrushSettings, BrushPattern } from './types.js';

/**
 * Returns all canvas pixels covered by a brush stroke at `center`.
 *
 * size=1 → single pixel.
 * size>1 → circular region with integer radius, optionally filtered by pattern.
 * Results are clamped to canvas bounds.
 * Never returns an empty array (falls back to center pixel).
 */
export function getBrushPixels(
  center: Coord,
  brush: BrushSettings,
  canvasWidth: number,
  canvasHeight: number,
): Coord[] {
  const { size, dithering, pattern, invert } = brush;

  if (size <= 1) {
    // Skip pattern filtering for single-pixel brush
    if (center.x < 0 || center.y < 0 || center.x >= canvasWidth || center.y >= canvasHeight) {
      return [];
    }
    return [center];
  }

  const r = size;
  const r2 = r * r;
  const pixels: Coord[] = [];

  for (let dy = -(r - 1); dy < r; dy++) {
    for (let dx = -(r - 1); dx < r; dx++) {
      if (dx * dx + dy * dy >= r2) continue;
      const x = center.x + dx;
      const y = center.y + dy;
      if (x < 0 || y < 0 || x >= canvasWidth || y >= canvasHeight) continue;
      if (dithering && pattern !== null && patternHit(x, y, pattern) === invert) continue;
      pixels.push({ x, y });
    }
  }

  // Fallback: if pattern filtered out every pixel, return center
  if (pixels.length === 0 && center.x >= 0 && center.y >= 0 && center.x < canvasWidth && center.y < canvasHeight) {
    return [center];
  }
  return pixels;
}

function patternHit(x: number, y: number, pattern: BrushPattern): boolean {
  switch (pattern) {
    case 'checkerboard': return (x + y) % 2 === 0;
    case 'dots':         return x % 3 === 0 && y % 3 === 0;
    case 'horizontal':   return y % 2 === 0;
    case 'vertical':     return x % 2 === 0;
    case 'diagonal_down': return ((x - y) % 3 + 3) % 3 === 0;
    case 'diagonal_up':   return ((x + y) % 3 + 3) % 3 === 0;
  }
}
