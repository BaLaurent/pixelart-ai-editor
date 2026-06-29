/**
 * Panel layout store — heights + collapse state for the right-sidebar docks
 * (Layers, Color, Palette).
 *
 * This is a pure presentational preference, so it is persisted to localStorage
 * and never touches the backend `Settings` contract.
 *
 * Resize model = neighbour splitters: dragging a panel's bottom handle grows
 * that panel and shrinks the next expanded panel. The last expanded panel
 * ("filler") flex-grows to fill the sidebar, so collapsing Color/Palette hands
 * their room to whichever panel is still open.
 */

export type PanelKey = 'layers' | 'color' | 'palette';

/** Top-to-bottom order in the sidebar. */
export const PANEL_ORDER: readonly PanelKey[] = ['layers', 'color', 'palette'];

/** Header height (px) a panel occupies when collapsed. Mirrors `--header-h`. */
export const HEADER_H = 27;

/** Minimum height (px) an expanded panel may be dragged to. */
export const MIN_PANEL = 96;

const STORAGE_KEY = 'drawkov.panel-layout';

interface LayoutState {
  /** Expanded panel heights (px, incl. header). Used as flex-basis when the panel is expanded and not the filler. */
  heights: Record<PanelKey, number>;
  /** Collapsed flags, per panel. */
  collapsed: Record<PanelKey, boolean>;
}

const DEFAULTS: LayoutState = {
  heights: { layers: 240, color: 200, palette: 240 },
  collapsed: { layers: false, color: false, palette: false },
};

function clampHeight(v: unknown, fallback: number): number {
  return typeof v === 'number' && Number.isFinite(v) && v >= MIN_PANEL ? v : fallback;
}

function load(): LayoutState {
  if (typeof localStorage === 'undefined') return structuredClone(DEFAULTS);
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return structuredClone(DEFAULTS);
    const parsed = JSON.parse(raw) as Partial<LayoutState>;
    return {
      heights: {
        layers: clampHeight(parsed.heights?.layers, DEFAULTS.heights.layers),
        color: clampHeight(parsed.heights?.color, DEFAULTS.heights.color),
        palette: clampHeight(parsed.heights?.palette, DEFAULTS.heights.palette),
      },
      collapsed: {
        layers: parsed.collapsed?.layers === true,
        color: parsed.collapsed?.color === true,
        palette: parsed.collapsed?.palette === true,
      },
    };
  } catch {
    return structuredClone(DEFAULTS);
  }
}

export const layout = $state<LayoutState>(load());

/** Write the current layout to localStorage. Call after every mutation. */
export function persistLayout(): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({ heights: layout.heights, collapsed: layout.collapsed }),
    );
  } catch {
    /* ignore quota / availability errors — layout is best-effort */
  }
}

function isExpanded(key: PanelKey): boolean {
  return !layout.collapsed[key];
}

/** Last expanded panel — the one that flex-grows to fill the sidebar, or null when every panel is collapsed. */
export function fillerPanel(): PanelKey | null {
  for (let i = PANEL_ORDER.length - 1; i >= 0; i--) {
    if (isExpanded(PANEL_ORDER[i])) return PANEL_ORDER[i];
  }
  return null;
}

/** Next expanded panel below `key`, or null when `key` is (or precedes only) the filler. */
export function nextExpanded(key: PanelKey): PanelKey | null {
  const start = PANEL_ORDER.indexOf(key);
  for (let i = start + 1; i < PANEL_ORDER.length; i++) {
    if (isExpanded(PANEL_ORDER[i])) return PANEL_ORDER[i];
  }
  return null;
}

/** Whether a resize handle should render on `key`'s bottom edge. */
export function hasHandle(key: PanelKey): boolean {
  return isExpanded(key) && nextExpanded(key) !== null;
}

/** flex shorthand for a panel slot. */
export function panelFlex(key: PanelKey): string {
  if (!isExpanded(key)) return `0 0 ${HEADER_H}px`;
  if (key === fillerPanel()) return '1 1 0';
  return `0 0 ${Math.round(layout.heights[key])}px`;
}

/**
 * Apply a neighbour-splitter drag.
 *
 * `abovePx0` / `belowPx0` are the measured pixel heights of the two panels at
 * drag start; `deltaPx` is the pointer delta since then (positive = drag down).
 *
 * When the lower neighbour is the filler its height is not stored — it absorbs
 * the change automatically — so pass `belowIsFiller=true` and its measured
 * height as `belowPx0` (used only for the clamp).
 */
export function applyResize(
  aboveKey: PanelKey,
  belowKey: PanelKey,
  belowIsFiller: boolean,
  abovePx0: number,
  belowPx0: number,
  deltaPx: number,
): void {
  const maxDelta = belowPx0 - MIN_PANEL; // below / filler can't shrink past MIN
  const minDelta = MIN_PANEL - abovePx0; // above can't shrink past MIN
  const delta = Math.max(minDelta, Math.min(maxDelta, deltaPx));
  layout.heights[aboveKey] = Math.round(abovePx0 + delta);
  if (!belowIsFiller) {
    layout.heights[belowKey] = Math.round(belowPx0 - delta);
  }
  persistLayout();
}
