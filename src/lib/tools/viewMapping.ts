import type { Coord } from '$lib/contract';
import type { ViewState } from './types.js';

/**
 * Maps a CSS pointer position to an integer canvas pixel coordinate.
 *
 * Transform:
 *   canvas.x = floor((clientX - rect.left - panX) / zoom)
 *   canvas.y = floor((clientY - rect.top  - panY) / zoom)
 *
 * Returns null when the mapped coordinate falls outside canvas bounds. Tools
 * that must reject out-of-canvas input (shapes, bucket, pipette, select) call
 * this; freehand tools use `mapPointerToCanvas` to keep tracking past the edge.
 */
export function mapPointerToCoord(
  clientX: number,
  clientY: number,
  view: ViewState,
): Coord | null {
  const at = mapPointerToCanvas(clientX, clientY, view);
  if (at.x < 0 || at.y < 0 || at.x >= view.canvasWidth || at.y >= view.canvasHeight) {
    return null;
  }
  return at;
}

/**
 * Maps a CSS pointer position to an integer canvas pixel coordinate WITHOUT
 * bounds checking. The result may be negative or beyond canvas dimensions.
 *
 * Freehand tools (pencil / eraser) use this so a stroke keeps tracking the true
 * pointer path while the cursor is outside the frame; out-of-bounds pixels are
 * clipped later by `getBrushPixels`. Tools that must reject out-of-canvas input
 * (shapes, bucket, pipette, select) use `mapPointerToCoord` instead.
 */
export function mapPointerToCanvas(
  clientX: number,
  clientY: number,
  view: ViewState,
): Coord {
  const screenX = clientX - view.rect.left;
  const screenY = clientY - view.rect.top;
  return {
    x: Math.floor((screenX - view.panX) / view.zoom),
    y: Math.floor((screenY - view.panY) / view.zoom),
  };
}
