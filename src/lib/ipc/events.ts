/**
 * Drawkov backend event listeners.
 *
 * Call `registerEventListeners()` once on app startup.  Each listener mutates
 * the appropriate store so that Svelte reactivity propagates to the UI.
 */

import { listen } from '@tauri-apps/api/event';
import {
  EVT_DOC_UPDATED,
  EVT_TIMELINE_UPDATED,
  EVT_CONSENT_REQUEST,
  EVT_AUDIT_APPENDED,
} from '$lib/contract';
import { doc } from '$lib/store/document.svelte.js';
import { pixelCache, celKey, applyDirtyRect } from '$lib/store/pixelCache.svelte.js';
import { selection } from '$lib/store/selection.svelte.js';
import { governance } from '$lib/store/governance.svelte.js';
import type { AuditEntry, ConsentRequest } from '$lib/panels/governance/types.js';
import {
  getCanvasInfo,
  getLayers,
  getFrames,
  getPalette,
  getCelPixels,
  getCelPixelsRect,
} from './commands.js';

// ---------------------------------------------------------------------------
// Payload shapes (matching Rust EVT_* serde output)
// ---------------------------------------------------------------------------

export interface DocUpdatedPayload {
  revision: number;
  dirty?: { layer: number; frame: number; rect: { x: number; y: number; w: number; h: number } };
  /** Monotonic backend selection epoch; advances only when a command changed the selection. */
  selection_epoch?: number;
}

export interface TimelineUpdatedPayload {
  revision: number;
}

// ---------------------------------------------------------------------------
// Main registration
// ---------------------------------------------------------------------------

type Unlisten = () => void;

/**
 * Register all backend event listeners.
 * Returns a cleanup function; call it when the app is torn down.
 */
export async function registerEventListeners(): Promise<Unlisten> {
  const unlisteners = await Promise.all([
    listen<DocUpdatedPayload>(EVT_DOC_UPDATED, async (event) => {
      const { revision, dirty, selection_epoch } = event.payload;
      doc.revision = revision;
      if (selection_epoch !== undefined) doc.selectionEpoch = selection_epoch;

      if (dirty) {
        // Selection / clipboard edits report a zero-size rect: no cel data
        // changed, so there is nothing to fetch or upload.
        if (dirty.rect.w === 0 || dirty.rect.h === 0) return;
        const info = doc.info;
        const layer = doc.layers[dirty.layer];
        if (!info || !layer) return;
        // Refetch only the changed rect of the one changed cel as raw bytes.
        const data = new Uint8Array(await getCelPixelsRect(dirty.layer, dirty.frame, dirty.rect));
        // Patch the cache in place — deliberately does NOT reassign `cels`, so the
        // App cels $effect (full re-upload) stays dormant…
        applyDirtyRect(layer.id, dirty.frame, info.width, dirty.rect, data);
        // …the targeted upload is driven by this hand-off instead.
        pixelCache.pendingUpload = { layerId: layer.id, frameIndex: dirty.frame, rect: dirty.rect, data };
      } else {
        // Whole-canvas / structural change (dirty == null): refresh metadata,
        // then reload all cels so the renderer sees the new pixels.
        await refreshDocument();
        await loadAllCels();
      }
    }),

    listen<TimelineUpdatedPayload>(EVT_TIMELINE_UPDATED, async () => {
      doc.frames = await getFrames();
    }),

    listen<ConsentRequest>(EVT_CONSENT_REQUEST, (event) => {
      governance.pendingConsent = event.payload;
    }),

    listen<AuditEntry>(EVT_AUDIT_APPENDED, (event) => {
      governance.auditEntries = [event.payload, ...governance.auditEntries];
    }),
  ]);

  return () => { for (const u of unlisteners) u(); };
}

// ---------------------------------------------------------------------------
// Helpers called by App on startup + from the doc-updated handler
// ---------------------------------------------------------------------------

/** Pull all document metadata from the backend and update the stores. */
export async function refreshDocument(): Promise<void> {
  const prevId = doc.info?.id;
  const [info, layers, frames, palette] = await Promise.all([
    getCanvasInfo(),
    getLayers(),
    getFrames(),
    getPalette(),
  ]);
  if (info.id !== prevId) {
    selection.active = false;
    selection.mask = [];
  }
  doc.info = info;
  doc.layers = layers;
  doc.frames = frames;
  doc.palette = palette;
  doc.revision = info.revision;
}

/**
 * Rebuild the pixel cache from the backend's cel data, dropping any cels left
 * over from a previously open document.
 * Call after `refreshDocument()` completes so that `doc.layers`/`doc.frames`
 * are populated.
 */
export async function loadAllCels(): Promise<void> {
  const { layers, frames } = doc;
  // Rebuild the cache from scratch into a fresh Map so cels keyed by a
  // previously open document's layer ids cannot linger. Otherwise palette
  // extraction (and any other whole-cache consumer) would see pixels from the
  // document we just closed — e.g. Extract after File > New returned the old
  // image's colors.
  const next = new Map<string, Uint8Array>();
  for (let i = 0; i < layers.length; i++) {
    for (const frame of frames) {
      const raw = await getCelPixels(i, frame.index);
      next.set(celKey(layers[i].id, frame.index), new Uint8Array(raw));
    }
  }
  // One assignment publishes the fully rebuilt cache (and triggers reactivity).
  pixelCache.cels = next;
}
