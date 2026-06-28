/**
 * Drawkov render module — barrel export.
 *
 * FeShell imports from here.  The WebGL2 renderer (with Canvas2D fallback)
 * is mounted via `Renderer.mount(canvas, opts)`.
 */

export { Renderer } from './renderer.js';
export type {
  MountOptions,
  CelUpload,
  DirtyRect,
  FrameChangeCallback,
  ViewState,
  OnionParams,
} from './renderer.js';

// Pure utilities FeShell may need directly.
export { fitView, clampZoom } from './view.js';
export type { ViewState as RenderViewState } from './view.js';
export { DEFAULT_ONION_PARAMS } from './onion.js';

// Cursor / brush-preview overlay (drawn on a sibling canvas above the renderer).
export { renderOverlay, footprintOutlineSegments } from './overlay.js';
export type { OverlayInput, LiveStroke, ColoredCell, Segment } from './overlay.js';

// Shader blend-mode constants (useful for any future shader extension).
export {
  BLEND_MODE_NORMAL,
  BLEND_MODE_MULTIPLY,
  BLEND_MODE_SCREEN,
  BLEND_MODE_OVERLAY,
  BLEND_MODE_ADD,
  BLEND_MODE_SUBTRACT,
  BLEND_MODE_DARKEN,
  BLEND_MODE_LIGHTEN,
  blendModeIndex,
} from './shaders/composite.js';
