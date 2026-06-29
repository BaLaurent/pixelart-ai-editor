/**
 * Pure helpers for building palette Commands and managing palette state.
 * All functions are side-effect-free so they are unit-testable without DOM.
 */

import type { Color, Command, PaletteInfo } from '$lib/contract';
import type { FileIntent, FileIntentFormat } from './types';

// ---------------------------------------------------------------------------
// Command builders — typed against the contract's discriminated union
// ---------------------------------------------------------------------------

export function buildSetPaletteCmd(
  palette: PaletteInfo,
  newColors: [number, number, number, number][],
): Extract<Command, { type: 'set_palette' }> {
  return { type: 'set_palette', palette: { ...palette, colors: newColors } };
}

export function buildSetColorIndexCmd(
  index: number,
  color: Color,
): Extract<Command, { type: 'set_color_index' }> {
  return { type: 'set_color_index', index, color };
}

export function buildRemapPaletteCmd(
  mapping: number[],
): Extract<Command, { type: 'remap_palette' }> {
  return { type: 'remap_palette', mapping };
}

// ---------------------------------------------------------------------------
// Gradient generation (N-stop piecewise linear)
// ---------------------------------------------------------------------------

/**
 * Generate `count` colors as a piecewise-linear gradient through `stops`.
 *
 * - <2 stops or count === 0 → returns `[]` (caller should treat as no-op).
 * - 2 stops [A, B]: linear A→B across `count` slots.
 * - 3+ stops [A, B, C, …]: piecewise linear; each consecutive pair of stops
 *   defines one segment, and the t=0…1 parameter is stretched across all
 *   segments uniformly.
 *
 * Alpha is interpolated along with RGB.
 */
export function generatePiecewiseGradient(
  stops: [number, number, number, number][],
  count: number,
): [number, number, number, number][] {
  if (stops.length < 2 || count === 0) return [];
  const segments = stops.length - 1;
  return Array.from({ length: count }, (_, i) => {
    const t = count > 1 ? i / (count - 1) : 0;
    const rawSeg = t * segments;
    const seg = Math.min(Math.floor(rawSeg), segments - 1);
    const localT = rawSeg - seg;
    const a = stops[seg];
    const b = stops[seg + 1];
    return [
      Math.round(a[0] + (b[0] - a[0]) * localT),
      Math.round(a[1] + (b[1] - a[1]) * localT),
      Math.round(a[2] + (b[2] - a[2]) * localT),
      Math.round(a[3] + (b[3] - a[3]) * localT),
    ] as [number, number, number, number];
  });
}

// ---------------------------------------------------------------------------
// Extract palette from canvas pixels
// ---------------------------------------------------------------------------

/**
 * Scan flat RGBA8 cel buffers and return the unique opaque colors used,
 * ordered by descending pixel frequency (ties broken by first appearance),
 * capped at `max` entries.
 *
 * Fully transparent pixels (alpha === 0) are skipped. Pure — no side effects,
 * so it is unit-testable without a DOM or renderer.
 *
 * @param cels  Iterable of flat RGBA8 buffers (length a multiple of 4).
 * @param max   Maximum number of colors to return (default 256).
 */
export function extractPaletteColors(
  cels: Iterable<Uint8Array>,
  max = 256,
): [number, number, number, number][] {
  if (max <= 0) return [];
  // packed 0xRRGGBBAA key → quad + frequency + first-seen order
  const seen = new Map<
    number,
    { quad: [number, number, number, number]; count: number; order: number }
  >();
  let order = 0;
  for (const buf of cels) {
    const n = buf.length - (buf.length % 4);
    for (let i = 0; i < n; i += 4) {
      const a = buf[i + 3];
      if (a === 0) continue; // skip fully transparent pixels
      const r = buf[i];
      const g = buf[i + 1];
      const b = buf[i + 2];
      const key = ((r << 24) | (g << 16) | (b << 8) | a) >>> 0;
      const hit = seen.get(key);
      if (hit) {
        hit.count++;
      } else {
        seen.set(key, { quad: [r, g, b, a], count: 1, order: order++ });
      }
    }
  }
  return [...seen.values()]
    .sort((x, y) => y.count - x.count || x.order - y.order)
    .slice(0, max)
    .map((e) => e.quad);
}

// ---------------------------------------------------------------------------
// File-intent factory
// ---------------------------------------------------------------------------

export function buildFileIntent(
  kind: 'import_palette' | 'export_palette',
  format: FileIntentFormat,
): FileIntent {
  return { kind, format };
}
