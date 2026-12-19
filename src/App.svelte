<script lang="ts">
  import { onMount, onDestroy } from 'svelte';

  // --- Panels ----------------------------------------------------------------
  import Toolbar       from '$lib/panels/tools/Toolbar.svelte';
  import BrushSettings from '$lib/panels/tools/BrushSettings.svelte';
  import TransformPanel from '$lib/panels/tools/TransformPanel.svelte';
  import LayersPanel   from '$lib/panels/layers/LayersPanel.svelte';
  import { buildNewLayerCmd, buildMergeLayerCmd, sortedAsc } from '$lib/panels/layers/layers.js';
  import Timeline      from '$lib/panels/timeline/Timeline.svelte';
  import PalettePanel  from '$lib/panels/palette/PalettePanel.svelte';
  import ColorPicker   from '$lib/panels/palette/ColorPicker.svelte';
  import ServerPanel   from '$lib/panels/governance/ServerPanel.svelte';
  import ConsentDialog from '$lib/panels/governance/ConsentDialog.svelte';
  import AuditViewer   from '$lib/panels/governance/AuditViewer.svelte';
  import SettingsPanel from '$lib/panels/governance/SettingsPanel.svelte';
  import PrivacyNotice from '$lib/panels/governance/PrivacyNotice.svelte';

  import MenuBar         from '$lib/panels/shell/MenuBar.svelte';
  import StatusBar       from '$lib/panels/shell/StatusBar.svelte';
  import NewSpriteDialog from '$lib/panels/shell/NewSpriteDialog.svelte';
  import DockPanel       from '$lib/panels/shell/DockPanel.svelte';
  import DockResizer     from '$lib/panels/shell/DockResizer.svelte';
  import type { MenuGroup } from '$lib/panels/shell/types';

  // --- Stores ----------------------------------------------------------------
  import { doc }          from '$lib/store/document.svelte.js';
  import { view }         from '$lib/store/view.svelte.js';
  import { governance }   from '$lib/store/governance.svelte.js';
  import { pixelCache, setCel, celKey } from '$lib/store/pixelCache.svelte.js';
  import { selection }    from '$lib/store/selection.svelte.js';
  import { layout, panelFlex, hasHandle, fillerPanel, persistLayout } from '$lib/store/layout.svelte.js';

  // --- IPC -------------------------------------------------------------------
  import { submitCommand, getServerStatus, getMcpToken, setMcpToken, regenerateMcpToken, settingsGet, settingsSet, panicStop, ackPrivacy, mcpSetEnabled, consentGrant, consentDeny, consentRevoke, consentEscalate, auditQuery, exportImage, importPalette, exportPalette, newDocument, openDocument, saveDocument, saveDocumentAs, importPng, importImageLayer, getSelection } from '$lib/ipc/commands.js';
  import { registerEventListeners, refreshDocument, loadAllCels } from '$lib/ipc/events.js';
  import { pickOpenDocumentPath, pickSaveDocumentPath, pickImportPngPath, pickImportImageLayerPath, pickExportImagePath, pickImportPalettePath, pickExportPalettePath } from '$lib/ipc/dialogs.js';

  // --- Renderer ---------------------------------------------------------------
  import { Renderer, DEFAULT_ONION_PARAMS, fitView, renderOverlay } from '$lib/render/index.js';
  import type { OnionParams, CelUpload, ColoredCell } from '$lib/render/index.js';

  // --- Tools -----------------------------------------------------------------
  import { PencilTool   } from '$lib/tools/pencil.js';
  import { EraserTool   } from '$lib/tools/eraser.js';
  import { BucketTool   } from '$lib/tools/bucket.js';
  import { PipetteTool  } from '$lib/tools/pipette.js';
  import { LineTool     } from '$lib/tools/line.js';
  import { RectTool     } from '$lib/tools/rect.js';
  import { EllipseTool  } from '$lib/tools/ellipse.js';
  import { CurveTool    } from '$lib/tools/curve.js';
  import { SelectTool   } from '$lib/tools/select.js';
  import type { SelectGesture } from '$lib/tools/select.js';
  import { PanTool      } from '$lib/tools/pan.js';
  import { MoveTool     } from '$lib/tools/move.js';
  import { TransformTool } from '$lib/tools/transformTool.js';
  import type { ToolHandler, ToolCtx, ViewState as ToolViewState, SelectionPreview, BrushPattern } from '$lib/tools/types.js';
  import type { ToolName } from '$lib/tools/registry.js';
  import { TOOLS } from '$lib/tools/registry.js';
  import { buildKeyMap } from '$lib/shortcuts/actions.js';
  import { eventToKey } from '$lib/shortcuts/keys.js';
  import KeyboardShortcutsDialog from '$lib/panels/shortcuts/KeyboardShortcutsDialog.svelte';

  // --- Cursor overlay deps ---------------------------------------------------
  import { mapPointerToCoord, mapPointerToCanvas } from '$lib/tools/viewMapping.js';
  import { getBrushPixels } from '$lib/tools/brushShape.js';
  import { rasterizeShapePreview } from '$lib/tools/rasterizeShape.js';
  import { rectMask, lassoMask, wandMask, unionMasks, subtractMasks } from '$lib/tools/selectionMask.js';
  import { selectionBounds, selectionHandles, hitTestHandle, resizeFromHandle, resampleCells, transformMask, scaleMask, snapToIntegerFactor, transformSelectionCmd, scaleSelectionCmd } from '$lib/tools/deform.js';
  import type { Bounds, HandleId } from '$lib/tools/deform.js';
  import { parseColor, parseIndexedColor, indexToHexColor } from '$lib/color/convert.js';

  // --- Contract / types ------------------------------------------------------
  import type { Command, Coord, ColorMode, TransformOp } from '$lib/contract';
  import type { OnionSettings, PlaybackIntent } from '$lib/panels/timeline/types.js';
  import type { FileIntent } from '$lib/panels/palette/types.js';
  import type { GovernanceSettings } from '$lib/panels/governance/types.js';
  import { extractPaletteColors, buildSetPaletteCmd } from '$lib/panels/palette/palette-ops.js';

  // ---------------------------------------------------------------------------
  // Tool registry: one persistent handler instance per tool name.
  // ---------------------------------------------------------------------------

  const toolHandlers: Record<ToolName, ToolHandler> = {
    pencil:       new PencilTool(),
    eraser:       new EraserTool(),
    bucket:       new BucketTool(),
    pipette:      new PipetteTool(),
    line:         new LineTool(),
    rect:         new RectTool(),
    ellipse:      new EllipseTool(),
    curve:        new CurveTool(),
    select_rect:  new SelectTool('rect'),
    select_lasso: new SelectTool('lasso'),
    select_wand:  new SelectTool('magic_wand'),
    move:         new MoveTool(),
    transform:    new TransformTool(),
    pan:          new PanTool(),
  };

  /** True when keystrokes should reach a focused text field instead of acting as shortcuts. */
  function isEditableTarget(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) return false;
    const tag = target.tagName;
    return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable;
  }

  /** Switch the active tool, cancelling any in-progress gesture/preview first. */
  function selectTool(name: ToolName): void {
    if (name === view.activeTool) return;
    if (scaleSession) commitScaleSession();
    toolHandlers[view.activeTool].cancel();
    view.activeTool = name;
    // Transform with no selection targets the whole current layer, so the
    // handles + size panel reflect it immediately on tool switch.
    if (name === 'transform' && !selection.active) selectWholeLayer();
    updateLiveStroke();
    updateSelectionPreview();
  }

  /** Run a bound editor action by id (tool select / option toggle / pattern set). */
  function runAction(id: string): void {
    if (id.startsWith('tool.')) {
      selectTool(id.slice(5) as ToolName);
    } else if (id.startsWith('option.')) {
      const field = id.slice(7) as 'filled' | 'dithering' | 'invert' | 'contiguous' | 'contact';
      view.brush = { ...view.brush, [field]: !view.brush[field] };
    } else if (id.startsWith('pattern.')) {
      const name = id.slice(8);
      view.brush = { ...view.brush, pattern: name === 'solid' ? null : (name as BrushPattern) };
    } else if (id.startsWith('transform.')) {
      applyTransformOp(id.slice(10) as TransformOp);
    }
  }

  /** Canonical key → action id, recomputed when the user's overrides change. */
  const keyMap = $derived(buildKeyMap(governance.settings.keybindings ?? {}));

  // ---------------------------------------------------------------------------
  // Canvas / renderer
  // ---------------------------------------------------------------------------

  let canvas = $state<HTMLCanvasElement | undefined>(undefined);
  let renderer = $state<Renderer | undefined>(undefined);
  /** Identity+size the renderer is currently mounted for; remount when it changes. */
  let mountedKey: string | undefined;
  /** Guards against overlapping renderer re-mounts triggered by the effect below. */
  let remounting = false;
  let unlisten: (() => void) | undefined;

  // Cursor-overlay canvas: a transparent sibling stacked above the renderer,
  // mirroring its backing-store size so we can draw a brush cursor + live stroke.
  let overlay = $state<HTMLCanvasElement | undefined>(undefined);
  let overlayCtx: CanvasRenderingContext2D | null = null;
  /** Device-pixel ratio, mirrored from the renderer so overlay math aligns. */
  let dpr = $state(1);
  /** Last pointer position (client px) while over the canvas; null = outside. */
  let lastPointer = $state<{ clientX: number; clientY: number } | null>(null);
  /** Document-space offscreen buffer holding the in-progress stroke/shape preview. */
  let strokeBuffer: HTMLCanvasElement | null = null;
  let strokeBufferCtx: CanvasRenderingContext2D | null = null;
  /** Count of stroke pixels already drawn into the buffer (incremental freehand). */
  let strokeFilled = 0;
  /** True while a live stroke/shape preview should be blitted by the overlay. */
  let strokeActive = $state(false);
  /**
   * Bumped each time {@link updateLiveStroke} mutates the in-place `strokeBuffer`.
   * Shape tools (rect/ellipse/line/curve) re-rasterise the buffer on every move
   * without flipping `strokeActive`, so this revision is what makes those
   * in-place mutations observable to the overlay repaint effect.
   */
  let strokeRev = $state(0);
  /** Live selection marquee/path preview during a select drag, or null. */
  let selPreview = $state<SelectionPreview | null>(null);
  /** Membership set of the committed selection mask, for clipping live previews. */
  const maskSet = $derived(
    selection.active && selection.mask.length > 0
      ? new Set(selection.mask.map((p) => `${p.x},${p.y}`))
      : null,
  );
  /** True between pointer-up and the committed repaint; keeps the frozen stroke. */
  let pendingCommit = false;
  /** Active middle-button / pan-tool drag (client + view origin), or null. */
  let panState = $state<{ clientX: number; clientY: number; panX: number; panY: number } | null>(null);
  /**
   * Active selection-move gesture, or null. Held from pointer-down through the
   * deferred post-commit repaint so the lifted-content ghost stays on screen
   * until the backend's move lands. `source` = the selected pixels at drag
   * start; `ghost` = their non-transparent colours; `dx/dy` = the current pixel
   * offset; `dragging` = pointer still down; `committing` = release submitted,
   * awaiting the cel reload. `cel` identifies the active-layer cel whose source
   * pixels were cleared on the renderer for the live lift preview.
   */
  let moveGesture = $state<{
    startX: number;
    startY: number;
    dx: number;
    dy: number;
    dragging: boolean;
    committing: boolean;
    source: Coord[];
    ghost: ColoredCell[];
    cel: { layerId: string; frameIndex: number } | null;
  } | null>(null);

  /**
   * Active transform-tool scale SESSION (floating), or null. Non-destructive: the
   * original content is lifted ONCE into `origCells` / `origBounds`; every drag or
   * panel resize re-resamples from that pristine source into the current
   * `origin`/`w`/`h` rectangle and only previews on the renderer — nothing is
   * written to the document until the session is confirmed. So scaling down then
   * back up returns to the original image. `dragging` = a handle is being dragged;
   * `handle` = which one; `committing` = the single bake was submitted, awaiting
   * the cel repaint.
   */
  let scaleSession = $state<{
    cel: { layerId: string; frameIndex: number } | null;
    origMask: Coord[];
    origBounds: Bounds;
    origCells: ColoredCell[];
    origin: Coord;
    w: number;
    h: number;
    dragging: boolean;
    handle: HandleId | null;
    committing: boolean;
  } | null>(null);

  /**
   * True while a human gesture owns the selection overlay (select drag, move, or
   * scale). Backend selection reconciliation defers while this holds so it never
   * clobbers an in-flight gesture's ghost.
   */
  const gestureActive = $derived(
    moveGesture !== null || scaleSession !== null || selPreview !== null,
  );

  /** Bounding box of the active selection (for the transform panel + handles). */
  const selBounds = $derived(
    selection.active && selection.mask.length > 0 ? selectionBounds(selection.mask) : null,
  );

  /** Current transform size: the floating session rect when active, else the selection bbox. */
  const transformSize = $derived(
    scaleSession
      ? { w: scaleSession.w, h: scaleSession.h }
      : selBounds
        ? { w: selBounds.w, h: selBounds.h }
        : { w: 0, h: 0 },
  );

  /** Pixel-art mode: snap interactive + panel scaling to integer factors. */
  let integerSnap = $state(true);

  /** Governance side-panel visibility toggle. */
  let showGovernance = $state(false);

  /** Keyboard-shortcuts configuration dialog visibility. */
  let showShortcuts = $state(false);

  // ---------------------------------------------------------------------------
  // Derived view state for the renderer.
  // ---------------------------------------------------------------------------

  /** Build OnionParams from the UI-level OnionSettings in the view store. */
  function onionParams(s: OnionSettings): OnionParams {
    return {
      ...DEFAULT_ONION_PARAMS,
      enabled:     s.enabled,
      prevCount:   s.prevFrames,
      nextCount:   s.nextFrames,
      prevOpacity: s.opacity,
      nextOpacity: s.opacity,
    };
  }

  // ---------------------------------------------------------------------------
  // Lifecycle
  // ---------------------------------------------------------------------------

  /** Keeps the renderer + overlay backing stores synced to the canvas CSS box. */
  let resizeObserver: ResizeObserver | undefined;

  onMount(async () => {
    // 1. Backend metadata + cel data
    await refreshDocument();

    // 2. Register backend event listeners
    unlisten = await registerEventListeners();

    // 3. Server status + settings
    try {
      const [status, settings, persistedToken] = await Promise.all([getServerStatus(), settingsGet(), getMcpToken()]);
      governance.serverEnabled = status.enabled;
      governance.serverPort    = status.port;
      governance.serverUrl     = status.url;
      governance.serverToken   = persistedToken || status.token;
      governance.settings      = settings;
      governance.privacyAcked  = settings.privacy_acked;
    } catch { /* backend may not be ready yet; UI shows defaults */ }

    // 4. Mount renderer for the freshly loaded document
    await initRenderer();

    // 5. Keep the canvas + overlay backing stores synced to the live CSS box.
    //    The renderer re-reads clientWidth each frame, but the overlay does not,
    //    so without this the brush cursor drifts from the grid after a resize.
    if (canvas && typeof ResizeObserver !== 'undefined') {
      resizeObserver = new ResizeObserver(() => {
        syncCanvasSize();
        renderer?.render();
        renderOverlayNow();
      });
      resizeObserver.observe(canvas);
    }
  });

  onDestroy(() => {
    unlisten?.();
    resizeObserver?.disconnect();
    renderer?.dispose();
  });

  /**
   * (Re)mount the WebGL renderer for the current document. Safe to call after a
   * new/open document changes the canvas dimensions — disposes any prior
   * renderer, re-fits the view, and re-uploads all cels.
   */
  async function initRenderer(): Promise<void> {
    if (!canvas || !doc.info) return;
    // Coalesce concurrent (re)mounts: a frontend reload and the backend-change
    // effect below can both fire for a single document swap. The first call wins
    // and sets mountedKey synchronously; the second sees the guard (or matching
    // key) and bails, so the renderer is mounted exactly once.
    if (remounting) return;
    remounting = true;
    try {
      renderer?.dispose();
      renderer = Renderer.mount(canvas, { docWidth: doc.info.width, docHeight: doc.info.height });
      mountedKey = `${doc.info.id}:${doc.info.width}:${doc.info.height}`;
      ensureStrokeBuffer(doc.info.width, doc.info.height);

      syncCanvasSize();

      const fit = fitView(doc.info.width, doc.info.height, canvas.clientWidth, canvas.clientHeight);
      view.zoom = fit.zoom;
      view.panX = fit.panX;
      view.panY = fit.panY;

      await loadAllCels();
      uploadAllCels();

      renderer.setLayers(doc.layers);
      renderer.setActiveFrame(doc.info.active_frame);
      renderer.setOnion(onionParams(view.onion));
      renderer.render();
    } finally {
      remounting = false;
    }
    // A doc swap that arrived mid-remount was skipped by the guard; reconcile to
    // the latest document now that the in-flight mount has settled.
    if (doc.info && `${doc.info.id}:${doc.info.width}:${doc.info.height}` !== mountedKey) {
      await initRenderer();
    }
  }

  /**
   * Size the renderer + overlay backing stores to the canvas's current CSS box
   * and record the effective device-pixel ratio actually realised by the
   * backing store. Both buffers must track the live size (and use the same
   * ratio) or the overlay's brush cursor drifts from the document grid — the
   * renderer compensates via its per-frame projection, the overlay cannot.
   */
  function syncCanvasSize(): void {
    if (!canvas) return;
    const ratio = typeof window !== 'undefined' ? (window.devicePixelRatio ?? 1) : 1;
    const bw = Math.max(1, Math.round(canvas.clientWidth  * ratio));
    const bh = Math.max(1, Math.round(canvas.clientHeight * ratio));
    if (canvas.width  !== bw) canvas.width  = bw;
    if (canvas.height !== bh) canvas.height = bh;
    if (overlay) {
      if (overlay.width  !== bw) overlay.width  = bw;
      if (overlay.height !== bh) overlay.height = bh;
      overlayCtx = overlay.getContext('2d');
    }
    dpr = canvas.clientWidth > 0 ? canvas.width / canvas.clientWidth : ratio;
  }

  // ---------------------------------------------------------------------------
  // Reactive effects: keep the renderer in sync with the stores.
  // ---------------------------------------------------------------------------

  // The backend can replace the document out from under us — e.g. an MCP-driven
  // new_document that changes the canvas size. The doc-updated handler only
  // refreshes metadata + cels; the WebGL renderer is built for fixed dimensions
  // at mount and has no resize path, so a size/identity change must trigger a
  // remount or the canvas composites nothing into stale-sized textures.
  $effect(() => {
    const info = doc.info;
    if (!renderer || !info) return;
    const key = `${info.id}:${info.width}:${info.height}`;
    if (key === mountedKey) return;
    void initRenderer();
  });

  $effect(() => {
    if (!renderer) return;
    renderer.setView({ zoom: view.zoom, panX: view.panX, panY: view.panY });
    renderer.render();
  });

  $effect(() => {
    if (!renderer) return;
    renderer.setLayers(doc.layers);
    renderer.render();
  });

  $effect(() => {
    if (!renderer) return;
    const frame = doc.info?.active_frame ?? 0;
    renderer.setActiveFrame(frame);
    renderer.render();
  });

  $effect(() => {
    if (!renderer) return;
    renderer.setOnion(onionParams(view.onion));
    renderer.render();
  });

  // When the pixel cache is fully reloaded (structural change / undo), re-upload
  // every cel and recomposite.
  $effect(() => {
    if (!renderer) return;
    // Touch the map to establish the reactive dependency.
    void pixelCache.cels.size;
    uploadAllCels();
    renderer.render();
    finishCommitCleanup();
  });

  // Targeted dirty-rect upload: a committed pixel edit handed off exactly one
  // changed rect of one cel — upload just that rect (no full re-tile / reload).
  $effect(() => {
    const up = pixelCache.pendingUpload;
    if (!up) return;
    if (renderer && up.frameIndex === (doc.info?.active_frame ?? 0)) {
      renderer.uploadDirtyRect(up.layerId, up.rect, up.data);
      renderer.render();
    }
    finishCommitCleanup();
    pixelCache.pendingUpload = null;
  });

  // Repaint the cursor / live-stroke overlay whenever the view, brush, pointer,
  // or in-progress stroke changes.
  $effect(() => {
    // `strokeRev` ties the in-place strokeBuffer mutations into this effect's
    // dependency set so shape-tool drags repaint live (not just on commit).
    void strokeRev;
    renderOverlayNow();
  });

  // Reconcile the human's selection mirror to the authoritative backend selection
  // whenever it changed there (MCP tool, undo/redo restore). Gated by a monotonic
  // `selectionEpoch` carried in doc-updated, so selection-neutral hot-path draws
  // never pull the (potentially large) mask. Deferred while a gesture is in flight.
  let lastSelEpoch = 0;
  $effect(() => {
    const epoch = doc.selectionEpoch;
    if (epoch === lastSelEpoch) return;
    // Re-runs on gesture end too (gestureActive is a dependency): a selection
    // change that arrived mid-gesture is reconciled once the gesture releases.
    if (gestureActive) return;
    lastSelEpoch = epoch;
    void reconcileSelection();
  });

  /** Pull the authoritative selection mask and overwrite the optimistic mirror. */
  async function reconcileSelection(): Promise<void> {
    const sel = await getSelection();
    // A gesture may have started during the await — don't clobber its ghost.
    if (gestureActive) return;
    if (sel) {
      selection.active = true;
      selection.mask = sel.pixels;
    } else {
      selection.active = false;
      selection.mask = [];
    }
  }

  // ---------------------------------------------------------------------------
  // Cel upload helpers
  // ---------------------------------------------------------------------------

  function uploadAllCels(): void {
    if (!renderer) return;
    const uploads: CelUpload[] = [];
    for (const layer of doc.layers) {
      for (const frame of doc.frames) {
        const data = pixelCache.cels.get(celKey(layer.id, frame.index));
        if (data) uploads.push({ layerId: layer.id, frameIndex: frame.index, data });
      }
    }
    if (uploads.length) renderer.uploadCels(uploads);
  }

  /**
   * Drop the now-redundant in-progress overlays once a commit's repaint lands.
   * Shared by the full-reload cels $effect and the targeted dirty-rect upload
   * $effect, so a commit cleans up regardless of which repaint path ran.
   */
  function finishCommitCleanup(): void {
    // A commit's repaint just landed — drop the now-redundant frozen stroke.
    if (pendingCommit) {
      pendingCommit = false;
      strokeActive = false;
    }
    // A move's repaint landed — the real moved pixels are now on the main
    // canvas, so drop the floating ghost + cleared-source preview.
    if (moveGesture?.committing) {
      moveGesture = null;
    }
    // A scale's repaint landed — drop the floating resampled ghost.
    if (scaleSession?.committing) {
      scaleSession = null;
    }
  }

  // ---------------------------------------------------------------------------
  // Pointer / tool routing
  // ---------------------------------------------------------------------------

  /** Build the tool ViewState from the current view store + canvas bounding rect. */
  function toolView(): ToolViewState {
    const rect = canvas?.getBoundingClientRect() ?? { left: 0, top: 0, width: 0, height: 0 };
    return {
      zoom:         view.zoom,
      panX:         view.panX,
      panY:         view.panY,
      canvasWidth:  doc.info?.width  ?? 0,
      canvasHeight: doc.info?.height ?? 0,
      rect: { left: rect.left, top: rect.top, width: rect.width, height: rect.height },
    };
  }

  /** UUID of the active layer, resolved from its z_order; null when no document. */
  function activeLayerId(): string | null {
    const info = doc.info;
    if (!info) return null;
    return doc.layers.find((l) => l.z_order === info.active_layer)?.id ?? null;
  }

  /** Build the tool context from current store values. */
  function toolCtx(): ToolCtx {
    return {
      view:  toolView(),
      color: view.activeColor,
      layer_id: activeLayerId(),
      brush: view.brush,
      onPickColor: (at) => {
        // Read from pixel cache at the composited position.
        const frame = doc.info?.active_frame ?? 0;
        const layer = doc.layers.find((l) => l.z_order === (doc.info?.active_layer ?? 0));
        if (!layer) return;
        const buf = pixelCache.cels.get(celKey(layer.id, frame));
        if (!buf || !doc.info) return;
        const idx = (at.y * doc.info.width + at.x) * 4;
        const r = buf[idx]; const g = buf[idx + 1]; const b = buf[idx + 2]; const a = buf[idx + 3];
        view.activeColor = `#${[r, g, b, a].map((v) => v.toString(16).padStart(2, '0')).join('')}`;
      },
    };
  }

  function onPointerDown(e: PointerEvent): void {
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    lastPointer = { clientX: e.clientX, clientY: e.clientY };
    // Start each gesture with a clean stroke buffer; the next updateLiveStroke
    // re-activates it for the pencil / eraser / shape tools.
    strokeActive = false;
    strokeFilled = 0;
    // Drag-to-pan: middle mouse button (any tool) or the dedicated pan tool.
    if ((e.buttons & 4) !== 0 || view.activeTool === 'pan') {
      e.preventDefault();
      panState = { clientX: e.clientX, clientY: e.clientY, panX: view.panX, panY: view.panY };
      return;
    }
    // Move tool: drag the active selection (handled by the shell, like pan).
    if (view.activeTool === 'move') {
      e.preventDefault();
      handleMoveDown(e);
      return;
    }
    // Transform tool: drag a bbox handle to scale the selection (shell-handled).
    if (view.activeTool === 'transform') {
      e.preventDefault();
      handleTransformDown(e);
      return;
    }
    const cmds = toolHandlers[view.activeTool].onPointerDown({ clientX: e.clientX, clientY: e.clientY, buttons: e.buttons, shiftKey: e.shiftKey, ctrlKey: e.ctrlKey }, toolCtx());
    updateLiveStroke();
    updateSelectionPreview();
    handleSelectionResult();
    for (const cmd of cmds) submitCommand(cmd).catch(console.error);
  }

  function onPointerMove(e: PointerEvent): void {
    // Always track the pointer so the brush cursor follows even with no button.
    lastPointer = { clientX: e.clientX, clientY: e.clientY };
    // An active pan drag overrides all tool handling.
    if (panState) {
      view.panX = panState.panX + (e.clientX - panState.clientX);
      view.panY = panState.panY + (e.clientY - panState.clientY);
      return;
    }
    // An active selection-move drag overrides all tool handling.
    if (moveGesture?.dragging) {
      updateMoveDrag(e);
      return;
    }
    // An active scale-handle drag overrides all tool handling.
    if (scaleSession?.dragging) {
      updateScaleDrag(e);
      return;
    }
    const handler = toolHandlers[view.activeTool];
    // With no button held, only a multi-click gesture already in progress (e.g.
    // the curve tool placing its next point) needs live move updates; an idle
    // tool keeps the current hover-only behaviour.
    const midGesture = handler.getPreview?.() != null || handler.getStrokePreview?.() != null;
    if (e.buttons === 0 && !midGesture) return;
    const cmds = handler.onPointerMove({ clientX: e.clientX, clientY: e.clientY, buttons: e.buttons }, toolCtx());
    updateLiveStroke();
    updateSelectionPreview();
    for (const cmd of cmds) submitCommand(cmd).catch(console.error);
  }

  function onPointerUp(e: PointerEvent): void {
    if (panState) { panState = null; return; }
    if (moveGesture?.dragging) { commitMoveDrag(); return; }
    if (scaleSession?.dragging) { endScaleDrag(); return; }
    const cmds = toolHandlers[view.activeTool].onPointerUp({ clientX: e.clientX, clientY: e.clientY, buttons: e.buttons }, toolCtx());
    updateSelectionPreview();
    handleSelectionResult();
    if (cmds.length === 0) {
      // Nothing to commit (e.g. click outside bounds) — drop any live overlay.
      strokeActive = false;
      pendingCommit = false;
      return;
    }
    // Keep the painted stroke on the overlay until the commit repaints the main
    // canvas, then clear it (handled by the pixel-cache effect).
    pendingCommit = true;
    for (const cmd of cmds) {
      submitCommand(cmd).catch((err) => {
        console.error(err);
        strokeActive = false;
        pendingCommit = false;
      });
    }
  }

  function onPointerLeave(): void {
    lastPointer = null;
  }

  /** Resolve the active foreground color to a CSS `rgba(...)` string. */
  function resolveColorCss(): string {
    const c = view.activeColor;
    const idx = parseIndexedColor(c);
    const hex = idx !== null ? indexToHexColor(idx, doc.palette?.colors ?? []) : c;
    const rgba = parseColor(hex);
    return rgba ? `rgba(${rgba.r}, ${rgba.g}, ${rgba.b}, ${rgba.a / 255})` : 'rgba(0, 0, 0, 1)';
  }

  const STROKE_ERASE_FILL = 'rgba(255, 255, 255, 0.35)';

  /** (Re)create the document-space offscreen buffer that holds the live stroke. */
  function ensureStrokeBuffer(w: number, h: number): void {
    if (!strokeBuffer) strokeBuffer = document.createElement('canvas');
    if (strokeBuffer.width !== w) strokeBuffer.width = w;
    if (strokeBuffer.height !== h) strokeBuffer.height = h;
    strokeBufferCtx = strokeBuffer.getContext('2d');
    if (strokeBufferCtx) strokeBufferCtx.imageSmoothingEnabled = false;
    strokeActive = false;
    strokeFilled = 0;
  }

  /**
   * Maintain the document-space live-stroke buffer for the active gesture.
   * Freehand strokes fill only the pixels appended since the previous move
   * (incremental, O(new) per move); shapes clear + re-rasterise each move. The
   * buffer is blitted once by the overlay; `strokeActive` gates whether shown.
   */
  function updateLiveStroke(): void {
    const handler = toolHandlers[view.activeTool];
    const bctx = strokeBufferCtx;
    if (!bctx || !strokeBuffer) { strokeActive = false; return; }

    const stroke = handler.getStrokePreview?.();
    if (stroke && stroke.pixels.length > 0) {
      if (!strokeActive) {
        bctx.clearRect(0, 0, strokeBuffer.width, strokeBuffer.height);
        strokeFilled = 0;
        strokeActive = true;
      }
      bctx.fillStyle = view.activeTool === 'eraser' ? STROKE_ERASE_FILL : resolveColorCss();
      for (let i = strokeFilled; i < stroke.pixels.length; i++) {
        const p = stroke.pixels[i];
        if (maskSet && !maskSet.has(`${p.x},${p.y}`)) continue;
        bctx.fillRect(p.x, p.y, 1, 1);
      }
      strokeFilled = stroke.pixels.length;
      strokeRev++;
      return;
    }

    const shape = handler.getPreview?.();
    if (shape) {
      const tv = toolView();
      const pixels = rasterizeShapePreview(shape, tv.canvasWidth, tv.canvasHeight);
      bctx.clearRect(0, 0, strokeBuffer.width, strokeBuffer.height);
      bctx.fillStyle = resolveColorCss();
      for (const p of pixels) {
        if (maskSet && !maskSet.has(`${p.x},${p.y}`)) continue;
        bctx.fillRect(p.x, p.y, 1, 1);
      }
      strokeFilled = 0;
      strokeActive = true;
      strokeRev++;
      return;
    }

    strokeActive = false;
  }

  /** Snapshot the active select tool's live marquee/path for the overlay. */
  function updateSelectionPreview(): void {
    selPreview = toolHandlers[view.activeTool].getSelectionPreview?.() ?? null;
  }

  /** A select gesture finished → build its pixel mask, mirror it, submit to the backend. */
  function handleSelectionResult(): void {
    const handler = toolHandlers[view.activeTool];
    if (!(handler instanceof SelectTool)) return;
    const res = handler.takeSelectionResult();
    if (res) applySelectionGesture(res);
  }

  function applySelectionGesture(res: SelectGesture): void {
    if (res.mode === 'clear') {
      deselect();
      return;
    }
    const w = doc.info?.width ?? 0;
    const h = doc.info?.height ?? 0;
    if (w === 0 || h === 0) return;
    const layerId = activeLayerId();
    let mask: Coord[];
    let cmd: Command;
    if (res.mode === 'rect') {
      mask = rectMask(res.from, res.to, w, h);
      cmd = { type: 'select_region', layer_id: layerId, layer_name: null, from: res.from, to: res.to };
    } else if (res.mode === 'lasso') {
      mask = lassoMask(res.path, w, h);
      cmd = { type: 'select_mask', layer_id: layerId, layer_name: null, pixels: mask };
    } else {
      const hit = wandMask(res.seed, colorAt, w, h, { tolerance: view.brush.tolerance ?? 0, contiguous: view.brush.contiguous ?? true, contact: view.brush.contact ?? false });
      const base = selection.active ? selection.mask : [];
      mask =
        res.combine === 'add' ? unionMasks(base, hit)
        : res.combine === 'subtract' ? subtractMasks(base, hit)
        : hit;
      cmd = { type: 'select_mask', layer_id: layerId, layer_name: null, pixels: mask };
    }
    if (mask.length === 0) {
      deselect();
      return;
    }
    selection.mask = mask;
    selection.active = true;
    submitCommand(cmd).catch(console.error);
  }

  /** Packed RGBA of a pixel on the active layer (for the magic-wand flood). */
  function colorAt(x: number, y: number): number {
    const frame = doc.info?.active_frame ?? 0;
    const layer = doc.layers.find((l) => l.z_order === (doc.info?.active_layer ?? 0));
    if (!layer || !doc.info) return 0;
    const buf = pixelCache.cels.get(celKey(layer.id, frame));
    if (!buf) return 0;
    const idx = (y * doc.info.width + x) * 4;
    return ((buf[idx] << 24) | (buf[idx + 1] << 16) | (buf[idx + 2] << 8) | buf[idx + 3]) >>> 0;
  }

  /** Clear the active selection in both the backend and the local mirror. */
  function deselect(): void {
    if (!selection.active) return;
    selection.active = false;
    selection.mask = [];
    submitCommand({ type: 'clear_selection' }).catch(console.error);
  }

  /**
   * Select the entire active layer. Used as the implicit target for move /
   * transform gestures when nothing is selected: a full-canvas mask makes
   * "no selection" behave as "the whole current layer". Returns false (and does
   * nothing) when there is no open document.
   */
  function selectWholeLayer(): boolean {
    const info = doc.info;
    if (!info) return false;
    const { width: w, height: h } = info;
    if (w === 0 || h === 0) return false;
    const mask: Coord[] = [];
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) mask.push({ x, y });
    }
    selection.mask = mask;
    selection.active = true;
    submitCommand({ type: 'select_mask', layer_id: activeLayerId(), layer_name: null, pixels: mask }).catch(console.error);
    return true;
  }

  /** Redraw the cursor overlay from the current view / stroke / brush state. */
  function renderOverlayNow(): void {
    if (!overlay) return;
    overlayCtx ??= overlay.getContext('2d');
    if (!overlayCtx) return;

    let footprint: Coord[] | null = null;
    let crosshair: Coord | null = null;
    const tool = view.activeTool;
    if ((tool === 'pencil' || tool === 'eraser') && lastPointer && !panState) {
      const tv = toolView();
      const at = mapPointerToCoord(lastPointer.clientX, lastPointer.clientY, tv);
      if (at) {
        footprint = getBrushPixels(at, view.brush, tv.canvasWidth, tv.canvasHeight);
        crosshair = at;
      }
    }

    // Selection feedback: a move drag floats the lifted content + outline at the
    // current offset; otherwise the live select preview wins, then the committed mask.
    let marquee: { from: Coord; to: Coord } | null = null;
    let lassoPath: Coord[] | null = null;
    let selectionMask: Coord[] | null = null;
    let coloredCells: ColoredCell[] | null = null;
    let transformHandles: Coord[] | null = null;
    const cw = doc.info?.width ?? 0;
    const ch = doc.info?.height ?? 0;
    if (moveGesture) {
      const { dx, dy } = moveGesture;
      selectionMask = moveGesture.source.map((p) => ({ x: p.x + dx, y: p.y + dy }));
      coloredCells = moveGesture.ghost.map((c) => ({ x: c.x + dx, y: c.y + dy, css: c.css }));
    } else if (scaleSession) {
      const s = scaleSession;
      coloredCells = resampleCells(s.origCells, s.origBounds, s.origin, s.w, s.h, cw, ch);
      marquee = { from: s.origin, to: { x: s.origin.x + s.w - 1, y: s.origin.y + s.h - 1 } };
    } else if (selPreview?.path) {
      lassoPath = selPreview.path;
    } else if (selPreview?.rect) {
      marquee = selPreview.rect;
    } else if (selection.active && selection.mask.length > 0) {
      selectionMask = selection.mask;
    }

    // Transform-tool resize handles, at the floating session rect or the selection bbox.
    if (view.activeTool === 'transform' && (scaleSession || selBounds)) {
      const rect = scaleSession ? sessionRect(scaleSession) : selBounds!;
      transformHandles = selectionHandles(rect).map((hnd) => ({ x: hnd.gx, y: hnd.gy }));
    }

    renderOverlay(overlayCtx, {
      width:  overlay.width,
      height: overlay.height,
      dpr,
      zoom: view.zoom,
      panX: view.panX,
      panY: view.panY,
      strokeBuffer: strokeActive ? strokeBuffer : null,
      docW: cw,
      docH: ch,
      footprint,
      crosshair,
      marquee,
      lassoPath,
      selectionMask,
      coloredCells,
      transformHandles,
    });
  }

  function onCanvasWheel(e: WheelEvent): void {
    e.preventDefault();
    const factor = e.deltaY < 0 ? 1.1 : 1 / 1.1;
    view.zoom = Math.max(0.5, Math.min(64, view.zoom * factor));
  }

  function onKeyDown(e: KeyboardEvent): void {
    // While the shortcut-config dialog is open, it owns the keyboard.
    if (showShortcuts) return;
    if (e.key === 'Escape') {
      panState = null;
      // Cancel a floating scale session, restoring the lifted source intact.
      if (scaleSession) {
        cancelScaleSession();
        return;
      }
      // Cancel an in-progress move drag (restore source, keep the selection).
      if (moveGesture?.dragging) {
        cancelMoveDrag();
        return;
      }
      toolHandlers[view.activeTool].cancel();
      updateLiveStroke();
      updateSelectionPreview();
      deselect();
    } else if (e.ctrlKey && e.shiftKey && (e.key === 'z' || e.key === 'Z')) {
      submitCommand({ type: 'redo' }).catch(console.error);
    } else if (e.ctrlKey && e.key === 'z') {
      submitCommand({ type: 'undo' }).catch(console.error);
    } else if (e.ctrlKey && e.key === 'y') {
      submitCommand({ type: 'redo' }).catch(console.error);
    } else if (e.ctrlKey && (e.key === 'c' || e.key === 'C')) {
      if (selection.active) {
        e.preventDefault();
        recordClipboard();
        submitCommand({ type: 'copy' }).catch(console.error);
      }
    } else if (e.ctrlKey && (e.key === 'x' || e.key === 'X')) {
      if (selection.active) {
        e.preventDefault();
        recordClipboard();
        submitCommand({ type: 'copy' }).catch(console.error);
        submitCommand({ type: 'delete_selection' }).catch(console.error);
      }
    } else if (e.ctrlKey && (e.key === 'v' || e.key === 'V')) {
      if (selection.hasClipboard) {
        e.preventDefault();
        pasteAtCursor();
      }
    } else if (e.key === 'Enter') {
      // Confirm a floating transform session, or merge a floating selection.
      if (scaleSession) {
        e.preventDefault();
        commitScaleSession();
      } else if (selection.active) {
        e.preventDefault();
        deselect();
      }
    } else if (e.key === 'Delete' || e.key === 'Backspace') {
      if (selection.active) {
        e.preventDefault();
        submitCommand({ type: 'delete_selection' }).catch(console.error);
      }
    } else if (selection.active && (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault();
      nudgeSelection(e.key);
    } else if (!isEditableTarget(e.target)) {
      const action = keyMap.get(eventToKey(e));
      if (action) {
        e.preventDefault();
        runAction(action);
      }
    }
  }

  /**
   * Snapshot the copied region's bounding box + non-transparent footprint so a
   * later paste can centre it on the cursor and reselect its exact shape. Only
   * non-transparent pixels are stored, matching the pixels the backend copy
   * actually places on paste.
   */
  function recordClipboard(): void {
    selection.hasClipboard = true;
    const mask = selection.mask;
    if (mask.length === 0) {
      selection.clipW = 0;
      selection.clipH = 0;
      selection.clipMask = [];
      return;
    }
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    for (const p of mask) {
      if (p.x < minX) minX = p.x;
      if (p.y < minY) minY = p.y;
      if (p.x > maxX) maxX = p.x;
      if (p.y > maxY) maxY = p.y;
    }
    selection.clipW = maxX - minX + 1;
    selection.clipH = maxY - minY + 1;
    const rel: Coord[] = [];
    for (const p of mask) {
      if (colorAt(p.x, p.y) !== 0) rel.push({ x: p.x - minX, y: p.y - minY });
    }
    selection.clipMask = rel;
  }

  /**
   * Top-left for a paste that centres the clipboard on the cursor, or null to
   * fall back to the canvas centre — when the cursor is off-canvas or the
   * centred content would overflow an edge.
   */
  function computePasteTopLeft(): Coord | null {
    const w = doc.info?.width ?? 0;
    const h = doc.info?.height ?? 0;
    const cw = selection.clipW;
    const ch = selection.clipH;
    if (w === 0 || h === 0 || cw === 0 || ch === 0) return null;
    const m = lastPointer ? mapPointerToCoord(lastPointer.clientX, lastPointer.clientY, toolView()) : null;
    if (!m) return null;
    const tlx = m.x - Math.floor(cw / 2);
    const tly = m.y - Math.floor(ch / 2);
    if (tlx < 0 || tly < 0 || tlx + cw > w || tly + ch > h) return null;
    return { x: tlx, y: tly };
  }

  /**
   * Paste the clipboard immediately at the cursor (centred), or the canvas
   * centre when off-canvas/overflowing, then make the pasted content the active
   * selection and switch to the move tool so it can be repositioned before being
   * confirmed (Enter / click outside).
   */
  function pasteAtCursor(): void {
    const w = doc.info?.width ?? 0;
    const h = doc.info?.height ?? 0;
    const layerId = activeLayerId();
    const at = computePasteTopLeft();
    submitCommand({ type: 'paste', at, layer_id: layerId, layer_name: null }).catch(console.error);

    const cw = selection.clipW;
    const ch = selection.clipH;
    // Mirror the backend's at:null centring so the reselect matches the paste.
    const tl = at ?? {
      x: Math.floor(Math.max(0, w - cw) / 2),
      y: Math.floor(Math.max(0, h - ch) / 2),
    };
    const footprint = selection.clipMask
      .map((r) => ({ x: tl.x + r.x, y: tl.y + r.y }))
      .filter((p) => p.x >= 0 && p.y >= 0 && p.x < w && p.y < h);
    if (footprint.length === 0) return;
    selection.mask = footprint;
    selection.active = true;
    submitCommand({ type: 'select_mask', layer_id: layerId, layer_name: null, pixels: footprint }).catch(console.error);
    view.activeTool = 'move';
  }

  /** Move the selection (content + mask) one pixel via the backend, then mirror it. */
  function nudgeSelection(key: string): void {
    const dx = key === 'ArrowLeft' ? -1 : key === 'ArrowRight' ? 1 : 0;
    const dy = key === 'ArrowUp' ? -1 : key === 'ArrowDown' ? 1 : 0;
    submitCommand({ type: 'move_selection', dx, dy }).catch(console.error);
    const w = doc.info?.width ?? 0;
    const h = doc.info?.height ?? 0;
    // Mirror the backend (apply_move_selection): the moved selection hugs only
    // its lifted CONTENT — the transparent cells of a rectangular selection are
    // dropped, so nudging over another element can't re-absorb it on the next
    // move. No full-mask fallback: empty content → empty mask, exactly matching
    // the backend's Some(empty) result. This is the keyboard twin of the
    // move-gesture commit path, which translates g.ghost the same way.
    const cel = activeCel();
    const content = cel ? liftSelection(cel.buf, selection.mask).cells : [];
    selection.mask = content
      .map((p) => ({ x: p.x + dx, y: p.y + dy }))
      .filter((p) => p.x >= 0 && p.y >= 0 && p.x < w && p.y < h);
  }

  // ---------------------------------------------------------------------------
  // Selection move (drag) — handled by the shell, like pan.
  // ---------------------------------------------------------------------------

  /** The active-layer cel (id, frame, RGBA buffer) for the move-tool lift. */
  function activeCel(): { layerId: string; frameIndex: number; buf: Uint8Array } | null {
    const info = doc.info;
    if (!info) return null;
    const layer = doc.layers.find((l) => l.z_order === info.active_layer);
    if (!layer) return null;
    const buf = pixelCache.cels.get(celKey(layer.id, info.active_frame));
    if (!buf) return null;
    return { layerId: layer.id, frameIndex: info.active_frame, buf };
  }

  /**
   * Move-tool pointer-down. With no active selection, the whole current layer
   * becomes the implicit target (select it, then drag). With a selection, a
   * press inside starts a drag; a press outside confirms/clears it.
   * Starting a drag lifts the content — the source pixels are cleared on the
   * renderer for a live emptied-source preview and their colours captured for
   * the floating ghost. The actual pixels move on release (one undo step).
   */
  function handleMoveDown(e: PointerEvent): void {
    const at = mapPointerToCanvas(e.clientX, e.clientY, toolView());
    if (!selection.active) {
      if (!selectWholeLayer()) return;
    } else if (!(maskSet?.has(`${at.x},${at.y}`) ?? false)) {
      deselect();
      return;
    }
    const cel = activeCel();
    if (!cel) return;
    const source = selection.mask.map((p) => ({ x: p.x, y: p.y }));
    const { cells: ghost, temp } = liftSelection(cel.buf, source);
    moveGesture = {
      startX: at.x, startY: at.y, dx: 0, dy: 0,
      dragging: true, committing: false,
      source, ghost,
      cel: { layerId: cel.layerId, frameIndex: cel.frameIndex },
    };
    renderer?.uploadCels([{ layerId: cel.layerId, frameIndex: cel.frameIndex, data: temp }]);
    renderer?.render();
  }

  /** Update the live drag offset (pixel-precise via the zoom-aware mapping). */
  function updateMoveDrag(e: PointerEvent): void {
    if (!moveGesture) return;
    const at = mapPointerToCanvas(e.clientX, e.clientY, toolView());
    moveGesture = { ...moveGesture, dx: at.x - moveGesture.startX, dy: at.y - moveGesture.startY };
  }

  /** Commit the drag: one move_selection for the net offset, mirror the mask. */
  function commitMoveDrag(): void {
    const g = moveGesture;
    if (!g) return;
    if (g.dx === 0 && g.dy === 0) {
      restoreMoveSource();
      moveGesture = null;
      return;
    }
    const { dx, dy } = g;
    const w = doc.info?.width ?? 0;
    const h = doc.info?.height ?? 0;
    submitCommand({ type: 'move_selection', dx, dy }).catch((err) => {
      console.error(err);
      restoreMoveSource();
      moveGesture = null;
    });
    // Mirror the backend: the moved selection hugs the lifted CONTENT (the ghost
    // cells), not the full source rectangle — so a rectangular selection dragged
    // over another element does not re-absorb it on the next move.
    selection.mask = g.ghost
      .map((c) => ({ x: c.x + dx, y: c.y + dy }))
      .filter((p) => p.x >= 0 && p.y >= 0 && p.x < w && p.y < h);
    // Hold the ghost + emptied source until the backend repaint lands.
    moveGesture = { ...g, dragging: false, committing: true };
  }

  /** Abort the drag, restoring the lifted source pixels on the renderer. */
  function cancelMoveDrag(): void {
    restoreMoveSource();
    moveGesture = null;
  }

  /** Re-upload the active cel's true pixels, undoing the live source-clear. */
  function restoreMoveSource(): void {
    restoreCel(moveGesture?.cel);
  }

  // ---------------------------------------------------------------------------
  // Selection transform (flip / rotate / scale) — handled by the shell.
  // ---------------------------------------------------------------------------

  /**
   * Lift the selection content: capture non-transparent colours as ghost cells
   * and return a copy of the cel buffer with those source pixels cleared (for the
   * live emptied-source preview). Shared by the move and transform gestures.
   */
  function liftSelection(buf: Uint8Array, mask: Coord[]): { cells: ColoredCell[]; temp: Uint8Array } {
    const w = doc.info?.width ?? 0;
    const cells: ColoredCell[] = [];
    const temp = new Uint8Array(buf);
    for (const p of mask) {
      const idx = (p.y * w + p.x) * 4;
      const r = temp[idx], g = temp[idx + 1], b = temp[idx + 2], a = temp[idx + 3];
      if (r !== 0 || g !== 0 || b !== 0 || a !== 0) {
        cells.push({ x: p.x, y: p.y, css: `rgba(${r}, ${g}, ${b}, ${a / 255})` });
      }
      temp[idx] = 0; temp[idx + 1] = 0; temp[idx + 2] = 0; temp[idx + 3] = 0;
    }
    return { cells, temp };
  }

  /** Re-upload a cel's true pixels, undoing a live source-clear lift. */
  function restoreCel(cel: { layerId: string; frameIndex: number } | null | undefined): void {
    if (!cel) return;
    const buf = pixelCache.cels.get(celKey(cel.layerId, cel.frameIndex));
    if (!buf) return;
    renderer?.uploadCels([{ layerId: cel.layerId, frameIndex: cel.frameIndex, data: buf }]);
    renderer?.render();
  }

  /** Apply a flip / rotate to the active selection; commits any pending scale session first. */
  function applyTransformOp(op: TransformOp): void {
    if (scaleSession) commitScaleSession();
    if (!selection.active && !selectWholeLayer()) return;
    if (selection.mask.length === 0) return;
    const w = doc.info?.width ?? 0;
    const h = doc.info?.height ?? 0;
    submitCommand(transformSelectionCmd(op)).catch(console.error);
    selection.mask = transformMask(selection.mask, op, w, h);
  }

  /**
   * Scale via the panel: start (or update) a non-destructive floating session sized
   * `width`×`height`, anchored at the selection's top-left. Confirm with Enter, by
   * clicking away on the canvas, or by switching tools.
   */
  function applySelectionScale(width: number, height: number): void {
    if (scaleSession) {
      const b = scaleSession.origBounds;
      const w2 = integerSnap ? snapToIntegerFactor(b.w, width) : width;
      const h2 = integerSnap ? snapToIntegerFactor(b.h, height) : height;
      scaleSession = {
        ...scaleSession,
        origin: { x: b.minX, y: b.minY }, w: w2, h: h2,
        dragging: false, handle: null,
      };
      return;
    }
    if (!selection.active && !selectWholeLayer()) return;
    const b = selBounds;
    if (!b) return;
    const cel = activeCel();
    if (!cel) return;
    const w2 = integerSnap ? snapToIntegerFactor(b.w, width) : width;
    const h2 = integerSnap ? snapToIntegerFactor(b.h, height) : height;
    const origMask = selection.mask.map((p) => ({ x: p.x, y: p.y }));
    const { cells: origCells, temp } = liftSelection(cel.buf, origMask);
    scaleSession = {
      cel: { layerId: cel.layerId, frameIndex: cel.frameIndex },
      origMask, origBounds: b, origCells,
      origin: { x: b.minX, y: b.minY }, w: w2, h: h2,
      dragging: false, handle: null, committing: false,
    };
    renderer?.uploadCels([{ layerId: cel.layerId, frameIndex: cel.frameIndex, data: temp }]);
    renderer?.render();
  }

  /** Continuous (unfloored) grid coordinate of a client pointer position. */
  function pointerToGridFloat(clientX: number, clientY: number): { gx: number; gy: number } {
    const rect = canvas?.getBoundingClientRect() ?? { left: 0, top: 0 };
    return {
      gx: (clientX - rect.left - view.panX) / view.zoom,
      gy: (clientY - rect.top - view.panY) / view.zoom,
    };
  }

  /** The current floating session rectangle as a Bounds (for handles + resize basis). */
  function sessionRect(s: { origin: Coord; w: number; h: number }): Bounds {
    return { minX: s.origin.x, minY: s.origin.y, maxX: s.origin.x + s.w - 1, maxY: s.origin.y + s.h - 1, w: s.w, h: s.h };
  }

  /**
   * Transform-tool pointer-down: grab a bbox handle to (re)start a scale drag. The
   * original content is lifted ONCE per session; re-grabbing keeps resampling from
   * it, so repeated resizes never compound. A press away from any handle confirms a
   * floating session.
   */
  function handleTransformDown(e: PointerEvent): void {
    if (scaleSession?.committing) return;
    const { gx, gy } = pointerToGridFloat(e.clientX, e.clientY);
    const tol = Math.max(0.5, 8 / view.zoom);
    if (scaleSession) {
      const handle = hitTestHandle(selectionHandles(sessionRect(scaleSession)), gx, gy, tol);
      if (handle) {
        scaleSession = { ...scaleSession, handle, dragging: true };
      } else {
        commitScaleSession();
      }
      return;
    }
    const b = selBounds;
    if (!b) return;
    const handle = hitTestHandle(selectionHandles(b), gx, gy, tol);
    if (!handle) return;
    const cel = activeCel();
    if (!cel) return;
    const origMask = selection.mask.map((p) => ({ x: p.x, y: p.y }));
    const { cells: origCells, temp } = liftSelection(cel.buf, origMask);
    scaleSession = {
      cel: { layerId: cel.layerId, frameIndex: cel.frameIndex },
      origMask, origBounds: b, origCells,
      origin: { x: b.minX, y: b.minY }, w: b.w, h: b.h,
      dragging: true, handle, committing: false,
    };
    renderer?.uploadCels([{ layerId: cel.layerId, frameIndex: cel.frameIndex, data: temp }]);
    renderer?.render();
  }

  /** Update the live scale rectangle from the dragged handle + clamped cursor. */
  function updateScaleDrag(e: PointerEvent): void {
    const s = scaleSession;
    if (!s || !s.handle) return;
    const w = doc.info?.width ?? 0;
    const h = doc.info?.height ?? 0;
    const { gx, gy } = pointerToGridFloat(e.clientX, e.clientY);
    const cgx = Math.max(0, Math.min(w, gx));
    const cgy = Math.max(0, Math.min(h, gy));
    const r = resizeFromHandle(s.handle, sessionRect(s), cgx, cgy, {
      lockAspect: e.shiftKey,
      snapInteger: integerSnap,
      origW: s.origBounds.w,
      origH: s.origBounds.h,
    });
    scaleSession = { ...s, origin: r.origin, w: r.width, h: r.height };
  }

  /** End the drag but keep the session floating (non-destructive — nothing baked yet). */
  function endScaleDrag(): void {
    if (!scaleSession) return;
    scaleSession = { ...scaleSession, dragging: false, handle: null };
  }

  /**
   * Confirm the floating scale: bake ONE `scale_selection` resampling the pristine
   * original to the final rect. A rect equal to the original is a no-op → cancel, so
   * a round-trip back to the original size restores the original pixels exactly.
   */
  function commitScaleSession(): void {
    const s = scaleSession;
    if (!s || s.committing) return;
    const b = s.origBounds;
    if (s.origin.x === b.minX && s.origin.y === b.minY && s.w === b.w && s.h === b.h) {
      cancelScaleSession();
      return;
    }
    const w = doc.info?.width ?? 0;
    const h = doc.info?.height ?? 0;
    submitCommand(scaleSelectionCmd(s.origin, s.w, s.h)).catch((err) => {
      console.error(err);
      restoreCel(s.cel);
      scaleSession = null;
    });
    selection.mask = scaleMask(s.origMask, s.origin, s.w, s.h, w, h);
    scaleSession = { ...s, dragging: false, handle: null, committing: true };
  }

  /** Discard the floating session, restoring the lifted source pixels untouched. */
  function cancelScaleSession(): void {
    restoreCel(scaleSession?.cel);
    scaleSession = null;
  }

  // ---------------------------------------------------------------------------
  // Panel callbacks → IPC
  // ---------------------------------------------------------------------------

  /** Route any Command from any panel through IPC. */
  function onCommand(cmd: Command): void {
    submitCommand(cmd).catch(console.error);
  }

  // LayersPanel special callbacks (visibility/lock/group aren't Commands from the panel)
  function onVisibilityToggle(layerId: string, visible: boolean): void {
    submitCommand({ type: 'set_layer_visible', layer_id: layerId, layer_name: null, visible }).catch(console.error);
  }

  function onLockToggle(layerId: string, locked: boolean): void {
    submitCommand({ type: 'set_layer_locked', layer_id: layerId, layer_name: null, locked }).catch(console.error);
  }

  function onAssignGroup(layerId: string, groupId: string | null): void {
    submitCommand({ type: 'set_layer_group', layer_id: layerId, layer_name: null, group_id: groupId }).catch(console.error);
  }

  // Layers panel header actions (relocated into the shared DockPanel header)
  function addLayer(): void {
    onCommand(buildNewLayerCmd({ above: activeLayerZOrder }));
  }

  function addGroup(): void {
    onCommand(buildNewLayerCmd({ name: 'Group' }));
  }

  function flattenAll(): void {
    const ordered = sortedAsc(doc.layers);
    for (let i = ordered.length - 1; i > 0; i--) {
      onCommand(buildMergeLayerCmd(ordered[i].id));
    }
  }

  // Timeline playback → renderer
  function onPlayback(intent: PlaybackIntent): void {
    if (!renderer) return;
    if (intent.action === 'play') {
      renderer.setLoop(intent.loop);
      renderer.setSpeed(intent.speed);
      renderer.play(doc.frames, null, (frameIndex) => {
        if (doc.info) doc.info.active_frame = frameIndex;
      });
    } else {
      renderer.pause();
      if (intent.action === 'stop' && doc.info) {
        doc.info.active_frame = 0;
        submitCommand({ type: 'set_active_frame', index: 0 }).catch(console.error);
      }
    }
  }

  // Timeline onion skin → view store + renderer
  function onOnionChange(settings: OnionSettings): void {
    view.onion = settings;
    // $effect will sync the renderer
  }

  // PalettePanel file intents (import/export palette)
  async function onFileIntent(intent: FileIntent): Promise<void> {
    if (intent.kind === 'import_palette') {
      const path = await pickImportPalettePath(intent.format);
      if (!path) return;
      importPalette(intent.format, path).catch(console.error);
    } else {
      const path = await pickExportPalettePath(intent.format, doc.info?.name ?? 'palette');
      if (!path) return;
      exportPalette(intent.format, path).catch(console.error);
    }
  }

  // PalettePanel: build a palette from the colors used across all document cels.
  function onExtractPalette(): void {
    const colors = extractPaletteColors(pixelCache.cels.values());
    if (colors.length === 0) return;
    onCommand(buildSetPaletteCmd(safePalette, colors));
  }

  // Governance
  function onToggleServer(): void {
    mcpSetEnabled(!governance.serverEnabled)
      .then((s) => {
        governance.serverEnabled = s.enabled;
        governance.serverPort    = s.port;
        governance.serverUrl     = s.url;
        if (s.token) governance.serverToken = s.token;
      })
      .catch(console.error);
  }

  function onSetToken(token: string): void {
    setMcpToken(token).then(() => { governance.serverToken = token; }).catch(console.error);
  }

  function onRegenerateToken(): void {
    regenerateMcpToken().then((t) => { governance.serverToken = t; }).catch(console.error);
  }

  function onConsent(mode: import('$lib/contract').Mode): void {
    if (!governance.pendingConsent) return;
    consentGrant(mode, governance.pendingConsent.client_id)
      .then(() => { governance.currentMode = mode; governance.pendingConsent = null; })
      .catch(console.error);
  }

  function onDeny(): void {
    if (!governance.pendingConsent) return;
    consentDeny(governance.pendingConsent.client_id)
      .then(() => { governance.pendingConsent = null; })
      .catch(console.error);
  }

  function onRevoke(): void {
    consentRevoke()
      .then(() => { governance.currentMode = null; })
      .catch(console.error);
  }

  function onEscalate(): void {
    consentEscalate()
      .then(() => { governance.currentMode = 'rw'; })
      .catch(console.error);
  }

  function onPanic(): void {
    panicStop()
      .then(() => { governance.currentMode = null; governance.pendingConsent = null; })
      .catch(console.error);
  }

  function onSettingsChange(s: GovernanceSettings): void {
    governance.settings = s;
    settingsSet(s).catch(console.error);
  }

  function onTextOnlyChange(enabled: boolean): void {
    governance.textOnly = enabled;
  }

  function onAckPrivacy(): void {
    ackPrivacy()
      .then(() => { governance.privacyAcked = true; })
      .catch(console.error);
  }

  // Derived: active layer z_order for panels
  const activeLayerZOrder = $derived(doc.info?.active_layer ?? null);

  // Derived: safe palette for components that require a non-null palette
  const safePalette = $derived(
    doc.palette ?? { id: '', name: 'Default', indexed: false, colors: [[0, 0, 0, 255]] as [number, number, number, number][] }
  );

  // ---------------------------------------------------------------------------
  // App-shell chrome: menu bar, status bar, document lifecycle
  // ---------------------------------------------------------------------------

  /** New-Sprite dialog visibility. */
  let showNewDialog = $state(false);

  const ZOOM_MIN = 0.5;
  const ZOOM_MAX = 64;
  const clampZoom = (z: number): number => Math.max(ZOOM_MIN, Math.min(ZOOM_MAX, z));

  function zoomIn():    void { view.zoom = clampZoom(view.zoom * 1.25); }
  function zoomOut():   void { view.zoom = clampZoom(view.zoom / 1.25); }
  function zoomReset(): void { view.zoom = 1; }
  function zoomFit():   void {
    if (!canvas || !doc.info) return;
    const fit = fitView(doc.info.width, doc.info.height, canvas.clientWidth, canvas.clientHeight);
    view.zoom = fit.zoom; view.panX = fit.panX; view.panY = fit.panY;
  }

  function doUndo(): void { submitCommand({ type: 'undo' }).catch(console.error); }
  function doRedo(): void { submitCommand({ type: 'redo' }).catch(console.error); }

  function toggleOnion():      void { view.onion = { ...view.onion, enabled: !view.onion.enabled }; }
  function toggleAiControls(): void { showGovernance = !showGovernance; }

  /** Reload document metadata + cels from the backend, then remount the renderer. */
  async function reloadDocument(): Promise<void> {
    await refreshDocument();
    await initRenderer();
  }

  function createDocument(width: number, height: number, mode: ColorMode): void {
    showNewDialog = false;
    newDocument(width, height, mode).then(reloadDocument).catch(console.error);
  }

  async function fileOpen(): Promise<void> {
    const path = await pickOpenDocumentPath();
    if (!path) return;
    openDocument(path).then(reloadDocument).catch(console.error);
  }
  function fileSave():   void { saveDocument().catch(console.error); }
  async function fileSaveAs(): Promise<void> {
    const path = await pickSaveDocumentPath(doc.info?.name ?? 'untitled');
    if (!path) return;
    saveDocumentAs(path).catch(console.error);
  }
  async function fileImportPng(): Promise<void> {
    const path = await pickImportPngPath();
    if (!path) return;
    importPng(path).then(reloadDocument).catch(console.error);
  }
  async function fileImportImageLayer(): Promise<void> {
    const path = await pickImportImageLayerPath();
    if (!path) return;
    importImageLayer(path).then(reloadDocument).catch(console.error);
  }
  async function fileExportPng(): Promise<void> {
    const path = await pickExportImagePath('png', doc.info?.name ?? 'export');
    if (!path) return;
    exportImage({ path, format: 'png' }).catch(console.error);
  }
  function showAbout(): void {
    window.alert('Drawkov 0.1.0\nLocal pixel-art editor with a built-in MCP server.');
  }

  /** Top menu structure — every item maps to a real, wired action. */
  const menus: MenuGroup[] = [
    { label: 'File', items: [
      { label: 'New…',        shortcut: 'Ctrl+N', onClick: () => { showNewDialog = true; }, separatorAfter: true },
      { label: 'Open…',       onClick: fileOpen },
      { label: 'Save',        shortcut: 'Ctrl+S', onClick: fileSave },
      { label: 'Save As…',    onClick: fileSaveAs, separatorAfter: true },
      { label: 'Import PNG…', onClick: fileImportPng },
      { label: 'Import as Layer…', onClick: fileImportImageLayer },
      { label: 'Export PNG…', onClick: fileExportPng },
    ] },
    { label: 'Edit', items: [
      { label: 'Undo', shortcut: 'Ctrl+Z', onClick: doUndo },
      { label: 'Redo', shortcut: 'Ctrl+Y', onClick: doRedo, separatorAfter: true },
      { label: 'Keyboard Shortcuts…', onClick: () => { showShortcuts = true; } },
    ] },
    { label: 'View', items: [
      { label: 'Zoom In',          shortcut: '+',    onClick: zoomIn },
      { label: 'Zoom Out',         shortcut: '-',    onClick: zoomOut },
      { label: 'Reset Zoom',       shortcut: '100%', onClick: zoomReset },
      { label: 'Fit to Window',    onClick: zoomFit, separatorAfter: true },
      { label: 'Toggle Onion Skin',  onClick: toggleOnion },
      { label: 'Toggle AI Controls', onClick: toggleAiControls },
    ] },
    { label: 'Help', items: [
      { label: 'About Drawkov', onClick: showAbout },
    ] },
  ];

  // --- Status-bar derived data ----------------------------------------------
  const activeToolLabel = $derived(TOOLS.find((t) => t.name === view.activeTool)?.label ?? view.activeTool);

  const cursorCoord = $derived.by(() => {
    if (!lastPointer || !doc.info) return null;
    const at = mapPointerToCoord(lastPointer.clientX, lastPointer.clientY, toolView());
    if (!at) return null;
    if (at.x < 0 || at.y < 0 || at.x >= doc.info.width || at.y >= doc.info.height) return null;
    return { x: at.x, y: at.y };
  });

  const docTitle = $derived(doc.info?.name && doc.info.name.length > 0 ? doc.info.name : 'Untitled');
  const docSubtitle = $derived(
    doc.info ? `${doc.info.width} × ${doc.info.height} · ${doc.info.color_mode.toUpperCase()}` : '',
  );
</script>

<svelte:window onkeydown={onKeyDown} />

<!-- Privacy notice overlay (shown until the user acknowledges) -->
{#if !governance.privacyAcked}
  <div class="privacy-overlay" role="dialog" aria-label="Privacy notice">
    <PrivacyNotice text_only={governance.textOnly} {onTextOnlyChange} />
    <button class="ack-btn" onclick={onAckPrivacy}>I Understand</button>
  </div>
{/if}

<!-- Consent dialog (floating modal, shown when a client requests access) -->
<ConsentDialog
  request={governance.pendingConsent}
  current_mode={governance.currentMode}
  {onConsent}
  {onDeny}
  {onRevoke}
  {onEscalate}
/>

<!-- New-sprite dialog (modal) -->
<NewSpriteDialog open={showNewDialog} onCreate={createDocument} onCancel={() => { showNewDialog = false; }} />

<!-- Keyboard-shortcuts configuration dialog (modal) -->
<KeyboardShortcutsDialog
  open={showShortcuts}
  bindings={governance.settings.keybindings ?? {}}
  onSave={(b) => { showShortcuts = false; onSettingsChange({ ...governance.settings, keybindings: b }); }}
  onCancel={() => { showShortcuts = false; }}
/>

<!-- AI Controls (governance) modal -->
{#if showGovernance}
  <div class="ai-controls-overlay" role="dialog" aria-modal="true" aria-label="AI Controls">
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="ai-controls-backdrop" onclick={() => { showGovernance = false; }}></div>
    <section class="ai-controls-modal" data-testid="governance-panel">
      <header class="ai-controls-head">
        <h2>AI Controls</h2>
        <button class="ai-controls-close" aria-label="Close AI Controls" onclick={() => { showGovernance = false; }}>×</button>
      </header>
      <div class="ai-controls-body">
        <ServerPanel
          server_enabled={governance.serverEnabled}
          token={governance.serverToken}
          url={governance.serverUrl}
          {onToggleServer}
          {onSetToken}
          {onRegenerateToken}
        />
        <AuditViewer
          entries={governance.auditEntries}
          {onPanic}
        />
        <SettingsPanel
          settings={governance.settings}
          {onSettingsChange}
        />
        <PrivacyNotice
          text_only={governance.textOnly}
          {onTextOnlyChange}
        />
      </div>
    </section>
  </div>
{/if}

<div class="app-shell">
  <MenuBar
    {menus}
    title={docTitle}
    subtitle={docSubtitle}
    zoom={view.zoom}
    onUndo={doUndo}
    onRedo={doRedo}
    onZoomOut={zoomOut}
    onZoomIn={zoomIn}
    onZoomReset={zoomReset}
    serverEnabled={governance.serverEnabled}
    onToggleServer={onToggleServer}
    onOpenAiControls={toggleAiControls}
  />
<!-- Main editor layout -->
<div class="editor" data-testid="editor">
  <!-- Left: tool sidebar -->
  <aside class="sidebar-left" data-testid="sidebar-left">
    <Toolbar activeTool={view.activeTool} onToolChange={selectTool} />
    {#if view.activeTool === 'transform'}
      <TransformPanel
        active={selection.active || scaleSession !== null}
        width={transformSize.w}
        height={transformSize.h}
        onTransform={applyTransformOp}
        onScale={applySelectionScale}
        integerSnap={integerSnap}
        onIntegerSnapChange={(v) => { integerSnap = v; }}
      />
    {:else}
      <BrushSettings activeTool={view.activeTool} settings={view.brush} onSettingsChange={(s) => { view.brush = s; }} />
    {/if}
  </aside>

  <!-- Centre: canvas -->
  <main class="canvas-area" data-testid="canvas-area">
    <canvas
      bind:this={canvas}
      class="draw-canvas"
      class:cursor-hidden={(view.activeTool === 'pencil' || view.activeTool === 'eraser') && !panState && cursorCoord !== null}
      class:cursor-grab={view.activeTool === 'pan' && !panState}
      class:cursor-grabbing={panState !== null || (moveGesture?.dragging ?? false)}
      class:cursor-move={view.activeTool === 'move' && !panState && !moveGesture?.dragging}
      data-testid="draw-canvas"
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointerleave={onPointerLeave}
      onwheel={onCanvasWheel}
    ></canvas>
    <canvas
      bind:this={overlay}
      class="overlay-canvas"
      data-testid="overlay-canvas"
    ></canvas>
  </main>

  <!-- Right: layers + palette -->
  <aside class="sidebar-right" data-testid="sidebar-right">
    <div class="dock-slot" data-panel="layers" class:filler={fillerPanel() === 'layers'} style="flex: {panelFlex('layers')}">
      <DockPanel title="Layers" bind:collapsed={layout.collapsed.layers} onToggle={persistLayout}>
        {#snippet actions()}
          <button class="dock-btn" onclick={addLayer} title="New layer" aria-label="Add new layer">+ Layer</button>
          <button class="dock-btn" onclick={addGroup} title="New group folder" aria-label="Add new group">📁 Group</button>
          <button class="dock-btn danger" onclick={flattenAll} disabled={doc.layers.length <= 1} title="Flatten all layers" aria-label="Flatten all layers">⊞ Flatten</button>
        {/snippet}
        <LayersPanel
          layers={doc.layers}
          activeLayer={activeLayerZOrder}
          {onCommand}
          {onVisibilityToggle}
          {onLockToggle}
          {onAssignGroup}
        />
      </DockPanel>
    </div>
    {#if hasHandle('layers')}<DockResizer panel="layers" />{/if}

    <div class="dock-slot" data-panel="color" class:filler={fillerPanel() === 'color'} style="flex: {panelFlex('color')}">
      <DockPanel title="Color" bind:collapsed={layout.collapsed.color} onToggle={persistLayout}>
        <ColorPicker
          color={view.activeColor}
          colorMode={doc.info?.color_mode ?? 'rgba'}
          palette={doc.palette ?? undefined}
          onColorPick={(color) => { view.activeColor = color; }}
        />
      </DockPanel>
    </div>
    {#if hasHandle('color')}<DockResizer panel="color" />{/if}

    <div class="dock-slot" data-panel="palette" class:filler={fillerPanel() === 'palette'} style="flex: {panelFlex('palette')}">
      <DockPanel title="Palette" bind:collapsed={layout.collapsed.palette} onToggle={persistLayout}>
        <PalettePanel
          palette={safePalette}
          colorMode={doc.info?.color_mode ?? 'rgba'}
          activeColor={view.activeColor}
          {onCommand}
          {onFileIntent}
          {onExtractPalette}
          onColorPick={(color) => { view.activeColor = color; }}
        />
      </DockPanel>
    </div>
  </aside>
</div>

<!-- Bottom: timeline -->
<div class="timeline-bar" data-testid="timeline-bar">
  <Timeline
    frames={doc.frames}
    tags={doc.tags}
    activeFrame={doc.info?.active_frame ?? 0}
    onionSettings={view.onion}
    activeLayer={activeLayerZOrder ?? 0}
    {onCommand}
    {onPlayback}
    {onOnionChange}
  />
</div>
<StatusBar
  tool={activeToolLabel}
  cursor={cursorCoord}
  docWidth={doc.info?.width ?? 0}
  docHeight={doc.info?.height ?? 0}
  zoom={view.zoom}
  colorMode={doc.info?.color_mode ?? 'rgba'}
  frames={doc.frames.length}
  layers={doc.layers.length}
/>
</div>

<style>
  :global(html, body, #app) {
    height: 100%;
    overflow: hidden;
  }

  .app-shell {
    display: flex;
    flex-direction: column;
    height: 100dvh;
    overflow: hidden;
  }

  .editor {
    display: flex;
    flex-direction: row;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  .sidebar-left {
    display: flex;
    flex-direction: column;
    width: 100px;
    flex-shrink: 0;
    background: var(--panel-bg, #1a1a1a);
    border-right: 1px solid var(--border, #333);
    overflow-y: auto;
  }

  .canvas-area {
    flex: 1;
    position: relative;
    overflow: hidden;
    background: var(--bg-canvas, #15151a);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .draw-canvas {
    display: block;
    cursor: crosshair;
    touch-action: none;
    width: 100%;
    height: 100%;
    image-rendering: pixelated;
  }

  .draw-canvas.cursor-hidden {
    cursor: none;
  }

  .draw-canvas.cursor-grab {
    cursor: grab;
  }

  .draw-canvas.cursor-grabbing {
    cursor: grabbing;
  }

  .draw-canvas.cursor-move {
    cursor: move;
  }

  .overlay-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    image-rendering: pixelated;
  }

  .sidebar-right {
    display: flex;
    flex-direction: column;
    width: 236px;
    flex-shrink: 0;
    background: var(--panel-bg, #1a1a1a);
    border-left: 1px solid var(--border, #333);
    overflow: hidden;
  }

  /* One resizable dock slot. Height is driven by the flex shorthand set inline
     from the layout store; the filler slot flex-grows to fill the sidebar. */
  .dock-slot {
    min-height: 0;
    overflow: hidden;
  }
  .dock-slot.filler { min-height: 96px; }
  .dock-slot :global(.layers-panel) { width: 100%; }

  .dock-btn {
    background: var(--btn-bg, #36363d);
    border: 1px solid var(--border-soft, #3b3b44);
    color: var(--text, #d2d2d7);
    padding: 1px 6px;
    font-size: 10px;
    cursor: pointer;
    border-radius: 3px;
    white-space: nowrap;
  }
  .dock-btn:hover:not(:disabled) { background: var(--btn-hover, #3a3a3a); }
  .dock-btn:disabled { opacity: 0.4; cursor: default; }
  .dock-btn.danger { color: var(--text-muted, #aaa); }
  .dock-btn.danger:hover:not(:disabled) { color: var(--danger, #ff5555); }

  .ai-controls-overlay {
    position: fixed;
    inset: 0;
    z-index: 900;
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 48px 16px;
    overflow-y: auto;
  }

  .ai-controls-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.6);
  }

  .ai-controls-modal {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    width: 420px;
    max-width: 100%;
    max-height: calc(100dvh - 96px);
    background: var(--panel-bg-2, #2e2e34);
    border: 1px solid var(--border, #141417);
    border-radius: 8px;
    box-shadow: 0 18px 48px rgba(0, 0, 0, 0.55);
    overflow: hidden;
  }

  .ai-controls-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 16px;
    border-bottom: 1px solid var(--border, #141417);
    background: linear-gradient(var(--header-bg-2, #3a3a42), var(--header-bg, #323239));
  }

  .ai-controls-head h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text, #d2d2d7);
  }

  .ai-controls-close {
    width: 26px;
    height: 26px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: none;
    border: none;
    border-radius: 4px;
    color: var(--text-muted, #8a8a93);
    font-size: 20px;
    line-height: 1;
    cursor: pointer;
  }
  .ai-controls-close:hover { background: var(--btn-hover, #43434c); color: var(--text, #d2d2d7); }

  .ai-controls-body {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    overflow-y: auto;
  }

  .timeline-bar {
    flex-shrink: 0;
    border-top: 1px solid var(--border, #333);
    background: var(--panel-bg, #1e1e1e);
  }

  .privacy-overlay {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.8);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    z-index: 1000;
    padding: 24px;
  }

  .ack-btn {
    margin-top: 16px;
    padding: 8px 24px;
    background: #2a6496;
    color: #fff;
    border: none;
    border-radius: 4px;
    font-size: 14px;
    cursor: pointer;
  }

  .ack-btn:hover {
    background: #3a74a6;
  }
</style>
