import type { Color, Command, Coord } from '$lib/contract';

/**
 * Describes the canvas viewport transform applied by the renderer.
 * All positions are in CSS client pixels.
 */
export interface ViewState {
  /** Scale: one canvas pixel occupies this many screen pixels. */
  zoom: number;
  /** Horizontal pan offset in screen pixels (applied before zoom). */
  panX: number;
  /** Vertical pan offset in screen pixels (applied before zoom). */
  panY: number;
  /** Canvas document width in canvas pixels. */
  canvasWidth: number;
  /** Canvas document height in canvas pixels. */
  canvasHeight: number;
  /** Bounding rect of the canvas DOM element (from getBoundingClientRect). */
  rect: { left: number; top: number; width: number; height: number };
}

export type BrushPattern = 'checkerboard' | 'dots' | 'horizontal' | 'vertical' | 'diagonal_down' | 'diagonal_up';

export interface BrushSettings {
  /** Pixel brush radius. 1 = single pixel, 2 = small circle, etc. */
  size: number;
  dithering: boolean;
  pattern: BrushPattern | null;
  /** When true, the pattern mask is inverted (paints the cells it would otherwise skip). */
  invert: boolean;
}

export interface PointerEventData {
  clientX: number;
  clientY: number;
  buttons: number;
}

/**
 * Fired by the pipette tool instead of a Command.
 * FeShell resolves the actual color (via get_pixels IPC or FeRender pixel buffer)
 * and updates the active color state.
 */
export type OnPickColor = (at: Coord) => void;

/** Context injected into every tool handler call. */
export interface ToolCtx {
  view: ViewState;
  /** Current foreground color: '#rrggbbaa' (RGBA) or decimal-index string (indexed mode). */
  color: Color;
  /** Active layer index; null = backend uses its own active layer. */
  layer: number | null;
  brush: BrushSettings;
  /** Pipette fires this instead of a Command. Optional — only wire when needed. */
  onPickColor?: OnPickColor;
}

/** Live shape preview emitted by shape tools during a drag. */
export interface ShapePreview {
  kind: 'line' | 'rect' | 'ellipse' | 'curve';
  color: Color;
  filled: boolean;
  // line / rect use from+to; ellipse uses center+rx+ry; curve uses points
  from?: Coord;
  to?: Coord;
  center?: Coord;
  rx?: number;
  ry?: number;
  points?: Coord[];
}

/** Live selection feedback emitted by select tools during a drag. */
export interface SelectionPreview {
  /** Rectangular marquee (rect mode), corners inclusive. */
  rect?: { from: Coord; to: Coord };
  /** Freehand lasso path in canvas pixels. */
  path?: Coord[];
}

/** Common interface that every tool handler implements. */
export interface ToolHandler {
  onPointerDown(ev: PointerEventData, ctx: ToolCtx): Command[];
  onPointerMove(ev: PointerEventData, ctx: ToolCtx): Command[];
  onPointerUp(ev: PointerEventData, ctx: ToolCtx): Command[];
  /** Shape tools expose live drag preview for the renderer overlay. */
  getPreview?(): ShapePreview | null;
  /** Select tools expose a live marquee/path preview for the renderer overlay. */
  getSelectionPreview?(): SelectionPreview | null;
  /**
   * Freehand tools (pencil/eraser) expose the pixels painted so far in the
   * active stroke, so the overlay can show them live before the stroke commits.
   * Returns null when no stroke is in progress.
   */
  getStrokePreview?(): { pixels: Coord[] } | null;
  /** Cancel active drag (pointer capture lost, Escape key). */
  cancel(): void;
}
