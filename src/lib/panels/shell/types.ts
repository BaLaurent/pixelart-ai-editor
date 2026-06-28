/**
 * Shared types for the app-shell chrome (menu bar, status bar).
 */

/** A single entry in a top-level menu dropdown. */
export interface MenuItem {
  label: string;
  /** Keyboard-shortcut hint shown right-aligned (display only). */
  shortcut?: string;
  onClick: () => void;
  disabled?: boolean;
  /** Render a divider directly below this item. */
  separatorAfter?: boolean;
}

/** A top-level menu (e.g. "File") and its items. */
export interface MenuGroup {
  label: string;
  items: MenuItem[];
}
