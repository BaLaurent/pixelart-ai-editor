/**
 * Drawkov TS contract — CoreError JSON-RPC code constants.
 *
 * Values match the Rust `CoreError::jsonrpc_code()` return values (canon §7).
 * (`method_not_found` -32601 and `internal_error` -32603 are produced by the
 * MCP layer, not CoreError, and are therefore not listed here.)
 */

export const CORE_ERROR_CODES = {
  INVALID_PARAMS: -32602,
  UNAUTHORIZED: -32001,
  FORBIDDEN: -32002,
  RATE_LIMITED: -32003,
  STALE_REVISION: -32004,
  LOCKED_LAYER: -32005,
  NOT_FOUND: -32006,
} as const;

/** Union of every numeric CoreError JSON-RPC code. */
export type CoreErrorCode = (typeof CORE_ERROR_CODES)[keyof typeof CORE_ERROR_CODES];
