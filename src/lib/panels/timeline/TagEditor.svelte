<script lang="ts">
  import type { TagInfo, TagDirection } from '$lib/contract';

  interface Props {
    tags: TagInfo[];
    /** Total number of frames in the document (used for validation). */
    frameCount: number;
    onAddTag: (name: string, from_frame: number, to_frame: number, direction: TagDirection) => void;
  }

  let { tags, frameCount, onAddTag }: Props = $props();

  let showForm = $state(false);
  let name = $state('');
  let fromFrame = $state(0);
  let toFrame = $state(0);
  let direction = $state<TagDirection>('forward');

  const DIRECTIONS: { value: TagDirection; label: string }[] = [
    { value: 'forward', label: '→ Forward' },
    { value: 'reverse', label: '← Reverse' },
    { value: 'ping_pong', label: '↔ Ping-pong' },
  ];

  const canAddFrames = $derived(frameCount > 0);

  const isValid = $derived(
    name.trim().length > 0 &&
    fromFrame >= 0 &&
    toFrame >= fromFrame &&
    toFrame < frameCount
  );

  function openForm() {
    fromFrame = 0;
    toFrame = frameCount > 0 ? frameCount - 1 : 0;
    direction = 'forward';
    name = '';
    showForm = true;
  }

  function submit() {
    if (!isValid) return;
    onAddTag(name.trim(), fromFrame, toFrame, direction);
    showForm = false;
  }

  function onFormKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' && isValid) submit();
    if (e.key === 'Escape') showForm = false;
  }
</script>

<div class="tag-editor" role="region" aria-label="Frame tags">
  <div class="tag-editor-header">
    <span class="section-label">Tags</span>
    <button
      class="header-btn"
      onclick={openForm}
      disabled={!canAddFrames}
      aria-label="Add tag"
      title={canAddFrames ? 'Add tag' : 'Add frames first'}
    >+</button>
  </div>

  {#if showForm}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="tag-form"
      role="form"
      aria-label="New tag"
      onkeydown={onFormKeydown}
    >
      <input
        type="text"
        class="tag-input"
        placeholder="Tag name"
        bind:value={name}
        aria-label="Tag name"
      />

      <div class="tag-form-row">
        <label class="field-label">
          From
          <input
            type="number"
            class="tag-num-input"
            bind:value={fromFrame}
            min="0"
            max={frameCount - 1}
            aria-label="From frame"
          />
        </label>
        <label class="field-label">
          To
          <input
            type="number"
            class="tag-num-input"
            bind:value={toFrame}
            min={fromFrame}
            max={frameCount - 1}
            aria-label="To frame"
          />
        </label>
      </div>

      <select class="tag-dir-select" bind:value={direction} aria-label="Direction">
        {#each DIRECTIONS as d}
          <option value={d.value}>{d.label}</option>
        {/each}
      </select>

      <div class="tag-form-actions">
        <button
          class="btn-primary"
          onclick={submit}
          disabled={!isValid}
          aria-label="Confirm add tag"
        >Add</button>
        <button
          class="btn-secondary"
          onclick={() => (showForm = false)}
          aria-label="Cancel add tag"
        >Cancel</button>
      </div>
    </div>
  {/if}

  {#if tags.length === 0}
    <div class="no-tags">No tags</div>
  {:else}
    <ul class="tag-list" role="list">
      {#each tags as tag (tag.id)}
        <li class="tag-item">
          <span class="tag-dot" aria-hidden="true"></span>
          <span class="tag-name">{tag.name}</span>
          <span class="tag-range">{tag.from_frame + 1}–{tag.to_frame + 1}</span>
          <span class="tag-dir">{tag.direction}</span>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .tag-editor {
    padding: 6px 8px;
    flex: 1;
    min-width: 0;
  }

  .tag-editor-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 5px;
  }

  .section-label {
    font-size: 10px;
    font-weight: 700;
    color: var(--text-muted, #8a8a93);
    text-transform: uppercase;
    letter-spacing: 0.09em;
  }

  .header-btn {
    width: 18px;
    height: 18px;
    background: var(--btn-bg, #36363d);
    border: 1px solid var(--border-soft, #3b3b44);
    border-radius: 3px;
    color: var(--text, #d2d2d7);
    cursor: pointer;
    font-size: 14px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    transition: background 0.1s, color 0.1s;
  }

  .header-btn:disabled { opacity: 0.4; cursor: default; }
  .header-btn:not(:disabled):hover {
    background: var(--btn-hover, #43434c);
    color: var(--accent, #5293d6);
  }

  .tag-form {
    display: flex;
    flex-direction: column;
    gap: 5px;
    background: var(--panel-bg-2, #2e2e34);
    border: 1px solid var(--border-soft, #3b3b44);
    border-radius: 3px;
    padding: 6px;
    margin-bottom: 5px;
  }

  .tag-form-row {
    display: flex;
    gap: 8px;
  }

  .field-label {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 10px;
    color: var(--text-muted, #8a8a93);
  }

  .tag-input {
    width: 100%;
    background: var(--input-bg, #161619);
    color: var(--input-fg, #e6e6ea);
    border: 1px solid var(--input-border, #45454e);
    border-radius: 2px;
    padding: 3px 6px;
    font-size: 12px;
    font-family: var(--font-ui, system-ui, sans-serif);
    box-sizing: border-box;
  }

  .tag-input:focus { outline: none; border-color: var(--focus-ring, #5b9dd9); }

  .tag-num-input {
    width: 44px;
    background: var(--input-bg, #161619);
    color: var(--input-fg, #e6e6ea);
    border: 1px solid var(--input-border, #45454e);
    border-radius: 2px;
    padding: 2px 4px;
    font-size: 11px;
    font-family: var(--font-mono, monospace);
    text-align: center;
    appearance: textfield;
  }
  .tag-num-input::-webkit-inner-spin-button,
  .tag-num-input::-webkit-outer-spin-button { appearance: none; }
  .tag-num-input:focus { outline: none; border-color: var(--focus-ring, #5b9dd9); }

  .tag-dir-select {
    width: 100%;
    background: var(--input-bg, #161619);
    color: var(--input-fg, #e6e6ea);
    border: 1px solid var(--input-border, #45454e);
    border-radius: 2px;
    padding: 2px 4px;
    font-size: 11px;
  }

  .tag-form-actions {
    display: flex;
    gap: 4px;
    justify-content: flex-end;
  }

  .btn-primary {
    background: var(--accent-strong, #3471b0);
    border: 1px solid var(--accent, #5293d6);
    color: var(--value-fg, #e2e2e6);
    border-radius: 3px;
    padding: 3px 10px;
    font-size: 11px;
    cursor: pointer;
    transition: background 0.1s;
  }

  .btn-primary:disabled { opacity: 0.4; cursor: default; }
  .btn-primary:not(:disabled):hover { background: var(--accent, #5293d6); }

  .btn-secondary {
    background: var(--btn-bg, #36363d);
    border: 1px solid var(--border-soft, #3b3b44);
    color: var(--text-muted, #8a8a93);
    border-radius: 3px;
    padding: 3px 10px;
    font-size: 11px;
    cursor: pointer;
    transition: background 0.1s, color 0.1s;
  }

  .btn-secondary:hover {
    background: var(--btn-hover, #43434c);
    color: var(--text, #d2d2d7);
  }

  .no-tags {
    font-size: 11px;
    color: var(--text-faint, #66666e);
    font-style: italic;
    padding: 2px 0;
  }

  .tag-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .tag-item {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    color: var(--text, #d2d2d7);
  }

  .tag-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent, #5293d6);
    flex-shrink: 0;
  }

  .tag-name {
    color: var(--text, #d2d2d7);
    font-weight: 500;
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tag-range {
    color: var(--text-muted, #8a8a93);
    font-family: var(--font-mono, monospace);
    font-size: 10px;
  }
  .tag-dir { color: var(--text-faint, #66666e); font-size: 10px; }
</style>
