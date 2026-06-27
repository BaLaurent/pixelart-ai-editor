<script lang="ts">
  import { TOOLS } from '$lib/tools/registry.js';
  import type { ToolName, ToolMeta } from '$lib/tools/registry.js';

  interface Props {
    activeTool: ToolName;
    onToolChange: (tool: ToolName) => void;
  }

  const { activeTool, onToolChange }: Props = $props();

  // Group tools for display; preserve insertion order
  type ToolGroup = { group: string; tools: ToolMeta[] };
  const groups = $derived(
    TOOLS.reduce<ToolGroup[]>((acc, tool) => {
      const existing = acc.find((g) => g.group === tool.group);
      if (existing) {
        existing.tools.push(tool);
      } else {
        acc.push({ group: tool.group, tools: [tool] });
      }
      return acc;
    }, []),
  );

  function handleKeydown(e: KeyboardEvent, name: ToolName) {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      onToolChange(name);
    }
  }
</script>

<nav class="toolbar" aria-label="Drawing tools">
  {#each groups as { group, tools }, gi}
    {#if gi > 0}
      <hr class="toolbar-divider" />
    {/if}
    <div class="toolbar-group" data-group={group} role="group" aria-label={group}>
      {#each tools as tool}
        <button
          class="tool-btn"
          class:active={activeTool === tool.name}
          aria-label={tool.label}
          aria-pressed={activeTool === tool.name}
          title="{tool.label}{tool.shortcut ? ` (${tool.shortcut})` : ''}"
          data-tool={tool.name}
          onclick={() => onToolChange(tool.name)}
          onkeydown={(e) => handleKeydown(e, tool.name)}
        >
          <span class="tool-icon {tool.icon}" aria-hidden="true"></span>
          <span class="tool-label">{tool.label}</span>
        </button>
      {/each}
    </div>
  {/each}
</nav>

<style>
  .toolbar {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 2px;
    background: var(--toolbar-bg, #2a2a2a);
    border-right: 1px solid var(--toolbar-border, #444);
    width: 52px;
    overflow: hidden;
    user-select: none;
  }

  .toolbar-group {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .toolbar-divider {
    border: none;
    border-top: 1px solid var(--toolbar-border, #444);
    margin: 3px 4px;
  }

  .tool-btn {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    padding: 3px 2px 2px;
    border: 1px solid transparent;
    border-radius: 4px;
    background: transparent;
    color: var(--toolbar-fg, #ccc);
    cursor: pointer;
    font-size: 9px;
    gap: 2px;
    transition:
      background 0.1s,
      border-color 0.1s,
      color 0.1s;
  }

  .tool-btn:hover {
    background: var(--toolbar-hover, #3a3a3a);
    border-color: var(--toolbar-hover-border, #555);
  }

  .tool-btn:focus-visible {
    outline: 2px solid var(--focus-ring, #4a9fe8);
    outline-offset: 1px;
  }

  .tool-btn.active {
    background: var(--toolbar-active-bg, #1a5fa8);
    border-color: var(--toolbar-active-border, #4a9fe8);
    color: #fff;
  }

  .tool-icon {
    width: 22px;
    height: 22px;
    display: block;
    background: currentColor;
    /* Each icon class sets its mask-image via the icon asset pipeline. */
    mask-size: contain;
    mask-repeat: no-repeat;
    mask-position: center;
    -webkit-mask-size: contain;
    -webkit-mask-repeat: no-repeat;
    -webkit-mask-position: center;
  }

  .tool-label {
    font-size: 7px;
    line-height: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 44px;
    text-align: center;
  }
</style>
