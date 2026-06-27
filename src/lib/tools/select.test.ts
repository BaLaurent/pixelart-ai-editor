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

function ctx(overrides?: Partial<ToolCtx>): ToolCtx {
  return {
    view: VIEW,
    color: '#ffffff',
    layer: null,
    brush: { size: 1, dithering: false, pattern: null },
    ...overrides,
  };
}

function ptr(cx: number, cy: number): PointerEventData {
  return { clientX: cx * 4, clientY: cy * 4, buttons: 1 };
}

describe('SelectTool — rect mode', () => {
  let sel: SelectTool;

  beforeEach(() => {
    sel = new SelectTool('rect');
  });

  it('drag emits select_region with from/to', () => {
    sel.onPointerDown(ptr(1, 1), ctx());
    const cmds = sel.onPointerUp(ptr(8, 6), ctx());
    expect(cmds).toHaveLength(1);
    expect(cmds[0].type).toBe('select_region');
    if (cmds[0].type === 'select_region') {
      expect(cmds[0].from).toEqual({ x: 1, y: 1 });
      expect(cmds[0].to).toEqual({ x: 8, y: 6 });
      expect(cmds[0].layer).toBeNull();
    }
  });

  it('sets hasSelection after successful drag', () => {
    expect(sel.hasSelection).toBe(false);
    sel.onPointerDown(ptr(0, 0), ctx());
    sel.onPointerUp(ptr(5, 5), ctx());
    expect(sel.hasSelection).toBe(true);
  });

  it('out-of-canvas down emits nothing', () => {
    const cmds = sel.onPointerDown({ clientX: 999, clientY: 999, buttons: 1 }, ctx());
    expect(cmds).toHaveLength(0);
  });

  it('up without prior down emits nothing', () => {
    expect(sel.onPointerUp(ptr(5, 5), ctx())).toHaveLength(0);
  });

  it('out-of-canvas up emits nothing', () => {
    sel.onPointerDown(ptr(0, 0), ctx());
    expect(sel.onPointerUp({ clientX: 999, clientY: 999, buttons: 0 }, ctx())).toHaveLength(0);
  });

  it('cancel resets pending drag', () => {
    sel.onPointerDown(ptr(0, 0), ctx());
    sel.cancel();
    expect(sel.onPointerUp(ptr(5, 5), ctx())).toHaveLength(0);
  });
});

describe('SelectTool — magic_wand mode', () => {
  it('pointer down emits select_region with from==to', () => {
    const sel = new SelectTool('magic_wand');
    const cmds = sel.onPointerDown(ptr(3, 7), ctx());
    expect(cmds).toHaveLength(1);
    expect(cmds[0].type).toBe('select_region');
    if (cmds[0].type === 'select_region') {
      expect(cmds[0].from).toEqual({ x: 3, y: 7 });
      expect(cmds[0].to).toEqual({ x: 3, y: 7 });
    }
  });
});

describe('SelectTool — lasso mode', () => {
  it('uses bounding box of traced path', () => {
    const sel = new SelectTool('lasso');
    sel.onPointerDown(ptr(3, 2), ctx());
    sel.onPointerMove(ptr(7, 5), ctx());
    sel.onPointerMove(ptr(1, 8), ctx());
    const cmds = sel.onPointerUp(ptr(1, 8), ctx());
    expect(cmds).toHaveLength(1);
    if (cmds[0].type === 'select_region') {
      expect(cmds[0].from.x).toBeLessThanOrEqual(cmds[0].to.x);
      expect(cmds[0].from.y).toBeLessThanOrEqual(cmds[0].to.y);
      // Bounding box must contain all visited coords
      expect(cmds[0].from.x).toBe(1); // min x of {3,7,1}
      expect(cmds[0].from.y).toBe(2); // min y of {2,5,8}
      expect(cmds[0].to.x).toBe(7);   // max x
      expect(cmds[0].to.y).toBe(8);   // max y
    }
  });
});

describe('SelectTool — post-selection operations', () => {
  let sel: SelectTool;

  beforeEach(() => {
    sel = new SelectTool('rect');
    sel.onPointerDown(ptr(0, 0), ctx());
    sel.onPointerUp(ptr(5, 5), ctx()); // establish selection
  });

  it('moveSelection emits move_selection with dx/dy', () => {
    const cmds = sel.moveSelection({ x: 2, y: -1 });
    expect(cmds).toHaveLength(1);
    expect(cmds[0].type).toBe('move_selection');
    if (cmds[0].type === 'move_selection') {
      expect(cmds[0].dx).toBe(2);
      expect(cmds[0].dy).toBe(-1);
    }
  });

  it('copySelection emits copy', () => {
    const cmds = sel.copySelection();
    expect(cmds).toHaveLength(1);
    expect(cmds[0].type).toBe('copy');
  });

  it('paste emits paste with coord', () => {
    const cmds = sel.paste({ x: 3, y: 4 }, null);
    expect(cmds).toHaveLength(1);
    expect(cmds[0].type).toBe('paste');
    if (cmds[0].type === 'paste') {
      expect(cmds[0].at).toEqual({ x: 3, y: 4 });
    }
  });

  it('deleteSelection emits delete_selection and clears hasSelection', () => {
    const cmds = sel.deleteSelection();
    expect(cmds).toHaveLength(1);
    expect(cmds[0].type).toBe('delete_selection');
    expect(sel.hasSelection).toBe(false);
  });
});

describe('SelectTool — empty selection guard', () => {
  let sel: SelectTool;

  beforeEach(() => {
    sel = new SelectTool('rect'); // no selection made
  });

  it('moveSelection returns [] with no selection (no command)', () => {
    expect(sel.moveSelection({ x: 1, y: 0 })).toHaveLength(0);
  });

  it('copySelection returns [] with no selection', () => {
    expect(sel.copySelection()).toHaveLength(0);
  });

  it('deleteSelection returns [] with no selection', () => {
    expect(sel.deleteSelection()).toHaveLength(0);
  });
});
