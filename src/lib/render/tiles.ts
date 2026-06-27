/**
 * Sparse tile index math for the Drawkov texture manager.
 *
 * Large document canvases are partitioned into TILE_SIZE×TILE_SIZE tiles so
 * that `uploadDirtyRect` can update only the affected GPU sub-textures rather
 * than re-uploading the entire layer buffer.
 *
 * All exports are pure functions — no GL dependency.
 */

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/** Size (pixels) of each texture tile edge. Power-of-two, ≤ 4096 to stay
 *  within universal WebGL2 minimums. */
export const TILE_SIZE = 512;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

export interface TileIndex {
  tx: number; // horizontal tile index (0-based)
  ty: number; // vertical tile index (0-based)
}

/**
 * Axis-aligned dirty region in document pixel coordinates.
 * The region covers columns [x, x+w) and rows [y, y+h).
 */
export interface PixelRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * The portion of a tile that a dirty rect covers, expressed in:
 *   - tile-local coordinates (origin = top-left of the tile), and
 *   - source offsets within the dirty-rect data buffer.
 */
export interface TileSubRect {
  /** Tile-local X of the top-left corner. */
  tileX: number;
  /** Tile-local Y of the top-left corner. */
  tileY: number;
  /** Width of the overlapping region. */
  tileW: number;
  /** Height of the overlapping region. */
  tileH: number;
  /** Column offset in the source dirty-rect data buffer. */
  srcX: number;
  /** Row offset in the source dirty-rect data buffer. */
  srcY: number;
}

// ---------------------------------------------------------------------------
// Core functions
// ---------------------------------------------------------------------------

/**
 * Return the stable string key for a tile.
 * Used as a Map key so callers do not have to allocate objects.
 */
export function tileKey(tx: number, ty: number): string {
  return `${tx},${ty}`;
}

/**
 * Enumerate all tile indices whose tile region intersects `rect`.
 *
 * The tile (tx, ty) covers document columns [tx·T, (tx+1)·T) and
 * rows [ty·T, (ty+1)·T) where T = TILE_SIZE.
 */
export function overlappingTiles(rect: PixelRect): TileIndex[] {
  if (rect.w <= 0 || rect.h <= 0) return [];

  const txMin = Math.floor(rect.x / TILE_SIZE);
  const tyMin = Math.floor(rect.y / TILE_SIZE);
  // Inclusive upper bounds: last column/row index inside the rect.
  const txMax = Math.floor((rect.x + rect.w - 1) / TILE_SIZE);
  const tyMax = Math.floor((rect.y + rect.h - 1) / TILE_SIZE);

  const result: TileIndex[] = [];
  for (let ty = tyMin; ty <= tyMax; ty++) {
    for (let tx = txMin; tx <= txMax; tx++) {
      result.push({ tx, ty });
    }
  }
  return result;
}

/**
 * Compute the overlap region between `rect` and tile (tx, ty).
 *
 * Returns tile-local coordinates for the sub-texture upload and
 * source offsets within the dirty-rect's RGBA8 data buffer so the
 * caller can use `UNPACK_ROW_LENGTH` / `UNPACK_SKIP_*` (WebGL2) or
 * manual row extraction (Canvas2D fallback) without an intermediate copy.
 *
 * Precondition: (tx, ty) must be one of the tiles returned by
 * `overlappingTiles(rect)` — i.e., they are guaranteed to intersect.
 */
export function tileSubRect(rect: PixelRect, tx: number, ty: number): TileSubRect {
  const tileLeft = tx * TILE_SIZE;
  const tileTop = ty * TILE_SIZE;

  // Intersection of rect and tile in document coordinates.
  const clipLeft = Math.max(rect.x, tileLeft);
  const clipTop = Math.max(rect.y, tileTop);
  const clipRight = Math.min(rect.x + rect.w, tileLeft + TILE_SIZE);
  const clipBottom = Math.min(rect.y + rect.h, tileTop + TILE_SIZE);

  return {
    tileX: clipLeft - tileLeft, // offset within the tile texture
    tileY: clipTop - tileTop,
    tileW: clipRight - clipLeft,
    tileH: clipBottom - clipTop,
    srcX: clipLeft - rect.x, // offset within the source dirty-rect buffer
    srcY: clipTop - rect.y,
  };
}

/**
 * Compute the number of tiles needed to cover a document of `size` pixels
 * along one axis.  Equivalent to `ceil(size / TILE_SIZE)`.
 */
export function tileCount(size: number): number {
  return Math.ceil(size / TILE_SIZE);
}

/**
 * Compute the actual pixel dimensions of a tile given its index and the
 * total document dimension.  The last tile in a row/column may be smaller
 * than TILE_SIZE when the document size is not a multiple of TILE_SIZE.
 */
export function tilePixelSize(tileIdx: number, docSize: number): number {
  const start = tileIdx * TILE_SIZE;
  return Math.min(TILE_SIZE, docSize - start);
}
