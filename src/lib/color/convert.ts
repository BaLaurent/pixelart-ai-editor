/**
 * FE color math — single source of truth for HSV↔RGB↔hex conversions.
 *
 * Wire format: `#rrggbbaa` (8 lowercase hex digits, alpha always included).
 * Indexed mode: bare decimal string, e.g. `"5"`.
 */

import type { Color } from '$lib/contract';

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

export interface RGBA {
  r: number; // 0–255 integer
  g: number; // 0–255 integer
  b: number; // 0–255 integer
  a: number; // 0–255 integer
}

export interface HSV {
  h: number; // 0–360
  s: number; // 0–1
  v: number; // 0–1
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function clamp(n: number, lo: number, hi: number): number {
  return n < lo ? lo : n > hi ? hi : n;
}

function byte2hex(n: number): string {
  return clamp(Math.round(n), 0, 255).toString(16).padStart(2, '0');
}

// ---------------------------------------------------------------------------
// Hex ↔ RGBA
// ---------------------------------------------------------------------------

/**
 * Parse `#RRGGBB` or `#RRGGBBAA` (case-insensitive).
 * Returns null on failure. Defaults alpha to 255 for 6-digit form.
 */
export function parseColor(hex: string): RGBA | null {
  const s = hex.trim().replace(/^#/, '');
  if (s.length !== 6 && s.length !== 8) return null;
  const r = parseInt(s.slice(0, 2), 16);
  const g = parseInt(s.slice(2, 4), 16);
  const b = parseInt(s.slice(4, 6), 16);
  if (isNaN(r) || isNaN(g) || isNaN(b)) return null;
  if (s.length === 8) {
    const a = parseInt(s.slice(6, 8), 16);
    if (isNaN(a)) return null;
    return { r, g, b, a };
  }
  return { r, g, b, a: 255 };
}

/**
 * Format as `#rrggbbaa` (8 lowercase hex digits, alpha always included).
 * Matches the wire format defined in the contract (`Color = string`).
 */
export function formatColor(rgba: RGBA): Color {
  return `#${byte2hex(rgba.r)}${byte2hex(rgba.g)}${byte2hex(rgba.b)}${byte2hex(rgba.a)}`;
}

// ---------------------------------------------------------------------------
// RGB ↔ HSV
// ---------------------------------------------------------------------------

/** Convert RGB components (0–255) to HSV. */
export function rgbToHsv(r: number, g: number, b: number): HSV {
  const rr = r / 255;
  const gg = g / 255;
  const bb = b / 255;
  const max = Math.max(rr, gg, bb);
  const min = Math.min(rr, gg, bb);
  const d = max - min;
  const v = max;
  const s = max === 0 ? 0 : d / max;
  let h = 0;
  if (d !== 0) {
    if (max === rr) {
      h = 60 * (((gg - bb) / d) % 6);
    } else if (max === gg) {
      h = 60 * ((bb - rr) / d + 2);
    } else {
      h = 60 * ((rr - gg) / d + 4);
    }
    if (h < 0) h += 360;
  }
  return { h, s, v };
}

/** Convert HSV to RGB components (0–255 integers). */
export function hsvToRgb(h: number, s: number, v: number): { r: number; g: number; b: number } {
  const c = v * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = v - c;
  let r = 0, g = 0, b = 0;
  if (h < 60)       { r = c; g = x; b = 0; }
  else if (h < 120) { r = x; g = c; b = 0; }
  else if (h < 180) { r = 0; g = c; b = x; }
  else if (h < 240) { r = 0; g = x; b = c; }
  else if (h < 300) { r = x; g = 0; b = c; }
  else              { r = c; g = 0; b = x; }
  return {
    r: Math.round((r + m) * 255),
    g: Math.round((g + m) * 255),
    b: Math.round((b + m) * 255),
  };
}

// ---------------------------------------------------------------------------
// Indexed-mode helpers
// ---------------------------------------------------------------------------

/** Return true if this Color string is a bare decimal palette index. */
export function isIndexedColor(color: Color): boolean {
  return /^\d+$/.test(color.trim());
}

/** Parse an indexed Color string → palette index, or null if not indexed. */
export function parseIndexedColor(color: Color): number | null {
  if (!isIndexedColor(color)) return null;
  const n = parseInt(color.trim(), 10);
  return isNaN(n) ? null : n;
}

/** Produce an indexed Color string for a palette index. */
export function indexedColor(index: number): Color {
  return String(Math.max(0, Math.round(index)));
}

// ---------------------------------------------------------------------------
// Palette quad helpers
// ---------------------------------------------------------------------------

/** Convert a PaletteInfo color quad `[r, g, b, a]` to RGBA. */
export function quadToRgba(quad: [number, number, number, number]): RGBA {
  return { r: quad[0], g: quad[1], b: quad[2], a: quad[3] };
}

/** Convert RGBA to a PaletteInfo color quad `[r, g, b, a]`. */
export function rgbaToQuad(rgba: RGBA): [number, number, number, number] {
  return [
    clamp(Math.round(rgba.r), 0, 255),
    clamp(Math.round(rgba.g), 0, 255),
    clamp(Math.round(rgba.b), 0, 255),
    clamp(Math.round(rgba.a), 0, 255),
  ];
}

/**
 * Resolve a palette index to a hex Color string.
 * Returns `#00000000` when the index is out of range.
 */
export function indexToHexColor(
  index: number,
  colors: [number, number, number, number][],
): Color {
  if (index < 0 || index >= colors.length) return '#00000000';
  return formatColor(quadToRgba(colors[index]));
}
