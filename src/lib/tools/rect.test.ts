import { describe, it, expect, beforeEach } from 'vitest';
import { RectTool } from './rect.js';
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
    color: '#00ff00ff',
    layer_id: null,
    brush: { size: 1, dithering: false, pattern: null, invert: false },
    ...overrides,
  };
}

function ptr(cx: number, cy: number): PointerEventData {
  return { clientX: cx * 4, clientY: cy * 4, buttons: 1 };
}

describe('RectTool (outline)', () => {
  let rect: RectTool;

  beforeEach(() => {
    rect = new RectTool();
  });

  it('emits draw_rect with exact from/to (M-03 determinism)', () => {
    rect.onPointerDown(ptr(1, 1), ctx());
    const cmds = rect.onPointerUp(ptr(8, 6), ctx());
    expect(cmds).toHaveLength(1);
    expect(cmds[0].type).toBe('draw_rect');
    if (cmds[0].type === 'draw_rect') {
      expect(cmds[0].from).toEqual({ x: 1, y: 1 });
      expect(cmds[0].to).toEqual({ x: 8, y: 6 });
      expect(cmds[0].filled).toBe(false);
      expect(cmds[0].color).toBe('#00ff00ff');
      expect(cmds[0].layer_id).toBeNull();
    }
  });

  it('filled=false for outline rect', () => {
    rect.onPointerDown(ptr(0, 0), ctx());
    const cmds = rect.onPointerUp(ptr(5, 5), ctx());
    if (cmds[0].type === 'draw_rect') expect(cmds[0].filled).toBe(false);
  });
});

describe('RectTool (filled)', () => {
  let rect: RectTool;

  beforeEach(() => {
    rect = new RectTool();
  });

  it('filled=true for solid rect', () => {
    const fctx = ctx({ brush: { size: 1, dithering: false, pattern: null, invert: false, filled: true } });
    rect.onPointerDown(ptr(0, 0), fctx);
    const cmds = rect.onPointerUp(ptr(5, 5), fctx);
    expect(cmds[0].type).toBe('draw_rect');
    if (cmds[0].type === 'draw_rect') expect(cmds[0].filled).toBe(true);
  });
});

describe('RectTool (shared behavior)', () => {
  let rect: RectTool;
  beforeEach(() => { rect = new RectTool(); });

  it('updates preview during drag', () => {
    rect.onPointerDown(ptr(0, 0), ctx());
    rect.onPointerMove(ptr(5, 3), ctx());
    const p = rect.getPreview();
    expect(p?.kind).toBe('rect');
    expect(p?.to).toEqual({ x: 5, y: 3 });
  });

  it('clears preview after commit', () => {
    rect.onPointerDown(ptr(0, 0), ctx());
    rect.onPointerUp(ptr(3, 3), ctx());
    expect(rect.getPreview()).toBeNull();
  });

  it('cancel clears preview and prevents emission', () => {
    rect.onPointerDown(ptr(0, 0), ctx());
    rect.cancel();
    expect(rect.getPreview()).toBeNull();
    expect(rect.onPointerUp(ptr(5, 5), ctx())).toHaveLength(0);
  });

  it('out-of-canvas up emits nothing', () => {
    rect.onPointerDown(ptr(0, 0), ctx());
    expect(rect.onPointerUp({ clientX: 999, clientY: 999, buttons: 0 }, ctx())).toHaveLength(0);
  });
});
