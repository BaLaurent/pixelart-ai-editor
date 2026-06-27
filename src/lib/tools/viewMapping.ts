import type { Coord } from '$lib/contract';
import type { ViewState } from './types.js';

/**
 * Maps a CSS pointer position to an integer canvas pixel coordinate.
 *
 * Transform:
 *   canvas.x = floor((clientX - rect.left - panX) / zoom)
 *   canvas.y = floor((clientY - rect.top  - panY) / zoom)
 *
 * Returns null when the mapped coordinate falls outside canvas bounds.
 * All tool handlers MUST call this and bail out on null (no out-of-canvas commands).
 */
export function mapPointerToCoord(
  clientX: number,
  clientY: number,
  view: ViewState,
): Coord | null {
  const screenX = clientX - view.rect.left;
  const screenY = clientY - view.rect.top;
  const x = Math.floor((screenX - view.panX) / view.zoom);
  const y = Math.floor((screenY - view.panY) / view.zoom);
  if (x < 0 || y < 0 || x >= view.canvasWidth || y >= view.canvasHeight) {
    return null;
  }
  return { x, y };
}
