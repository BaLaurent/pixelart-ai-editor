/**
 * TASK-431 — Store mutation tests.
 *
 * Verifies that stores update correctly in response to simulated events,
 * and that commands submitted from panel callbacks route through IPC invoke.
 */

import { describe, it, expect, vi, beforeEach } from 'vitest';

// ---- hoisted mocks ---------------------------------------------------------
const listeners: Record<string, (event: { payload: unknown }) => unknown> = {};

const mockListen = vi.hoisted(() =>
  vi.fn((name: string, cb: (e: { payload: unknown }) => void) => {
    listeners[name] = cb;
    return Promise.resolve(() => { delete listeners[name]; });
  }),
);

const mockInvoke = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/event', () => ({ listen: mockListen }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: mockInvoke }));

// ---- imports ---------------------------------------------------------------
import { doc } from './document.svelte.js';
import { governance } from './governance.svelte.js';
import { pixelCache, setCel, celKey } from './pixelCache.svelte.js';
import { view } from './view.svelte.js';
import { selection } from './selection.svelte.js';
import { registerEventListeners } from '$lib/ipc/events.js';
import { submitCommand } from '$lib/ipc/commands.js';
import { EVT_DOC_UPDATED, EVT_AUDIT_APPENDED } from '$lib/contract';

// ---------------------------------------------------------------------------
beforeEach(async () => {
  vi.clearAllMocks();
  for (const k of Object.keys(listeners)) delete listeners[k];
  mockListen.mockImplementation((name: string, cb: (e: { payload: unknown }) => void) => {
    listeners[name] = cb;
    return Promise.resolve(() => { delete listeners[name]; });
  });

  // Reset stores to blank state
  doc.info = null; doc.layers = []; doc.frames = []; doc.revision = 0;
  governance.pendingConsent = null; governance.auditEntries = [];
  pixelCache.cels.clear();
  pixelCache.pendingUpload = null;
  view.activeTool = 'pencil'; view.activeColor = '#000000ff';
  selection.active = false;

  mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, number>) => {
    if (cmd === 'get_canvas_info') return { id: 'd1', name: 'Doc', width: 8, height: 8, color_mode: 'rgba', active_frame: 0, active_layer: 0, layer_count: 1, frame_count: 1, revision: 7 };
    if (cmd === 'get_layers') return [{ id: 'L1', z_order: 0, name: 'BG', opacity: 1, blend_mode: 'normal', visible: true, locked: false, group_id: null }];
    if (cmd === 'get_frames') return [{ id: 'F0', index: 0, duration_ms: 100 }];
    if (cmd === 'get_palette') return { id: 'P1', name: 'Default', indexed: false, colors: [[0, 0, 0, 255]] };
    if (cmd === 'get_pixels') return new Array(8 * 8 * 4).fill(0);
    if (cmd === 'get_cel_pixels') return new Uint8Array(8 * 8 * 4).buffer;
    if (cmd === 'get_cel_pixels_rect') return new Uint8Array(args!.w * args!.h * 4).buffer;
    return undefined;
  });

  await registerEventListeners();
});

// ---------------------------------------------------------------------------
describe('document store + doc-updated event', () => {
  it('doc.revision updates on doc-updated with no dirty rect (full refresh)', async () => {
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 7 } });
    expect(doc.revision).toBe(7);
  });

  it('doc.layers populated on full refresh', async () => {
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 7 } });
    expect(doc.layers).toHaveLength(1);
    expect(doc.layers[0].id).toBe('L1');
  });

  it('doc.frames populated on full refresh', async () => {
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 7 } });
    expect(doc.frames[0].id).toBe('F0');
  });

  it('doc.palette populated on full refresh', async () => {
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 7 } });
    expect(doc.palette?.name).toBe('Default');
  });

  it('dirty-rect path sets revision without clearing layers', async () => {
    // Full refresh first to populate layers
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 7 } });
    const layerCount = doc.layers.length;

    // Dirty-rect update should bump revision but not clear layers
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 8, dirty: { layer: 0, frame: 0, rect: { x: 0, y: 0, w: 4, h: 4 } } } });
    expect(doc.revision).toBe(8);
    expect(doc.layers).toHaveLength(layerCount);
  });
});

// ---------------------------------------------------------------------------
describe('pixelCache store', () => {
  it('setCel stores data accessible via celKey', () => {
    const data = new Uint8Array([255, 0, 0, 255]);
    setCel('layer-abc', 0, data);
    const stored = pixelCache.cels.get(celKey('layer-abc', 0));
    expect(stored).toBeDefined();
    expect(stored![0]).toBe(255);
  });

  it('cel data is replaced on second setCel call', () => {
    setCel('L1', 0, new Uint8Array([10, 20, 30, 255]));
    setCel('L1', 0, new Uint8Array([1, 2, 3, 255]));
    expect(pixelCache.cels.get(celKey('L1', 0))![0]).toBe(1);
  });

  it('doc-updated dirty path fetches only the changed rect via get_cel_pixels_rect', async () => {
    // Full refresh first so doc.layers/doc.info are populated
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 7 } });
    mockInvoke.mockClear();

    // Dirty rect update → targeted fetch + in-place patch hand-off (no full reload)
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 8, dirty: { layer: 0, frame: 0, rect: { x: 0, y: 0, w: 2, h: 2 } } } });
    expect(mockInvoke).toHaveBeenCalledWith('get_cel_pixels_rect', { layer: 0, frame: 0, x: 0, y: 0, w: 2, h: 2 });
    expect(mockInvoke).not.toHaveBeenCalledWith('get_cel_pixels', expect.anything());
    expect(pixelCache.pendingUpload?.rect).toEqual({ x: 0, y: 0, w: 2, h: 2 });
  });
});

// ---------------------------------------------------------------------------
describe('view store', () => {
  it('activeTool starts as pencil', () => {
    expect(view.activeTool).toBe('pencil');
  });

  it('can switch active tool', () => {
    view.activeTool = 'eraser';
    expect(view.activeTool).toBe('eraser');
  });

  it('activeColor can be updated', () => {
    view.activeColor = '#ff0000ff';
    expect(view.activeColor).toBe('#ff0000ff');
  });
});

// ---------------------------------------------------------------------------
describe('governance store + audit-appended event', () => {
  it('audit entries are prepended on each event', () => {
    const entry1 = { client_id: 'c1', kind: 'tool_call' as const, params: {}, ts: 1, reverted: false };
    const entry2 = { client_id: 'c2', kind: 'consent' as const, params: {}, ts: 2, reverted: false };
    listeners[EVT_AUDIT_APPENDED]?.({ payload: entry1 });
    listeners[EVT_AUDIT_APPENDED]?.({ payload: entry2 });
    expect(governance.auditEntries[0]).toEqual(entry2);
    expect(governance.auditEntries[1]).toEqual(entry1);
  });
});

// ---------------------------------------------------------------------------
describe('IPC round-trip: panel callback → submitCommand → invoke', () => {
  it('submitCommand calls invoke("submit_command", { cmd }) with correct payload', async () => {
    const cmd = { type: 'draw_pixel' as const, at: { x: 3, y: 4 }, color: '#abcdefff' };
    await submitCommand(cmd);
    expect(mockInvoke).toHaveBeenCalledWith('submit_command', { cmd });
  });

  it('submitCommand returns the receipt from invoke', async () => {
    const receipt = { revision: 10, affected: 1, history_id: 'h1' };
    mockInvoke.mockResolvedValueOnce(receipt);
    const result = await submitCommand({ type: 'undo' });
    expect(result).toEqual(receipt);
  });
});
