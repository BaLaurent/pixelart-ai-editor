/**
 * Drawkov TS contract — barrel export.
 *
 * Every Svelte panel, the FE store, and IPC wrappers import from here.
 * All symbols come from the three contract modules which must stay
 * in lock-step with `drawkov-model` (enforced in Phase 5).
 */

export * from './model.js';
export * from './ipc.js';
export * from './errors.js';
