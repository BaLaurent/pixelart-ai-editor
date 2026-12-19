import { describe, it, expect, beforeEach } from 'vitest';
import { SelectTool } from './select.js';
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
    color: '#ffffff',
    layer_id: null,
    brush: { size: 1, dithering: false, pattern: null, invert: false },
  };
}

// zoom 4, pan 0 → canvas coord == client / 4.
function ptr(cx: number, cy: number): PointerEventData {
  return { clientX: cx * 4, clientY: cy * 4, buttons: 1 };
}

describe('SelectTool — rect mode', () => {
  let sel: SelectTool;
  beforeEach(() => {
    sel = new SelectTool('rect');
  });

  it('emits no commands (the shell owns selection state)', () => {
    expect(sel.onPointerDown(ptr(1, 1), ctx())).toEqual([]);
    expect(sel.onPointerUp(ptr(8, 6), ctx())).toEqual([]);
  });

  it('reports a rect gesture from the drag corners', () => {
    sel.onPointerDown(ptr(1, 1), ctx());
    sel.onPointerUp(ptr(8, 6), ctx());
    expect(sel.takeSelectionResult()).toEqual({
      mode: 'rect',
      from: { x: 1, y: 1 },
      to: { x: 8, y: 6 },
    });
  });

  it('takeSelectionResult clears after one read', () => {
    sel.onPointerDown(ptr(0, 0), ctx());
    sel.onPointerUp(ptr(2, 2), ctx());
    expect(sel.takeSelectionResult()).not.toBeNull();
    expect(sel.takeSelectionResult()).toBeNull();
  });

  it('out-of-canvas down reports a clear gesture (deselect)', () => {
    sel.onPointerDown({ clientX: 999, clientY: 999, buttons: 1 }, ctx());
    expect(sel.takeSelectionResult()).toEqual({ mode: 'clear' });
  });

  it('up without a prior down reports nothing', () => {
    sel.onPointerUp(ptr(5, 5), ctx());
    expect(sel.takeSelectionResult()).toBeNull();
  });

  it('exposes a live marquee from anchor to current pointer', () => {
    sel.onPointerDown(ptr(2, 3), ctx());
    expect(sel.getSelectionPreview()).toEqual({ rect: { from: { x: 2, y: 3 }, to: { x: 2, y: 3 } } });
    sel.onPointerMove(ptr(7, 9), ctx());
    expect(sel.getSelectionPreview()).toEqual({ rect: { from: { x: 2, y: 3 }, to: { x: 7, y: 9 } } });
  });

  it('cancel clears the preview and the pending result', () => {
    sel.onPointerDown(ptr(2, 2), ctx());
    sel.cancel();
    expect(sel.getSelectionPreview()).toBeNull();
    expect(sel.takeSelectionResult()).toBeNull();
  });
});

describe('SelectTool — lasso mode', () => {
  let sel: SelectTool;
  beforeEach(() => {
    sel = new SelectTool('lasso');
  });

  it('reports the traced path', () => {
    sel.onPointerDown(ptr(0, 0), ctx());
    sel.onPointerMove(ptr(1, 2), ctx());
    sel.onPointerMove(ptr(3, 4), ctx());
    sel.onPointerUp(ptr(3, 4), ctx());
    const res = sel.takeSelectionResult();
    expect(res?.mode).toBe('lasso');
    if (res?.mode === 'lasso') {
      expect(res.path).toEqual([{ x: 0, y: 0 }, { x: 1, y: 2 }, { x: 3, y: 4 }]);
    }
  });

  it('exposes the live path preview during the drag', () => {
    sel.onPointerDown(ptr(0, 0), ctx());
    sel.onPointerMove(ptr(1, 2), ctx());
    expect(sel.getSelectionPreview()?.path).toEqual([{ x: 0, y: 0 }, { x: 1, y: 2 }]);
  });
});

describe('SelectTool — magic wand', () => {
  it('reports a seed on click with replace combine and no live preview', () => {
    const sel = new SelectTool('magic_wand');
    expect(sel.onPointerDown(ptr(4, 4), ctx())).toEqual([]);
    expect(sel.getSelectionPreview()).toBeNull();
    expect(sel.takeSelectionResult()).toEqual({ mode: 'wand', seed: { x: 4, y: 4 }, combine: 'replace' });
  });

  it('shift reports an additive combine', () => {
    const sel = new SelectTool('magic_wand');
    sel.onPointerDown({ clientX: 16, clientY: 16, buttons: 1, shiftKey: true }, ctx());
    expect(sel.takeSelectionResult()).toEqual({ mode: 'wand', seed: { x: 4, y: 4 }, combine: 'add' });
  });

  it('ctrl reports a subtractive combine', () => {
    const sel = new SelectTool('magic_wand');
    sel.onPointerDown({ clientX: 16, clientY: 16, buttons: 1, ctrlKey: true }, ctx());
    expect(sel.takeSelectionResult()).toEqual({ mode: 'wand', seed: { x: 4, y: 4 }, combine: 'subtract' });
  });

  it('shift takes priority over ctrl when both are held', () => {
    const sel = new SelectTool('magic_wand');
    sel.onPointerDown({ clientX: 16, clientY: 16, buttons: 1, shiftKey: true, ctrlKey: true }, ctx());
    expect(sel.takeSelectionResult()).toEqual({ mode: 'wand', seed: { x: 4, y: 4 }, combine: 'add' });
  });
});
