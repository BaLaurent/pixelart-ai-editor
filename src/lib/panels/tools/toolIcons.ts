/**
 * Inline SVG glyphs for each tool, drawn in `currentColor` so the toolbar
 * controls their tint via CSS. Each value is a complete `<svg>` element string
 * rendered with `{@html}` (the HTML parser handles SVG foreign content), so the
 * markup stays crisp at any size and needs no external asset pipeline.
 */
import type { ToolName } from '$lib/tools/registry.js';

const SVG =
  '<svg viewBox="0 0 16 16" width="20" height="20" fill="none" stroke="currentColor" ' +
  'stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">';
const F = ' fill="currentColor" stroke="none"';

export const TOOL_ICONS: Record<ToolName, string> = {
  pencil:
    SVG +
    `<path d="M2 14l1-3.4L10.4 3.2 12.8 5.6 5.4 13z"${F}/>` +
    `<path d="M9.2 4.4l2.4 2.4"/>` +
    '</svg>',

  eraser:
    SVG +
    `<path d="M2.5 13.2h11"/>` +
    `<path d="M4.2 11L9.5 5.7a1.4 1.4 0 012 0l1.6 1.6a1.4 1.4 0 010 2L9.4 12.8H6z"/>` +
    '</svg>',

  bucket:
    SVG +
    `<path d="M6.3 2.2l5.6 5.6a1 1 0 010 1.4l-3.5 3.5a1.5 1.5 0 01-2.1 0L2.6 9.1a1 1 0 010-1.4z"/>` +
    `<path d="M4.4 7.4h7.4"/>` +
    `<path d="M13.4 10.4c.7 1 .7 1.9.1 2.5a1.2 1.2 0 01-1.7-1.7z"${F}/>` +
    '</svg>',

  pipette:
    SVG +
    `<path d="M10.6 2.4l3 3-1.3 1.3-3-3z"${F}/>` +
    `<path d="M10.7 5.4L4 12.1V13.6h1.5l6.7-6.7z"/>` +
    '</svg>',

  line:
    SVG +
    `<path d="M3.4 12.6L12.6 3.4"/>` +
    `<circle cx="3.4" cy="12.6" r="1.3"${F}/>` +
    `<circle cx="12.6" cy="3.4" r="1.3"${F}/>` +
    '</svg>',

  rect:
    SVG + `<rect x="2.5" y="3.6" width="11" height="8.8" rx="0.6"/>` + '</svg>',

  ellipse:
    SVG + `<ellipse cx="8" cy="8" rx="5.6" ry="4.4"/>` + '</svg>',

  curve:
    SVG +
    `<path d="M2.6 12.4C4 4.8 12 4.8 13.4 12.4"/>` +
    `<circle cx="2.6" cy="12.4" r="1.2"${F}/>` +
    `<circle cx="13.4" cy="12.4" r="1.2"${F}/>` +
    '</svg>',

  select_rect:
    SVG +
    `<rect x="2.6" y="3.6" width="10.8" height="8.8" rx="0.4" stroke-dasharray="2 1.6"/>` +
    '</svg>',

  select_lasso:
    SVG +
    `<path d="M8 3.4c3 0 5 1.8 5 4.1 0 2-1.8 3.4-4 3.6"/>` +
    `<path d="M9 11.1C6 11.3 3 10.1 3 7.5 3 5.2 5 3.4 8 3.4"/>` +
    `<path d="M8.2 11.1c-.9.3-1.4 1-1.1 1.9.2.7 1 .9 1.6.5"/>` +
    '</svg>',

  select_wand:
    SVG +
    `<path d="M3.4 12.6L10.4 5.6"/>` +
    `<path d="M11 2.6l.6 1.5 1.5.6-1.5.6L11 6.8 10.4 5.3 8.9 4.7l1.5-.6z"${F}/>` +
    `<path d="M13.4 8.6l.3.9.9.3-.9.3-.3.9-.3-.9-.9-.3.9-.3z"${F}/>` +
    '</svg>',

  move:
    SVG +
    `<path d="M8 1.6v12.8"/>` +
    `<path d="M1.6 8h12.8"/>` +
    `<path d="M8 1.6L6.4 3.4M8 1.6l1.6 1.8"/>` +
    `<path d="M8 14.4l-1.6-1.8M8 14.4l1.6-1.8"/>` +
    `<path d="M1.6 8l1.8-1.6M1.6 8l1.8 1.6"/>` +
    `<path d="M14.4 8l-1.8-1.6M14.4 8l-1.8 1.6"/>` +
    `<rect x="5.6" y="5.6" width="4.8" height="4.8" rx="0.4" stroke-dasharray="1.6 1.2"/>` +
    '</svg>',

  transform:
    SVG +
    `<rect x="3" y="3" width="10" height="10" rx="0.4" stroke-dasharray="2 1.4"/>` +
    `<rect x="1.7" y="1.7" width="2.2" height="2.2"${F}/>` +
    `<rect x="12.1" y="1.7" width="2.2" height="2.2"${F}/>` +
    `<rect x="1.7" y="12.1" width="2.2" height="2.2"${F}/>` +
    `<rect x="12.1" y="12.1" width="2.2" height="2.2"${F}/>` +
    '</svg>',

  pan:
    SVG +
    `<path d="M8 2.4v11.2"/>` +
    `<path d="M2.4 8h11.2"/>` +
    `<path d="M6.2 4.2L8 2.4l1.8 1.8"/>` +
    `<path d="M6.2 11.8L8 13.6l1.8-1.8"/>` +
    `<path d="M4.2 6.2L2.4 8l1.8 1.8"/>` +
    `<path d="M11.8 6.2L13.6 8l-1.8 1.8"/>` +
    '</svg>',
};
