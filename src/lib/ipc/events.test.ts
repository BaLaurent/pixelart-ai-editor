/**
 * TASK-430 — IPC events.ts tests.
 *
 * Mocks `@tauri-apps/api/event` at the module edge.  Captures the listener
 * callbacks registered by `registerEventListeners()` and fires them manually
 * to verify that the correct store mutations happen.
 */

import { describe, it, expect, vi, beforeEach } from 'vitest';
import type { AuditEntry } from '$lib/panels/governance/types.js';

// ---- hoisted mocks ---------------------------------------------------------
const mockListen = vi.hoisted(() =>
  vi.fn((name: string, cb: (e: { payload: unknown }) => void) => {
    listeners[name] = cb;
    return Promise.resolve(() => { delete listeners[name]; });
  }),
);
const listeners: Record<string, (event: { payload: unknown }) => unknown> = {};

const mockInvoke = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/event', () => ({ listen: mockListen }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: mockInvoke }));

// ---- imports after mocks ---------------------------------------------------
import { registerEventListeners, loadAllCels } from './events.js';
import { doc } from '$lib/store/document.svelte.js';
import { pixelCache, celKey } from '$lib/store/pixelCache.svelte.js';
import { selection } from '$lib/store/selection.svelte.js';
import { governance } from '$lib/store/governance.svelte.js';
import {
  EVT_DOC_UPDATED,
  EVT_TIMELINE_UPDATED,
  EVT_CONSENT_REQUEST,
  EVT_AUDIT_APPENDED,
} from '$lib/contract';

// ---------------------------------------------------------------------------

beforeEach(async () => {
  vi.clearAllMocks();
  mockListen.mockImplementation((name: string, cb: (e: { payload: unknown }) => void) => {
    listeners[name] = cb;
    return Promise.resolve(() => { delete listeners[name]; });
  });

  // Reset doc state
  doc.info = null;
  doc.layers = [];
  doc.frames = [];
  doc.revision = 0;
  doc.selectionEpoch = 0;

  // Reset governance state
  governance.pendingConsent = null;
  governance.auditEntries = [];

  // Reset selection state
  selection.active = false;
  selection.mask = [];

  // Reset pixel cache
  pixelCache.cels.clear();
  pixelCache.pendingUpload = null;

  // Default invoke stubs
  mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, number>) => {
    if (cmd === 'get_canvas_info') return { id: 'doc1', name: 'Test', width: 16, height: 16, color_mode: 'rgba', active_frame: 0, active_layer: 0, layer_count: 1, frame_count: 1, revision: 42 };
    if (cmd === 'get_layers') return [{ id: 'layer1', z_order: 0, name: 'Layer 0', opacity: 1, blend_mode: 'normal', visible: true, locked: false, group_id: null }];
    if (cmd === 'get_frames') return [{ id: 'f0', index: 0, duration_ms: 100 }];
    if (cmd === 'get_palette') return { id: 'pal1', name: 'Default', indexed: false, colors: [[0, 0, 0, 255]] };
    if (cmd === 'get_pixels') return new Array(16 * 16 * 4).fill(0);
    if (cmd === 'get_cel_pixels') return new Uint8Array(16 * 16 * 4).buffer;
    if (cmd === 'get_cel_pixels_rect') return new Uint8Array(args!.w * args!.h * 4).buffer;
    return undefined;
  });

  // Register listeners fresh for each test
  for (const k of Object.keys(listeners)) delete listeners[k];
  await registerEventListeners();
});

// ---------------------------------------------------------------------------
describe('EVT_DOC_UPDATED', () => {
  it('triggers a full refresh (updates doc.revision) when no dirty rect', async () => {
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 42 } });
    expect(doc.revision).toBe(42);
  });

  it('populates doc.layers after full refresh', async () => {
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 42 } });
    expect(doc.layers).toHaveLength(1);
    expect(doc.layers[0].id).toBe('layer1');
  });

  it('populates doc.frames after full refresh', async () => {
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 42 } });
    expect(doc.frames).toHaveLength(1);
  });

  it('sets doc.revision on a real-rect payload', async () => {
    // Full refresh first so doc.info + doc.layers exist for the targeted path.
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 42 } });
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 99, dirty: { layer: 0, frame: 0, rect: { x: 0, y: 0, w: 1, h: 1 } } } });
    expect(doc.revision).toBe(99);
  });

  it('a real-rect payload fetches only the changed rect — no full reload', async () => {
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 42 } });
    mockInvoke.mockClear();
    await listeners[EVT_DOC_UPDATED]?.({
      payload: { revision: 100, dirty: { layer: 0, frame: 0, rect: { x: 2, y: 3, w: 4, h: 5 } } },
    });
    expect(mockInvoke).toHaveBeenCalledWith('get_cel_pixels_rect', { layer: 0, frame: 0, x: 2, y: 3, w: 4, h: 5 });
    expect(mockInvoke).not.toHaveBeenCalledWith('get_canvas_info');
    expect(mockInvoke).not.toHaveBeenCalledWith('get_layers');
    expect(mockInvoke).not.toHaveBeenCalledWith('get_frames');
    expect(mockInvoke).not.toHaveBeenCalledWith('get_cel_pixels', expect.anything());
    expect(pixelCache.pendingUpload?.rect).toEqual({ x: 2, y: 3, w: 4, h: 5 });
  });

  it('a zero-rect (selection) payload only bumps revision — no fetch, no upload', async () => {
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 42 } });
    mockInvoke.mockClear();
    pixelCache.pendingUpload = null;
    await listeners[EVT_DOC_UPDATED]?.({
      payload: { revision: 101, dirty: { layer: 0, frame: 0, rect: { x: 0, y: 0, w: 0, h: 0 } } },
    });
    expect(doc.revision).toBe(101);
    expect(mockInvoke).not.toHaveBeenCalled();
    expect(pixelCache.pendingUpload).toBeNull();
  });

  it('an absent-dirty payload still triggers a full reload', async () => {
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 42 } });
    mockInvoke.mockClear();
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 102 } });
    expect(mockInvoke).toHaveBeenCalledWith('get_canvas_info');
  });

  it('clears selection when a new document is loaded (id changes)', async () => {
    // doc.info is null → prevId is undefined; backend returns id 'doc1' → mismatch
    selection.active = true;
    selection.mask = [{ x: 3, y: 3 }];
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 42 } });
    expect(selection.active).toBe(false);
    expect(selection.mask).toHaveLength(0);
  });

  it('preserves selection when the same document updates without a new id', async () => {
    // Pre-load doc with id 'doc1' so prevId matches what the backend returns
    doc.info = { id: 'doc1', name: 'Test', width: 16, height: 16, color_mode: 'rgba', active_frame: 0, active_layer: 0, layer_count: 1, frame_count: 1, revision: 1 };
    selection.active = true;
    selection.mask = [{ x: 1, y: 1 }];
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 42 } });
    expect(selection.active).toBe(true);
    expect(selection.mask).toHaveLength(1);
  });

  it('sets doc.selectionEpoch from the payload', async () => {
    await listeners[EVT_DOC_UPDATED]?.({
      payload: { revision: 5, dirty: { layer: 0, frame: 0, rect: { x: 0, y: 0, w: 0, h: 0 } }, selection_epoch: 7 },
    });
    expect(doc.selectionEpoch).toBe(7);
  });

  it('leaves doc.selectionEpoch unchanged when the payload omits it', async () => {
    doc.selectionEpoch = 3;
    await listeners[EVT_DOC_UPDATED]?.({ payload: { revision: 6 } });
    expect(doc.selectionEpoch).toBe(3);
  });
});

// ---------------------------------------------------------------------------
describe('loadAllCels', () => {
  it('rebuilds the cache, dropping cels from a previously open document', async () => {
    // Stale cel from a previous document A — its layer id is gone after a swap.
    pixelCache.cels.set(celKey('A-layer', 0), new Uint8Array([255, 0, 0, 255]));

    // Switch to document B: one layer, one frame.
    doc.layers = [
      { id: 'B-layer', z_order: 0, name: 'L0', opacity: 1, blend_mode: 'normal', visible: true, locked: false, group_id: null },
    ];
    doc.frames = [{ id: 'f0', index: 0, duration_ms: 100 }];

    await loadAllCels();

    // The previous document's cel must not survive the reload…
    expect(pixelCache.cels.has(celKey('A-layer', 0))).toBe(false);
    // …and the new document's cel is populated.
    expect(pixelCache.cels.has(celKey('B-layer', 0))).toBe(true);
  });
});

// ---------------------------------------------------------------------------
describe('EVT_TIMELINE_UPDATED', () => {
  it('refreshes doc.frames from the backend', async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'get_frames') return [{ id: 'f0', index: 0, duration_ms: 200 }, { id: 'f1', index: 1, duration_ms: 300 }];
      return undefined;
    });
    await listeners[EVT_TIMELINE_UPDATED]?.({ payload: { revision: 1 } });
    expect(doc.frames).toHaveLength(2);
  });
});

// ---------------------------------------------------------------------------
describe('EVT_CONSENT_REQUEST', () => {
  it('sets governance.pendingConsent', () => {
    listeners[EVT_CONSENT_REQUEST]?.({ payload: { client_id: 'c1', client_name: 'TestClient' } });
    expect(governance.pendingConsent).toEqual({ client_id: 'c1', client_name: 'TestClient' });
  });
});

// ---------------------------------------------------------------------------
describe('EVT_AUDIT_APPENDED', () => {
  it('prepends the new entry to governance.auditEntries', () => {
    const entry: AuditEntry = {
      client_id: 'c1', kind: 'tool_call', tool_name: 'draw_pixel',
      params: { x: 1, y: 2 }, ts: Date.now(), reverted: false,
    };
    listeners[EVT_AUDIT_APPENDED]?.({ payload: entry });
    expect(governance.auditEntries).toHaveLength(1);
    expect(governance.auditEntries[0].tool_name).toBe('draw_pixel');
  });

  it('newest entries appear first', () => {
    const make = (name: string): AuditEntry => ({
      client_id: 'c1', kind: 'tool_call', tool_name: name,
      params: {}, ts: Date.now(), reverted: false,
    });
    listeners[EVT_AUDIT_APPENDED]?.({ payload: make('first') });
    listeners[EVT_AUDIT_APPENDED]?.({ payload: make('second') });
    expect(governance.auditEntries[0].tool_name).toBe('second');
    expect(governance.auditEntries[1].tool_name).toBe('first');
  });
});

// ---------------------------------------------------------------------------
describe('cleanup', () => {
  it('registerEventListeners returns an unlisten function that removes all listeners', async () => {
    for (const k of Object.keys(listeners)) delete listeners[k];
    const unlisten = await registerEventListeners();
    unlisten();
    expect(Object.keys(listeners)).toHaveLength(0);
  });
});
