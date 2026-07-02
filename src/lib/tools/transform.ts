import type { Command, Coord } from '$lib/contract';

/**
 * Symmetry drawing modifier.
 *
 * These are pure coordinate transforms applied at paint time by the drawing tools
 * (pencil, eraser) to add mirrored pixels alongside the painted ones.
 *
 * There are no dedicated symmetry/flip/rotate commands in the contract (contract gap —
 * see notes below). Transforms that affect the whole canvas produce a set_pixels command
 * re-encoding all pixel data.
 */
export type SymmetryMode = 'none' | 'x' | 'y' | 'both';

/**
 * Returns the original coordinate plus any mirror copies required by `mode`.
 *
 * Used by drawing tools to expand a single paint point into its mirrored set.
 * All returned coordinates lie within [0, canvasWidth) × [0, canvasHeight).
 */
export function applySymmetry(
  coord: Coord,
  mode: SymmetryMode,
  canvasWidth: number,
  canvasHeight: number,
): Coord[] {
  const { x, y } = coord;
  const mx = canvasWidth - 1 - x;
  const my = canvasHeight - 1 - y;
  switch (mode) {
    case 'none': return [{ x, y }];
    case 'x':    return [{ x, y }, { x: mx, y }];
    case 'y':    return [{ x, y }, { x, y: my }];
    case 'both': return [{ x, y }, { x: mx, y }, { x, y: my }, { x: mx, y: my }];
  }
}

/**
 * Rotates a full set of canvas pixels 90° clockwise.
 *
 * Requires the caller to supply the complete pixel list (sourced from get_pixels IPC
 * or the FeRender composited buffer). Returns a set_pixels command that replaces the
 * canvas content with the rotated result.
 *
 * Contract gap: there is no dedicated `rotate_90` command; rotation is re-encoded as
 * set_pixels. The backend must therefore accept arbitrarily large set_pixels payloads.
 */
export function rotatePixels90CW(
  pixels: Array<{ at: Coord; color: string }>,
  canvasWidth: number,
  _canvasHeight: number,
  layer_id: string | null,
): Command {
  // 90° CW: (x, y) → (height - 1 - y, x)   [height of source = canvasHeight]
  // After rotation the image dimensions are swapped, but the command targets the same
  // canvas so we use canvasWidth as the new height index.
  return {
    type: 'set_pixels',
    layer_id: layer_id ?? null,
    layer_name: null,
    pixels: pixels.map(({ at, color }) => ({ at: { x: canvasWidth - 1 - at.y, y: at.x }, color })),
  };
}

/**
 * Mirrors a full pixel set horizontally (flip X).
 * Returns a set_pixels command.
 */
export function mirrorPixelsX(
  pixels: Array<{ at: Coord; color: string }>,
  canvasWidth: number,
  layer_id: string | null,
): Command {
  return {
    type: 'set_pixels',
    layer_id: layer_id ?? null,
    layer_name: null,
    pixels: pixels.map(({ at, color }) => ({ at: { x: canvasWidth - 1 - at.x, y: at.y }, color })),
  };
}

/**
 * Mirrors a full pixel set vertically (flip Y).
 * Returns a set_pixels command.
 */
export function mirrorPixelsY(
  pixels: Array<{ at: Coord; color: string }>,
  canvasHeight: number,
  layer_id: string | null,
): Command {
  return {
    type: 'set_pixels',
    layer_id: layer_id ?? null,
    layer_name: null,
    pixels: pixels.map(({ at, color }) => ({ at: { x: at.x, y: canvasHeight - 1 - at.y }, color })),
  };
}

/**
 * CONTRACT GAP NOTE:
 *
 * The contract (src/lib/contract/model.ts) does not include commands for:
 *   - rotate_90 / rotate_180 / rotate_270
 *   - flip_x / flip_y (dedicated)
 *   - symmetry_x / symmetry_y (toggle)
 *
 * Current workarounds:
 *   - Symmetry drawing: applySymmetry() is a pure modifier applied by tools at draw time.
 *   - Whole-canvas transforms: rotatePixels90CW / mirrorPixelsX / mirrorPixelsY re-encode
 *     the result as set_pixels. FeShell must supply the full pixel data.
 *
 * A dedicated transform command (e.g. `{ type: 'transform_layer', op: 'rotate_90' }`)
 * would eliminate the need to round-trip pixel data through the frontend.
 */
