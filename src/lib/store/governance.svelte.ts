/**
 * Governance store — MCP server state, consent, audit log, settings.
 *
 * Mutated by:
 *  - EVT_CONSENT_REQUEST listener (pendingConsent)
 *  - EVT_AUDIT_APPENDED listener (auditEntries)
 *  - App-level IPC calls to getServerStatus / settingsGet
 */

import type { Mode } from '$lib/contract';
import type { AuditEntry, ConsentRequest, GovernanceSettings } from '$lib/panels/governance/types.js';

export const governance = $state({
  /** Whether the MCP server is currently running. */
  serverEnabled: false,
  /** Ephemeral port the server is listening on; null when stopped. */
  serverPort: null as number | null,
  /** Full URL for the MCP endpoint, e.g. `http://127.0.0.1:7717/mcp`. */
  serverUrl: '',
  /** Bearer token for the running server (empty when disabled). */
  serverToken: '',
  /** Currently granted consent mode; null = no active session. */
  currentMode: null as Mode | null,
  /** Pending consent request from an AI client, or null. */
  pendingConsent: null as ConsentRequest | null,
  /** Audit log entries, newest first. */
  auditEntries: [] as AuditEntry[],
  /** Current governance settings. */
  settings: {
    port_mode: { fixed: 33135 },
    autosave_interval_secs: 300,
    feedback_verbosity: 'region',
    default_onion: { enabled: false, count: 2, opacity: 0.5 },
    history_limit: 100,
    privacy_acked: false,
    keybindings: {},
  } as GovernanceSettings,
  /** Whether the user has acknowledged the privacy notice. */
  privacyAcked: false,
  /** Text-only mode: RO without pixel data shared with AI clients. */
  textOnly: false,
});
