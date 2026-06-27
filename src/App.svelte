<script lang="ts">
  import { onMount, onDestroy } from 'svelte';

  // --- Panels ----------------------------------------------------------------
  import Toolbar       from '$lib/panels/tools/Toolbar.svelte';
  import BrushSettings from '$lib/panels/tools/BrushSettings.svelte';
  import LayersPanel   from '$lib/panels/layers/LayersPanel.svelte';
  import Timeline      from '$lib/panels/timeline/Timeline.svelte';
  import PalettePanel  from '$lib/panels/palette/PalettePanel.svelte';
  import ColorPicker   from '$lib/panels/palette/ColorPicker.svelte';
  import ServerPanel   from '$lib/panels/governance/ServerPanel.svelte';
  import ConsentDialog from '$lib/panels/governance/ConsentDialog.svelte';
  import AuditViewer   from '$lib/panels/governance/AuditViewer.svelte';
  import SettingsPanel from '$lib/panels/governance/SettingsPanel.svelte';
  import PrivacyNotice from '$lib/panels/governance/PrivacyNotice.svelte';

  // --- Stores ----------------------------------------------------------------
  import { doc }          from '$lib/store/document.svelte.js';
  import { view }         from '$lib/store/view.svelte.js';
  import { governance }   from '$lib/store/governance.svelte.js';
  import { pixelCache, setCel, celKey } from '$lib/store/pixelCache.svelte.js';

  // --- IPC -------------------------------------------------------------------
  import { submitCommand, getServerStatus, settingsGet, settingsSet, panicStop, ackPrivacy, mcpSetEnabled, consentGrant, consentDeny, consentRevoke, consentEscalate, auditQuery, exportImage, importPalette, exportPalette } from '$lib/ipc/commands.js';
  import { registerEventListeners, refreshDocument, loadAllCels } from '$lib/ipc/events.js';

  // --- Renderer ---------------------------------------------------------------
  import { Renderer, DEFAULT_ONION_PARAMS } from '$lib/render/index.js';
  import type { OnionParams, CelUpload } from '$lib/render/index.js';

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
  import type { ToolHandler, ToolCtx, ViewState as ToolViewState } from '$lib/tools/types.js';
  import type { ToolName } from '$lib/tools/registry.js';

  // --- Contract / types ------------------------------------------------------
  import type { Command } from '$lib/contract';
  import type { OnionSettings, PlaybackIntent } from '$lib/panels/timeline/types.js';
  import type { FileIntent } from '$lib/panels/palette/types.js';
  import type { GovernanceSettings } from '$lib/panels/governance/types.js';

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
  };

  // ---------------------------------------------------------------------------
  // Canvas / renderer
  // ---------------------------------------------------------------------------

  let canvas = $state<HTMLCanvasElement | undefined>(undefined);
  let renderer = $state<Renderer | undefined>(undefined);
  let unlisten: (() => void) | undefined;

  /** Governance side-panel visibility toggle. */
  let showGovernance = $state(false);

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

  onMount(async () => {
    // 1. Backend metadata + cel data
    await refreshDocument();

    // 2. Register backend event listeners
    unlisten = await registerEventListeners();

    // 3. Server status + settings
    try {
      const [status, settings] = await Promise.all([getServerStatus(), settingsGet()]);
      governance.serverEnabled = status.enabled;
      governance.serverPort    = status.port;
      governance.serverUrl     = status.url;
      governance.serverToken   = status.token;
      governance.settings      = settings;
    } catch { /* backend may not be ready yet; UI shows defaults */ }

    // 4. Mount renderer
    if (canvas && doc.info) {
      renderer = Renderer.mount(canvas, { docWidth: doc.info.width, docHeight: doc.info.height });

      // Initial cel upload
      await loadAllCels();
      uploadAllCels();

      // Initial state push
      renderer.setLayers(doc.layers);
      renderer.setActiveFrame(doc.info.active_frame);
      renderer.setOnion(onionParams(view.onion));
      renderer.render();
    }
  });

  onDestroy(() => {
    unlisten?.();
    renderer?.dispose();
  });

  // ---------------------------------------------------------------------------
  // Reactive effects: keep the renderer in sync with the stores.
  // ---------------------------------------------------------------------------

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

  // When the pixel cache changes (full reload), re-upload all cels.
  $effect(() => {
    if (!renderer) return;
    // Touch the map to establish the reactive dependency.
    void pixelCache.cels.size;
    uploadAllCels();
    renderer.render();
  });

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

  /** Build the tool context from current store values. */
  function toolCtx(): ToolCtx {
    return {
      view:  toolView(),
      color: view.activeColor,
      layer: doc.info?.active_layer ?? null,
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
    const cmds = toolHandlers[view.activeTool].onPointerDown({ clientX: e.clientX, clientY: e.clientY, buttons: e.buttons }, toolCtx());
    for (const cmd of cmds) submitCommand(cmd).catch(console.error);
  }

  function onPointerMove(e: PointerEvent): void {
    if (e.buttons === 0) return;
    const cmds = toolHandlers[view.activeTool].onPointerMove({ clientX: e.clientX, clientY: e.clientY, buttons: e.buttons }, toolCtx());
    for (const cmd of cmds) submitCommand(cmd).catch(console.error);
  }

  function onPointerUp(e: PointerEvent): void {
    const cmds = toolHandlers[view.activeTool].onPointerUp({ clientX: e.clientX, clientY: e.clientY, buttons: e.buttons }, toolCtx());
    for (const cmd of cmds) submitCommand(cmd).catch(console.error);
  }

  function onCanvasWheel(e: WheelEvent): void {
    e.preventDefault();
    const factor = e.deltaY < 0 ? 1.1 : 1 / 1.1;
    view.zoom = Math.max(0.5, Math.min(64, view.zoom * factor));
  }

  function onKeyDown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      toolHandlers[view.activeTool].cancel();
    } else if (e.ctrlKey && e.key === 'z') {
      submitCommand({ type: 'undo' }).catch(console.error);
    } else if (e.ctrlKey && (e.key === 'y' || (e.shiftKey && e.key === 'z'))) {
      submitCommand({ type: 'redo' }).catch(console.error);
    }
  }

  // ---------------------------------------------------------------------------
  // Panel callbacks → IPC
  // ---------------------------------------------------------------------------

  /** Route any Command from any panel through IPC. */
  function onCommand(cmd: Command): void {
    submitCommand(cmd).catch(console.error);
  }

  // LayersPanel special callbacks (visibility/lock/group aren't Commands from the panel)
  function onVisibilityToggle(zOrder: number, visible: boolean): void {
    submitCommand({ type: 'set_layer_visible', layer: zOrder, visible }).catch(console.error);
  }

  function onLockToggle(zOrder: number, locked: boolean): void {
    submitCommand({ type: 'set_layer_locked', layer: zOrder, locked }).catch(console.error);
  }

  function onAssignGroup(layerZOrder: number, groupId: string | null): void {
    submitCommand({ type: 'set_layer_group', layer: layerZOrder, group_id: groupId }).catch(console.error);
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
  function onFileIntent(intent: FileIntent): void {
    // Phase 4 gap: Tauri plugin-dialog is not installed; file path would come
    // from a native dialog.  Wire the IPC call with a placeholder path for now.
    // Phase 5: replace with `open()`/`save()` from @tauri-apps/plugin-dialog.
    const path = window.prompt(
      intent.kind === 'import_palette'
        ? `Import palette (${intent.format}) — enter file path:`
        : `Export palette (${intent.format}) — enter file path:`,
      '',
    );
    if (!path) return;
    if (intent.kind === 'import_palette') {
      importPalette(intent.format, path).catch(console.error);
    } else {
      exportPalette(intent.format, path).catch(console.error);
    }
  }

  // Governance
  function onToggleServer(): void {
    mcpSetEnabled(!governance.serverEnabled)
      .then(() => getServerStatus())
      .then((s) => {
        governance.serverEnabled = s.enabled;
        governance.serverPort    = s.port;
        governance.serverUrl     = s.url;
        governance.serverToken   = s.token;
      })
      .catch(console.error);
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

<!-- Main editor layout -->
<div class="editor" data-testid="editor">
  <!-- Left: tool sidebar -->
  <aside class="sidebar-left" data-testid="sidebar-left">
    <Toolbar activeTool={view.activeTool} onToolChange={(t) => { view.activeTool = t; }} />
    <BrushSettings settings={view.brush} onSettingsChange={(s) => { view.brush = s; }} />
  </aside>

  <!-- Centre: canvas -->
  <main class="canvas-area" data-testid="canvas-area">
    <canvas
      bind:this={canvas}
      class="draw-canvas"
      data-testid="draw-canvas"
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onwheel={onCanvasWheel}
    ></canvas>
  </main>

  <!-- Right: layers + palette -->
  <aside class="sidebar-right" data-testid="sidebar-right">
    <LayersPanel
      layers={doc.layers}
      activeLayer={activeLayerZOrder}
      {onCommand}
      {onVisibilityToggle}
      {onLockToggle}
      {onAssignGroup}
    />

    <div class="palette-section">
      <PalettePanel
        palette={safePalette}
        colorMode={doc.info?.color_mode ?? 'rgba'}
        {onCommand}
        {onFileIntent}
        onColorPick={(color) => { view.activeColor = color; }}
      />
      <ColorPicker
        color={view.activeColor}
        colorMode={doc.info?.color_mode ?? 'rgba'}
        palette={doc.palette ?? undefined}
        onColorPick={(color) => { view.activeColor = color; }}
      />
    </div>

    <!-- Governance toggle -->
    <button
      class="gov-toggle"
      aria-label="Toggle governance panel"
      aria-pressed={showGovernance}
      onclick={() => { showGovernance = !showGovernance; }}
    >
      AI Controls
    </button>

    {#if showGovernance}
      <section class="governance-panel" data-testid="governance-panel">
        <ServerPanel
          server_enabled={governance.serverEnabled}
          token={governance.serverToken}
          url={governance.serverUrl}
          {onToggleServer}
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
      </section>
    {/if}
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

<style>
  :global(html, body, #app) {
    height: 100%;
    overflow: hidden;
  }

  .editor {
    display: flex;
    flex-direction: row;
    height: calc(100dvh - var(--timeline-h, 160px));
    overflow: hidden;
  }

  .sidebar-left {
    display: flex;
    flex-direction: column;
    width: 56px;
    flex-shrink: 0;
    background: var(--panel-bg, #1a1a1a);
    border-right: 1px solid var(--border, #333);
    overflow-y: auto;
  }

  .canvas-area {
    flex: 1;
    position: relative;
    overflow: hidden;
    background: #111;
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

  .sidebar-right {
    display: flex;
    flex-direction: column;
    width: 220px;
    flex-shrink: 0;
    background: var(--panel-bg, #1a1a1a);
    border-left: 1px solid var(--border, #333);
    overflow-y: auto;
  }

  .palette-section {
    border-top: 1px solid var(--border, #333);
    flex-shrink: 0;
  }

  .gov-toggle {
    margin: 8px;
    padding: 6px 10px;
    background: var(--btn-bg, #2a2a2a);
    border: 1px solid var(--border, #444);
    color: var(--text, #ddd);
    font-size: 11px;
    cursor: pointer;
    border-radius: 3px;
    text-align: left;
    flex-shrink: 0;
  }

  .gov-toggle:hover {
    background: var(--btn-hover, #3a3a3a);
  }

  .governance-panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
    border-top: 1px solid var(--border, #333);
    flex-shrink: 0;
    overflow-y: auto;
    max-height: 40vh;
  }

  .timeline-bar {
    height: var(--timeline-h, 160px);
    flex-shrink: 0;
    border-top: 1px solid var(--border, #333);
    background: var(--panel-bg, #1e1e1e);
    overflow: hidden;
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
