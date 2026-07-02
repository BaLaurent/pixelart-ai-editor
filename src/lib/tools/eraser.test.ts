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

const BRUSH_1PX: BrushSettings = { size: 1, dithering: false, pattern: null, invert: false };

function ctx(overrides?: Partial<ToolCtx>): ToolCtx {
  return { view: VIEW, color: '#ffffffff', layer_id: null, brush: BRUSH_1PX, ...overrides };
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
      expect(cmds[0].layer_id).toBeNull();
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
    eraser.onPointerDown(ptr(0, 0), ctx({ layer_id: 'L2' }));
    const cmds = eraser.onPointerUp(ptr(0, 0), ctx({ layer_id: 'L2' }));
    if (cmds[0].type === 'erase') {
      expect(cmds[0].layer_id).toBe('L2');
    }
  });

  it('getStrokePreview returns null when inactive', () => {
    expect(eraser.getStrokePreview()).toBeNull();
  });

  it('getStrokePreview reports erased pixels during an active stroke', () => {
    eraser.onPointerDown(ptr(0, 0), ctx());
    eraser.onPointerMove(ptr(2, 0), ctx());
    const preview = eraser.getStrokePreview();
    expect(preview).not.toBeNull();
    const keys = new Set(preview!.pixels.map((p) => `${p.x},${p.y}`));
    expect(keys.has('0,0')).toBe(true);
    expect(keys.has('2,0')).toBe(true);
  });

  it('getStrokePreview clears after commit', () => {
    eraser.onPointerDown(ptr(0, 0), ctx());
    eraser.onPointerUp(ptr(0, 0), ctx());
    expect(eraser.getStrokePreview()).toBeNull();
  });

  it('continues the stroke across the frame edge, clipping out-of-bounds pixels', () => {
    // Down inside, drag out the right edge, travel outside, then re-enter. Only
    // the in-bounds pixels of the true path get erase commands.
    eraser.onPointerDown(ptr(10, 8), ctx());
    eraser.onPointerMove(ptr(20, 8), ctx());  // exit right edge (x 16..20 clipped)
    eraser.onPointerMove(ptr(20, 12), ctx()); // travel outside the frame
    eraser.onPointerMove(ptr(10, 12), ctx()); // re-enter
    const cmds = eraser.onPointerUp(ptr(10, 12), ctx());
    const coords = cmds.map((c) => (c.type === 'erase' ? c.at : { x: -1, y: -1 }));
    const keys = new Set(coords.map((a) => `${a.x},${a.y}`));
    expect(cmds.every((c) => c.type === 'erase')).toBe(true);
    expect(keys.has('10,8')).toBe(true);
    expect(keys.has('15,8')).toBe(true);
    expect(keys.has('10,12')).toBe(true);
    expect(keys.has('15,12')).toBe(true);
    // Every erased pixel is inside the frame...
    expect(coords.every((a) => a.x >= 0 && a.x < 16 && a.y >= 0 && a.y < 16)).toBe(true);
    // ...and no straight interior chord bridged the off-canvas excursion.
    expect(coords.every((a) => a.y === 8 || a.y === 12)).toBe(true);
  });
});
