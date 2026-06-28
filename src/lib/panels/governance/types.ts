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

export type PortMode = 'random' | 'fixed';
export type FeedbackVerbosity = 'region' | 'full' | 'diff';

/** MCP / governance settings DTO — mirrors Rust Settings struct fields. */
export interface GovernanceSettings {
  /** Whether the MCP port is random (ephemeral) or fixed. */
  port_mode: PortMode;
  /** Port number used when port_mode === 'fixed'. */
  port_fixed: number;
  /** Auto-save debounce interval in milliseconds. */
  autosave_interval_ms: number;
  /** How much context the feedback tool returns. */
  feedback_verbosity: FeedbackVerbosity;
  /** Default onion-skin state for new documents. */
  default_onion_skin: boolean;
  /** Maximum undo history entries kept in memory. */
  history_limit: number;
  /** Whether the user has acknowledged the privacy notice. */
  privacy_acked: boolean;
}
