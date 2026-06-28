<script lang="ts">
  import type { MenuItem, MenuGroup } from './types';

  interface Props {
    menus: MenuGroup[];
    /** Document name. */
    title: string;
    /** Secondary line, e.g. "32 × 32 · RGBA". */
    subtitle?: string;
    /** Zoom factor where 1 = 100%. */
    zoom: number;
    onUndo: () => void;
    onRedo: () => void;
    onZoomOut: () => void;
    onZoomIn: () => void;
    onZoomReset: () => void;
    /** Whether the MCP server is currently running (drives the status dot). */
    serverEnabled?: boolean;
    /** Flip the MCP server on/off. */
    onToggleServer?: () => void;
    /** Open the AI Controls modal. */
    onOpenAiControls?: () => void;
  }

  let {
    menus, title, subtitle, zoom,
    onUndo, onRedo, onZoomOut, onZoomIn, onZoomReset,
    serverEnabled = false,
    onToggleServer = () => {},
    onOpenAiControls = () => {},
  }: Props = $props();

  let openIdx = $state<number | null>(null);

  function toggle(i: number): void { openIdx = openIdx === i ? null : i; }
  function hover(i: number): void { if (openIdx !== null) openIdx = i; }
  function close(): void { openIdx = null; }

  function run(item: MenuItem): void {
    if (item.disabled) return;
    close();
    item.onClick();
  }

  const zoomPct = $derived(Math.round(zoom * 100));

  /** Native window controls (no-op outside Tauri, e.g. the browser preview). */
  async function windowAction(action: 'minimize' | 'toggleMaximize' | 'close'): Promise<void> {
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      const w = getCurrentWindow();
      if (action === 'minimize') await w.minimize();
      else if (action === 'toggleMaximize') await w.toggleMaximize();
      else await w.close();
    } catch {
      /* not running under Tauri — nothing to control */
    }
  }
</script>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape') close(); }} />

<header class="menubar" data-testid="menu-bar" data-tauri-drag-region>
  <nav class="menus" aria-label="Application menu">
    {#each menus as group, i}
      <div class="menu-slot">
        <button
          class="menu-btn"
          class:open={openIdx === i}
          aria-haspopup="menu"
          aria-expanded={openIdx === i}
          onclick={() => toggle(i)}
          onmouseenter={() => hover(i)}
        >{group.label}</button>

        {#if openIdx === i}
          <div class="dropdown" role="menu">
            {#each group.items as item}
              <button
                class="item"
                role="menuitem"
                disabled={item.disabled}
                onclick={() => run(item)}
              >
                <span class="item-label">{item.label}</span>
                {#if item.shortcut}<span class="item-shortcut">{item.shortcut}</span>{/if}
              </button>
              {#if item.separatorAfter}<div class="item-sep"></div>{/if}
            {/each}
          </div>
        {/if}
      </div>
    {/each}
  </nav>

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="title-block" data-tauri-drag-region ondblclick={() => windowAction('toggleMaximize')}>
    <span class="doc-title">{title}</span>
    {#if subtitle}<span class="doc-sub">{subtitle}</span>{/if}
  </div>

  <div class="quick">
    <button class="qbtn" title="Undo (Ctrl+Z)" aria-label="Undo" onclick={onUndo}>⤺</button>
    <button class="qbtn" title="Redo (Ctrl+Y)" aria-label="Redo" onclick={onRedo}>⤻</button>
    <span class="qsep"></span>
    <button class="qbtn" title="Zoom out" aria-label="Zoom out" onclick={onZoomOut}>−</button>
    <button class="qbtn zoom-label" title="Reset zoom to 100%" aria-label="Reset zoom" onclick={onZoomReset}>{zoomPct}%</button>
    <button class="qbtn" title="Zoom in" aria-label="Zoom in" onclick={onZoomIn}>+</button>
  </div>

  <div class="gov-cluster">
    <button
      class="qbtn mcp-toggle"
      class:on={serverEnabled}
      data-testid="mcp-toggle"
      aria-pressed={serverEnabled}
      title={serverEnabled ? 'MCP server running — click to stop' : 'MCP server stopped — click to start'}
      aria-label={serverEnabled ? 'Stop MCP server' : 'Start MCP server'}
      onclick={onToggleServer}
    ><span class="mcp-dot" aria-hidden="true"></span>MCP</button>
    <button
      class="qbtn ai-controls-btn"
      aria-label="Toggle governance panel"
      onclick={onOpenAiControls}
    >AI Controls</button>
  </div>

  <div class="window-controls">
    <button class="wbtn" title="Minimize" aria-label="Minimize window" onclick={() => windowAction('minimize')}>
      <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><line x1="1.5" y1="5" x2="8.5" y2="5" stroke="currentColor" stroke-width="1"/></svg>
    </button>
    <button class="wbtn" title="Maximize" aria-label="Maximize window" onclick={() => windowAction('toggleMaximize')}>
      <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><rect x="1.5" y="1.5" width="7" height="7" fill="none" stroke="currentColor" stroke-width="1"/></svg>
    </button>
    <button class="wbtn close" title="Close" aria-label="Close window" onclick={() => windowAction('close')}>
      <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><line x1="1.5" y1="1.5" x2="8.5" y2="8.5" stroke="currentColor" stroke-width="1"/><line x1="8.5" y1="1.5" x2="1.5" y2="8.5" stroke="currentColor" stroke-width="1"/></svg>
    </button>
  </div>

  {#if openIdx !== null}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="menu-backdrop" onclick={close}></div>
  {/if}
</header>

<style>
  .menubar {
    display: flex;
    align-items: stretch;
    height: 30px;
    flex-shrink: 0;
    background: var(--menubar-bg, #2a2a30);
    border-bottom: 1px solid var(--border, #141417);
    user-select: none;
    position: relative;
    z-index: 100;
  }

  .menus { display: flex; align-items: stretch; }

  .menu-slot { position: relative; display: flex; }

  .menu-btn {
    background: none;
    border: none;
    color: var(--text, #d2d2d7);
    font-size: 12px;
    padding: 0 11px;
    cursor: pointer;
  }
  .menu-btn:hover,
  .menu-btn.open {
    background: var(--btn-hover, #43434c);
    color: #fff;
  }

  .dropdown {
    position: absolute;
    top: 100%;
    left: 0;
    min-width: 200px;
    background: var(--panel-bg-2, #2e2e34);
    border: 1px solid var(--border, #141417);
    border-radius: 0 0 5px 5px;
    box-shadow: 0 10px 32px rgba(0, 0, 0, 0.5);
    padding: 4px;
    z-index: 110;
  }

  .item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    width: 100%;
    background: none;
    border: none;
    color: var(--text, #d2d2d7);
    font-size: 12px;
    text-align: left;
    padding: 5px 10px;
    border-radius: 3px;
    cursor: pointer;
  }
  .item:hover:not(:disabled) { background: var(--accent-strong, #3471b0); color: #fff; }
  .item:disabled { color: var(--text-faint, #66666e); cursor: default; }

  .item-shortcut {
    font-size: 10px;
    color: var(--text-muted, #8a8a93);
    font-family: var(--font-mono, monospace);
  }
  .item:hover:not(:disabled) .item-shortcut { color: rgba(255, 255, 255, 0.75); }

  .item-sep {
    height: 1px;
    background: var(--border-soft, #3b3b44);
    margin: 4px 6px;
  }

  .title-block {
    flex: 1;
    display: flex;
    align-items: baseline;
    justify-content: center;
    gap: 8px;
    min-width: 0;
    padding: 0 12px;
  }
  .doc-title {
    font-size: 12px;
    color: var(--text, #d2d2d7);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .doc-sub {
    font-size: 11px;
    color: var(--text-muted, #8a8a93);
    font-family: var(--font-mono, monospace);
    white-space: nowrap;
  }
  /* Let drags initiate from the title text, not just the empty bar. */
  .doc-title, .doc-sub { pointer-events: none; }

  .quick {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 0 8px;
  }
  .qbtn {
    min-width: 24px;
    height: 22px;
    padding: 0 6px;
    background: none;
    border: 1px solid transparent;
    border-radius: 3px;
    color: var(--text-muted, #8a8a93);
    font-size: 13px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .qbtn:hover { background: var(--btn-hover, #43434c); color: var(--text, #d2d2d7); }
  .qbtn.zoom-label {
    font-size: 11px;
    font-family: var(--font-mono, monospace);
    min-width: 46px;
    color: var(--text, #d2d2d7);
  }
  .qsep {
    width: 1px;
    height: 14px;
    background: var(--border-soft, #3b3b44);
    margin: 0 4px;
  }

  .gov-cluster {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 8px;
    border-left: 1px solid var(--border-soft, #3b3b44);
  }
  .mcp-toggle {
    gap: 6px;
    font-size: 11px;
    font-weight: 600;
  }
  .mcp-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--text-faint, #66666e);
    flex-shrink: 0;
  }
  .mcp-toggle.on { color: var(--text, #d2d2d7); }
  .mcp-toggle.on .mcp-dot {
    background: #3fb950;
    box-shadow: 0 0 6px rgba(63, 185, 80, 0.6);
  }
  .ai-controls-btn { font-size: 11px; }

  .menu-backdrop {
    position: fixed;
    inset: 0;
    z-index: 105;
  }

  .window-controls {
    display: flex;
    align-items: stretch;
    margin-left: 2px;
  }
  .wbtn {
    width: 42px;
    background: none;
    border: none;
    color: var(--text-muted, #8a8a93);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .wbtn:hover { background: var(--btn-hover, #43434c); color: var(--text, #d2d2d7); }
  .wbtn.close:hover { background: var(--danger, #e0575b); color: #fff; }
</style>
