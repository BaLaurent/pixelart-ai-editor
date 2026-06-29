<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    /** Title shown in the dock header (rendered upper-case via CSS). */
    title: string;
    /** Whether the header toggles body visibility. */
    collapsible?: boolean;
    /** Two-way bindable collapsed state. */
    collapsed?: boolean;
    /** Optional right-aligned header controls. */
    actions?: Snippet;
    /** Panel body. */
    children: Snippet;
    onToggle?: (collapsed: boolean) => void;
  }

  let {
    title,
    collapsible = true,
    collapsed = $bindable(false),
    actions,
    children,
    onToggle,
  }: Props = $props();

  function toggle(): void {
    if (!collapsible) return;
    collapsed = !collapsed;
    onToggle?.(collapsed);
  }
</script>

<section class="dock" class:collapsed>
  <div class="dock-head">
    {#if collapsible}
      <button
        class="dock-toggle"
        aria-expanded={!collapsed}
        aria-label={`${collapsed ? 'Expand' : 'Collapse'} ${title}`}
        onclick={toggle}
      >
        <span class="chev" class:open={!collapsed} aria-hidden="true">▾</span>
        <span class="dock-title">{title}</span>
      </button>
    {:else}
      <span class="dock-title">{title}</span>
    {/if}
    {#if actions}
      <div class="dock-actions">{@render actions()}</div>
    {/if}
  </div>
  {#if !collapsed}
    <div class="dock-body">{@render children()}</div>
  {/if}
</section>

<style>
  .dock {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    border-bottom: 1px solid var(--border, #141417);
  }

  .dock-head {
    display: flex;
    align-items: center;
    height: var(--header-h, 27px);
    padding: 0 6px 0 4px;
    background: linear-gradient(var(--header-bg-2, #3a3a42), var(--header-bg, #323239));
    border-bottom: 1px solid var(--border, #141417);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.04);
    flex-shrink: 0;
  }

  .dock-toggle {
    display: flex;
    align-items: center;
    gap: 5px;
    flex: 1;
    height: 100%;
    background: none;
    border: none;
    padding: 0;
    cursor: pointer;
    color: var(--text-muted, #8a8a93);
    text-align: left;
  }

  .dock-toggle:hover { color: var(--text, #d2d2d7); }

  .dock-toggle:focus-visible {
    outline: 1px solid var(--focus-ring, #5b9dd9);
    outline-offset: -1px;
  }

  .chev {
    display: inline-block;
    font-size: 9px;
    line-height: 1;
    transform: rotate(-90deg);
    transition: transform 0.12s ease;
    color: var(--text-faint, #66666e);
  }
  .chev.open { transform: rotate(0deg); }

  .dock-title {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.09em;
    text-transform: uppercase;
  }

  .dock-actions {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .dock-body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    background: var(--panel-bg, #26262b);
  }
</style>
