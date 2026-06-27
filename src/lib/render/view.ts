/**
 * Pure view-matrix math for the Drawkov canvas renderer.
 *
 * Zero WebGL dependency — every export is a deterministic function over plain
 * data structures.  Import freely in tests without a DOM or GL context.
 */

import type { Coord } from '$lib/contract';

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

export interface ViewState {
  /** Zoom level: 1× – 32×. */
  zoom: number;
  /** Horizontal pan in CSS pixels (document origin distance from canvas left edge). */
  panX: number;
  /** Vertical pan in CSS pixels (document origin distance from canvas top edge). */
  panY: number;
}

// ---------------------------------------------------------------------------
// Coordinate conversion
// ---------------------------------------------------------------------------

/**
 * Map a screen (CSS pixel) coordinate to a document pixel coordinate.
 * Result is fractional — use `magnetize` to snap to an integer pixel.
 */
export function screenToPixel(
  view: ViewState,
  sx: number,
  sy: number,
): { x: number; y: number } {
  return {
    x: (sx - view.panX) / view.zoom,
    y: (sy - view.panY) / view.zoom,
  };
}

/**
 * Map a document pixel coordinate (integer top-left origin) to a screen
 * (CSS pixel) coordinate.
 */
export function pixelToScreen(
  view: ViewState,
  px: number,
  py: number,
): { x: number; y: number } {
  return {
    x: px * view.zoom + view.panX,
    y: py * view.zoom + view.panY,
  };
}

// ---------------------------------------------------------------------------
// Projection matrix
// ---------------------------------------------------------------------------

/**
 * Build a column-major 4×4 orthographic projection matrix mapping document
 * pixel coordinates (integer top-left origin) to WebGL clip space.
 *
 * Two transforms are composed:
 *   1. Pixel → screen:  screenX = px · zoom + panX,   screenY = py · zoom + panY
 *   2. Screen → clip:   clipX   = 2·sX/W − 1,         clipY   = 1 − 2·sY/H  (Y flipped)
 *
 * Combined per-component:
 *   clipX = (2·zoom/W)·px + (2·panX/W − 1)
 *   clipY = (−2·zoom/H)·py + (1 − 2·panY/H)
 *
 * Column-major layout (gl.uniformMatrix4fv transpose=false):
 *   col0 = [sx,  0, 0, 0]
 *   col1 = [ 0, sy, 0, 0]
 *   col2 = [ 0,  0, 1, 0]
 *   col3 = [tx, ty, 0, 1]
 *
 * where sx = 2·zoom/W,  sy = −2·zoom/H,
 *       tx = 2·panX/W−1, ty = 1−2·panY/H
 */
export function buildProjectionMatrix(
  view: ViewState,
  canvasWidthCss: number,
  canvasHeightCss: number,
): Float32Array {
  const sx = (2 * view.zoom) / canvasWidthCss;
  const sy = (-2 * view.zoom) / canvasHeightCss;
  const tx = (2 * view.panX) / canvasWidthCss - 1;
  const ty = 1 - (2 * view.panY) / canvasHeightCss;

  // prettier-ignore
  return new Float32Array([
    sx,  0, 0, 0,  // column 0
     0, sy, 0, 0,  // column 1
     0,  0, 1, 0,  // column 2
    tx, ty, 0, 1,  // column 3
  ]);
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/** Clamp zoom to the valid range [1, 32]. */
export function clampZoom(zoom: number): number {
  return Math.min(32, Math.max(1, zoom));
}

/**
 * Snap a screen coordinate to the nearest document pixel (floor), returning
 * integer document pixel coordinates.  Used for magnetism / pixel-perfect
 * pointer input.
 */
export function magnetize(view: ViewState, sx: number, sy: number): Coord {
  const { x, y } = screenToPixel(view, sx, sy);
  return { x: Math.floor(x), y: Math.floor(y) };
}

/**
 * Fit the document into the canvas, centring it and choosing the largest
 * integer zoom that still fits.  Returns the resulting ViewState.
 */
export function fitView(
  docWidth: number,
  docHeight: number,
  canvasWidthCss: number,
  canvasHeightCss: number,
): ViewState {
  const zoom = clampZoom(
    Math.floor(Math.min(canvasWidthCss / docWidth, canvasHeightCss / docHeight)),
  );
  const panX = Math.round((canvasWidthCss - docWidth * zoom) / 2);
  const panY = Math.round((canvasHeightCss - docHeight * zoom) / 2);
  return { zoom, panX, panY };
}
