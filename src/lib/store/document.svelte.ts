/**
 * Document store — DocInfo, layers, frames, tags, palette, active state, revision.
 *
 * Mutated by:
 *  - `refreshDocument()` on startup or after a full reload
 *  - EVT_DOC_UPDATED event listener (revision + dirty-rect tracking)
 *  - EVT_TIMELINE_UPDATED event listener (frames/tags)
 */

import type { DocInfo, LayerInfo, FrameInfo, TagInfo, PaletteInfo } from '$lib/contract';

export const doc = $state({
  info: null as DocInfo | null,
  layers: [] as LayerInfo[],
  frames: [] as FrameInfo[],
  tags: [] as TagInfo[],
  palette: null as PaletteInfo | null,
  revision: 0,
  /** Last-seen backend selection epoch (from EVT_DOC_UPDATED); drives selection reconciliation. */
  selectionEpoch: 0,
});
