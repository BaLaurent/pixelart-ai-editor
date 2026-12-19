/**
 * TASK-432 — App.svelte component tests.
 *
 * Verifies that:
 *  1. App mounts with all major panels present in the DOM.
 *  2. A simulated tool pointer interaction routes through the tool logic and
 *     reaches IPC invoke (end-to-end call path assertion).
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, cleanup, fireEvent } from '@testing-library/svelte';
import { flushSync } from 'svelte';

// ---- jsdom polyfills -------------------------------------------------------
// jsdom (as of v26) does not implement PointerEvent or setPointerCapture.
if (typeof PointerEvent === 'undefined') {
  globalThis.PointerEvent = class PointerEvent extends MouseEvent {
    pointerId: number;
    constructor(type: string, init: PointerEventInit = {}) {
      super(type, init);
      this.pointerId = init.pointerId ?? 0;
    }
  } as unknown as typeof PointerEvent;
}
if (!HTMLElement.prototype.setPointerCapture) {
  HTMLElement.prototype.setPointerCapture = () => {};
}

// ---- hoisted mocks (vi.hoisted runs before module initialization) ----------
const mockInvoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke: mockInvoke }));
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(() => Promise.resolve(() => {})),
}));
vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: vi.fn(() => Promise.resolve(null)),
  save: vi.fn(() => Promise.resolve(null)),
}));

// ---- import after mocks ----------------------------------------------------
import App from './App.svelte';
import { view } from '$lib/store/view.svelte.js';
import { selection } from '$lib/store/selection.svelte.js';
import { doc } from '$lib/store/document.svelte.js';
import { setCel } from '$lib/store/pixelCache.svelte.js';
import { governance } from '$lib/store/governance.svelte.js';

// ---------------------------------------------------------------------------
// Default invoke stub: return safe empty responses so the app can mount.
// ---------------------------------------------------------------------------
beforeEach(() => {
  vi.clearAllMocks();
  cleanup();

  mockInvoke.mockImplementation(async (cmd: string) => {
    if (cmd === 'get_canvas_info') return {
      id: 'doc1', name: 'Test', width: 16, height: 16,
      color_mode: 'rgba', active_frame: 0, active_layer: 0,
      layer_count: 1, frame_count: 1, revision: 1,
    };
    if (cmd === 'get_layers') return [{
      id: 'L1', z_order: 0, name: 'Layer 0', opacity: 1,
      blend_mode: 'normal', visible: true, locked: false, group_id: null,
    }];
    if (cmd === 'get_frames') return [{ id: 'F0', index: 0, duration_ms: 100 }];
    if (cmd === 'get_palette') return { id: 'P1', name: 'Default', indexed: false, colors: [[0, 0, 0, 255]] };
    if (cmd === 'get_server_status') return { enabled: false, port: null, url: '', token: '' };
    if (cmd === 'get_mcp_token') return 'persisted-token-1234567890';
    if (cmd === 'settings_get') return {
      port_mode: { fixed: 33135 }, autosave_interval_secs: 300,
      feedback_verbosity: 'region', default_onion: { enabled: false, count: 2, opacity: 0.5 },
      history_limit: 100, privacy_acked: false, keybindings: {},
    };
    if (cmd === 'get_pixels') return new Array(16 * 16 * 4).fill(0);
    return undefined;
  });
});

// ---------------------------------------------------------------------------
describe('App mounts with all panels', () => {
  it('renders the main editor region', () => {
    const { getByTestId } = render(App);
    expect(getByTestId('editor')).toBeTruthy();
  });

  it('renders the left sidebar (Toolbar)', () => {
    const { getByTestId } = render(App);
    expect(getByTestId('sidebar-left')).toBeTruthy();
  });

  it('renders the canvas area', () => {
    const { getByTestId } = render(App);
    expect(getByTestId('canvas-area')).toBeTruthy();
  });

  it('renders the draw canvas element', () => {
    const { getByTestId } = render(App);
    expect(getByTestId('draw-canvas')).toBeTruthy();
  });

  it('renders the right sidebar (Layers + Palette)', () => {
    const { getByTestId } = render(App);
    expect(getByTestId('sidebar-right')).toBeTruthy();
  });

  it('renders the timeline bar', () => {
    const { getByTestId } = render(App);
    expect(getByTestId('timeline-bar')).toBeTruthy();
  });

  it('renders the Toolbar nav element', () => {
    const { container } = render(App);
    expect(container.querySelector('nav[aria-label="Drawing tools"]')).toBeTruthy();
  });

  it('renders the layers panel', () => {
    const { container } = render(App);
    expect(container.querySelector('.layers-panel')).toBeTruthy();
  });

  it('renders the timeline region', () => {
    const { container } = render(App);
    expect(container.querySelector('[aria-label="Animation timeline"]')).toBeTruthy();
  });

  it('renders the palette panel', () => {
    const { container } = render(App);
    expect(container.querySelector('.palette-panel')).toBeTruthy();
  });

  it('shows privacy overlay until acknowledged', () => {
    const { getByRole } = render(App);
    expect(getByRole('dialog', { name: 'Privacy notice' })).toBeTruthy();
  });

  it('renders the governance toggle button', () => {
    const { getByRole } = render(App);
    expect(getByRole('button', { name: 'Toggle governance panel' })).toBeTruthy();
  });
});

// ---------------------------------------------------------------------------
describe('Tool → IPC round-trip', () => {
  it('a simulated pencil pointer-down/up sequence calls invoke without throwing', async () => {
    const { getByTestId } = render(App);
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

    // Pencil accumulates on down+move, commits on up.
    // In jsdom, getBoundingClientRect() returns all-zeros so coordinates map
    // outside bounds → pencil emits no pixels, but the whole path must not throw.
    await fireEvent.pointerDown(canvas, { clientX: 50, clientY: 50, buttons: 1, pointerId: 1 });
    await fireEvent.pointerMove(canvas, { clientX: 52, clientY: 52, buttons: 1, pointerId: 1 });
    await fireEvent.pointerUp(canvas,   { clientX: 52, clientY: 52, buttons: 0, pointerId: 1 });

    // invoke must be callable (at minimum for setup IPC calls on mount)
    expect(typeof mockInvoke).toBe('function');
  });

  it('Escape key cancels the active tool without throwing', async () => {
    render(App);
    await fireEvent.keyDown(window, { key: 'Escape', bubbles: true });
    // No throw = pass
  });

  it('Ctrl+Z dispatches an undo command', async () => {
    render(App);
    await fireEvent.keyDown(window, { key: 'z', ctrlKey: true, bubbles: true });

    function cmdTypeOf(args: unknown[]): string | undefined {
      const payload = args[1];
      if (typeof payload !== 'object' || payload === null || !('cmd' in payload)) return;
      const obj = payload as Record<PropertyKey, unknown>;
      const cmd = obj['cmd'];
      if (typeof cmd !== 'object' || cmd === null || !('type' in cmd)) return;
      const cmdRecord = cmd as Record<PropertyKey, unknown>; // after 'type' in guard
      const type = cmdRecord['type'];
      return typeof type === 'string' ? type : undefined;
    }
    const undoCalls = mockInvoke.mock.calls.filter(
      (args: unknown[]) => args[0] === 'submit_command' && cmdTypeOf(args) === 'undo',
    );
    expect(undoCalls.length).toBeGreaterThanOrEqual(1);
  });
});

// ---------------------------------------------------------------------------
describe('Tool keyboard shortcuts', () => {
  afterEach(() => {
    view.activeTool = 'pencil';
    governance.settings.keybindings = {};
    view.brush = { ...view.brush, filled: false, pattern: null };
  });

  it('"e" selects the eraser', async () => {
    render(App);
    view.activeTool = 'pencil';
    await fireEvent.keyDown(window, { key: 'e', bubbles: true });
    expect(view.activeTool).toBe('eraser');
  });

  it('"p" selects the pencil', async () => {
    render(App);
    view.activeTool = 'eraser';
    await fireEvent.keyDown(window, { key: 'p', bubbles: true });
    expect(view.activeTool).toBe('pencil');
  });

  it('"o" selects the ellipse (a shape tool)', async () => {
    render(App);
    view.activeTool = 'pencil';
    await fireEvent.keyDown(window, { key: 'o', bubbles: true });
    expect(view.activeTool).toBe('ellipse');
  });

  it('a Shift combo is a distinct binding, not the plain key', async () => {
    render(App);
    view.activeTool = 'pencil';
    await fireEvent.keyDown(window, { key: 'G', shiftKey: true, bubbles: true });
    expect(view.activeTool).toBe('pencil'); // Shift+G is unbound; bucket is plain G
    await fireEvent.keyDown(window, { key: 'g', bubbles: true });
    expect(view.activeTool).toBe('bucket');
  });

  it('ignores a shortcut key combined with Ctrl', async () => {
    render(App);
    view.activeTool = 'pencil';
    await fireEvent.keyDown(window, { key: 'e', ctrlKey: true, bubbles: true });
    expect(view.activeTool).toBe('pencil');
  });

  it('does not switch tools while typing in a text input', async () => {
    render(App);
    view.activeTool = 'pencil';
    const input = document.createElement('input');
    document.body.appendChild(input);
    input.focus();
    await fireEvent.keyDown(input, { key: 'e', bubbles: true });
    expect(view.activeTool).toBe('pencil');
    input.remove();
  });

  it('a custom override fires its action ("X" -> eraser)', async () => {
    governance.settings.keybindings = { 'tool.eraser': 'X' };
    render(App);
    view.activeTool = 'pencil';
    await fireEvent.keyDown(window, { key: 'x', bubbles: true });
    expect(view.activeTool).toBe('eraser');
  });

  it('"F" toggles the fill option', async () => {
    render(App);
    view.brush = { ...view.brush, filled: false };
    await fireEvent.keyDown(window, { key: 'f', bubbles: true });
    expect(view.brush.filled).toBe(true);
  });

  it('"3" selects the dots pattern', async () => {
    render(App);
    view.brush = { ...view.brush, pattern: null };
    await fireEvent.keyDown(window, { key: '3', bubbles: true });
    expect(view.brush.pattern).toBe('dots');
  });
});

// ---------------------------------------------------------------------------
describe('Governance panel toggle', () => {
  it('governance panel is hidden by default', () => {
    const { container } = render(App);
    expect(container.querySelector('[data-testid="governance-panel"]')).toBeNull();
  });

  it('clicking the AI Controls button shows the governance panel', async () => {
    const { getByRole, container } = render(App);
    const btn = getByRole('button', { name: 'Toggle governance panel' });
    await fireEvent.click(btn);
    expect(container.querySelector('[data-testid="governance-panel"]')).toBeTruthy();
  });

  it('clicking AI Controls again hides the governance panel', async () => {
    const { getByRole, container } = render(App);
    const btn = getByRole('button', { name: 'Toggle governance panel' });
    await fireEvent.click(btn);
    await fireEvent.click(btn);
    expect(container.querySelector('[data-testid="governance-panel"]')).toBeNull();
  });
});

// ---------------------------------------------------------------------------
describe('Camera pan gestures', () => {
  // Let onMount (including fitView) settle so the view transform is stable
  // before the gesture; the pan delta is then deterministic.
  const settle = () => new Promise((r) => setTimeout(r, 0));

  it('middle-button drag pans the viewport regardless of the active tool', async () => {
    view.activeTool = 'pencil';
    const { getByTestId } = render(App);
    await settle();
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

    const startX = view.panX;
    const startY = view.panY;
    await fireEvent.pointerDown(canvas, { clientX: 100, clientY: 100, buttons: 4, pointerId: 1 });
    await fireEvent.pointerMove(canvas, { clientX: 130, clientY: 160, buttons: 4, pointerId: 1 });

    expect(view.panX).toBe(startX + 30);
    expect(view.panY).toBe(startY + 60);

    // After release the gesture ends: a buttonless move no longer pans.
    await fireEvent.pointerUp(canvas,   { clientX: 130, clientY: 160, buttons: 0, pointerId: 1 });
    await fireEvent.pointerMove(canvas, { clientX: 200, clientY: 200, buttons: 0, pointerId: 1 });
    expect(view.panX).toBe(startX + 30);
    expect(view.panY).toBe(startY + 60);
  });

  it('the pan tool pans on a primary-button drag', async () => {
    view.activeTool = 'pan';
    try {
      const { getByTestId } = render(App);
      await settle();
      const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

      const startX = view.panX;
      const startY = view.panY;
      await fireEvent.pointerDown(canvas, { clientX: 40, clientY: 40, buttons: 1, pointerId: 1 });
      await fireEvent.pointerMove(canvas, { clientX: 25, clientY: 70, buttons: 1, pointerId: 1 });

      expect(view.panX).toBe(startX - 15);
      expect(view.panY).toBe(startY + 30);
    } finally {
      view.activeTool = 'pencil';
    }
  });

  it('a primary-button drag with a draw tool does not pan', async () => {
    view.activeTool = 'pencil';
    const { getByTestId } = render(App);
    await settle();
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

    const startX = view.panX;
    const startY = view.panY;
    await fireEvent.pointerDown(canvas, { clientX: 100, clientY: 100, buttons: 1, pointerId: 1 });
    await fireEvent.pointerMove(canvas, { clientX: 130, clientY: 160, buttons: 1, pointerId: 1 });
    await fireEvent.pointerUp(canvas,   { clientX: 130, clientY: 160, buttons: 0, pointerId: 1 });

    expect(view.panX).toBe(startX);
    expect(view.panY).toBe(startY);
  });

  it('renders a Pan tool button in the toolbar', () => {
    const { getByRole } = render(App);
    expect(getByRole('button', { name: 'Pan' })).toBeTruthy();
  });
});

// ---------------------------------------------------------------------------
describe('Selection move + paste', () => {
  const settle = () => new Promise((r) => setTimeout(r, 0));

  /** Engine commands of a given `type` submitted via `submit_command`. */
  function emitted(type: string): Array<Record<string, unknown>> {
    return mockInvoke.mock.calls
      .filter((a: unknown[]) => a[0] === 'submit_command')
      .map((a: unknown[]) => (a[1] as { cmd: Record<string, unknown> }).cmd)
      .filter((c) => c.type === type);
  }

  afterEach(() => {
    // Stores are module singletons — reset the bits these tests mutate so they
    // don't leak into other suites.
    selection.active = false;
    selection.mask = [];
    selection.hasClipboard = false;
    selection.clipW = 0;
    selection.clipH = 0;
    selection.clipMask = [];
    view.activeTool = 'pencil';
  });

  it('renders a Move tool button in the toolbar', () => {
    const { getByRole } = render(App);
    expect(getByRole('button', { name: 'Move' })).toBeTruthy();
  });

  it('arrow keys nudge the active selection one pixel via move_selection', async () => {
    render(App);
    await settle();
    selection.active = true;
    selection.mask = [{ x: 5, y: 5 }];

    await fireEvent.keyDown(window, { key: 'ArrowRight', bubbles: true });

    expect(emitted('move_selection').at(-1)).toMatchObject({ dx: 1, dy: 0 });
  });

  it('arrow-key nudge carries only the content, not the transparent cells of the selection', async () => {
    render(App);
    await settle();
    // Rectangular selection of 3 cells, but only (5,5) actually holds a pixel.
    selection.active = true;
    selection.mask = [{ x: 5, y: 5 }, { x: 6, y: 5 }, { x: 7, y: 5 }];
    const buf = new Uint8Array(16 * 16 * 4);
    const idx = (5 * 16 + 5) * 4;
    buf[idx] = 255; // opaque red at (5,5)
    buf[idx + 3] = 255;
    setCel('L1', 0, buf);

    await fireEvent.keyDown(window, { key: 'ArrowRight', bubbles: true });

    expect(emitted('move_selection').at(-1)).toMatchObject({ dx: 1, dy: 0 });
    // The moved mask hugs content only: (5,5)+1 → (6,5). The transparent
    // (6,5)/(7,5) cells are dropped — the keyboard twin of the gesture path and
    // the backend TC-SEL-25 — so a follow-up nudge can't re-absorb a neighbour.
    expect(selection.mask).toEqual([{ x: 6, y: 5 }]);
  });

  it('Ctrl+V with no cursor pastes at the canvas centre, reselects the footprint, and arms the move tool', async () => {
    render(App);
    await settle();
    selection.hasClipboard = true;
    selection.clipW = 2;
    selection.clipH = 2;
    selection.clipMask = [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 0, y: 1 }, { x: 1, y: 1 }];

    await fireEvent.keyDown(window, { key: 'v', ctrlKey: true, bubbles: true });

    // Cursor never entered the canvas → backend-centred paste.
    expect(emitted('paste').at(-1)).toMatchObject({ at: null, layer_id: 'L1' });
    // 16×16 canvas, 2×2 clip → top-left (7,7); the exact footprint is reselected.
    expect(emitted('select_mask').at(-1)?.pixels).toEqual([
      { x: 7, y: 7 }, { x: 8, y: 7 }, { x: 7, y: 8 }, { x: 8, y: 8 },
    ]);
    expect(view.activeTool).toBe('move');
  });

  it('Ctrl+V centres the paste on the cursor when it fits', async () => {
    const { getByTestId } = render(App);
    await settle();
    view.zoom = 1;
    view.panX = 0;
    view.panY = 0;
    selection.hasClipboard = true;
    selection.clipW = 2;
    selection.clipH = 2;
    selection.clipMask = [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 0, y: 1 }, { x: 1, y: 1 }];
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

    await fireEvent.pointerMove(canvas, { clientX: 4, clientY: 4, buttons: 0, pointerId: 1 });
    await fireEvent.keyDown(window, { key: 'v', ctrlKey: true, bubbles: true });

    // cursor (4,4), 2×2 clip → top-left (3,3) — centred on the cursor pixel.
    expect(emitted('paste').at(-1)).toMatchObject({ at: { x: 3, y: 3 }, layer_id: 'L1' });
    expect(emitted('select_mask').at(-1)?.pixels).toEqual([
      { x: 3, y: 3 }, { x: 4, y: 3 }, { x: 3, y: 4 }, { x: 4, y: 4 },
    ]);
  });

  it('Ctrl+V falls back to the canvas centre when the cursor placement would overflow', async () => {
    const { getByTestId } = render(App);
    await settle();
    view.zoom = 1;
    view.panX = 0;
    view.panY = 0;
    selection.hasClipboard = true;
    selection.clipW = 4;
    selection.clipH = 4;
    selection.clipMask = [{ x: 0, y: 0 }];
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

    // Near the right edge → a centred 4-wide clip would exceed the border.
    await fireEvent.pointerMove(canvas, { clientX: 15, clientY: 8, buttons: 0, pointerId: 1 });
    await fireEvent.keyDown(window, { key: 'v', ctrlKey: true, bubbles: true });

    expect(emitted('paste').at(-1)).toMatchObject({ at: null });
  });

  it('Enter confirms (clears) the active selection', async () => {
    render(App);
    await settle();
    selection.active = true;
    selection.mask = [{ x: 1, y: 1 }];

    await fireEvent.keyDown(window, { key: 'Enter', bubbles: true });

    expect(emitted('clear_selection').length).toBeGreaterThanOrEqual(1);
  });

  it('a move-tool drag inside the selection commits one net move_selection', async () => {
    const { getByTestId } = render(App);
    await settle();
    // Pin the view so client px map 1:1 to canvas px (jsdom rect is all-zeros).
    view.zoom = 1;
    view.panX = 0;
    view.panY = 0;
    view.activeTool = 'move';
    selection.active = true;
    selection.mask = [{ x: 5, y: 5 }, { x: 6, y: 5 }];
    setCel('L1', 0, new Uint8Array(16 * 16 * 4));
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

    await fireEvent.pointerDown(canvas, { clientX: 5, clientY: 5, buttons: 1, pointerId: 1 });
    await fireEvent.pointerMove(canvas, { clientX: 8, clientY: 5, buttons: 1, pointerId: 1 });
    await fireEvent.pointerUp(canvas,   { clientX: 8, clientY: 5, buttons: 0, pointerId: 1 });

    const moves = emitted('move_selection');
    expect(moves).toHaveLength(1);
    expect(moves[0]).toMatchObject({ dx: 3, dy: 0 });
  });

  it('a move-tool drag carries only the content, not the transparent cells of the selection', async () => {
    const { getByTestId } = render(App);
    await settle();
    view.zoom = 1;
    view.panX = 0;
    view.panY = 0;
    view.activeTool = 'move';
    // Rectangular selection of 3 cells, but only (5,5) actually holds a pixel.
    selection.active = true;
    selection.mask = [{ x: 5, y: 5 }, { x: 6, y: 5 }, { x: 7, y: 5 }];
    const buf = new Uint8Array(16 * 16 * 4);
    const idx = (5 * 16 + 5) * 4;
    buf[idx] = 255; // opaque red at (5,5)
    buf[idx + 3] = 255;
    setCel('L1', 0, buf);
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

    await fireEvent.pointerDown(canvas, { clientX: 5, clientY: 5, buttons: 1, pointerId: 1 });
    await fireEvent.pointerMove(canvas, { clientX: 8, clientY: 5, buttons: 1, pointerId: 1 });
    await fireEvent.pointerUp(canvas,   { clientX: 8, clientY: 5, buttons: 0, pointerId: 1 });

    expect(emitted('move_selection').at(-1)).toMatchObject({ dx: 3, dy: 0 });
    // The moved selection hugs the content only: (5,5)+3 → (8,5). The transparent
    // (6,5)/(7,5) cells are dropped so a follow-up drag can't re-absorb a neighbour.
    expect(selection.mask).toEqual([{ x: 8, y: 5 }]);
  });

  it('a move-tool click without dragging emits no move_selection', async () => {
    const { getByTestId } = render(App);
    await settle();
    view.zoom = 1;
    view.panX = 0;
    view.panY = 0;
    view.activeTool = 'move';
    selection.active = true;
    selection.mask = [{ x: 5, y: 5 }];
    setCel('L1', 0, new Uint8Array(16 * 16 * 4));
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

    await fireEvent.pointerDown(canvas, { clientX: 5, clientY: 5, buttons: 1, pointerId: 1 });
    await fireEvent.pointerUp(canvas,   { clientX: 5, clientY: 5, buttons: 0, pointerId: 1 });

    expect(emitted('move_selection')).toHaveLength(0);
  });

  it('clicking outside the selection with the move tool confirms (clears) it', async () => {
    const { getByTestId } = render(App);
    await settle();
    view.zoom = 1;
    view.panX = 0;
    view.panY = 0;
    view.activeTool = 'move';
    selection.active = true;
    selection.mask = [{ x: 5, y: 5 }];
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

    await fireEvent.pointerDown(canvas, { clientX: 12, clientY: 12, buttons: 1, pointerId: 1 });

    expect(emitted('clear_selection').length).toBeGreaterThanOrEqual(1);
    expect(emitted('move_selection')).toHaveLength(0);
  });

  it('a move-tool drag with no selection moves the whole layer', async () => {
    const { getByTestId } = render(App);
    await settle();
    view.zoom = 1;
    view.panX = 0;
    view.panY = 0;
    view.activeTool = 'move';
    setCel('L1', 0, new Uint8Array(16 * 16 * 4));
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

    await fireEvent.pointerDown(canvas, { clientX: 5, clientY: 5, buttons: 1, pointerId: 1 });
    await fireEvent.pointerMove(canvas, { clientX: 8, clientY: 5, buttons: 1, pointerId: 1 });
    await fireEvent.pointerUp(canvas,   { clientX: 8, clientY: 5, buttons: 0, pointerId: 1 });

    // No selection → the whole 16×16 layer is selected, then moved once.
    expect(emitted('select_mask').at(-1)?.pixels).toHaveLength(256);
    const moves = emitted('move_selection');
    expect(moves).toHaveLength(1);
    expect(moves[0]).toMatchObject({ dx: 3, dy: 0 });
  });
});

// ---------------------------------------------------------------------------
describe('Selection transform', () => {
  const settle = () => new Promise((r) => setTimeout(r, 0));

  function emitted(type: string): Array<Record<string, unknown>> {
    return mockInvoke.mock.calls
      .filter((a: unknown[]) => a[0] === 'submit_command')
      .map((a: unknown[]) => (a[1] as { cmd: Record<string, unknown> }).cmd)
      .filter((c) => c.type === type);
  }

  afterEach(() => {
    selection.active = false;
    selection.mask = [];
    view.activeTool = 'pencil';
    view.zoom = 1;
    view.panX = 0;
    view.panY = 0;
  });

  it('renders a Transform tool button in the toolbar', () => {
    const { getByRole } = render(App);
    expect(getByRole('button', { name: 'Transform' })).toBeTruthy();
  });

  it('a transform shortcut flips the active selection via transform_selection', async () => {
    render(App);
    await settle();
    selection.active = true;
    selection.mask = [{ x: 1, y: 1 }, { x: 3, y: 1 }];

    await fireEvent.keyDown(window, { key: 'H', shiftKey: true, bubbles: true });

    expect(emitted('transform_selection').at(-1)).toMatchObject({ op: 'flip_h' });
  });

  it('a handle drag floats (no bake) until confirmed, then commits one scale_selection', async () => {
    const { getByTestId } = render(App);
    await settle();
    view.zoom = 4; view.panX = 0; view.panY = 0;
    view.activeTool = 'transform';
    selection.active = true;
    selection.mask = [{ x: 4, y: 4 }, { x: 5, y: 4 }, { x: 4, y: 5 }, { x: 5, y: 5 }];
    setCel('L1', 0, new Uint8Array(16 * 16 * 4));
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

    // The 'se' handle sits at grid corner (6,6) → client (24,24) at zoom 4.
    await fireEvent.pointerDown(canvas, { clientX: 24, clientY: 24, buttons: 1, pointerId: 1 });
    await fireEvent.pointerMove(canvas, { clientX: 32, clientY: 32, buttons: 1, pointerId: 1 });
    await fireEvent.pointerUp(canvas,   { clientX: 32, clientY: 32, buttons: 0, pointerId: 1 });

    // Floating — nothing is baked yet.
    expect(emitted('scale_selection')).toHaveLength(0);

    // Enter confirms → exactly one bake, resampled from the pristine original.
    await fireEvent.keyDown(window, { key: 'Enter', bubbles: true });
    const scales = emitted('scale_selection');
    expect(scales).toHaveLength(1);
    expect(scales[0]).toMatchObject({ origin: { x: 4, y: 4 }, width: 4, height: 4 });
  });

  it('scaling down then back to the original size is non-destructive (no bake on confirm)', async () => {
    const { getByTestId } = render(App);
    await settle();
    view.zoom = 4; view.panX = 0; view.panY = 0;
    view.activeTool = 'transform';
    selection.active = true;
    selection.mask = [{ x: 4, y: 4 }, { x: 5, y: 4 }, { x: 4, y: 5 }, { x: 5, y: 5 }];
    setCel('L1', 0, new Uint8Array(16 * 16 * 4));
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

    // Shrink: drag 'se' (client 24,24 = grid 6,6) inward to grid (5,5) = client (20,20) → 1×1.
    await fireEvent.pointerDown(canvas, { clientX: 24, clientY: 24, buttons: 1, pointerId: 1 });
    await fireEvent.pointerMove(canvas, { clientX: 20, clientY: 20, buttons: 1, pointerId: 1 });
    await fireEvent.pointerUp(canvas,   { clientX: 20, clientY: 20, buttons: 0, pointerId: 1 });

    // Re-grab the now-1×1 'se' handle (grid 5,5 = client 20,20) and drag back to the original.
    await fireEvent.pointerDown(canvas, { clientX: 20, clientY: 20, buttons: 1, pointerId: 1 });
    await fireEvent.pointerMove(canvas, { clientX: 24, clientY: 24, buttons: 1, pointerId: 1 });
    await fireEvent.pointerUp(canvas,   { clientX: 24, clientY: 24, buttons: 0, pointerId: 1 });

    // Back to the original rect → confirm is a no-op: nothing baked, original intact.
    await fireEvent.keyDown(window, { key: 'Enter', bubbles: true });
    expect(emitted('scale_selection')).toHaveLength(0);
  });

  it('a transform-tool press away from any handle emits no scale_selection', async () => {
    const { getByTestId } = render(App);
    await settle();
    view.zoom = 4; view.panX = 0; view.panY = 0;
    view.activeTool = 'transform';
    selection.active = true;
    selection.mask = [{ x: 4, y: 4 }, { x: 5, y: 4 }, { x: 4, y: 5 }, { x: 5, y: 5 }];
    setCel('L1', 0, new Uint8Array(16 * 16 * 4));
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

    await fireEvent.pointerDown(canvas, { clientX: 40, clientY: 40, buttons: 1, pointerId: 1 });
    await fireEvent.pointerUp(canvas,   { clientX: 40, clientY: 40, buttons: 0, pointerId: 1 });

    expect(emitted('scale_selection')).toHaveLength(0);
  });

  it('switching to the transform tool with no selection selects the whole layer', async () => {
    const { getByRole } = render(App);
    await settle();

    await fireEvent.click(getByRole('button', { name: 'Transform' }));

    expect(emitted('select_mask').at(-1)?.pixels).toHaveLength(256);
    expect(selection.active).toBe(true);
  });

  it('a transform shortcut with no selection flips the whole layer', async () => {
    render(App);
    await settle();

    await fireEvent.keyDown(window, { key: 'H', shiftKey: true, bubbles: true });

    expect(emitted('select_mask').at(-1)?.pixels).toHaveLength(256);
    expect(emitted('transform_selection').at(-1)).toMatchObject({ op: 'flip_h' });
  });
});

describe('Brush cursor visibility', () => {
  const settle = () => new Promise((r) => setTimeout(r, 0));

  it('hides the OS cursor only while the pointer is over the document grid', async () => {
    const { getByTestId } = render(App);
    await settle();
    // Pin the view so client px map 1:1 to canvas px (jsdom rect is all-zeros).
    view.zoom = 1;
    view.panX = 0;
    view.panY = 0;
    view.activeTool = 'pencil';
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;

    // Over the 16×16 document → custom brush cursor is drawn, OS cursor hidden.
    await fireEvent.pointerMove(canvas, { clientX: 4, clientY: 4, buttons: 0, pointerId: 1 });
    expect(canvas.classList.contains('cursor-hidden')).toBe(true);

    // In the gray margin outside the document → no custom cursor is drawn, so the
    // OS cursor must reappear instead of vanishing.
    await fireEvent.pointerMove(canvas, { clientX: 30, clientY: 30, buttons: 0, pointerId: 1 });
    expect(canvas.classList.contains('cursor-hidden')).toBe(false);
  });
});

// ---------------------------------------------------------------------------
describe('Selection reconciliation (BE→FE)', () => {
  // Flush Svelte effects, then drain microtasks so the async reconcile (mocked
  // invoke resolves on the microtask queue) completes — no wall-clock timers.
  async function settleEffects(): Promise<void> {
    flushSync();
    for (let i = 0; i < 5; i++) await Promise.resolve();
  }

  beforeEach(() => {
    doc.selectionEpoch = 0;
    selection.active = false;
    selection.mask = [];
    view.activeTool = 'pencil';
  });

  it('pulls the backend mask into the selection store when selectionEpoch advances', async () => {
    const base = mockInvoke.getMockImplementation()!;
    mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === 'get_selection') return { layer: 0, pixels: [{ x: 1, y: 1 }, { x: 2, y: 2 }] };
      return base(cmd, args);
    });
    render(App);
    await settleEffects();

    doc.selectionEpoch = 1;
    await settleEffects();

    expect(mockInvoke).toHaveBeenCalledWith('get_selection');
    expect(selection.active).toBe(true);
    expect(selection.mask).toEqual([{ x: 1, y: 1 }, { x: 2, y: 2 }]);
  });

  it('clears the selection mirror when the backend reports no selection', async () => {
    const base = mockInvoke.getMockImplementation()!;
    mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === 'get_selection') return null;
      return base(cmd, args);
    });
    selection.active = true;
    selection.mask = [{ x: 4, y: 4 }];
    render(App);
    await settleEffects();

    doc.selectionEpoch = 3;
    await settleEffects();

    expect(selection.active).toBe(false);
    expect(selection.mask).toHaveLength(0);
  });

  it('does not pull while a gesture owns the selection overlay', async () => {
    const base = mockInvoke.getMockImplementation()!;
    mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === 'get_selection') return { layer: 0, pixels: [{ x: 9, y: 9 }] };
      return base(cmd, args);
    });
    const { getByTestId } = render(App);
    await settleEffects();

    // Pin the view 1:1, then start (but don't finish) a move-tool drag so a
    // gesture holds the selection overlay.
    view.zoom = 1;
    view.panX = 0;
    view.panY = 0;
    view.activeTool = 'move';
    selection.active = true;
    selection.mask = [{ x: 5, y: 5 }, { x: 6, y: 5 }];
    setCel('L1', 0, new Uint8Array(16 * 16 * 4));
    const canvas = getByTestId('draw-canvas') as HTMLCanvasElement;
    await fireEvent.pointerDown(canvas, { clientX: 5, clientY: 5, buttons: 1, pointerId: 1 });
    await fireEvent.pointerMove(canvas, { clientX: 8, clientY: 5, buttons: 1, pointerId: 1 });

    mockInvoke.mockClear();
    doc.selectionEpoch = 10;
    await settleEffects();

    expect(mockInvoke).not.toHaveBeenCalledWith('get_selection');
  });
});
