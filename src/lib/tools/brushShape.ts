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
  const spacing = Math.max(1, Math.floor(brush.patternSpacing ?? 2));
  const thickness = Math.max(1, Math.min(Math.floor(brush.patternThickness ?? 1), spacing));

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
      if (dithering && pattern !== null && patternHit(x, y, pattern, spacing, thickness) === invert) continue;
      pixels.push({ x, y });
    }
  }

  // Fallback: if pattern filtered out every pixel, return center
  if (pixels.length === 0 && center.x >= 0 && center.y >= 0 && center.x < canvasWidth && center.y < canvasHeight) {
    return [center];
  }
  return pixels;
}

/** True when (x,y) falls on the pattern's "on" cells, given period `spacing` and band width `thickness`. */
function patternHit(x: number, y: number, pattern: BrushPattern, spacing: number, thickness: number): boolean {
  switch (pattern) {
    case 'checkerboard':  return (Math.floor(x / spacing) + Math.floor(y / spacing)) % 2 === 0;
    case 'dots':          return band(x, spacing, thickness) && band(y, spacing, thickness);
    case 'horizontal':    return band(y, spacing, thickness);
    case 'vertical':      return band(x, spacing, thickness);
    case 'diagonal_down': return band(x - y, spacing, thickness);
    case 'diagonal_up':   return band(x + y, spacing, thickness);
  }
}

/** True when `v` lies within the first `thickness` cells of each `spacing`-wide period (handles negatives). */
function band(v: number, spacing: number, thickness: number): boolean {
  return (((v % spacing) + spacing) % spacing) < thickness;
}
