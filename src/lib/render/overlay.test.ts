import { describe, it, expect } from 'vitest';
import { footprintOutlineSegments, renderOverlay, type Segment } from './overlay.js';

/** Set of order- and direction-independent edge keys, for set comparison. */
function edgeSet(segs: Segment[]): Set<string> {
  return new Set(
    segs.map((s) => {
      const a = `${s.x1},${s.y1}`;
      const b = `${s.x2},${s.y2}`;
      return a < b ? `${a}|${b}` : `${b}|${a}`;
    }),
  );
}

describe('footprintOutlineSegments', () => {
  it('returns nothing for an empty footprint', () => {
    expect(footprintOutlineSegments([])).toEqual([]);
  });

  it('a single pixel has exactly its 4 boundary edges', () => {
    const segs = footprintOutlineSegments([{ x: 0, y: 0 }]);
    expect(segs).toHaveLength(4);
    expect(edgeSet(segs)).toEqual(
      new Set(['0,0|1,0', '0,1|1,1', '0,0|0,1', '1,0|1,1']),
    );
  });

  it('two horizontally adjacent pixels share an edge → 6 edges', () => {
    const segs = footprintOutlineSegments([
      { x: 0, y: 0 },
      { x: 1, y: 0 },
    ]);
    expect(segs).toHaveLength(6);
    const keys = edgeSet(segs);
    // The shared interior edge between the two cells must be omitted.
    expect(keys.has('1,0|1,1')).toBe(false);
    // Outer perimeter is present.
    expect(keys.has('0,0|0,1')).toBe(true); // far-left
    expect(keys.has('2,0|2,1')).toBe(true); // far-right
  });

  it('two vertically adjacent pixels share an edge → 6 edges', () => {
    const segs = footprintOutlineSegments([
      { x: 0, y: 0 },
      { x: 0, y: 1 },
    ]);
    expect(segs).toHaveLength(6);
    // Shared horizontal edge between the cells omitted.
    expect(edgeSet(segs).has('0,1|1,1')).toBe(false);
  });

  it('two diagonal (non-adjacent) pixels keep all 8 edges', () => {
    const segs = footprintOutlineSegments([
      { x: 0, y: 0 },
      { x: 1, y: 1 },
    ]);
    expect(segs).toHaveLength(8);
  });

  it('emits each boundary edge exactly once (no duplicates)', () => {
    const segs = footprintOutlineSegments([
      { x: 0, y: 0 },
      { x: 1, y: 0 },
      { x: 0, y: 1 },
      { x: 1, y: 1 },
    ]);
    // A 2×2 block: perimeter is 8 unit edges, no interior edges.
    expect(segs).toHaveLength(8);
    expect(edgeSet(segs).size).toBe(segs.length);
  });
});

/** Minimal recording 2D context — jsdom has no real canvas context. */
function recordingCtx() {
  const calls = {
    setTransform: [] as number[][],
    clearRect: [] as number[][],
    fillRect: [] as number[][],
    drawImage: [] as unknown[][],
  };
  const ctx = {
    fillStyle: '',
    imageSmoothingEnabled: true,
    setTransform: (...a: number[]) => calls.setTransform.push(a),
    clearRect: (...a: number[]) => calls.clearRect.push(a),
    fillRect: (...a: number[]) => calls.fillRect.push(a),
    drawImage: (...a: unknown[]) => calls.drawImage.push(a),
  };
  return { ctx: ctx as unknown as CanvasRenderingContext2D, calls, ref: ctx };
}

describe('renderOverlay', () => {
  it('blits the live-stroke buffer scaled to the view', () => {
    const { ctx, calls, ref } = recordingCtx();
    const buf = { __id: 'stroke' } as unknown as HTMLCanvasElement;

    // zoom 8, dpr 2 → cell = 16 device px; pan (10,5) CSS → (20,10) device.
    renderOverlay(ctx, {
      width: 200,
      height: 100,
      dpr: 2,
      zoom: 8,
      panX: 10,
      panY: 5,
      strokeBuffer: buf,
      docW: 16,
      docH: 16,
      footprint: null,
      crosshair: null,
      marquee: null,
      lassoPath: null,
      selectionMask: null,
      coloredCells: null,
      transformHandles: null,
    });

    expect(calls.setTransform[0]).toEqual([1, 0, 0, 1, 0, 0]);
    expect(calls.clearRect[0]).toEqual([0, 0, 200, 100]);
    // 9-arg drawImage: whole doc-space buffer → dest at pan*dpr, sized docW*cell.
    // dx = devX(0) = 10*2 = 20 ; dy = devY(0) = 5*2 = 10 ; dw = dh = 16*16 = 256.
    expect(calls.drawImage[0]).toEqual([buf, 0, 0, 16, 16, 20, 10, 256, 256]);
    expect(ref.imageSmoothingEnabled).toBe(false);
  });

  it('clears the overlay and blits nothing when no stroke is active', () => {
    const { ctx, calls } = recordingCtx();

    renderOverlay(ctx, {
      width: 80,
      height: 60,
      dpr: 1,
      zoom: 4,
      panX: 0,
      panY: 0,
      strokeBuffer: null,
      docW: 80,
      docH: 60,
      footprint: null,
      crosshair: null,
      marquee: null,
      lassoPath: null,
      selectionMask: null,
      coloredCells: null,
      transformHandles: null,
    });

    expect(calls.clearRect[0]).toEqual([0, 0, 80, 60]);
    expect(calls.drawImage).toHaveLength(0);
    expect(calls.fillRect).toHaveLength(0);
  });
});

describe('renderOverlay selection marquee', () => {
  // jsdom has no Path2D; a no-op stand-in lets the stroke path build without a real canvas.
  function stubPath2D(): void {
    (globalThis as unknown as { Path2D: unknown }).Path2D = class {
      rect(): void {}
      moveTo(): void {}
      lineTo(): void {}
    };
  }

  function strokingCtx() {
    const strokes: unknown[] = [];
    const ctx = {
      fillStyle: '',
      strokeStyle: '',
      lineWidth: 0,
      imageSmoothingEnabled: true,
      setTransform: () => {},
      clearRect: () => {},
      fillRect: () => {},
      setLineDash: () => {},
      stroke: (p: unknown) => strokes.push(p),
    };
    return { ctx: ctx as unknown as CanvasRenderingContext2D, strokes };
  }

  const base = {
    width: 32,
    height: 32,
    dpr: 1,
    zoom: 4,
    panX: 0,
    panY: 0,
    strokeBuffer: null,
    docW: 32,
    docH: 32,
    footprint: null,
    crosshair: null,
    lassoPath: null,
    selectionMask: null,
    coloredCells: null,
    transformHandles: null,
  };

  it('strokes a two-tone marching-ants outline when a marquee is present', () => {
    stubPath2D();
    const { ctx, strokes } = strokingCtx();
    renderOverlay(ctx, { ...base, marquee: { from: { x: 1, y: 1 }, to: { x: 4, y: 4 } } });
    // Light underlay + dark dashes = two stroke passes.
    expect(strokes.length).toBe(2);
  });

  it('strokes a lasso polyline preview when a path is active', () => {
    stubPath2D();
    const { ctx, strokes } = strokingCtx();
    renderOverlay(ctx, {
      ...base,
      marquee: null,
      lassoPath: [{ x: 0, y: 0 }, { x: 2, y: 1 }, { x: 3, y: 4 }],
    });
    expect(strokes.length).toBe(2);
  });

  it('does not stroke when no marquee or lasso is active', () => {
    stubPath2D();
    const { ctx, strokes } = strokingCtx();
    renderOverlay(ctx, { ...base, marquee: null });
    expect(strokes.length).toBe(0);
  });
});
