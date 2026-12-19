/**
 * Drawkov TS contract — data model layer.
 *
 * This file mirrors `drawkov-model` exactly per the Drawkov cross-boundary
 * CONTRACT CANON. String-literal union values must match the Rust serde
 * `rename_all = "snake_case"` wire format (verified in Phase 5).
 */

// ---------------------------------------------------------------------------
// Primitive aliases
// ---------------------------------------------------------------------------

/** Integer pixel coordinate (top-left origin). */
export interface Coord {
  x: number;
  y: number;
}

/**
 * Color crossing the IPC boundary as a string.
 * RGBA mode  → `"#rrggbbaa"` (8 lowercase hex digits, alpha always included).
 * Indexed mode → decimal index as a bare string, e.g. `"5"`.
 */
export type Color = string;

// ---------------------------------------------------------------------------
// Enums (string-literal unions matching Rust `rename_all = "snake_case"`)
// ---------------------------------------------------------------------------

/** Document color space. Wire values: `"rgba"` | `"indexed"`. */
export type ColorMode = 'rgba' | 'indexed';

/**
 * Layer compositing blend mode.
 * Wire values mirror Rust snake_case rename.
 */
export type BlendMode =
  | 'normal'
  | 'multiply'
  | 'screen'
  | 'overlay'
  | 'add'
  | 'subtract'
  | 'darken'
  | 'lighten';

/** Frame-tag playback direction. */
export type TagDirection = 'forward' | 'reverse' | 'ping_pong';

/**
 * Rigid / reflective transform applied to the active selection.
 * Wire values mirror Rust `TransformOp` snake_case rename.
 */
export type TransformOp = 'flip_h' | 'flip_v' | 'rotate_cw' | 'rotate_ccw' | 'rotate_180';

/** MCP audit event kind. */
export type AuditKind = 'tool_call' | 'resource_read' | 'consent' | 'panic' | 'denied';

/** MCP consent access mode. */
export type Mode = 'ro' | 'rw';

// ---------------------------------------------------------------------------
// Read DTOs (canon §3) — field names are snake_case to match serde output
// ---------------------------------------------------------------------------

/** Top-level document metadata returned by `get_canvas_info`. */
export interface DocInfo {
  id: string;
  name: string;
  width: number;
  height: number;
  color_mode: ColorMode;
  active_frame: number;
  active_layer: number;
  layer_count: number;
  frame_count: number;
  revision: number;
}

/** Single layer metadata returned by `get_layers`. */
export interface LayerInfo {
  id: string;
  z_order: number;
  name: string;
  opacity: number;
  blend_mode: BlendMode;
  visible: boolean;
  locked: boolean;
  group_id: string | null;
}

/** Single frame metadata returned by `get_frames`. */
export interface FrameInfo {
  id: string;
  index: number;
  duration_ms: number;
}

/** Frame tag metadata. */
export interface TagInfo {
  id: string;
  name: string;
  from_frame: number;
  to_frame: number;
  direction: TagDirection;
}

/**
 * Palette metadata returned by `get_palette`.
 * `colors` is an array of raw RGBA quads: `[r, g, b, a][]`.
 */
export interface PaletteInfo {
  id: string;
  name: string;
  indexed: boolean;
  colors: [number, number, number, number][];
}

/**
 * Full active-selection pixel mask, returned by the `get_selection` IPC query.
 * `null` over the wire when nothing is selected. Used to reconcile the FE
 * selection overlay to the authoritative backend selection.
 */
export interface SelectionMask {
  layer: number;
  pixels: Coord[];
}

/** Returned by every write command on success. */
export interface Receipt {
  revision: number;
  affected: number;
  history_id: string;
}

// ---------------------------------------------------------------------------
// Command discriminated union (canon §4)
//
// Every variant has a `type` field matching the snake_case CMD_* constant
// value so that `JSON.stringify(cmd)` produces the exact wire payload.
// Layer targeting: `layer_id` (a layer UUID) takes precedence over `layer_name`;
// when both are absent, draw/selection commands fall back to the active layer.
// `layer` is a legacy z-index tombstone — deserialize/compat only, NEVER
// authored by the frontend (target via layer_id/layer_name instead).
// ---------------------------------------------------------------------------

// --- draw / edit ---

export interface CmdNewDocument {
  type: 'new_document';
  width: number;
  height: number;
  mode: ColorMode;
  palette?: PaletteInfo | null;
}

export interface CmdDrawPixel {
  type: 'draw_pixel';
  layer?: number | null;
  layer_id?: string | null;
  layer_name?: string | null;
  at: Coord;
  color: Color;
}

export interface CmdSetPixels {
  type: 'set_pixels';
  layer?: number | null;
  layer_id?: string | null;
  layer_name?: string | null;
  pixels: Array<{ at: Coord; color: Color }>;
}

export interface CmdErase {
  type: 'erase';
  layer?: number | null;
  layer_id?: string | null;
  layer_name?: string | null;
  at: Coord;
}

export interface CmdClearLayer {
  type: 'clear_layer';
  layer?: number | null; // legacy z-index tombstone — deserialize/compat only, NEVER author; target via layer_id/layer_name
  layer_id?: string | null;
  layer_name?: string | null;
}

export interface CmdDrawLine {
  type: 'draw_line';
  layer?: number | null;
  layer_id?: string | null;
  layer_name?: string | null;
  from: Coord;
  to: Coord;
  color: Color;
}

export interface CmdDrawRect {
  type: 'draw_rect';
  layer?: number | null;
  layer_id?: string | null;
  layer_name?: string | null;
  from: Coord;
  to: Coord;
  color: Color;
  filled: boolean;
}

export interface CmdDrawEllipse {
  type: 'draw_ellipse';
  layer?: number | null;
  layer_id?: string | null;
  layer_name?: string | null;
  center: Coord;
  rx: number;
  ry: number;
  color: Color;
  filled: boolean;
}

export interface CmdDrawCurve {
  type: 'draw_curve';
  layer?: number | null;
  layer_id?: string | null;
  layer_name?: string | null;
  points: Coord[];
  color: Color;
}

export interface CmdFillBucket {
  type: 'fill_bucket';
  layer?: number | null;
  layer_id?: string | null;
  layer_name?: string | null;
  at: Coord;
  color: Color;
}

export interface CmdSelectRegion {
  type: 'select_region';
  layer?: number | null;
  layer_id?: string | null;
  layer_name?: string | null;
  from: Coord;
  to: Coord;
}

export interface CmdMoveSelection {
  type: 'move_selection';
  /** Signed horizontal offset in pixels. */
  dx: number;
  /** Signed vertical offset in pixels. */
  dy: number;
}

export interface CmdCopy {
  type: 'copy';
}

export interface CmdPaste {
  type: 'paste';
  at?: Coord | null;
  layer?: number | null;
  layer_id?: string | null;
  layer_name?: string | null;
}

export interface CmdDeleteSelection {
  type: 'delete_selection';
}

export interface CmdSelectMask {
  type: 'select_mask';
  layer?: number | null;
  layer_id?: string | null;
  layer_name?: string | null;
  pixels: Coord[];
}

export interface CmdClearSelection {
  type: 'clear_selection';
}

/**
 * Flip / rotate the active selection in place (footprint preserved for flips and
 * 180°, swapped W×H for 90° rotates, anchored at the selection's bounding-box
 * top-left and clipped to the canvas).
 */
export interface CmdTransformSelection {
  type: 'transform_selection';
  op: TransformOp;
}

/**
 * Nearest-neighbour resample of the active selection's bounding-box content into
 * a `width`×`height` rectangle whose top-left is `origin` (clipped to canvas).
 */
export interface CmdScaleSelection {
  type: 'scale_selection';
  /** Top-left of the destination rectangle, in canvas pixels. */
  origin: Coord;
  /** Destination width in pixels (≥ 1). */
  width: number;
  /** Destination height in pixels (≥ 1). */
  height: number;
}

// --- layers ---

export interface CmdNewLayer {
  type: 'new_layer';
  name?: string;
  above?: number | null;
}

export interface CmdDeleteLayer {
  type: 'delete_layer';
  layer?: number | null; // legacy z-index tombstone — deserialize/compat only, NEVER author; target via layer_id/layer_name
  layer_id?: string | null;
  layer_name?: string | null;
}

export interface CmdRenameLayer {
  type: 'rename_layer';
  layer?: number | null; // legacy z-index tombstone — deserialize/compat only, NEVER author; target via layer_id/layer_name
  layer_id?: string | null;
  layer_name?: string | null;
  name: string;
}

export interface CmdReorderLayer {
  type: 'reorder_layer';
  layer?: number | null; // legacy z-index tombstone — deserialize/compat only, NEVER author; target via layer_id/layer_name
  layer_id?: string | null;
  layer_name?: string | null;
  z_order: number;
}

export interface CmdSetActiveLayer {
  type: 'set_active_layer';
  layer?: number | null; // legacy z-index tombstone — deserialize/compat only, NEVER author; target via layer_id/layer_name
  layer_id?: string | null;
  layer_name?: string | null;
}

export interface CmdSetLayerOpacity {
  type: 'set_layer_opacity';
  layer?: number | null; // legacy z-index tombstone — deserialize/compat only, NEVER author; target via layer_id/layer_name
  layer_id?: string | null;
  layer_name?: string | null;
  opacity: number;
}

export interface CmdSetBlendMode {
  type: 'set_blend_mode';
  layer?: number | null; // legacy z-index tombstone — deserialize/compat only, NEVER author; target via layer_id/layer_name
  layer_id?: string | null;
  layer_name?: string | null;
  blend_mode: BlendMode;
}

export interface CmdMergeLayer {
  type: 'merge_layer';
  layer?: number | null; // legacy z-index tombstone — deserialize/compat only, NEVER author; target via layer_id/layer_name
  layer_id?: string | null;
  layer_name?: string | null;
}

export interface CmdSetLayerVisible {
  type: 'set_layer_visible';
  layer?: number | null; // legacy z-index tombstone — deserialize/compat only, NEVER author; target via layer_id/layer_name
  layer_id?: string | null;
  layer_name?: string | null;
  visible: boolean;
}

export interface CmdSetLayerLocked {
  type: 'set_layer_locked';
  layer?: number | null; // legacy z-index tombstone — deserialize/compat only, NEVER author; target via layer_id/layer_name
  layer_id?: string | null;
  layer_name?: string | null;
  locked: boolean;
}

export interface CmdDuplicateLayer {
  type: 'duplicate_layer';
  layer?: number | null; // legacy z-index tombstone — deserialize/compat only, NEVER author; target via layer_id/layer_name
  layer_id?: string | null;
  layer_name?: string | null;
}

export interface CmdSetLayerGroup {
  type: 'set_layer_group';
  layer?: number | null; // legacy z-index tombstone — deserialize/compat only, NEVER author; target via layer_id/layer_name
  layer_id?: string | null;
  layer_name?: string | null;
  /** Target group (folder) layer UUID; `null` removes the layer from any group. */
  group_id: string | null;
}

// --- palette ---

export interface CmdSetPalette {
  type: 'set_palette';
  palette: PaletteInfo;
}

export interface CmdSetColorIndex {
  type: 'set_color_index';
  index: number;
  color: Color;
}

export interface CmdRemapPalette {
  type: 'remap_palette';
  /** Mapping from old index to new index, length == palette size. */
  mapping: number[];
}

// --- animation ---

export interface CmdAddFrame {
  type: 'add_frame';
  after?: number | null;
}

export interface CmdDeleteFrame {
  type: 'delete_frame';
  index: number;
}

export interface CmdDuplicateFrame {
  type: 'duplicate_frame';
  index: number;
}

export interface CmdSetActiveFrame {
  type: 'set_active_frame';
  index: number;
}

export interface CmdSetFrameDuration {
  type: 'set_frame_duration';
  index: number;
  duration_ms: number;
}

export interface CmdSetOnionSkin {
  type: 'set_onion_skin';
  enabled: boolean;
  prev_frames: number;
  next_frames: number;
}

export interface CmdAddFrameTag {
  type: 'add_frame_tag';
  name: string;
  from_frame: number;
  to_frame: number;
  direction: TagDirection;
}

export interface CmdLinkCel {
  type: 'link_cel';
  frame: number;
  layer: number;
  linked_frame: number;
}

export interface CmdReorderFrame {
  type: 'reorder_frame';
  index: number;
  to_index: number;
}

// --- history ---

export interface CmdUndo {
  type: 'undo';
}

export interface CmdRedo {
  type: 'redo';
}

export interface CmdUndoEntry {
  type: 'undo_entry';
  id: string;
}

// ---------------------------------------------------------------------------
// Full Command union
// ---------------------------------------------------------------------------

export type Command =
  | CmdNewDocument
  | CmdDrawPixel
  | CmdSetPixels
  | CmdErase
  | CmdClearLayer
  | CmdDrawLine
  | CmdDrawRect
  | CmdDrawEllipse
  | CmdDrawCurve
  | CmdFillBucket
  | CmdSelectRegion
  | CmdMoveSelection
  | CmdCopy
  | CmdPaste
  | CmdDeleteSelection
  | CmdSelectMask
  | CmdClearSelection
  | CmdTransformSelection
  | CmdScaleSelection
  | CmdNewLayer
  | CmdDeleteLayer
  | CmdRenameLayer
  | CmdReorderLayer
  | CmdSetActiveLayer
  | CmdSetLayerOpacity
  | CmdSetBlendMode
  | CmdMergeLayer
  | CmdSetLayerVisible
  | CmdSetLayerLocked
  | CmdDuplicateLayer
  | CmdSetLayerGroup
  | CmdSetPalette
  | CmdSetColorIndex
  | CmdRemapPalette
  | CmdAddFrame
  | CmdDeleteFrame
  | CmdDuplicateFrame
  | CmdSetActiveFrame
  | CmdSetFrameDuration
  | CmdSetOnionSkin
  | CmdAddFrameTag
  | CmdLinkCel
  | CmdReorderFrame
  | CmdUndo
  | CmdRedo
  | CmdUndoEntry;
