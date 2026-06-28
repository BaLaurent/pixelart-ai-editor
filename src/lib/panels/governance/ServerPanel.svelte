<script lang="ts">
  // TASK-267 — MCP server control: on/off toggle, token + URL display, copy-ready config block.

  interface Props {
    /** Whether the MCP server is currently running. */
    server_enabled: boolean;
    /** Bearer token for the running server (always available, even when disabled). */
    token: string;
    /** Full /mcp URL for the running server (empty string when disabled). */
    url: string;
    /** Called when the user flips the on/off switch. */
    onToggleServer: () => void;
    /** Called when the user saves a custom token. */
    onSetToken: (token: string) => void;
    /** Called when the user requests a freshly regenerated token. */
    onRegenerateToken: () => void;
  }

  let { server_enabled, token, url, onToggleServer, onSetToken, onRegenerateToken }: Props = $props();

  let copied_token = $state(false);
  let copied_url = $state(false);
  let copied_config = $state(false);

  let draft = $state('');
  let error = $state<string | null>(null);

  const mcp_config = $derived(
    server_enabled
      ? JSON.stringify(
          {
            mcpServers: {
              drawkov: { url, headers: { Authorization: `Bearer ${token}` } },
            },
          },
          null,
          2,
        )
      : '',
  );

  async function copy_text(text: string, mark: (v: boolean) => void): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      // Fallback for environments without Clipboard API (tests, legacy).
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.focus();
      ta.select();
      document.execCommand('copy');
      document.body.removeChild(ta);
    }
    mark(true);
    setTimeout(() => mark(false), 1500);
  }

  function tokenError(v: string): string | null {
    if (!/^[\x21-\x7e]{16,256}$/.test(v)) return 'Token must be 16-256 visible ASCII characters, no spaces';
    return null;
  }

  function handleSave(): void {
    const err = tokenError(draft);
    if (err) { error = err; return; }
    onSetToken(draft);
    draft = '';
    error = null;
  }

  function handleRegenerate(): void {
    onRegenerateToken();
    draft = '';
    error = null;
  }
</script>

<section class="server-panel" aria-label="MCP Server Control">
  <div class="server-row">
    <span class="label">MCP Server</span>
    <button
      type="button"
      role="switch"
      aria-checked={server_enabled}
      class="toggle"
      class:toggle--on={server_enabled}
      onclick={onToggleServer}
      aria-label={server_enabled ? 'Disable MCP server' : 'Enable MCP server'}
    >
      {server_enabled ? 'ON' : 'OFF'}
    </button>
  </div>

  <!-- Token section: always visible so the user can inspect/set the token even when server is OFF -->
  <div class="server-info" aria-label="Token settings">
    <div class="field-row">
      <label class="field-label" for="sp-token">Token</label>
      <code class="field-value" id="sp-token">{token}</code>
      <button
        type="button"
        class="copy-btn"
        aria-label="Copy token"
        onclick={() => copy_text(token, (v) => (copied_token = v))}
      >
        {copied_token ? 'Copied!' : 'Copy'}
      </button>
    </div>

    <div class="field-row token-edit-row">
      <input
        class="token-input"
        id="sp-token-input"
        bind:value={draft}
        placeholder="Set a custom token"
        aria-label="Custom token input"
      />
      <button
        type="button"
        class="copy-btn"
        aria-label="Save token"
        onclick={handleSave}
      >
        Save
      </button>
      <button
        type="button"
        class="copy-btn"
        aria-label="Regenerate token"
        onclick={handleRegenerate}
      >
        Regenerate
      </button>
    </div>

    {#if error}
      <p class="token-error" role="alert">{error}</p>
    {/if}
  </div>

  {#if server_enabled}
    <div class="server-info" aria-label="Server details">
      <div class="field-row">
        <label class="field-label" for="sp-url">URL</label>
        <code class="field-value" id="sp-url">{url}</code>
        <button
          type="button"
          class="copy-btn"
          aria-label="Copy URL"
          onclick={() => copy_text(url, (v) => (copied_url = v))}
        >
          {copied_url ? 'Copied!' : 'Copy'}
        </button>
      </div>

      <div class="config-block">
        <div class="config-header">
          <span class="field-label">MCP Config (paste into your client)</span>
          <button
            type="button"
            class="copy-btn"
            aria-label="Copy MCP config"
            onclick={() => copy_text(mcp_config, (v) => (copied_config = v))}
          >
            {copied_config ? 'Copied!' : 'Copy Config'}
          </button>
        </div>
        <pre class="config-pre" aria-label="MCP config block">{mcp_config}</pre>
      </div>
    </div>
  {/if}
</section>

<style>
  .server-panel {
    padding: 0.75rem 1rem;
    background: #1a1a2e;
    border: 1px solid #2d2d4e;
    border-radius: 6px;
    color: #e0e0f0;
    font-family: inherit;
  }

  .server-row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }

  .label {
    font-weight: 600;
    font-size: 0.95rem;
  }

  .toggle {
    min-width: 3.5rem;
    padding: 0.3em 0.8em;
    border: 1px solid #555;
    border-radius: 4px;
    background: #333;
    color: #ccc;
    cursor: pointer;
    font-weight: bold;
    font-size: 0.85rem;
    transition: background 0.15s, color 0.15s;
  }

  .toggle--on {
    background: #1a7a4a;
    color: #9fffcc;
    border-color: #1a7a4a;
  }

  .server-info {
    margin-top: 0.75rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .field-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .field-label {
    font-size: 0.8rem;
    color: #9090b0;
    min-width: 3.5rem;
  }

  .field-value {
    flex: 1;
    font-size: 0.8rem;
    background: #111;
    padding: 0.2em 0.5em;
    border-radius: 3px;
    word-break: break-all;
  }

  .copy-btn {
    padding: 0.2em 0.6em;
    font-size: 0.78rem;
    border: 1px solid #444;
    border-radius: 3px;
    background: #2a2a4a;
    color: #ccd;
    cursor: pointer;
    white-space: nowrap;
  }

  .copy-btn:hover {
    background: #3a3a6a;
  }

  .token-edit-row {
    align-items: center;
  }

  .token-input {
    flex: 1;
    padding: 0.2em 0.5em;
    font-size: 0.8rem;
    background: #111;
    border: 1px solid #444;
    border-radius: 3px;
    color: #e0e0f0;
    font-family: monospace;
  }

  .token-input::placeholder {
    color: #666;
  }

  .token-error {
    font-size: 0.75rem;
    color: #ff6b6b;
    margin: 0;
    padding: 0.15em 0;
  }

  .config-block {
    margin-top: 0.25rem;
  }

  .config-header {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-bottom: 0.3rem;
  }

  .config-pre {
    background: #111;
    padding: 0.6em;
    border-radius: 4px;
    font-size: 0.75rem;
    white-space: pre-wrap;
    word-break: break-all;
    margin: 0;
    color: #b0ffb0;
    border: 1px solid #2a4a2a;
  }
</style>
