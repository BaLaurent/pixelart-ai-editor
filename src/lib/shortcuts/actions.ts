/**
 * Registry of every keyboard-bindable editor action.
 *
 * This is the single source of truth for shortcuts: the live handler, the
 * configuration modal, and the persisted defaults all read from it. Tool
 * actions are derived from the tool registry so their default keys stay in
 * lockstep with `registry.ts`.
 */

import { TOOLS } from '$lib/tools/registry.js';

export type ShortcutCategory = 'Tools' | 'Tool Options' | 'Patterns' | 'Transform';

export interface ShortcutAction {
  /** Stable id, also used as the key in the persisted overrides map. */
  id: string;
  /** Human label shown in the configuration modal. */
  label: string;
  category: ShortcutCategory;
  /** Default canonical key, or '' when unbound by default. */
  defaultKey: string;
}

const TOOL_ACTIONS: ShortcutAction[] = TOOLS.map((t) => ({
  id: `tool.${t.name}`,
  label: t.label,
  category: 'Tools',
  defaultKey: (t.shortcut ?? '').toUpperCase(),
}));

const OPTION_ACTIONS: ShortcutAction[] = [
  { id: 'option.filled',     label: 'Toggle Fill',       category: 'Tool Options', defaultKey: 'F' },
  { id: 'option.dithering',  label: 'Toggle Dithering',  category: 'Tool Options', defaultKey: 'D' },
  { id: 'option.invert',     label: 'Toggle Invert',     category: 'Tool Options', defaultKey: '' },
  { id: 'option.contiguous', label: 'Toggle Contiguous', category: 'Tool Options', defaultKey: '' },
  { id: 'option.contact',    label: 'Toggle Contact',    category: 'Tool Options', defaultKey: '' },
];

const PATTERN_ACTIONS: ShortcutAction[] = [
  { id: 'pattern.solid',         label: 'Solid pattern',        category: 'Patterns', defaultKey: '1' },
  { id: 'pattern.checkerboard',  label: 'Checkerboard pattern', category: 'Patterns', defaultKey: '2' },
  { id: 'pattern.dots',          label: 'Dots pattern',         category: 'Patterns', defaultKey: '3' },
  { id: 'pattern.horizontal',    label: 'Horizontal pattern',   category: 'Patterns', defaultKey: '4' },
  { id: 'pattern.vertical',      label: 'Vertical pattern',     category: 'Patterns', defaultKey: '5' },
  { id: 'pattern.diagonal_down', label: 'Diagonal \u2198 pattern', category: 'Patterns', defaultKey: '6' },
  { id: 'pattern.diagonal_up',   label: 'Diagonal \u2197 pattern', category: 'Patterns', defaultKey: '7' },
];

const TRANSFORM_ACTIONS: ShortcutAction[] = [
  { id: 'transform.flip_h',     label: 'Flip Horizontal',    category: 'Transform', defaultKey: 'Shift+H' },
  { id: 'transform.flip_v',     label: 'Flip Vertical',      category: 'Transform', defaultKey: 'Shift+V' },
  { id: 'transform.rotate_cw',  label: 'Rotate 90\u00b0 CW',      category: 'Transform', defaultKey: 'Shift+R' },
  { id: 'transform.rotate_ccw', label: 'Rotate 90\u00b0 CCW',     category: 'Transform', defaultKey: 'Shift+L' },
  { id: 'transform.rotate_180', label: 'Rotate 180\u00b0',        category: 'Transform', defaultKey: 'Shift+U' },
];

/** All bindable actions, in display order: Tools, Tool Options, Patterns, Transform. */
export const SHORTCUT_ACTIONS: ShortcutAction[] = [
  ...TOOL_ACTIONS,
  ...OPTION_ACTIONS,
  ...PATTERN_ACTIONS,
  ...TRANSFORM_ACTIONS,
];

/** Categories in display order. */
export const SHORTCUT_CATEGORIES: ShortcutCategory[] = ['Tools', 'Tool Options', 'Patterns', 'Transform'];

/**
 * Effective key for an action given the user overrides.
 *
 * An override present and non-empty rebinds the action; an override present and
 * empty ('') explicitly unbinds it; an absent override falls back to the
 * built-in default. The three-way distinction is why this is not a plain `??`.
 */
export function effectiveKey(action: ShortcutAction, overrides: Record<string, string>): string {
  return Object.prototype.hasOwnProperty.call(overrides, action.id)
    ? overrides[action.id]
    : action.defaultKey;
}

/**
 * Reverse lookup (canonical key → action id) for the effective bindings.
 * Unbound actions are skipped. On a key collision the later action wins, but the
 * modal prevents collisions, so this is only a defensive fallback.
 */
export function buildKeyMap(overrides: Record<string, string>): Map<string, string> {
  const map = new Map<string, string>();
  for (const action of SHORTCUT_ACTIONS) {
    const key = effectiveKey(action, overrides);
    if (key !== '') map.set(key, action.id);
  }
  return map;
}
