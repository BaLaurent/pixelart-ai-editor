import { describe, it, expect, beforeEach } from 'vitest';
import { CurveTool } from './curve.js';
import type { PointerEventData, ToolCtx, ViewState } from './types.js';

const VIEW: ViewState = {
  zoom: 4,
  panX: 0,
  panY: 0,
  canvasWidth: 16,
  canvasHeight: 16,
  rect: { left: 0, top: 0, width: 64, height: 64 },
};

function ctx(): ToolCtx {
  return {
    view: VIEW,
    color: '#ff8800ff',
    layer_id: null,
    brush: { size: 1, dithering: false, pattern: null, invert: false },
  };
}

function ptr(cx: number, cy: number): PointerEventData {
  return { clientX: cx * 4, clientY: cy * 4, buttons: 1 };
}

function ptrUp(cx: number, cy: number): PointerEventData {
  return { clientX: cx * 4, clientY: cy * 4, buttons: 0 };
}

describe('CurveTool', () => {
  let curve: CurveTool;

  beforeEach(() => {
    curve = new CurveTool();
  });

  it('emits draw_curve after MAX_POINTS clicks (4)', () => {
    curve.onPointerDown(ptr(0, 0), ctx());
    curve.onPointerDown(ptr(5, 0), ctx());
    curve.onPointerDown(ptr(5, 5), ctx());
    const cmds = curve.onPointerDown(ptr(0, 5), ctx()); // 4th click → commit
    expect(cmds).toHaveLength(1);
    expect(cmds[0].type).toBe('draw_curve');
    if (cmds[0].type === 'draw_curve') {
      expect(cmds[0].points).toHaveLength(4);
      expect(cmds[0].points[0]).toEqual({ x: 0, y: 0 });
      expect(cmds[0].points[3]).toEqual({ x: 0, y: 5 });
    }
  });

  it('control points match exactly what was clicked (M-03 determinism)', () => {
    curve.onPointerDown(ptr(1, 2), ctx());
    curve.onPointerDown(ptr(7, 3), ctx());
    curve.onPointerDown(ptr(13, 8), ctx());
    const cmds = curve.onPointerDown(ptr(4, 12), ctx());
    if (cmds[0].type === 'draw_curve') {
      expect(cmds[0].points).toEqual([
        { x: 1, y: 2 },
        { x: 7, y: 3 },
        { x: 13, y: 8 },
        { x: 4, y: 12 },
      ]);
    }
  });

  it('no command until MIN_POINTS (2) are placed', () => {
    const cmds1 = curve.onPointerDown(ptr(0, 0), ctx()); // 1st click
    expect(cmds1).toHaveLength(0);
  });

  it('same-position click after 2 points commits early', () => {
    curve.onPointerDown(ptr(0, 0), ctx());
    curve.onPointerDown(ptr(5, 5), ctx());
    // Click the same canvas position again → early commit
    const cmds = curve.onPointerDown(ptr(5, 5), ctx());
    expect(cmds).toHaveLength(1);
    expect(cmds[0].type).toBe('draw_curve');
    if (cmds[0].type === 'draw_curve') {
      expect(cmds[0].points.length).toBeGreaterThanOrEqual(2);
    }
  });

  it('updates preview with tentative next point on move', () => {
    curve.onPointerDown(ptr(0, 0), ctx());
    curve.onPointerMove(ptr(5, 5), ctx());
    const p = curve.getPreview();
    expect(p?.kind).toBe('curve');
    expect(p?.points).toBeDefined();
    // Preview should have committed + tentative point
    if (p?.points) expect(p.points.length).toBeGreaterThanOrEqual(2);
  });

  it('cancel clears pending points and preview', () => {
    curve.onPointerDown(ptr(0, 0), ctx());
    curve.onPointerDown(ptr(3, 3), ctx());
    curve.cancel();
    expect(curve.getPreview()).toBeNull();
    // After cancel, 4 more clicks are needed (fresh start)
    const cmds = curve.onPointerDown(ptr(0, 0), ctx());
    expect(cmds).toHaveLength(0); // still accumulating
  });

  it('out-of-canvas down does not add a point', () => {
    curve.onPointerDown(ptr(0, 0), ctx());
    curve.onPointerDown({ clientX: 999, clientY: 999, buttons: 1 }, ctx()); // oob, ignored
    curve.onPointerDown(ptr(5, 0), ctx());
    curve.onPointerDown(ptr(5, 5), ctx());
    // Only 3 valid points so far — 4th valid click triggers commit
    const cmds = curve.onPointerDown(ptr(0, 5), ctx());
    expect(cmds).toHaveLength(1);
    if (cmds[0].type === 'draw_curve') {
      // All 4 points are valid canvas coords
      expect(cmds[0].points.every((p) => p.x >= 0 && p.y >= 0)).toBe(true);
    }
  });

  it('pointer up is a no-op', () => {
    curve.onPointerDown(ptr(0, 0), ctx());
    expect(curve.onPointerUp(ptrUp(0, 0), ctx())).toHaveLength(0);
  });

  it('respects layer in emitted command', () => {
    const c: ToolCtx = { ...ctx(), layer_id: 'L4' };
    curve.onPointerDown(ptr(0, 0), c);
    curve.onPointerDown(ptr(5, 0), c);
    curve.onPointerDown(ptr(5, 5), c);
    const cmds = curve.onPointerDown(ptr(0, 5), c);
    if (cmds[0].type === 'draw_curve') {
      expect(cmds[0].layer_id).toBe('L4');
    }
  });
});
