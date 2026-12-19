import { describe, it, expect, beforeEach } from 'vitest';
import { LineTool } from './line.js';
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
    color: '#ff00ffff',
    layer_id: null,
    brush: { size: 1, dithering: false, pattern: null, invert: false },
    ...overrides,
  };
}

/** canvas pixel coord → screen pointer (zoom=4, no pan, rect at origin) */
function ptr(cx: number, cy: number): PointerEventData {
  return { clientX: cx * 4, clientY: cy * 4, buttons: 1 };
}

describe('LineTool', () => {
  let line: LineTool;

  beforeEach(() => {
    line = new LineTool();
  });

  it('emits draw_line on pointer up with exact from/to endpoints', () => {
    line.onPointerDown(ptr(1, 2), ctx());
    line.onPointerMove(ptr(5, 7), ctx());
    const cmds = line.onPointerUp(ptr(5, 7), ctx());
    expect(cmds).toHaveLength(1);
    expect(cmds[0].type).toBe('draw_line');
    if (cmds[0].type === 'draw_line') {
      expect(cmds[0].from).toEqual({ x: 1, y: 2 });
      expect(cmds[0].to).toEqual({ x: 5, y: 7 });
      expect(cmds[0].color).toBe('#ff00ffff');
      expect(cmds[0].layer_id).toBeNull();
    }
  });

  it('endpoints are identical to mapped coords (M-03 determinism)', () => {
    line.onPointerDown(ptr(0, 0), ctx());
    const cmds = line.onPointerUp(ptr(15, 15), ctx());
    if (cmds[0].type === 'draw_line') {
      expect(cmds[0].from).toEqual({ x: 0, y: 0 });
      expect(cmds[0].to).toEqual({ x: 15, y: 15 });
    }
  });

  it('no command emitted on move without prior down', () => {
    expect(line.onPointerMove(ptr(2, 2), ctx())).toHaveLength(0);
  });

  it('updates preview during drag', () => {
    line.onPointerDown(ptr(0, 0), ctx());
    expect(line.getPreview()).not.toBeNull();
    line.onPointerMove(ptr(3, 4), ctx());
    const preview = line.getPreview();
    expect(preview?.kind).toBe('line');
    expect(preview?.to).toEqual({ x: 3, y: 4 });
  });

  it('clears preview after commit', () => {
    line.onPointerDown(ptr(0, 0), ctx());
    line.onPointerUp(ptr(3, 3), ctx());
    expect(line.getPreview()).toBeNull();
  });

  it('cancel clears preview and prevents emission', () => {
    line.onPointerDown(ptr(0, 0), ctx());
    line.cancel();
    expect(line.getPreview()).toBeNull();
    expect(line.onPointerUp(ptr(3, 3), ctx())).toHaveLength(0);
  });

  it('out-of-canvas up emits nothing', () => {
    line.onPointerDown(ptr(0, 0), ctx());
    const cmds = line.onPointerUp({ clientX: 999, clientY: 999, buttons: 0 }, ctx());
    expect(cmds).toHaveLength(0);
  });

  it('respects layer from ctx', () => {
    line.onPointerDown(ptr(0, 0), ctx({ layer_id: 'L1' }));
    const cmds = line.onPointerUp(ptr(5, 5), ctx({ layer_id: 'L1' }));
    if (cmds[0].type === 'draw_line') {
      expect(cmds[0].layer_id).toBe('L1');
    }
  });
});
