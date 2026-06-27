<script lang="ts">
  // TASK-269 — Standalone panic button: revoke all MCP access immediately.

  interface Props {
    /** Called when the user activates the panic button. */
    onPanic: () => void;
  }

  let { onPanic }: Props = $props();
</script>

<button
  type="button"
  class="panic-btn"
  aria-label="Panic — emergency stop, revoke all AI access"
  onclick={onPanic}
>
  ⚠ PANIC — Revoke All AI Access
</button>

<style>
  .panic-btn {
    background: #8b0000;
    color: #ffe0e0;
    font-size: 0.95rem;
    font-weight: 700;
    letter-spacing: 0.03em;
    padding: 0.55em 1.2em;
    border: 2px solid #cc0000;
    border-radius: 5px;
    cursor: pointer;
    text-transform: uppercase;
    transition: background 0.1s, box-shadow 0.1s;
    box-shadow: 0 0 0 0 rgba(204, 0, 0, 0);
  }

  .panic-btn:hover {
    background: #aa0000;
    box-shadow: 0 0 8px 2px rgba(204, 0, 0, 0.4);
  }

  .panic-btn:active {
    background: #660000;
    box-shadow: 0 0 12px 3px rgba(204, 0, 0, 0.6);
  }
</style>
