/**
 * TASK-250 — view-matrix math unit tests.
 *
 * Covers:
 *  - screenToPixel / pixelToScreen exact inverses at integer zooms
 *  - buildProjectionMatrix clip-space values
 *  - Canvas2D fallback selected when WebGL2 is absent (jsdom path)
 */

import { describe, it, expect, beforeEach } from 'vitest';
import {
  screenToPixel,
  pixelToScreen,
  buildProjectionMatrix,
  clampZoom,
  magnetize,
  fitView,
} from './view.js';
import type { ViewState } from './view.js';
import { Renderer } from './renderer.js';

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/** Assert two numbers are equal within floating-point tolerance. */
function near(a: number, b: number, eps = 1e-6): boolean {
  return Math.abs(a - b) < eps;
}

// ---------------------------------------------------------------------------
// screenToPixel / pixelToScreen
// ---------------------------------------------------------------------------

describe('screenToPixel / pixelToScreen round-trip', () => {
  const view: ViewState = { zoom: 4, panX: 100, panY: 50 };

  it('returns the exact inverse at integer zoom', () => {
    const doc = { x: 17, y: 23 };
    const screen = pixelToScreen(view, doc.x, doc.y);
    const back   = screenToPixel(view, screen.x, screen.y);
    expect(near(back.x, doc.x)).toBe(true);
    expect(near(back.y, doc.y)).toBe(true);
  });

  it('maps (0,0) doc pixel to (panX, panY) screen pixel', () => {
    const s = pixelToScreen(view, 0, 0);
    expect(s.x).toBe(view.panX);
    expect(s.y).toBe(view.panY);
  });

  it('maps (panX, panY) screen pixel to (0,0) doc pixel', () => {
    const d = screenToPixel(view, view.panX, view.panY);
    expect(near(d.x, 0)).toBe(true);
    expect(near(d.y, 0)).toBe(true);
  });

  it('scales correctly: one doc pixel = zoom screen pixels', () => {
    const s0 = pixelToScreen(view, 0, 0);
    const s1 = pixelToScreen(view, 1, 0);
    expect(near(s1.x - s0.x, view.zoom)).toBe(true);
  });

  it('handles zoom=1 (identity scale)', () => {
    const v: ViewState = { zoom: 1, panX: 0, panY: 0 };
    const doc = { x: 99, y: 77 };
    const screen = pixelToScreen(v, doc.x, doc.y);
    expect(screen.x).toBe(doc.x);
    expect(screen.y).toBe(doc.y);
    const back = screenToPixel(v, screen.x, screen.y);
    expect(near(back.x, doc.x)).toBe(true);
    expect(near(back.y, doc.y)).toBe(true);
  });

  it('handles zoom=32 (max zoom, exact round-trip)', () => {
    const v: ViewState = { zoom: 32, panX: 0, panY: 0 };
    for (const px of [0, 1, 10, 100]) {
      const s = pixelToScreen(v, px, px);
      const d = screenToPixel(v, s.x, s.y);
      expect(near(d.x, px)).toBe(true);
    }
  });
});

// ---------------------------------------------------------------------------
// buildProjectionMatrix
// ---------------------------------------------------------------------------

describe('buildProjectionMatrix', () => {
  const W = 800;
  const H = 600;

  it('returns a Float32Array of length 16', () => {
    const view: ViewState = { zoom: 1, panX: 0, panY: 0 };
    const m = buildProjectionMatrix(view, W, H);
    expect(m).toBeInstanceOf(Float32Array);
    expect(m.length).toBe(16);
  });

  it('maps doc (0,0) to clip (-1, 1) when pan=0', () => {
    const view: ViewState = { zoom: 1, panX: 0, panY: 0 };
    const m = buildProjectionMatrix(view, W, H);
    // col-major: x = sx*px + tx, y = sy*py + ty
    // px=0,py=0: x = tx, y = ty
    const clipX = m[12]; // tx
    const clipY = m[13]; // ty
    expect(near(clipX, -1)).toBe(true);
    expect(near(clipY,  1)).toBe(true);
  });

  it('maps doc (W,H) to clip (1,-1) when zoom=1, pan=0', () => {
    const view: ViewState = { zoom: 1, panX: 0, panY: 0 };
    const m = buildProjectionMatrix(view, W, H);
    const sx = m[0]; // scale x
    const sy = m[5]; // scale y
    const tx = m[12];
    const ty = m[13];
    const clipX = sx * W + tx;
    const clipY = sy * H + ty;
    expect(near(clipX, 1)).toBe(true);
    expect(near(clipY, -1)).toBe(true);
  });

  it('correctly places a doc pixel at a known screen position', () => {
    // zoom=4, panX=100, panY=50, canvas 800×600
    // doc(10,20) → screen(10*4+100, 20*4+50) = (140, 130)
    // clip_x = 2*140/800 - 1 = 0.35 - 1 = -0.65
    // clip_y = 1 - 2*130/600 = 1 - 0.4333 = 0.5667
    const view: ViewState = { zoom: 4, panX: 100, panY: 50 };
    const m  = buildProjectionMatrix(view, W, H);
    const px = 10;
    const py = 20;
    const clipX = m[0] * px + m[12];
    const clipY = m[5] * py + m[13];
    expect(near(clipX, -0.65, 1e-5)).toBe(true);
    expect(near(clipY, 1 - 2 * (py * 4 + 50) / H, 1e-5)).toBe(true);
  });

  it('is consistent with pixelToScreen → clip transform', () => {
    const view: ViewState = { zoom: 6, panX: 32, panY: 16 };
    const m = buildProjectionMatrix(view, W, H);
    const testPixels = [{ x: 0, y: 0 }, { x: 5, y: 3 }, { x: 50, y: 100 }];

    for (const { x: px, y: py } of testPixels) {
      const { x: sx, y: sy } = pixelToScreen(view, px, py);
      const expectedClipX = (2 * sx) / W - 1;
      const expectedClipY = 1 - (2 * sy) / H;
      const matClipX = m[0] * px + m[12];
      const matClipY = m[5] * py + m[13];
      expect(near(matClipX, expectedClipX, 1e-5)).toBe(true);
      expect(near(matClipY, expectedClipY, 1e-5)).toBe(true);
    }
  });
});

// ---------------------------------------------------------------------------
// clampZoom
// ---------------------------------------------------------------------------

describe('clampZoom', () => {
  it('clamps below 1 to 1',   () => { expect(clampZoom(0)).toBe(1);  });
  it('clamps above 32 to 32', () => { expect(clampZoom(64)).toBe(32); });
  it('passes through valid values', () => {
    for (const z of [1, 2, 8, 16, 32]) expect(clampZoom(z)).toBe(z);
  });
});

// ---------------------------------------------------------------------------
// magnetize
// ---------------------------------------------------------------------------

describe('magnetize', () => {
  it('returns the integer floor of the doc pixel', () => {
    const view: ViewState = { zoom: 4, panX: 0, panY: 0 };
    // screen (6.7) → doc (6.7/4 = 1.675) → floor → (1, 1)
    const r = magnetize(view, 6.7, 6.7);
    expect(r.x).toBe(1);
    expect(r.y).toBe(1);
  });

  it('snaps exactly on a pixel boundary', () => {
    const view: ViewState = { zoom: 8, panX: 0, panY: 0 };
    // screen (16) → doc (2.0) → floor → 2
    const r = magnetize(view, 16, 16);
    expect(r.x).toBe(2);
    expect(r.y).toBe(2);
  });
});

// ---------------------------------------------------------------------------
// fitView
// ---------------------------------------------------------------------------

describe('fitView', () => {
  it('centres the document in the canvas', () => {
    // 64×64 doc in 800×600 canvas → zoom=floor(min(800/64, 600/64))=9
    const v = fitView(64, 64, 800, 600);
    expect(v.zoom).toBe(9);
    // panX = round((800 - 64*9)/2) = round((800-576)/2) = round(112) = 112
    expect(v.panX).toBe(Math.round((800 - 64 * v.zoom) / 2));
    expect(v.panY).toBe(Math.round((600 - 64 * v.zoom) / 2));
  });

  it('clamps zoom to at least 1', () => {
    // Tiny canvas relative to huge doc.
    const v = fitView(4096, 4096, 800, 600);
    expect(v.zoom).toBeGreaterThanOrEqual(1);
  });
});

// ---------------------------------------------------------------------------
// Fallback selection (TASK-250 acceptance)
// ---------------------------------------------------------------------------

describe('Renderer fallback selection', () => {
  it('sets isWebGL=false in jsdom (no WebGL2 available)', () => {
    // jsdom never provides a WebGL2RenderingContext so getContext('webgl2')
    // returns null, forcing the Canvas2D fallback.
    const canvas = document.createElement('canvas');
    canvas.width  = 64;
    canvas.height = 64;
    const renderer = Renderer.mount(canvas, { docWidth: 64, docHeight: 64 });
    expect(renderer.isWebGL).toBe(false);
  });

  it('exposes correct view-math methods after mount', () => {
    const canvas = document.createElement('canvas');
    canvas.width  = 128;
    canvas.height = 128;
    const renderer = Renderer.mount(canvas, { docWidth: 32, docHeight: 32 });
    renderer.setView({ zoom: 4, panX: 0, panY: 0 });
    // screen (12, 8) → doc (3, 2) at zoom=4, panX/Y=0
    const coord = renderer.screenToPixel(12, 8);
    expect(coord.x).toBeCloseTo(3, 5);
    expect(coord.y).toBeCloseTo(2, 5);
  });

  it('magnetize snaps to integer doc pixel', () => {
    const canvas = document.createElement('canvas');
    canvas.width = 256; canvas.height = 256;
    const renderer = Renderer.mount(canvas, { docWidth: 64, docHeight: 64 });
    renderer.setView({ zoom: 8, panX: 0, panY: 0 });
    // screen (17) → doc (17/8 = 2.125) → floor → 2
    const snapped = renderer.magnetize(17, 17);
    expect(snapped.x).toBe(2);
    expect(snapped.y).toBe(2);
  });
});
