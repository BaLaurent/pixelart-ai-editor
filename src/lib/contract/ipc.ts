/**
 * Drawkov TS contract — IPC command-name and event-name constants.
 *
 * Values are IDENTICAL to the Rust `drawkov-model::ipc` `pub const CMD_*`
 * and `pub const EVT_*` string literals (canon §5 & §6). Verified byte-for-byte
 * in Phase 5. Do NOT modify values without updating the Rust side.
 */

// ---------------------------------------------------------------------------
// IPC command-name constants (canon §5)
// ---------------------------------------------------------------------------

// draw / edit
export const CMD_NEW_DOCUMENT = 'new_document' as const;
export const CMD_DRAW_PIXEL = 'draw_pixel' as const;
export const CMD_SET_PIXELS = 'set_pixels' as const;
export const CMD_ERASE = 'erase' as const;
export const CMD_CLEAR_LAYER = 'clear_layer' as const;
export const CMD_DRAW_LINE = 'draw_line' as const;
export const CMD_DRAW_RECT = 'draw_rect' as const;
export const CMD_DRAW_ELLIPSE = 'draw_ellipse' as const;
export const CMD_DRAW_CURVE = 'draw_curve' as const;
export const CMD_FILL_BUCKET = 'fill_bucket' as const;
export const CMD_SELECT_REGION = 'select_region' as const;
export const CMD_MOVE_SELECTION = 'move_selection' as const;
export const CMD_COPY = 'copy' as const;
export const CMD_PASTE = 'paste' as const;
export const CMD_DELETE_SELECTION = 'delete_selection' as const;
export const CMD_TRANSFORM_SELECTION = 'transform_selection' as const;
export const CMD_SCALE_SELECTION = 'scale_selection' as const;

// layers
export const CMD_NEW_LAYER = 'new_layer' as const;
export const CMD_DELETE_LAYER = 'delete_layer' as const;
export const CMD_RENAME_LAYER = 'rename_layer' as const;
export const CMD_REORDER_LAYER = 'reorder_layer' as const;
export const CMD_SET_ACTIVE_LAYER = 'set_active_layer' as const;
export const CMD_SET_LAYER_OPACITY = 'set_layer_opacity' as const;
export const CMD_SET_BLEND_MODE = 'set_blend_mode' as const;
export const CMD_MERGE_LAYER = 'merge_layer' as const;
export const CMD_SET_LAYER_VISIBLE = 'set_layer_visible' as const;
export const CMD_SET_LAYER_LOCKED = 'set_layer_locked' as const;
export const CMD_DUPLICATE_LAYER = 'duplicate_layer' as const;
export const CMD_SET_LAYER_GROUP = 'set_layer_group' as const;

// palette
export const CMD_SET_PALETTE = 'set_palette' as const;
export const CMD_SET_COLOR_INDEX = 'set_color_index' as const;
export const CMD_REMAP_PALETTE = 'remap_palette' as const;

// animation
export const CMD_ADD_FRAME = 'add_frame' as const;
export const CMD_DELETE_FRAME = 'delete_frame' as const;
export const CMD_DUPLICATE_FRAME = 'duplicate_frame' as const;
export const CMD_SET_ACTIVE_FRAME = 'set_active_frame' as const;
export const CMD_SET_FRAME_DURATION = 'set_frame_duration' as const;
export const CMD_SET_ONION_SKIN = 'set_onion_skin' as const;
export const CMD_ADD_FRAME_TAG = 'add_frame_tag' as const;
export const CMD_LINK_CEL = 'link_cel' as const;
export const CMD_REORDER_FRAME = 'reorder_frame' as const;

// history
export const CMD_UNDO = 'undo' as const;
export const CMD_REDO = 'redo' as const;

// reads
export const CMD_GET_CANVAS_INFO = 'get_canvas_info' as const;
export const CMD_GET_PIXELS = 'get_pixels' as const;
export const CMD_GET_LAYERS = 'get_layers' as const;
export const CMD_GET_FRAMES = 'get_frames' as const;
export const CMD_GET_PALETTE = 'get_palette' as const;
export const CMD_GET_SELECTION = 'get_selection' as const;

// document lifecycle
export const CMD_OPEN_DOCUMENT = 'open_document' as const;
export const CMD_SAVE_DOCUMENT = 'save_document' as const;
export const CMD_SAVE_DOCUMENT_AS = 'save_document_as' as const;
export const CMD_CLOSE_DOCUMENT = 'close_document' as const;
export const CMD_RECENT_LIST = 'recent_list' as const;
export const CMD_IMPORT_PNG = 'import_png' as const;
export const CMD_IMPORT_IMAGE_LAYER = 'import_image_layer' as const;
/** Payload picks format (png/gif/spritesheet/ora/aseprite), path, and scale. */
export const CMD_EXPORT_IMAGE = 'export_image' as const;
export const CMD_IMPORT_PALETTE = 'import_palette' as const;
export const CMD_EXPORT_PALETTE = 'export_palette' as const;

// macros
export const CMD_RECORD_MACRO = 'record_macro' as const;
export const CMD_PLAY_MACRO = 'play_macro' as const;
export const CMD_LIST_MACROS = 'list_macros' as const;
export const CMD_SAVE_MACRO = 'save_macro' as const;
export const CMD_DELETE_MACRO = 'delete_macro' as const;

// governance
/** Payload: `{ enabled: boolean }` */
export const CMD_MCP_SET_ENABLED = 'mcp_set_enabled' as const;
export const CMD_GET_SERVER_STATUS = 'get_server_status' as const;
export const CMD_GET_MCP_TOKEN = 'get_mcp_token' as const;
export const CMD_SET_MCP_TOKEN = 'set_mcp_token' as const;
export const CMD_REGENERATE_MCP_TOKEN = 'regenerate_mcp_token' as const;
export const CMD_CONSENT_GRANT = 'consent_grant' as const;
export const CMD_CONSENT_DENY = 'consent_deny' as const;
export const CMD_CONSENT_REVOKE = 'consent_revoke' as const;
export const CMD_CONSENT_ESCALATE = 'consent_escalate' as const;
export const CMD_AUDIT_QUERY = 'audit_query' as const;
export const CMD_SETTINGS_GET = 'settings_get' as const;
export const CMD_SETTINGS_SET = 'settings_set' as const;
export const CMD_PANIC = 'panic' as const;
export const CMD_ACK_PRIVACY = 'ack_privacy_notice' as const;

// ---------------------------------------------------------------------------
// Event-name constants (canon §6)
// ---------------------------------------------------------------------------

/** Emitted whenever the document changes. Payload: `{ revision: number, dirty?: { x, y, w, h } }`. */
export const EVT_DOC_UPDATED = 'doc-updated' as const;

/** Emitted when the timeline (frames/tags) changes. */
export const EVT_TIMELINE_UPDATED = 'timeline-updated' as const;

/** Emitted when an MCP client requests elevated consent. Payload: `{ client_id: string, client_name: string }`. */
export const EVT_CONSENT_REQUEST = 'consent-request' as const;

/** Emitted when a new audit entry is appended. */
export const EVT_AUDIT_APPENDED = 'audit-appended' as const;
