/**
 * View store — viewport transform, active tool, foreground color, brush settings.
 *
 * Zoom/pan are driven by user gestures on the canvas.
 * activeTool / activeColor / brush are driven by Toolbar / ColorPicker callbacks.
 * onionSettings is shared between Timeline and the renderer.
 */

import type { Color } from '$lib/contract';
import type { ToolName } from '$lib/tools/registry.js';
import type { BrushSettings } from '$lib/tools/types.js';
import type { OnionSettings } from '$lib/panels/timeline/types.js';

export const view = $state({
  /** CSS-pixel zoom factor (renderer clamps to [0.5, 64]). */
  zoom: 1,
  /** Horizontal pan offset in CSS pixels. */
  panX: 0,
  /** Vertical pan offset in CSS pixels. */
  panY: 0,
  /** Currently selected tool. */
  activeTool: 'pencil' as ToolName,
  /** Foreground color: `#rrggbbaa` in RGBA mode; bare decimal index in indexed mode. */
  activeColor: '#000000ff' as Color,
  /** Brush shape settings forwarded into every draw tool. */
  brush: { size: 1, dithering: false, pattern: null, invert: false, patternSpacing: 2, patternThickness: 1, filled: false, tolerance: 0, contiguous: true, contact: false } as BrushSettings,
  /** Whether the pixel grid overlay is shown. */
  gridVisible: false,
  /** Onion-skin settings shared between the Timeline panel and the renderer. */
  onion: {
    enabled: false,
    prevFrames: 1,
    nextFrames: 1,
    opacity: 0.5,
  } as OnionSettings,
});
