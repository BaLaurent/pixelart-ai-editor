import { describe, it, expect } from 'vitest';
import { mapPointerToCoord } from './viewMapping.js';
import type { ViewState } from './types.js';

const VIEW: ViewState = {
  zoom: 4,
  panX: 0,
  panY: 0,
  canvasWidth: 16,
  canvasHeight: 16,
  rect: { left: 10, top: 10, width: 64, height: 64 },
};

describe('mapPointerToCoord', () => {
  it('maps top-left corner', () => {
    // rect.left=10, rect.top=10, zoom=4 → canvas (0,0) is at client (10,10)
    expect(mapPointerToCoord(10, 10, VIEW)).toEqual({ x: 0, y: 0 });
  });

  it('maps interior coordinate', () => {
    // clientX=18 → screenX=8 → canvasX=floor(8/4)=2
    expect(mapPointerToCoord(18, 10, VIEW)).toEqual({ x: 2, y: 0 });
  });

  it('maps bottom-right corner', () => {
    // canvasX = floor(63/4) = 15, canvasY = 15
    expect(mapPointerToCoord(10 + 63, 10 + 63, VIEW)).toEqual({ x: 15, y: 15 });
  });

  it('returns null for pointer left of canvas', () => {
    expect(mapPointerToCoord(9, 10, VIEW)).toBeNull();
  });

  it('returns null for pointer above canvas', () => {
    expect(mapPointerToCoord(10, 9, VIEW)).toBeNull();
  });

  it('returns null for pointer right of canvas', () => {
    // canvasX = floor(64/4) = 16 >= canvasWidth(16)
    expect(mapPointerToCoord(10 + 64, 10, VIEW)).toBeNull();
  });

  it('returns null for pointer below canvas', () => {
    expect(mapPointerToCoord(10, 10 + 64, VIEW)).toBeNull();
  });

  it('respects pan offset', () => {
    const panned: ViewState = { ...VIEW, panX: 8, panY: 4 };
    // screenX=8, panX=8 → x=floor(0/4)=0
    expect(mapPointerToCoord(18, 14, panned)).toEqual({ x: 0, y: 0 });
  });

  it('respects zoom=1 (1:1 mapping)', () => {
    const zoomed: ViewState = { ...VIEW, zoom: 1 };
    expect(mapPointerToCoord(13, 15, zoomed)).toEqual({ x: 3, y: 5 });
  });
});
