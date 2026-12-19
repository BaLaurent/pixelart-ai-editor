import { describe, it, expect, beforeEach } from 'vitest';
import { EllipseTool } from './ellipse.js';
import type { PointerEventData, ToolCtx, ViewState } from './types.js';

const VIEW: ViewState = {
  zoom: 4,
  panX: 0,
  panY: 0,
  canvasWidth: 16,
  canvasHeight: 16,
  rect: { left: 0, top: 0, width: 64, height: 64 },
};

function ctx(overrides?: Partial<ToolCtx>): ToolCtx {
  return {
    view: VIEW,
    color: '#0000ffff',
    layer_id: null,
    brush: { size: 1, dithering: false, pattern: null, invert: false },
    ...overrides,
  };
}

function ptr(cx: number, cy: number): PointerEventData {
  return { clientX: cx * 4, clientY: cy * 4, buttons: 1 };
}

describe('EllipseTool', () => {
  let ellipse: EllipseTool;

  beforeEach(() => {
    ellipse = new EllipseTool();
  });

  it('emits draw_ellipse on pointer up', () => {
    ellipse.onPointerDown(ptr(2, 2), ctx());
    const cmds = ellipse.onPointerUp(ptr(10, 8), ctx());
    expect(cmds).toHaveLength(1);
    expect(cmds[0].type).toBe('draw_ellipse');
  });

  it('derives center and radii from bounding box (M-03 determinism)', () => {
    // from=(2,2) to=(10,8): cx=round(12/2)=6, cy=round(10/2)=5, rx=|10-2|>>1=4, ry=|8-2|>>1=3
    ellipse.onPointerDown(ptr(2, 2), ctx());
    const cmds = ellipse.onPointerUp(ptr(10, 8), ctx());
    if (cmds[0].type === 'draw_ellipse') {
      expect(cmds[0].center).toEqual({ x: 6, y: 5 });
      expect(cmds[0].rx).toBe(4);
      expect(cmds[0].ry).toBe(3);
    }
  });

  it('filled=false for outline ellipse', () => {
    ellipse.onPointerDown(ptr(0, 0), ctx());
    const cmds = ellipse.onPointerUp(ptr(8, 8), ctx());
    if (cmds[0].type === 'draw_ellipse') expect(cmds[0].filled).toBe(false);
  });

  it('filled=true when ctx.brush.filled is true', () => {
    const filled = new EllipseTool();
    const fctx = ctx({ brush: { size: 1, dithering: false, pattern: null, invert: false, filled: true } });
    filled.onPointerDown(ptr(0, 0), fctx);
    const cmds = filled.onPointerUp(ptr(8, 8), fctx);
    if (cmds[0].type === 'draw_ellipse') expect(cmds[0].filled).toBe(true);
  });

  it('rx and ry are always at least 1 (zero-size drag)', () => {
    ellipse.onPointerDown(ptr(5, 5), ctx());
    const cmds = ellipse.onPointerUp(ptr(5, 5), ctx());
    if (cmds[0].type === 'draw_ellipse') {
      expect(cmds[0].rx).toBeGreaterThanOrEqual(1);
      expect(cmds[0].ry).toBeGreaterThanOrEqual(1);
    }
  });

  it('updates preview during drag', () => {
    ellipse.onPointerDown(ptr(0, 0), ctx());
    ellipse.onPointerMove(ptr(6, 4), ctx());
    const p = ellipse.getPreview();
    expect(p?.kind).toBe('ellipse');
    expect(p?.center).toBeDefined();
  });

  it('cancel clears preview and prevents emission', () => {
    ellipse.onPointerDown(ptr(0, 0), ctx());
    ellipse.cancel();
    expect(ellipse.getPreview()).toBeNull();
    expect(ellipse.onPointerUp(ptr(5, 5), ctx())).toHaveLength(0);
  });

  it('out-of-canvas up emits nothing', () => {
    ellipse.onPointerDown(ptr(0, 0), ctx());
    expect(ellipse.onPointerUp({ clientX: 999, clientY: 999, buttons: 0 }, ctx())).toHaveLength(0);
  });
});
