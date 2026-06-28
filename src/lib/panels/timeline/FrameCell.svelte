<script lang="ts">
  import type { FrameInfo, TagInfo } from '$lib/contract';
  import { clampDuration } from './timeline.js';

  interface Props {
    frame: FrameInfo;
    isActive: boolean;
    isLinked: boolean;
    /** Tags that cover this frame index (pre-filtered by Timeline). */
    tags: TagInfo[];
    onSelect: () => void;
    onDelete: () => void;
    onDuplicate: () => void;
    onAddAfter: () => void;
    /** Called with the clamped duration in ms. */
    onDurationChange: (ms: number) => void;
    onLinkCel: () => void;
  }

  let {
    frame,
    isActive,
    isLinked,
    tags,
    onSelect,
    onDelete,
    onDuplicate,
    onAddAfter,
    onDurationChange,
    onLinkCel,
  }: Props = $props();

  let editingDuration = $state(false);
  // durationInput is only the edit buffer — initialized when editing starts,
  // not from the prop, so Svelte doesn't warn about capturing a stale reference.
  let durationInput = $state('');

  function startEditDuration(e: MouseEvent) {
    e.stopPropagation();
    durationInput = String(frame.duration_ms); // snapshot current prop value
    editingDuration = true;
  }

  function commitDuration() {
    const raw = parseInt(durationInput, 10);
    if (!isNaN(raw) && raw > 0) {
      onDurationChange(clampDuration(raw));
    } else {
      durationInput = String(frame.duration_ms);
    }
    editingDuration = false;
  }

  function onDurationKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') { e.preventDefault(); commitDuration(); }
    if (e.key === 'Escape') { durationInput = String(frame.duration_ms); editingDuration = false; }
  }

  function focusEl(node: HTMLElement) {
    node.focus();
  }

  const tagLabel = $derived(tags.map(t => t.name).join(', '));
</script>

<div
  class="frame-cell"
  class:active={isActive}
  class:linked={isLinked}
  role="option"
  tabindex="0"
  aria-selected={isActive}
  aria-label={`Frame ${frame.index + 1}${isLinked ? ' (linked)' : ''}`}
  onclick={onSelect}
  onkeydown={(e) => {
    if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onSelect(); }
  }}
>
  <!-- Tag colour bar at top of cell -->
  {#if tags.length > 0}
    <div class="tag-bar" title={tagLabel}></div>
  {/if}

  <!-- Thumbnail placeholder -->
  <div class="thumbnail" aria-hidden="true">
    {#if isLinked}
      <span class="link-icon">⛓</span>
    {/if}
    <span class="frame-num">{frame.index + 1}</span>
  </div>

  <!-- Duration display — dblclick opens inline editor; role+tabindex makes it keyboard-accessible -->
  <div
    class="duration"
    role="button"
    tabindex="0"
    aria-label={`Duration ${frame.duration_ms}ms, double-click to edit`}
    ondblclick={startEditDuration}
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => {
      if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); durationInput = String(frame.duration_ms); editingDuration = true; }
    }}
  >
    {#if editingDuration}
      <input
        type="number"
        class="duration-input"
        bind:value={durationInput}
        min="1"
        max="60000"
        aria-label="Frame duration in ms"
        onblur={commitDuration}
        onkeydown={onDurationKeydown}
        onclick={(e) => e.stopPropagation()}
        use:focusEl
      />
    {:else}
      <span class="duration-label">{frame.duration_ms}ms</span>
    {/if}
  </div>

  <!-- Hover action buttons; onclick/onkeydown stop propagation so clicks don't select the frame -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="cell-actions"
    role="group"
    aria-label="Frame {frame.index + 1} actions"
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => e.stopPropagation()}
  >
    <button
      class="action-btn"
      onclick={onAddAfter}
      title="Add frame after"
      aria-label="Add frame after"
    >+</button>
    <button
      class="action-btn"
      onclick={onDuplicate}
      title="Duplicate frame"
      aria-label="Duplicate frame"
    >⿻</button>
    <button
      class="action-btn"
      onclick={onLinkCel}
      title="Link cel to adjacent frame"
      aria-label="Link cel"
    >⛓</button>
    <button
      class="action-btn danger"
      onclick={onDelete}
      title="Delete frame"
      aria-label="Delete frame"
    >✕</button>
  </div>
</div>

<style>
  .frame-cell {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    width: 60px;
    min-width: 60px;
    border: 2px solid transparent;
    border-radius: 3px;
    background: var(--panel-bg-2, #2e2e34);
    color: var(--text, #d2d2d7);
    cursor: pointer;
    padding: 2px 2px 4px;
    gap: 2px;
    user-select: none;
    transition: border-color 0.1s, background 0.1s;
    flex-shrink: 0;
  }

  .frame-cell:hover {
    border-color: var(--border-soft, #3b3b44);
    background: var(--row-hover, #31313a);
  }

  .frame-cell.active {
    border-color: var(--accent, #5293d6);
    background: var(--row-active, #30507c);
  }

  .frame-cell.linked { outline: 1px dashed var(--warn, #e6a13c); }

  .tag-bar {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 3px;
    background: var(--accent, #5293d6);
    border-radius: 2px 2px 0 0;
  }

  .thumbnail {
    width: 48px;
    height: 48px;
    margin-top: 3px;
    background: var(--input-bg, #161619);
    border: 1px solid var(--border-soft, #3b3b44);
    border-radius: 2px;
    display: flex;
    align-items: center;
    justify-content: center;
    position: relative;
    font-size: 10px;
    color: var(--text-faint, #66666e);
    overflow: hidden;
  }

  .link-icon {
    position: absolute;
    bottom: 2px;
    right: 2px;
    font-size: 9px;
    color: var(--warn, #e6a13c);
    opacity: 0.85;
  }

  .frame-num {
    font-family: var(--font-mono, monospace);
    color: var(--text-muted, #8a8a93);
  }

  .frame-cell.active .frame-num { color: var(--value-fg, #e2e2e6); }

  .duration {
    width: 100%;
    text-align: center;
    min-height: 16px;
    line-height: 1;
    cursor: text;
  }

  .duration-label {
    font-size: 10px;
    font-family: var(--font-mono, monospace);
    color: var(--text-muted, #8a8a93);
  }

  .duration-input {
    width: 56px;
    font-size: 10px;
    font-family: var(--font-mono, monospace);
    background: var(--input-bg, #161619);
    color: var(--input-fg, #e6e6ea);
    border: 1px solid var(--accent, #5293d6);
    border-radius: 2px;
    text-align: center;
    padding: 0 2px;
    /* hide number spinners */
    appearance: textfield;
  }
  .duration-input::-webkit-inner-spin-button,
  .duration-input::-webkit-outer-spin-button { appearance: none; }

  .cell-actions {
    display: flex;
    gap: 1px;
    opacity: 0;
    transition: opacity 0.12s;
  }

  .frame-cell:hover .cell-actions { opacity: 1; }
  .frame-cell:focus-within .cell-actions { opacity: 1; }

  .action-btn {
    font-size: 9px;
    padding: 2px 3px;
    background: var(--btn-bg, #36363d);
    color: var(--text-muted, #8a8a93);
    border: 1px solid var(--border-soft, #3b3b44);
    border-radius: 2px;
    cursor: pointer;
    line-height: 1;
  }

  .action-btn:hover { background: var(--btn-hover, #43434c); color: var(--text, #d2d2d7); }
  .action-btn.danger:hover {
    background: var(--danger, #e0575b);
    border-color: var(--danger, #e0575b);
    color: #fff;
  }
</style>
