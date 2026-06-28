/**
 * Governance panel shared types.
 * Mirrors the Rust-side DTO shapes used by the MCP guard layer.
 */

import type { AuditKind, Mode } from '$lib/contract';

// Re-export for downstream convenience.
export type { AuditKind, Mode };

// ---------------------------------------------------------------------------
// Audit
// ---------------------------------------------------------------------------

/** One row from the MCP audit log. */
export interface AuditEntry {
  /** MCP client identifier. */
  client_id: string;
  /** Event category. */
  kind: AuditKind;
  /** Tool name (present for tool_call and denied-tool events). */
  tool_name?: string;
  /** Raw JSON parameters logged with the event. */
  params: Record<string, unknown>;
  /** Unix epoch milliseconds. */
  ts: number;
  /** True when the action was rolled back by panic or explicit undo. */
  reverted: boolean;
}

// ---------------------------------------------------------------------------
// Consent
// ---------------------------------------------------------------------------

/** Payload of an incoming EVT_CONSENT_REQUEST event. */
export interface ConsentRequest {
  client_id: string;
  client_name: string;
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

/** MCP port mode — mirrors the Rust PortMode enum's JSON shape. */
export type PortMode = 'random' | { fixed: number };
export type FeedbackVerbosity = 'region' | 'full' | 'diff';

/** Default onion-skin parameters — mirrors the Rust OnionSkinDefaults struct. */
export interface OnionSkinDefaults {
  /** Whether onion-skin ghosts are shown by default. */
  enabled: boolean;
  /** Number of preceding/following frames shown as ghosts. */
  count: number;
  /** Ghost opacity in [0, 1]. */
  opacity: number;
}

/** MCP / governance settings DTO — mirrors the Rust `Settings` struct exactly. */
export interface GovernanceSettings {
  /** MCP port mode: 'random' (ephemeral) or `{ fixed: <port> }`. */
  port_mode: PortMode;
  /** Auto-save interval in seconds. 0 = disabled. */
  autosave_interval_secs: number;
  /** How much context the feedback tool returns. */
  feedback_verbosity: FeedbackVerbosity;
  /** Default onion-skin parameters for new documents. */
  default_onion: OnionSkinDefaults;
  /** Maximum undo history entries kept in memory. */
  history_limit: number;
  /** Whether the user has acknowledged the privacy notice. */
  privacy_acked: boolean;
  /** User keyboard-shortcut overrides: action id -> canonical key. Absent/empty entry = use default. */
  keybindings: Record<string, string>;
}
