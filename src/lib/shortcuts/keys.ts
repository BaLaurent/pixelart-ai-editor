/**
 * Canonical keyboard-shortcut string helpers.
 *
 * A binding is a single string such as "P", "Shift+F", or "Ctrl+Alt+K".
 * Modifiers are always emitted in a fixed order (Ctrl, Alt, Shift) so that two
 * equivalent combos compare equal regardless of how the event reports them, and
 * so the value stored in settings is stable.
 */

/** Keys that are modifiers on their own — never a binding by themselves. */
const MODIFIER_KEYS: Record<string, true> = { Control: true, Alt: true, Shift: true, Meta: true };

/**
 * Canonical binding string for a keyboard event, or '' for a modifier-only
 * press (which can never stand as a binding on its own — the caller waits for
 * the full combo).
 */
export function eventToKey(e: KeyboardEvent): string {
  if (MODIFIER_KEYS[e.key]) return '';
  const parts: string[] = [];
  if (e.ctrlKey) parts.push('Ctrl');
  if (e.altKey) parts.push('Alt');
  if (e.shiftKey) parts.push('Shift');
  parts.push(e.key.length === 1 ? e.key.toUpperCase() : e.key);
  return parts.join('+');
}

/** Human-friendly label for a binding ('' renders as an em-dash placeholder). */
export function formatKey(key: string): string {
  return key === '' ? '—' : key;
}
