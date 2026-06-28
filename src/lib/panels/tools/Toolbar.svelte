<script lang="ts">
  import { TOOLS } from '$lib/tools/registry.js';
  import type { ToolName, ToolMeta } from '$lib/tools/registry.js';
  import { TOOL_ICONS } from './toolIcons.js';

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
          <span class="tool-icon" aria-hidden="true">{@html TOOL_ICONS[tool.name]}</span>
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
    padding: 5px 4px;
    background: var(--toolbar-bg, #2a2a2a);
    border-right: 1px solid var(--toolbar-border, #444);
    width: 100%;
    overflow: hidden;
    user-select: none;
  }

  .toolbar-group {
    display: flex;
    flex-direction: row;
    flex-wrap: wrap;
    justify-content: center;
    gap: 2px;
  }

  .toolbar-divider {
    border: none;
    border-top: 1px solid var(--toolbar-border, #444);
    margin: 3px 4px;
  }

  .tool-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 4px;
    background: transparent;
    color: var(--toolbar-fg, #c4c4cb);
    cursor: pointer;
    transition: background 0.1s, border-color 0.1s, color 0.1s;
  }

  .tool-btn:hover {
    background: var(--toolbar-hover, #31313a);
    border-color: var(--toolbar-hover-border, #45454e);
    color: var(--text, #d2d2d7);
  }

  .tool-btn:focus-visible {
    outline: 2px solid var(--focus-ring, #5b9dd9);
    outline-offset: 1px;
  }

  .tool-btn.active {
    background: var(--toolbar-active-bg, #3471b0);
    border-color: var(--toolbar-active-border, #5b9dd9);
    color: #fff;
  }

  .tool-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
  }
  .tool-icon :global(svg) { display: block; }
</style>
