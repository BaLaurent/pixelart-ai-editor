/**
 * Inline SVG swatches for each brush pattern, drawn in `currentColor` so the
 * tool-options panel tints them via CSS — matching the toolbar tool glyphs
 * (16×16 viewBox, rendered with `{@html}`). Keyed by `BrushPattern`, plus
 * `solid` for the "no pattern" (null) case.
 */
import type { BrushPattern } from '$lib/tools/types.js';

const SVG =
  '<svg viewBox="0 0 16 16" width="20" height="20" fill="none" stroke="currentColor" ' +
  'stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">';
const F = ' fill="currentColor" stroke="none"';

/** 3×3 grid of filled cells (each 3px) within the 2..14 swatch box. */
function cells(coords: Array<[number, number]>): string {
  return coords
    .map(([c, r]) => `<rect x="${2 + c * 3}" y="${2 + r * 3}" width="3" height="3"${F}/>`)
    .join('');
}

export const PATTERN_ICONS: Record<BrushPattern | 'solid', string> = {
  solid: SVG + `<rect x="2.5" y="2.5" width="11" height="11" rx="1"${F}/>` + '</svg>',

  checkerboard:
    SVG +
    `<rect x="2" y="2" width="12" height="12" rx="1"/>` +
    cells([
      [0, 0], [2, 0],
      [1, 1], [3, 1],
      [0, 2], [2, 2],
      [1, 3], [3, 3],
    ]) +
    '</svg>',

  dots:
    SVG +
    `<rect x="2" y="2" width="12" height="12" rx="1"/>` +
    [
      [4.5, 4.5], [9.5, 4.5],
      [7, 7],
      [4.5, 9.5], [9.5, 9.5],
    ]
      .map(([cx, cy]) => `<circle cx="${cx}" cy="${cy}" r="1"${F}/>`)
      .join('') +
    '</svg>',

  horizontal:
    SVG +
    `<rect x="2" y="2" width="12" height="12" rx="1"/>` +
    `<path d="M3.5 5.5h9M3.5 8h9M3.5 10.5h9"/>` +
    '</svg>',

  vertical:
    SVG +
    `<rect x="2" y="2" width="12" height="12" rx="1"/>` +
    `<path d="M5.5 3.5v9M8 3.5v9M10.5 3.5v9"/>` +
    '</svg>',

  // "\" lines: top-left → bottom-right
  diagonal_down:
    SVG +
    `<rect x="2" y="2" width="12" height="12" rx="1"/>` +
    `<path d="M3.5 3.5L12.5 12.5M8 3.5L12.5 8M3.5 8L8 12.5"/>` +
    '</svg>',

  // "/" lines: top-right → bottom-left
  diagonal_up:
    SVG +
    `<rect x="2" y="2" width="12" height="12" rx="1"/>` +
    `<path d="M3.5 12.5L12.5 3.5M3.5 8L8 3.5M8 12.5L12.5 8"/>` +
    '</svg>',
};
