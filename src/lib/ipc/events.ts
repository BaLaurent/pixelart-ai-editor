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
import { pixelCache, setCel } from '$lib/store/pixelCache.svelte.js';
import { selection } from '$lib/store/selection.svelte.js';
import { governance } from '$lib/store/governance.svelte.js';
import type { AuditEntry, ConsentRequest } from '$lib/panels/governance/types.js';
import {
  getCanvasInfo,
  getLayers,
  getFrames,
  getPalette,
  getCelPixels,
} from './commands.js';

// ---------------------------------------------------------------------------
// Payload shapes (matching Rust EVT_* serde output)
// ---------------------------------------------------------------------------

export interface DocUpdatedPayload {
  revision: number;
  dirty?: { x: number; y: number; w: number; h: number };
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
      const { revision, dirty } = event.payload;
      doc.revision = revision;

      if (dirty) {
        // Incremental: refetch the active frame's cels and patch the cache.
        const info = doc.info;
        if (info) {
          for (let i = 0; i < doc.layers.length; i++) {
            const raw = await getCelPixels(i, info.active_frame);
            setCel(doc.layers[i].id, info.active_frame, new Uint8Array(raw));
          }
          // Svelte 5 does not track in-place Map mutations; reassign to trigger
          // the $effect in App.svelte that re-uploads cels and re-renders.
          pixelCache.cels = new Map(pixelCache.cels);
        }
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
 * Fetch all cel pixel data and populate the pixel cache.
 * Call after `refreshDocument()` completes so that `doc.layers`/`doc.frames`
 * are populated.
 */
export async function loadAllCels(): Promise<void> {
  const { layers, frames } = doc;
  for (let i = 0; i < layers.length; i++) {
    for (const frame of frames) {
      const raw = await getCelPixels(i, frame.index);
      setCel(layers[i].id, frame.index, new Uint8Array(raw));
    }
  }
  // Trigger reactivity by reassigning cels reference after bulk load.
  pixelCache.cels = new Map(pixelCache.cels);
}
