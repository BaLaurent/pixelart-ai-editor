/**
 * Pixel cache store — typed-array RGBA8 cel data indexed by "layerId::frameIndex".
 *
 * Initial population: `loadAllCels()` in events.ts fetches each cel from `get_pixels`.
 * Incremental updates: EVT_DOC_UPDATED dirty-rect payloads are applied via `applyDirtyRect`.
 * The Renderer reads from this cache via `uploadCels` / `uploadDirtyRect`.
 */

export const pixelCache = $state({
  /** layerId::frameIndex → RGBA8 flat Uint8Array */
  cels: new Map<string, Uint8Array>(),
  /**
   * Reactive hand-off for the targeted dirty-rect upload: set by the
   * EVT_DOC_UPDATED handler after patching `cels` in place, consumed by App's
   * upload `$effect` which uploads just this rect to the renderer. `null` = idle.
   */
  pendingUpload: null as
    | {
        layerId: string;
        frameIndex: number;
        rect: { x: number; y: number; w: number; h: number };
        data: Uint8Array;
      }
    | null,
});

export function celKey(layerId: string, frameIndex: number): string {
  return `${layerId}::${frameIndex}`;
}

/** Replace the full buffer for one cel. */
export function setCel(layerId: string, frameIndex: number, data: Uint8Array): void {
  pixelCache.cels.set(celKey(layerId, frameIndex), data);
}

/** Apply a dirty-rect patch into an existing cel buffer (or create it). */
export function applyDirtyRect(
  layerId: string,
  frameIndex: number,
  docWidth: number,
  rect: { x: number; y: number; w: number; h: number },
  patch: Uint8Array,
): void {
  const key = celKey(layerId, frameIndex);
  let buf = pixelCache.cels.get(key);
  if (!buf) {
    buf = new Uint8Array(docWidth * rect.h * 4); // best-effort partial buffer
    pixelCache.cels.set(key, buf);
  }
  for (let row = 0; row < rect.h; row++) {
    const dstOff = ((rect.y + row) * docWidth + rect.x) * 4;
    const srcOff = row * rect.w * 4;
    buf.set(patch.subarray(srcOff, srcOff + rect.w * 4), dstOff);
  }
}
