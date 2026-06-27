<script lang="ts">
  // TASK-268 — Consent dialog: pending request → RO / RW / Deny;
  //            active session → Revoke + RO→RW Escalate.

  import type { Mode } from '$lib/contract';
  import type { ConsentRequest } from './types.js';

  interface Props {
    /** Pending incoming consent request, or null if none. */
    request: ConsentRequest | null;
    /** Currently granted mode, or null when no active session. */
    current_mode: Mode | null;
    /** Called with 'ro' or 'rw' when the user grants access. */
    onConsent: (mode: Mode) => void;
    /** Called when the user explicitly denies the pending request. */
    onDeny: () => void;
    /** Called when the user revokes an active consent session. */
    onRevoke: () => void;
    /** Called when the user escalates an active RO session to RW. */
    onEscalate: () => void;
  }

  let { request, current_mode, onConsent, onDeny, onRevoke, onEscalate }: Props = $props();
</script>

{#if request}
  <div class="dialog-backdrop" role="presentation">
    <dialog
      class="consent-dialog"
      open
      aria-modal="true"
      aria-labelledby="cd-title"
      aria-describedby="cd-desc"
    >
      <h2 class="dialog-title" id="cd-title">AI Client Connection Request</h2>

      <div class="client-identity" aria-label="Client identity">
        <span class="client-name">{request.client_name}</span>
        <code class="client-id">({request.client_id})</code>
      </div>

      <p class="dialog-desc" id="cd-desc">
        This AI client is requesting access to your pixel-art document. Choose an access level or
        deny the request.
      </p>

      <div class="consent-actions" role="group" aria-label="Consent options">
        <button
          type="button"
          class="btn btn--ro"
          aria-label="Grant Read-Only access"
          onclick={() => onConsent('ro')}
        >
          Grant Read-Only (RO)
        </button>

        <button
          type="button"
          class="btn btn--rw"
          aria-label="Grant Read-Write access"
          onclick={() => onConsent('rw')}
        >
          Grant Read-Write (RW)
        </button>

        <button
          type="button"
          class="btn btn--deny"
          aria-label="Deny request"
          onclick={onDeny}
        >
          Deny
        </button>
      </div>
    </dialog>
  </div>
{/if}

{#if current_mode}
  <div class="active-consent" aria-label="Active consent session">
    <span class="session-label">
      Active AI session:
      <strong class="mode-badge" class:mode-badge--rw={current_mode === 'rw'}>
        {current_mode.toUpperCase()}
      </strong>
    </span>

    {#if current_mode === 'ro'}
      <button
        type="button"
        class="btn btn--escalate"
        aria-label="Escalate to Read-Write"
        onclick={onEscalate}
      >
        Escalate to RW
      </button>
    {/if}

    <button
      type="button"
      class="btn btn--revoke"
      aria-label="Revoke consent"
      onclick={onRevoke}
    >
      Revoke
    </button>
  </div>
{/if}

<style>
  .dialog-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.6);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 1000;
  }

  .consent-dialog {
    background: #1e1e36;
    border: 1px solid #3a3a6a;
    border-radius: 8px;
    padding: 1.5rem;
    color: #e0e0f0;
    width: 28rem;
    max-width: 90vw;
    box-shadow: 0 8px 32px rgba(0, 0, 0, 0.5);
  }

  .dialog-title {
    margin: 0 0 0.75rem;
    font-size: 1.1rem;
    color: #ffd080;
  }

  .client-identity {
    display: flex;
    align-items: baseline;
    gap: 0.5rem;
    margin-bottom: 0.75rem;
  }

  .client-name {
    font-weight: 600;
    font-size: 1rem;
  }

  .client-id {
    font-size: 0.8rem;
    color: #9090b0;
  }

  .dialog-desc {
    font-size: 0.875rem;
    color: #b0b0d0;
    margin: 0 0 1rem;
    line-height: 1.5;
  }

  .consent-actions {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
  }

  .active-consent {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.5rem 0.75rem;
    background: #1e2a1e;
    border: 1px solid #2a4a2a;
    border-radius: 4px;
    flex-wrap: wrap;
  }

  .session-label {
    font-size: 0.875rem;
    color: #c0d8c0;
  }

  .mode-badge {
    font-size: 0.8rem;
    padding: 0.1em 0.4em;
    border-radius: 3px;
    background: #1a5a3a;
    color: #9fffc0;
  }

  .mode-badge--rw {
    background: #5a3a1a;
    color: #ffc09f;
  }

  .btn {
    padding: 0.4em 0.9em;
    border-radius: 4px;
    border: 1px solid transparent;
    cursor: pointer;
    font-size: 0.875rem;
    font-weight: 500;
    transition: filter 0.1s;
  }

  .btn:hover {
    filter: brightness(1.15);
  }

  .btn--ro {
    background: #1a5a3a;
    color: #9fffc0;
    border-color: #2a7a5a;
  }

  .btn--rw {
    background: #5a4a1a;
    color: #ffe09f;
    border-color: #7a6a2a;
  }

  .btn--deny {
    background: #3a1a1a;
    color: #ffb0b0;
    border-color: #6a2a2a;
  }

  .btn--escalate {
    background: #5a3a1a;
    color: #ffe09f;
    border-color: #7a6a2a;
    font-size: 0.8rem;
  }

  .btn--revoke {
    background: #3a1a1a;
    color: #ffb0b0;
    border-color: #6a2a2a;
    font-size: 0.8rem;
  }
</style>
