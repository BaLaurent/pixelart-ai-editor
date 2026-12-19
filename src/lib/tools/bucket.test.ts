import { describe, it, expect } from 'vitest';
import { BucketTool } from './bucket.js';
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
    color: '#aabbccdd',
    layer_id: null,
    brush: { size: 1, dithering: false, pattern: null, invert: false },
    ...overrides,
  };
}

describe('BucketTool', () => {
  const bucket = new BucketTool();

  it('pointer down emits fill_bucket at correct coordinate', () => {
    const cmds = bucket.onPointerDown({ clientX: 8, clientY: 12, buttons: 1 }, ctx());
    expect(cmds).toHaveLength(1);
    expect(cmds[0].type).toBe('fill_bucket');
    if (cmds[0].type === 'fill_bucket') {
      expect(cmds[0].at).toEqual({ x: 2, y: 3 });
      expect(cmds[0].color).toBe('#aabbccdd');
      expect(cmds[0].layer_id).toBeNull();
    }
  });

  it('respects layer', () => {
    const cmds = bucket.onPointerDown({ clientX: 0, clientY: 0, buttons: 1 }, ctx({ layer_id: 'L5' }));
    if (cmds[0].type === 'fill_bucket') {
      expect(cmds[0].layer_id).toBe('L5');
    }
  });

  it('out-of-canvas pointer emits nothing', () => {
    expect(bucket.onPointerDown({ clientX: 999, clientY: 0, buttons: 1 }, ctx())).toHaveLength(0);
  });

  it('pointer move and up emit nothing', () => {
    expect(bucket.onPointerMove({ clientX: 0, clientY: 0, buttons: 1 }, ctx())).toHaveLength(0);
    expect(bucket.onPointerUp({ clientX: 0, clientY: 0, buttons: 1 }, ctx())).toHaveLength(0);
  });

  it('cancel is a no-op (no state to clear)', () => {
    expect(() => bucket.cancel()).not.toThrow();
  });
});
