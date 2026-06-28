<script lang="ts">
  import { SHORTCUT_ACTIONS, SHORTCUT_CATEGORIES, effectiveKey } from '$lib/shortcuts/actions.js';
  import { eventToKey, formatKey } from '$lib/shortcuts/keys.js';

  interface Props {
    /** Whether the dialog is shown. */
    open: boolean;
    /** Current persisted overrides (action id -> canonical key). */
    bindings: Record<string, string>;
    /** Persist the edited overrides. */
    onSave: (bindings: Record<string, string>) => void;
    /** Dismiss without saving. */
    onCancel: () => void;
  }

  const { open, bindings, onSave, onCancel }: Props = $props();

  /** Editable copy, reseeded each time the dialog transitions to open. */
  let draft = $state<Record<string, string>>({});
  /** Action currently capturing a keypress, or null. */
  let recordingId = $state<string | null>(null);
  /** Transient feedback line (e.g. a reassignment notice). */
  let notice = $state('');

  let wasOpen = false;
  $effect(() => {
    if (open && !wasOpen) {
      draft = { ...bindings };
      recordingId = null;
      notice = '';
    }
    wasOpen = open;
  });

  function startRecording(id: string): void {
    recordingId = id;
    notice = '';
  }

  /** Bind `key` to `id`, stealing it from any action that already holds it. */
  function assign(id: string, key: string): void {
    let stolenLabel = '';
    for (const a of SHORTCUT_ACTIONS) {
      if (a.id !== id && effectiveKey(a, draft) === key) {
        draft[a.id] = '';
        stolenLabel = a.label;
      }
    }
    draft[id] = key;
    draft = { ...draft };
    recordingId = null;
    notice = stolenLabel ? `"${formatKey(key)}" reassigned from ${stolenLabel}.` : '';
  }

  function resetOne(id: string): void {
    delete draft[id];
    draft = { ...draft };
    recordingId = null;
  }

  function unbindOne(id: string): void {
    draft[id] = '';
    draft = { ...draft };
    recordingId = null;
  }

  function resetAll(): void {
    draft = {};
    recordingId = null;
    notice = 'All shortcuts reset to defaults.';
  }

  // While open, intercept keys in the capture phase so configuring a shortcut
  // never triggers the app's live handler. recordingId/draft are read live
  // inside the listener, so the listener is attached once per open.
  $effect(() => {
    if (!open) return;
    function onCapture(e: KeyboardEvent): void {
      if (recordingId !== null) {
        e.preventDefault();
        e.stopImmediatePropagation();
        if (e.key === 'Escape') { recordingId = null; return; }
        const key = eventToKey(e);
        if (key === '') return; // modifier-only; wait for the full combo
        assign(recordingId, key);
        return;
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopImmediatePropagation();
        onCancel();
      }
    }
    window.addEventListener('keydown', onCapture, { capture: true });
    return () => { window.removeEventListener('keydown', onCapture, { capture: true }); };
  });
</script>

{#if open}
  <div class="ks-overlay" role="dialog" aria-modal="true" aria-label="Keyboard Shortcuts">
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="ks-backdrop" onclick={onCancel}></div>
    <section class="ks-modal" data-testid="shortcuts-dialog">
      <header class="ks-head">
        <h2>Keyboard Shortcuts</h2>
        <button class="ks-close" aria-label="Close keyboard shortcuts" onclick={onCancel}>×</button>
      </header>

      <p class="ks-hint">Click a shortcut, then press the key (or combo) to assign it. Esc cancels capture.</p>
      {#if notice}<p class="ks-notice" data-testid="ks-notice">{notice}</p>{/if}

      <div class="ks-body">
        {#each SHORTCUT_CATEGORIES as cat}
          <h3 class="ks-cat">{cat}</h3>
          <ul class="ks-list">
            {#each SHORTCUT_ACTIONS.filter((a) => a.category === cat) as action (action.id)}
              <li class="ks-row">
                <span class="ks-label">{action.label}</span>
                <button
                  class="ks-key"
                  class:recording={recordingId === action.id}
                  data-testid={`rec-${action.id}`}
                  onclick={() => startRecording(action.id)}
                >
                  {recordingId === action.id ? 'Press a key…' : formatKey(effectiveKey(action, draft))}
                </button>
                <button class="ks-mini" title="Unbind" aria-label={`Unbind ${action.label}`} onclick={() => unbindOne(action.id)}>⌫</button>
                <button class="ks-mini" title="Reset to default" aria-label={`Reset ${action.label}`} onclick={() => resetOne(action.id)}>↺</button>
              </li>
            {/each}
          </ul>
        {/each}
      </div>

      <footer class="ks-foot">
        <button class="ks-btn" onclick={resetAll}>Reset all</button>
        <span class="ks-spacer"></span>
        <button class="ks-btn" onclick={onCancel}>Cancel</button>
        <button class="ks-btn primary" data-testid="ks-save" onclick={() => onSave({ ...draft })}>Save</button>
      </footer>
    </section>
  </div>
{/if}

<style>
  .ks-overlay {
    position: fixed;
    inset: 0;
    z-index: 200;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .ks-backdrop {
    position: absolute;
    inset: 0;
    background: rgba(0, 0, 0, 0.55);
  }
  .ks-modal {
    position: relative;
    width: min(560px, 92vw);
    max-height: 86vh;
    display: flex;
    flex-direction: column;
    background: var(--toolbar-bg, #222227);
    border: 1px solid var(--toolbar-border, #141417);
    border-radius: 8px;
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.5);
    color: var(--text, #d2d2d7);
  }
  .ks-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 16px;
    border-bottom: 1px solid var(--border-soft, #3b3b44);
  }
  .ks-head h2 { font-size: 15px; margin: 0; font-weight: 600; }
  .ks-close {
    background: transparent;
    border: none;
    color: var(--text, #d2d2d7);
    font-size: 20px;
    line-height: 1;
    cursor: pointer;
    padding: 0 4px;
  }
  .ks-close:hover { color: #fff; }
  .ks-hint { margin: 10px 16px 4px; font-size: 12px; color: var(--toolbar-fg, #9a9aa3); }
  .ks-notice { margin: 0 16px 4px; font-size: 12px; color: var(--toolbar-active-border, #5b9dd9); }
  .ks-body { overflow-y: auto; padding: 6px 16px 12px; }
  .ks-cat {
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--toolbar-fg, #9a9aa3);
    margin: 14px 0 6px;
  }
  .ks-list { list-style: none; margin: 0; padding: 0; }
  .ks-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 0;
  }
  .ks-label { flex: 1; font-size: 13px; }
  .ks-key {
    min-width: 110px;
    text-align: center;
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 12px;
    padding: 4px 8px;
    background: var(--btn-bg, #36363d);
    border: 1px solid var(--border-soft, #3b3b44);
    border-radius: 4px;
    color: var(--text, #d2d2d7);
    cursor: pointer;
  }
  .ks-key:hover { background: var(--toolbar-hover, #31313a); }
  .ks-key.recording {
    background: var(--toolbar-active-bg, #3471b0);
    border-color: var(--toolbar-active-border, #5b9dd9);
    color: #fff;
  }
  .ks-mini {
    background: transparent;
    border: 1px solid transparent;
    border-radius: 4px;
    color: var(--toolbar-fg, #9a9aa3);
    cursor: pointer;
    font-size: 13px;
    padding: 2px 6px;
  }
  .ks-mini:hover { background: var(--toolbar-hover, #31313a); color: var(--text, #d2d2d7); }
  .ks-foot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 16px;
    border-top: 1px solid var(--border-soft, #3b3b44);
  }
  .ks-spacer { flex: 1; }
  .ks-btn {
    background: var(--btn-bg, #36363d);
    border: 1px solid var(--border-soft, #3b3b44);
    border-radius: 4px;
    color: var(--text, #d2d2d7);
    cursor: pointer;
    font-size: 13px;
    padding: 6px 14px;
  }
  .ks-btn:hover { background: var(--toolbar-hover, #31313a); }
  .ks-btn.primary {
    background: var(--toolbar-active-bg, #3471b0);
    border-color: var(--toolbar-active-border, #5b9dd9);
    color: #fff;
  }
</style>
