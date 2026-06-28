<script lang="ts">
  interface Props {
    /** Human label of the active tool (e.g. "Pencil"). */
    tool: string;
    /** Document-space cursor coordinate, or null when off-canvas. */
    cursor: { x: number; y: number } | null;
    docWidth: number;
    docHeight: number;
    /** Zoom factor where 1 = 100%. */
    zoom: number;
    colorMode: string;
    frames: number;
    layers: number;
  }

  let { tool, cursor, docWidth, docHeight, zoom, colorMode, frames, layers }: Props = $props();

  const zoomPct = $derived(Math.round(zoom * 100));
</script>

<footer class="statusbar" data-testid="status-bar" aria-label="Status bar">
  <span class="seg tool">{tool}</span>
  <span class="sep"></span>
  <span class="seg coord mono">{cursor ? `${cursor.x} : ${cursor.y}` : '—'}</span>

  <span class="spacer"></span>

  <span class="seg mono">{docWidth} × {docHeight}</span>
  <span class="sep"></span>
  <span class="seg">{colorMode.toUpperCase()}</span>
  <span class="sep"></span>
  <span class="seg mono" title="frames · layers">{frames}f · {layers}L</span>
  <span class="sep"></span>
  <span class="seg zoom mono">{zoomPct}%</span>
</footer>

<style>
  .statusbar {
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--statusbar-h, 22px);
    flex-shrink: 0;
    padding: 0 10px;
    background: var(--statusbar-bg, #1f1f24);
    border-top: 1px solid var(--border, #141417);
    color: var(--text-muted, #8a8a93);
    font-size: 11px;
    user-select: none;
    white-space: nowrap;
  }

  .seg { display: inline-flex; align-items: center; }
  .seg.tool { color: var(--text, #d2d2d7); font-weight: 600; min-width: 64px; }
  .seg.coord { min-width: 70px; color: var(--text, #d2d2d7); }
  .seg.zoom { color: var(--accent, #5293d6); font-weight: 600; min-width: 44px; justify-content: flex-end; }

  .sep {
    width: 1px;
    height: 12px;
    background: var(--border-soft, #3b3b44);
    flex-shrink: 0;
  }

  .spacer { flex: 1; }

  .mono { font-family: var(--font-mono, monospace); }
</style>
