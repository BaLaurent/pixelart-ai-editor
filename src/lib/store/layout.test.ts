import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  layout,
  fillerPanel,
  nextExpanded,
  hasHandle,
  panelFlex,
  applyResize,
  persistLayout,
  MIN_PANEL,
  HEADER_H,
} from './layout.svelte.js';

// The test runtime's built-in localStorage is a partial stub (no removeItem /
// clear), so back it with a real in-memory implementation for these tests.
const memStore = new Map<string, string>();
const memLocalStorage = {
  getItem: (k: string): string | null => memStore.get(k) ?? null,
  setItem: (k: string, v: string): void => void memStore.set(k, String(v)),
  removeItem: (k: string): void => void memStore.delete(k),
  clear: (): void => memStore.clear(),
  key: (i: number): string | null => [...memStore.keys()][i] ?? null,
  get length(): number {
    return memStore.size;
  },
};

beforeEach(() => {
  memStore.clear();
  vi.stubGlobal('localStorage', memLocalStorage);
  // Module state is shared; reset to a known baseline before each test.
  layout.collapsed.layers = false;
  layout.collapsed.color = false;
  layout.collapsed.palette = false;
  layout.heights.layers = 240;
  layout.heights.color = 200;
  layout.heights.palette = 240;
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('fillerPanel', () => {
  it('is the last expanded panel', () => {
    expect(fillerPanel()).toBe('palette');
  });

  it('walks up as lower panels collapse', () => {
    layout.collapsed.palette = true;
    expect(fillerPanel()).toBe('color');
    layout.collapsed.color = true;
    expect(fillerPanel()).toBe('layers');
  });

  it('stays palette when only color collapses', () => {
    layout.collapsed.color = true;
    expect(fillerPanel()).toBe('palette');
  });
});

describe('nextExpanded', () => {
  it('skips collapsed panels', () => {
    expect(nextExpanded('layers')).toBe('color');
    layout.collapsed.color = true;
    expect(nextExpanded('layers')).toBe('palette');
  });

  it('returns null below the last expanded panel', () => {
    expect(nextExpanded('palette')).toBeNull();
    layout.collapsed.palette = true;
    expect(nextExpanded('color')).toBeNull();
  });
});

describe('hasHandle', () => {
  it('shows a handle only when an expanded panel exists below', () => {
    expect(hasHandle('layers')).toBe(true);
    expect(hasHandle('color')).toBe(true);
    expect(hasHandle('palette')).toBe(false);
  });

  it('hides the color handle when palette is collapsed (color becomes filler)', () => {
    layout.collapsed.palette = true;
    expect(hasHandle('color')).toBe(false);
    expect(hasHandle('layers')).toBe(true);
  });

  it('has no handle on a collapsed panel', () => {
    layout.collapsed.color = true;
    expect(hasHandle('color')).toBe(false);
  });
});

describe('panelFlex', () => {
  it('uses stored heights for expanded non-filler panels', () => {
    expect(panelFlex('layers')).toBe('0 0 240px');
    expect(panelFlex('color')).toBe('0 0 200px');
  });

  it('flex-grows the filler', () => {
    expect(panelFlex('palette')).toBe('1 1 0');
  });

  it('shrinks a collapsed panel to its header', () => {
    layout.collapsed.color = true;
    expect(panelFlex('color')).toBe(`0 0 ${HEADER_H}px`);
  });
});

describe('layers collapse', () => {
  it('drops the layers handle and shrinks to header when collapsed', () => {
    layout.collapsed.layers = true;
    expect(hasHandle('layers')).toBe(false);
    expect(panelFlex('layers')).toBe(`0 0 ${HEADER_H}px`);
  });

  it('keeps a lower panel as filler when only layers collapses', () => {
    layout.collapsed.layers = true;
    expect(fillerPanel()).toBe('palette');
    expect(nextExpanded('layers')).toBe('color');
  });

  it('shows every panel as a header when all are collapsed', () => {
    layout.collapsed.layers = true;
    layout.collapsed.color = true;
    layout.collapsed.palette = true;
    expect(panelFlex('layers')).toBe(`0 0 ${HEADER_H}px`);
    expect(panelFlex('color')).toBe(`0 0 ${HEADER_H}px`);
    expect(panelFlex('palette')).toBe(`0 0 ${HEADER_H}px`);
    expect(hasHandle('layers')).toBe(false);
    expect(fillerPanel()).toBeNull();
  });
});

describe('applyResize', () => {
  it('trades height between two fixed neighbours', () => {
    applyResize('layers', 'color', false, 240, 200, 30);
    expect(layout.heights.layers).toBe(270);
    expect(layout.heights.color).toBe(170);
  });

  it('grows only the upper panel when the lower neighbour is the filler', () => {
    applyResize('color', 'palette', true, 200, 300, 40);
    expect(layout.heights.color).toBe(240);
    expect(layout.heights.palette).toBe(240); // filler height never stored
  });

  it('clamps so the lower neighbour cannot shrink past MIN_PANEL', () => {
    applyResize('layers', 'color', false, 240, 200, 1000);
    expect(layout.heights.color).toBe(MIN_PANEL);
    expect(layout.heights.layers).toBe(240 + (200 - MIN_PANEL));
  });

  it('clamps so the upper panel cannot shrink past MIN_PANEL', () => {
    applyResize('layers', 'color', false, 240, 200, -1000);
    expect(layout.heights.layers).toBe(MIN_PANEL);
    expect(layout.heights.color).toBe(200 + (240 - MIN_PANEL));
  });

  it('persists the new heights to localStorage', () => {
    applyResize('layers', 'color', false, 240, 200, 30);
    const saved = JSON.parse(localStorage.getItem('drawkov.panel-layout') ?? '{}');
    expect(saved.heights.layers).toBe(270);
    expect(saved.heights.color).toBe(170);
  });
});

describe('persistLayout', () => {
  it('round-trips collapse flags', () => {
    layout.collapsed.layers = true;
    layout.collapsed.color = true;
    persistLayout();
    const saved = JSON.parse(localStorage.getItem('drawkov.panel-layout') ?? '{}');
    expect(saved.collapsed.layers).toBe(true);
    expect(saved.collapsed.color).toBe(true);
    expect(saved.collapsed.palette).toBe(false);
  });
});
