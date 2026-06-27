/**
 * GL texture manager for the Drawkov renderer.
 *
 * Organises per-cel (layer × frame) pixel data into TILE_SIZE×TILE_SIZE
 * WebGL2 textures.  Exports a pure `tileSubRect`-based upload path so the
 * tile-index math can be unit-tested without a real GL context.
 */

import { TILE_SIZE, overlappingTiles, tileKey, tileSubRect, tileCount, tilePixelSize } from './tiles.js';
import type { PixelRect } from './tiles.js';

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/** Key that uniquely identifies a cel (layer + frame combination). */
export function celKey(layerId: string, frameIndex: number): string {
  return `${layerId}::${frameIndex}`;
}

export interface TileEntry {
  tex: WebGLTexture;
  /** Width of this tile in pixels (may be < TILE_SIZE at right/bottom edge). */
  w: number;
  /** Height of this tile in pixels. */
  h: number;
}

interface CelTextures {
  /** tile key → TileEntry */
  tiles: Map<string, TileEntry>;
}

// ---------------------------------------------------------------------------
// TextureManager
// ---------------------------------------------------------------------------

export class TextureManager {
  /** cel key → CelTextures */
  private readonly cels = new Map<string, CelTextures>();

  constructor(
    private readonly gl: WebGL2RenderingContext,
    private readonly docWidth: number,
    private readonly docHeight: number,
  ) {}

  // ---- upload API -------------------------------------------------------

  /**
   * Upload a full RGBA8 pixel buffer for a cel.
   * Allocates tile textures as needed and populates each tile from `data`.
   * `data` must be `docWidth * docHeight * 4` bytes.
   */
  uploadCel(layerId: string, frameIndex: number, data: Uint8Array): void {
    const key = celKey(layerId, frameIndex);
    let cel = this.cels.get(key);
    if (!cel) {
      cel = { tiles: new Map() };
      this.cels.set(key, cel);
    }

    const gl = this.gl;
    const txCount = tileCount(this.docWidth);
    const tyCount = tileCount(this.docHeight);

    for (let ty = 0; ty < tyCount; ty++) {
      for (let tx = 0; tx < txCount; tx++) {
        const tileW = tilePixelSize(tx, this.docWidth);
        const tileH = tilePixelSize(ty, this.docHeight);
        const k = tileKey(tx, ty);

        let entry = cel.tiles.get(k);
        if (!entry) {
          const tex = gl.createTexture();
          if (!tex) throw new Error('GL: createTexture failed');
          gl.bindTexture(gl.TEXTURE_2D, tex);
          this.setTexParams(gl);
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, tileW, tileH, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
          entry = { tex, w: tileW, h: tileH };
          cel.tiles.set(k, entry);
        }

        // Upload the tile region from the full doc buffer.
        gl.bindTexture(gl.TEXTURE_2D, entry.tex);
        gl.pixelStorei(gl.UNPACK_ROW_LENGTH, this.docWidth);
        gl.pixelStorei(gl.UNPACK_SKIP_PIXELS, tx * TILE_SIZE);
        gl.pixelStorei(gl.UNPACK_SKIP_ROWS, ty * TILE_SIZE);
        gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, tileW, tileH, gl.RGBA, gl.UNSIGNED_BYTE, data);
      }
    }
    this.resetPixelStore(gl);
  }

  /**
   * Incremental dirty-rect upload for the given cel.
   *
   * Only the tiles overlapping `rect` are touched; `data` is an RGBA8 buffer
   * exactly `rect.w * rect.h * 4` bytes, row-major.
   *
   * Uses `UNPACK_ROW_LENGTH` / `UNPACK_SKIP_*` (WebGL2) to avoid an
   * intermediate copy when a rect spans multiple tiles.
   */
  uploadDirtyRect(
    layerId: string,
    frameIndex: number,
    rect: PixelRect,
    data: Uint8Array,
  ): void {
    const key = celKey(layerId, frameIndex);
    const cel = this.cels.get(key);
    if (!cel) {
      // Cel not yet allocated — upload nothing; FeShell should call
      // uploadCel first to initialise the texture.
      return;
    }

    const gl = this.gl;
    const tiles = overlappingTiles(rect);

    for (const { tx, ty } of tiles) {
      const k = tileKey(tx, ty);
      const entry = cel.tiles.get(k);
      if (!entry) continue; // tile not yet allocated

      const sub = tileSubRect(rect, tx, ty);
      gl.bindTexture(gl.TEXTURE_2D, entry.tex);
      gl.pixelStorei(gl.UNPACK_ROW_LENGTH, rect.w);
      gl.pixelStorei(gl.UNPACK_SKIP_PIXELS, sub.srcX);
      gl.pixelStorei(gl.UNPACK_SKIP_ROWS, sub.srcY);
      gl.texSubImage2D(
        gl.TEXTURE_2D,
        0,
        sub.tileX, sub.tileY,
        sub.tileW, sub.tileH,
        gl.RGBA, gl.UNSIGNED_BYTE,
        data,
      );
    }
    this.resetPixelStore(gl);
  }

  // ---- retrieval --------------------------------------------------------

  /**
   * Return the tile map for a cel, or null if the cel has no uploaded data.
   */
  getCelTiles(layerId: string, frameIndex: number): Map<string, TileEntry> | null {
    return this.cels.get(celKey(layerId, frameIndex))?.tiles ?? null;
  }

  /** True if the cel has at least one tile uploaded. */
  hasCel(layerId: string, frameIndex: number): boolean {
    return this.cels.has(celKey(layerId, frameIndex));
  }

  // ---- lifecycle --------------------------------------------------------

  /** Release all GL textures for a single cel. */
  deleteCel(layerId: string, frameIndex: number): void {
    const key = celKey(layerId, frameIndex);
    const cel = this.cels.get(key);
    if (!cel) return;
    for (const entry of cel.tiles.values()) {
      this.gl.deleteTexture(entry.tex);
    }
    this.cels.delete(key);
  }

  /** Release all GL textures held by this manager. */
  dispose(): void {
    for (const cel of this.cels.values()) {
      for (const entry of cel.tiles.values()) {
        this.gl.deleteTexture(entry.tex);
      }
    }
    this.cels.clear();
  }

  // ---- helpers ----------------------------------------------------------

  private setTexParams(gl: WebGL2RenderingContext): void {
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  }

  private resetPixelStore(gl: WebGL2RenderingContext): void {
    gl.pixelStorei(gl.UNPACK_ROW_LENGTH, 0);
    gl.pixelStorei(gl.UNPACK_SKIP_PIXELS, 0);
    gl.pixelStorei(gl.UNPACK_SKIP_ROWS, 0);
  }
}
