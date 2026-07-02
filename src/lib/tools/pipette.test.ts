import { describe, it, expect, vi } from 'vitest';
import { PipetteTool } from './pipette.js';
import type { ToolCtx, ViewState } from './types.js';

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
    layer_id: null,
    brush: { size: 1, dithering: false, pattern: null, invert: false },
    ...overrides,
  };
}

describe('PipetteTool', () => {
  const pipette = new PipetteTool();

  it('fires onPickColor with the canvas coord on pointer down', () => {
    const onPickColor = vi.fn();
    const cmds = pipette.onPointerDown(
      { clientX: 8, clientY: 12, buttons: 1 },
      ctx({ onPickColor }),
    );
    expect(onPickColor).toHaveBeenCalledOnce();
    expect(onPickColor).toHaveBeenCalledWith({ x: 2, y: 3 });
    expect(cmds).toHaveLength(0); // no Commands emitted
  });

  it('does not fire onPickColor for out-of-canvas pointer', () => {
    const onPickColor = vi.fn();
    pipette.onPointerDown(
      { clientX: 999, clientY: 999, buttons: 1 },
      ctx({ onPickColor }),
    );
    expect(onPickColor).not.toHaveBeenCalled();
  });

  it('is safe when onPickColor is not provided', () => {
    expect(() =>
      pipette.onPointerDown({ clientX: 4, clientY: 4, buttons: 1 }, ctx()),
    ).not.toThrow();
  });

  it('pointer move and up emit nothing and do not fire onPickColor', () => {
    const onPickColor = vi.fn();
    const c = ctx({ onPickColor });
    expect(pipette.onPointerMove({ clientX: 4, clientY: 4, buttons: 1 }, c)).toHaveLength(0);
    expect(pipette.onPointerUp({ clientX: 4, clientY: 4, buttons: 1 }, c)).toHaveLength(0);
    expect(onPickColor).not.toHaveBeenCalled();
  });

  it('cancel is a no-op', () => {
    expect(() => pipette.cancel()).not.toThrow();
  });
});
