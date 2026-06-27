import { describe, it, expect, beforeEach } from 'vitest';
import { PencilTool } from './pencil.js';
import type { BrushSettings, PointerEventData, ToolCtx, ViewState } from './types.js';

// 16×16 canvas, zoom=4, no pan, element at (0,0)
const VIEW: ViewState = {
  zoom: 4,
  panX: 0,
  panY: 0,
  canvasWidth: 16,
  canvasHeight: 16,
  rect: { left: 0, top: 0, width: 64, height: 64 },
};

const BRUSH_1PX: BrushSettings = { size: 1, dithering: false, pattern: null };
const COLOR = '#ff000080';

function ctx(overrides?: Partial<ToolCtx>): ToolCtx {
  return { view: VIEW, color: COLOR, layer: null, brush: BRUSH_1PX, ...overrides };
}

/** screen coord → PointerEventData (zoom=4, no pan, rect at origin) */
function ptr(cx: number, cy: number): PointerEventData {
  return { clientX: cx * 4, clientY: cy * 4, buttons: 1 };
}

describe('PencilTool', () => {
  let pencil: PencilTool;

  beforeEach(() => {
    pencil = new PencilTool();
  });

  it('down+up at same point emits single set_pixels with one pixel', () => {
    pencil.onPointerDown(ptr(0, 0), ctx());
    const cmds = pencil.onPointerUp(ptr(0, 0), ctx());
    expect(cmds).toHaveLength(1);
    const cmd = cmds[0];
    expect(cmd.type).toBe('set_pixels');
    if (cmd.type === 'set_pixels') {
      expect(cmd.pixels).toHaveLength(1);
      expect(cmd.pixels[0].at).toEqual({ x: 0, y: 0 });
      expect(cmd.pixels[0].color).toBe(COLOR);
      expect(cmd.layer).toBeNull();
    }
  });

  it('drag from (0,0) to (3,0) emits all interpolated pixels', () => {
    pencil.onPointerDown(ptr(0, 0), ctx());
    pencil.onPointerMove(ptr(1, 0), ctx());
    pencil.onPointerMove(ptr(2, 0), ctx());
    pencil.onPointerMove(ptr(3, 0), ctx());
    const cmds = pencil.onPointerUp(ptr(3, 0), ctx());
    expect(cmds).toHaveLength(1);
    if (cmds[0].type === 'set_pixels') {
      const xs = cmds[0].pixels.map((p) => p.at.x).sort((a, b) => a - b);
      expect(xs).toEqual([0, 1, 2, 3]);
    }
  });

  it('fast drag skips — Bresenham fills gaps', () => {
    pencil.onPointerDown(ptr(0, 0), ctx());
    // Skip directly to (5,0) without intermediate moves
    pencil.onPointerMove(ptr(5, 0), ctx());
    const cmds = pencil.onPointerUp(ptr(5, 0), ctx());
    if (cmds[0].type === 'set_pixels') {
      const xs = cmds[0].pixels.map((p) => p.at.x).sort((a, b) => a - b);
      expect(xs).toEqual([0, 1, 2, 3, 4, 5]);
    }
  });

  it('entire stroke is batched into one command', () => {
    pencil.onPointerDown(ptr(0, 0), ctx());
    pencil.onPointerMove(ptr(1, 0), ctx());
    pencil.onPointerMove(ptr(2, 0), ctx());
    pencil.onPointerMove(ptr(3, 0), ctx());
    pencil.onPointerMove(ptr(4, 0), ctx());
    const cmds = pencil.onPointerUp(ptr(4, 0), ctx());
    expect(cmds).toHaveLength(1); // single set_pixels, not 5
  });

  it('out-of-canvas pointer down emits nothing', () => {
    const oob = { clientX: 999, clientY: 999, buttons: 1 };
    const cmds = pencil.onPointerDown(oob, ctx());
    expect(cmds).toHaveLength(0);
    const cmdsUp = pencil.onPointerUp(oob, ctx());
    expect(cmdsUp).toHaveLength(0);
  });

  it('pointer move without prior down emits nothing', () => {
    expect(pencil.onPointerMove(ptr(2, 2), ctx())).toHaveLength(0);
  });

  it('cancel discards accumulated stroke', () => {
    pencil.onPointerDown(ptr(0, 0), ctx());
    pencil.onPointerMove(ptr(2, 0), ctx());
    pencil.cancel();
    const cmds = pencil.onPointerUp(ptr(3, 0), ctx());
    expect(cmds).toHaveLength(0);
  });

  it('brush size 2 paints multiple pixels per stroke point', () => {
    const c = ctx({ brush: { size: 2, dithering: false, pattern: null } });
    pencil.onPointerDown(ptr(5, 5), c);
    const cmds = pencil.onPointerUp(ptr(5, 5), c);
    if (cmds[0].type === 'set_pixels') {
      expect(cmds[0].pixels.length).toBeGreaterThan(1);
    }
  });

  it('respects layer from ctx', () => {
    const c = ctx({ layer: 3 });
    pencil.onPointerDown(ptr(0, 0), c);
    const cmds = pencil.onPointerUp(ptr(0, 0), c);
    if (cmds[0].type === 'set_pixels') {
      expect(cmds[0].layer).toBe(3);
    }
  });

  it('deduplicates revisited pixels — last color wins', () => {
    pencil.onPointerDown(ptr(0, 0), ctx({ color: '#ff0000ff' }));
    pencil.onPointerMove(ptr(1, 0), ctx({ color: '#0000ffff' }));
    // Move back over (0,0)
    pencil.onPointerMove(ptr(0, 0), ctx({ color: '#00ff00ff' }));
    const cmds = pencil.onPointerUp(ptr(0, 0), ctx());
    if (cmds[0].type === 'set_pixels') {
      const p0 = cmds[0].pixels.find((p) => p.at.x === 0 && p.at.y === 0);
      expect(p0?.color).toBe('#00ff00ff');
    }
  });
});
