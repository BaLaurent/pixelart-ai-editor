/**
 * Drawkov canvas renderer — public API consumed by FeShell.
 *
 * Selects WebGL2 at construction time; falls back to Canvas2D when WebGL2 is
 * absent (headless tests, old hardware).  FeShell drives the renderer
 * entirely through method calls + data buffers; the renderer never calls
 * Tauri APIs and never imports the application store.
 *
 * Public API surface (stable for Phase 4 FeShell integration)
 * ===========================================================
 * Lifecycle:
 *   Renderer.mount(canvas, opts)     → Renderer
 *   renderer.dispose()
 *
 * View:
 *   renderer.setView({ zoom, panX, panY })   zoom clamped to [1, 32]
 *   renderer.setGridVisible(visible)          only drawn at zoom ≥ 2
 *   renderer.screenToPixel(sx, sy)            → Coord  (fractional)
 *   renderer.pixelToScreen(px, py)            → {x, y}
 *   renderer.magnetize(sx, sy)               → Coord  (floor-snapped)
 *
 * Cel data (FeShell feeds from doc-updated events):
 *   renderer.uploadCels(cels)
 *   renderer.uploadDirtyRect(layerId, rect, data)
 *   renderer.setLayers(layers)
 *   renderer.setActiveFrame(index)
 *
 * Onion skin:
 *   renderer.setOnion(params)
 *
 * Playback (drives its own rAF loop; coalesces repaints):
 *   renderer.play(frames, activeTag, onFrameChange)
 *   renderer.pause()
 *   renderer.setLoop(loop)
 *   renderer.setSpeed(speed)
 *
 * Repaint:
 *   renderer.render()    explicit repaint request; no-op while playing
 */

import type { Coord, LayerInfo, FrameInfo, TagInfo, BlendMode } from '$lib/contract';
import type { ViewState } from './view.js';
import type { OnionParams } from './onion.js';
import type { PixelRect } from './tiles.js';
import type { PlaybackCallbacks } from './playback.js';
import { screenToPixel, pixelToScreen, magnetize as viewMagnetize, clampZoom } from './view.js';
import { PlaybackController } from './playback.js';
import { resolveOnionFrames, frameSequenceFor, DEFAULT_ONION_PARAMS } from './onion.js';
import { GLCompositor } from './composite.js';
import { TextureManager } from './textures.js';

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

export type { ViewState } from './view.js';
export type { OnionParams } from './onion.js';

export interface MountOptions {
  /** Document canvas width in pixels. */
  docWidth: number;
  /** Document canvas height in pixels. */
  docHeight: number;
  /**
   * Device pixel ratio.  Defaults to `window.devicePixelRatio` (falls back to 1
   * in environments without a window object).
   */
  dpr?: number;
}

/** RGBA8 pixel data for a single cel (layer × frame combination). */
export interface CelUpload {
  layerId: string;
  frameIndex: number;
  /** Raw RGBA8, exactly `docWidth * docHeight * 4` bytes. */
  data: Uint8Array;
}

/** Axis-aligned dirty region passed to `uploadDirtyRect`. */
export interface DirtyRect extends PixelRect {}

/** Called by the Renderer when the active frame changes during playback. */
export type FrameChangeCallback = (frameIndex: number) => void;

// ---------------------------------------------------------------------------
// Canvas2D fallback blend-mode mapping (static lookup → Record)
// ---------------------------------------------------------------------------

const BLEND_OP: Record<BlendMode, GlobalCompositeOperation> = {
  normal:   'source-over',
  multiply: 'multiply',
  screen:   'screen',
  overlay:  'overlay',
  add:      'lighter',
  subtract: 'difference',
  darken:   'darken',
  lighten:  'lighten',
};

// ---------------------------------------------------------------------------
// Canvas2D fallback state
// ---------------------------------------------------------------------------

interface Canvas2DState {
  ctx: CanvasRenderingContext2D;
  /** cel key ("layerId::frameIndex") → RGBA8 buffer. */
  cels: Map<string, Uint8Array>;
  /** Scratch canvas used to convert ImageData → drawable image. */
  scratchCanvas: HTMLCanvasElement;
  scratchCtx: CanvasRenderingContext2D;
}

function c2dCelKey(layerId: string, frame: number): string {
  return `${layerId}::${frame}`;
}

/** Try to create a Canvas2DState.  Returns null when `getContext('2d')` fails. */
function makeCanvas2DState(
  canvas: HTMLCanvasElement,
  docWidth: number,
  docHeight: number,
): Canvas2DState | null {
  const ctx = canvas.getContext('2d');
  if (!ctx) return null;

  const scratch = document.createElement('canvas');
  scratch.width  = docWidth;
  scratch.height = docHeight;
  const scratchCtx = scratch.getContext('2d');
  if (!scratchCtx) return null;

  return { ctx, cels: new Map(), scratchCanvas: scratch, scratchCtx };
}

// ---------------------------------------------------------------------------
// Renderer
// ---------------------------------------------------------------------------

export class Renderer {
  private view: ViewState            = { zoom: 1, panX: 0, panY: 0 };
  private gridVisible                = false;
  private layers: LayerInfo[]        = [];
  private activeFrame                = 0;
  private frames: FrameInfo[]        = [];
  private activeTag: TagInfo | null  = null;
  private onion: OnionParams         = { ...DEFAULT_ONION_PARAMS };
  private dirty                      = true;

  private readonly playback: PlaybackController;

  /** Non-null when the renderer uses WebGL2. */
  private readonly glCompositor: GLCompositor | null;
  private readonly glTextures:   TextureManager | null;

  /** Non-null when the renderer uses the Canvas2D fallback. */
  private readonly c2d: Canvas2DState | null;

  private readonly docWidth:  number;
  private readonly docHeight: number;
  private readonly dpr:       number;

  private constructor(
    private readonly canvas: HTMLCanvasElement,
    opts: Required<MountOptions>,
    glCompositor: GLCompositor | null,
    glTextures:   TextureManager | null,
    c2d:          Canvas2DState | null,
  ) {
    this.docWidth    = opts.docWidth;
    this.docHeight   = opts.docHeight;
    this.dpr         = opts.dpr;
    this.glCompositor = glCompositor;
    this.glTextures   = glTextures;
    this.c2d          = c2d;

    const cbs: PlaybackCallbacks = {
      onFrameChange: (fi) => { this.activeFrame = fi; this.dirty = true; },
      onRepaint:     () => { if (this.dirty) { this._render(); this.dirty = false; } },
    };
    this.playback = new PlaybackController(cbs);
  }

  // ---- factory -----------------------------------------------------------

  /**
   * Mount the renderer onto `canvas`.
   * Prefers WebGL2; falls back to Canvas2D when `getContext('webgl2')` returns null.
   */
  static mount(canvas: HTMLCanvasElement, opts: MountOptions): Renderer {
    const dpr = opts.dpr ?? (typeof window !== 'undefined' ? (window.devicePixelRatio ?? 1) : 1);

    // Size the backing store at physical (DPR-scaled) resolution.
    const cssW = canvas.clientWidth  || canvas.width  || opts.docWidth;
    const cssH = canvas.clientHeight || canvas.height || opts.docHeight;
    canvas.width  = Math.round(cssW * dpr);
    canvas.height = Math.round(cssH * dpr);

    const full: Required<MountOptions> = { docWidth: opts.docWidth, docHeight: opts.docHeight, dpr };

    // Attempt WebGL2.
    const gl = canvas.getContext('webgl2') as WebGL2RenderingContext | null;
    if (gl) {
      const compositor = new GLCompositor(gl, opts.docWidth, opts.docHeight);
      const textures   = new TextureManager(gl,  opts.docWidth, opts.docHeight);
      return new Renderer(canvas, full, compositor, textures, null);
    }

    // Canvas2D fallback.
    return new Renderer(canvas, full, null, null, makeCanvas2DState(canvas, opts.docWidth, opts.docHeight));
  }

  // ---- introspection -----------------------------------------------------

  /** True when the backing context is WebGL2; false for Canvas2D fallback. */
  get isWebGL(): boolean {
    return this.glCompositor !== null;
  }

  // ---- view --------------------------------------------------------------

  setView(view: ViewState): void {
    this.view = { ...view, zoom: clampZoom(view.zoom) };
    this.dirty = true;
  }

  setGridVisible(visible: boolean): void {
    this.gridVisible = visible;
    this.dirty = true;
  }

  /**
   * Convert a screen (CSS pixel) coordinate to a document pixel coordinate.
   * Result is fractional — use `magnetize` to floor-snap to an integer pixel.
   */
  screenToPixel(sx: number, sy: number): Coord {
    // Screen coords arrive in CSS pixels; divide by DPR before applying the
    // view transform which operates in CSS pixel space.
    return screenToPixel(this.view, sx / this.dpr, sy / this.dpr);
  }

  /** Convert a document pixel coordinate to screen (CSS pixel) coordinates. */
  pixelToScreen(px: number, py: number): { x: number; y: number } {
    const s = pixelToScreen(this.view, px, py);
    return { x: s.x * this.dpr, y: s.y * this.dpr };
  }

  /** Snap a screen coordinate to the nearest document pixel (floor). */
  magnetize(sx: number, sy: number): Coord {
    return viewMagnetize(this.view, sx / this.dpr, sy / this.dpr);
  }

  // ---- cel data ----------------------------------------------------------

  setLayers(layers: LayerInfo[]): void {
    this.layers = layers;
    this.dirty  = true;
  }

  setActiveFrame(frameIndex: number): void {
    this.activeFrame = frameIndex;
    this.dirty       = true;
  }

  /**
   * Upload full pixel buffers for one or more cels.
   * Each cel's data must be exactly `docWidth * docHeight * 4` bytes.
   */
  uploadCels(cels: CelUpload[]): void {
    for (const cel of cels) {
      if (this.glTextures) {
        this.glTextures.uploadCel(cel.layerId, cel.frameIndex, cel.data);
      } else if (this.c2d) {
        this.c2d.cels.set(c2dCelKey(cel.layerId, cel.frameIndex), cel.data.slice());
      }
    }
    this.dirty = true;
  }

  /**
   * Incremental dirty-rect upload for the active frame.
   * `data` must be RGBA8, exactly `rect.w * rect.h * 4` bytes, row-major.
   */
  uploadDirtyRect(layerId: string, rect: DirtyRect, data: Uint8Array): void {
    if (this.glTextures) {
      this.glTextures.uploadDirtyRect(layerId, this.activeFrame, rect, data);
    } else if (this.c2d) {
      const key = c2dCelKey(layerId, this.activeFrame);
      let buf = this.c2d.cels.get(key);
      if (!buf) {
        buf = new Uint8Array(this.docWidth * this.docHeight * 4);
        this.c2d.cels.set(key, buf);
      }
      for (let row = 0; row < rect.h; row++) {
        const dstOff = ((rect.y + row) * this.docWidth + rect.x) * 4;
        const srcOff = row * rect.w * 4;
        buf.set(data.subarray(srcOff, srcOff + rect.w * 4), dstOff);
      }
    }
    this.dirty = true;
  }

  // ---- onion skin --------------------------------------------------------

  setOnion(params: OnionParams): void {
    this.onion = params;
    this.dirty = true;
  }

  // ---- playback ----------------------------------------------------------

  /**
   * Start animation playback.
   *
   * @param frames      All frames (with durations).
   * @param activeTag   Tag constraining range/direction; null = play all frames.
   * @param onFrameChange  Fired whenever the active frame advances.
   */
  play(
    frames: FrameInfo[],
    activeTag: TagInfo | null,
    onFrameChange: FrameChangeCallback,
  ): void {
    this.frames    = frames;
    this.activeTag = activeTag;
    // Route the external callback through the controller's public hook.
    this.playback.onExternalFrameChange = onFrameChange;
    this.playback.play(frames, activeTag, this.activeFrame);
  }

  pause(): void  { this.playback.pause(); }
  setLoop(loop: boolean): void   { this.playback.setLoop(loop); }
  setSpeed(speed: number): void  { this.playback.setSpeed(speed); }

  // ---- repaint -----------------------------------------------------------

  /**
   * Request one repaint.  While `play()` is active the rAF loop handles
   * repaints automatically — `render()` is primarily used in paused/static
   * states.
   */
  render(): void {
    this.dirty = true;
    if (!this.playback.playing) {
      this._render();
      this.dirty = false;
    }
  }

  // ---- lifecycle ---------------------------------------------------------

  dispose(): void {
    this.playback.dispose();
    this.glCompositor?.dispose();
    this.glTextures?.dispose();
  }

  // ---- internal ----------------------------------------------------------

  private _render(): void {
    if (this.glCompositor && this.glTextures) {
      this._renderGL();
    } else if (this.c2d) {
      this._renderCanvas2D();
    }
  }

  private _renderGL(): void {
    const comp = this.glCompositor!; // guarded by caller
    const tex  = this.glTextures!;

    const cssW = this.canvas.clientWidth  || this.canvas.width  / this.dpr;
    const cssH = this.canvas.clientHeight || this.canvas.height / this.dpr;

    const sequence   = frameSequenceFor(this.frames.length, this.activeTag);
    const onionFrames = resolveOnionFrames(this.activeFrame, sequence, this.onion);

    comp.renderFrame(
      this.layers,
      this.activeFrame,
      tex,
      this.view,
      cssW, cssH,
      this.canvas.width, this.canvas.height,
      this.gridVisible,
      onionFrames,
    );
  }

  private _renderCanvas2D(): void {
    const state = this.c2d!; // guarded by caller
    const { ctx, scratchCanvas, scratchCtx } = state;
    const { zoom, panX, panY } = this.view;
    const W = ctx.canvas.width;
    const H = ctx.canvas.height;

    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, W, H);

    // Simple checkerboard (8 CSS-pixel cells, drawn in screen space).
    const cellPx = 8 * zoom * this.dpr;
    const offX   = (panX * this.dpr) % cellPx;
    const offY   = (panY * this.dpr) % cellPx;
    for (let cy = -1; cy * cellPx < H + cellPx; cy++) {
      for (let cx = -1; cx * cellPx < W + cellPx; cx++) {
        ctx.fillStyle = (cx + cy) % 2 === 0 ? '#bfbfbf' : '#ffffff';
        ctx.fillRect(cx * cellPx + offX, cy * cellPx + offY, cellPx, cellPx);
      }
    }

    // Layer compositing via Canvas2D.
    const sorted = [...this.layers].sort((a, b) => a.z_order - b.z_order);
    for (const layer of sorted) {
      if (!layer.visible) continue;
      const buf = state.cels.get(c2dCelKey(layer.id, this.activeFrame));
      if (!buf) continue;

      // putImageData into the scratch canvas, then drawImage with blend op.
      const img = new ImageData(
        new Uint8ClampedArray(buf.buffer as ArrayBuffer, buf.byteOffset, buf.byteLength),
        this.docWidth,
        this.docHeight,
      );
      scratchCtx.putImageData(img, 0, 0);

      ctx.save();
      ctx.globalAlpha = layer.opacity;
      ctx.globalCompositeOperation = BLEND_OP[layer.blend_mode];
      ctx.setTransform(zoom * this.dpr, 0, 0, zoom * this.dpr, panX * this.dpr, panY * this.dpr);
      ctx.drawImage(scratchCanvas, 0, 0);
      ctx.restore();
    }

    // Pixel grid.
    if (this.gridVisible && zoom >= 2) {
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.save();
      ctx.globalAlpha  = 0.28;
      ctx.strokeStyle  = '#000000';
      ctx.lineWidth    = 1;
      const step = zoom * this.dpr;
      const sx   = (panX * this.dpr) % step;
      const sy   = (panY * this.dpr) % step;
      ctx.beginPath();
      for (let x = sx; x <= W; x += step) { ctx.moveTo(x, 0); ctx.lineTo(x, H); }
      for (let y = sy; y <= H; y += step) { ctx.moveTo(0, y); ctx.lineTo(W, y); }
      ctx.stroke();
      ctx.restore();
    }
  }
}
