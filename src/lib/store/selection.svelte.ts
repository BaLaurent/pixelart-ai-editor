/**
 * Selection store — tracks the current rectangular selection and clipboard state.
 *
 * Mutated by select-tool commands as they flow through the IPC layer.
 * The authoritative selection lives in the backend; this mirrors it for UI feedback.
 */

import type { Coord } from '$lib/contract';

export const selection = $state({
  /** Whether a selection is currently active. */
  active: false,
  /** Top-left corner of the selection in canvas pixel coordinates. */
  from: null as Coord | null,
  /** Bottom-right corner (exclusive) of the selection. */
  to: null as Coord | null,
  /** True while the clipboard holds something pasteable. */
  hasClipboard: false,
});
