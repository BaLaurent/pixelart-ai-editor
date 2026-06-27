import { describe, it, expect, beforeEach } from 'vitest';
import { EraserTool } from './eraser.js';
import type { BrushSettings, PointerEventData, ToolCtx, ViewState } from './types.js';

const VIEW: ViewState = {
  zoom: 4,
  panX: 0,
  panY: 0,
  canvasWidth: 16,
  canvasHeight: 16,
  rect: { left: 0, top: 0, width: 64, height: 64 },
};

const BRUSH_1PX: BrushSettings = { size: 1, dithering: false, pattern: null };

function ctx(overrides?: Partial<ToolCtx>): ToolCtx {
  return { view: VIEW, color: '#ffffffff', layer: null, brush: BRUSH_1PX, ...overrides };
}

function ptr(cx: number, cy: number): PointerEventData {
  return { clientX: cx * 4, clientY: cy * 4, buttons: 1 };
}

describe('EraserTool', () => {
  let eraser: EraserTool;

  beforeEach(() => {
    eraser = new EraserTool();
  });

  it('down+up emits CmdErase with correct coordinate', () => {
    eraser.onPointerDown(ptr(2, 3), ctx());
    const cmds = eraser.onPointerUp(ptr(2, 3), ctx());
    expect(cmds).toHaveLength(1);
    expect(cmds[0].type).toBe('erase');
    if (cmds[0].type === 'erase') {
      expect(cmds[0].at).toEqual({ x: 2, y: 3 });
      expect(cmds[0].layer).toBeNull();
    }
  });

  it('drag emits erase for each unique pixel', () => {
    eraser.onPointerDown(ptr(0, 0), ctx());
    eraser.onPointerMove(ptr(1, 0), ctx());
    eraser.onPointerMove(ptr(2, 0), ctx());
    const cmds = eraser.onPointerUp(ptr(2, 0), ctx());
    expect(cmds.length).toBeGreaterThanOrEqual(3);
    expect(cmds.every((c) => c.type === 'erase')).toBe(true);
  });

  it('all emitted commands have type erase', () => {
    eraser.onPointerDown(ptr(0, 0), ctx());
    eraser.onPointerMove(ptr(3, 3), ctx());
    const cmds = eraser.onPointerUp(ptr(3, 3), ctx());
    expect(cmds.every((c) => c.type === 'erase')).toBe(true);
  });

  it('deduplicates revisited pixels — no duplicate erase commands', () => {
    eraser.onPointerDown(ptr(1, 1), ctx());
    eraser.onPointerMove(ptr(2, 1), ctx());
    eraser.onPointerMove(ptr(1, 1), ctx()); // back to start
    const cmds = eraser.onPointerUp(ptr(1, 1), ctx());
    const coords = cmds.map((c) => (c.type === 'erase' ? `${c.at.x},${c.at.y}` : ''));
    const unique = new Set(coords);
    expect(unique.size).toBe(coords.length); // no duplicates
  });

  it('out-of-canvas pointer emits nothing', () => {
    const oob = { clientX: 999, clientY: 999, buttons: 1 };
    eraser.onPointerDown(oob, ctx());
    expect(eraser.onPointerUp(oob, ctx())).toHaveLength(0);
  });

  it('cancel discards accumulated pixels', () => {
    eraser.onPointerDown(ptr(0, 0), ctx());
    eraser.onPointerMove(ptr(2, 0), ctx());
    eraser.cancel();
    expect(eraser.onPointerUp(ptr(3, 0), ctx())).toHaveLength(0);
  });

  it('respects layer from ctx', () => {
    eraser.onPointerDown(ptr(0, 0), ctx({ layer: 2 }));
    const cmds = eraser.onPointerUp(ptr(0, 0), ctx({ layer: 2 }));
    if (cmds[0].type === 'erase') {
      expect(cmds[0].layer).toBe(2);
    }
  });
});
