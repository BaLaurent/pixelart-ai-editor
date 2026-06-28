/**
 * Selection store — mirrors the backend selection for UI feedback.
 *
 * The authoritative selection + clipboard live in the backend (`EditorState`,
 * with undo/redo history). This store holds the pixel mask the frontend computed
 * and sent, so the overlay can outline the true (rect / lasso / wand) shape and
 * the shell can gate copy/cut/move/delete on whether a selection is active.
 */

import type { Coord } from '$lib/contract';

export const selection = $state({
  /** Whether a selection is currently active. */
  active: false,
  /** Selected canvas pixels (the true mask shape), empty when inactive. */
  mask: [] as Coord[],
  /** True once something has been copied (enables paste). */
  hasClipboard: false,
  /** Width of the copied region's bounding box, in canvas pixels. */
  clipW: 0,
  /** Height of the copied region's bounding box, in canvas pixels. */
  clipH: 0,
  /**
   * Non-transparent copied pixels, relative to the copied region's top-left
   * `(0,0)`. Used to reselect the exact pasted footprint after a paste so it can
   * be moved before confirmation.
   */
  clipMask: [] as Coord[],
});
