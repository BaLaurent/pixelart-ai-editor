//! IPC command-name constants and event-name constants.
//!
//! Every `CMD_*` and `EVT_*` value matches the wire string exactly; the TypeScript
//! `src/lib/contract` mirrors these with identical string values so they can never
//! drift independently.
//!
//! # Draw / Edit
pub const CMD_NEW_DOCUMENT: &str = "new_document";
pub const CMD_DRAW_PIXEL: &str = "draw_pixel";
pub const CMD_SET_PIXELS: &str = "set_pixels";
pub const CMD_ERASE: &str = "erase";
pub const CMD_CLEAR_LAYER: &str = "clear_layer";
pub const CMD_DRAW_LINE: &str = "draw_line";
pub const CMD_DRAW_RECT: &str = "draw_rect";
pub const CMD_DRAW_ELLIPSE: &str = "draw_ellipse";
pub const CMD_DRAW_CURVE: &str = "draw_curve";
pub const CMD_FILL_BUCKET: &str = "fill_bucket";
pub const CMD_SELECT_REGION: &str = "select_region";
pub const CMD_MOVE_SELECTION: &str = "move_selection";
pub const CMD_COPY: &str = "copy";
pub const CMD_PASTE: &str = "paste";
pub const CMD_DELETE_SELECTION: &str = "delete_selection";
pub const CMD_TRANSFORM_SELECTION: &str = "transform_selection";
pub const CMD_SCALE_SELECTION: &str = "scale_selection";

// # Layers
pub const CMD_NEW_LAYER: &str = "new_layer";
pub const CMD_DELETE_LAYER: &str = "delete_layer";
pub const CMD_RENAME_LAYER: &str = "rename_layer";
pub const CMD_REORDER_LAYER: &str = "reorder_layer";
pub const CMD_SET_ACTIVE_LAYER: &str = "set_active_layer";
pub const CMD_SET_LAYER_OPACITY: &str = "set_layer_opacity";
pub const CMD_SET_BLEND_MODE: &str = "set_blend_mode";
pub const CMD_MERGE_LAYER: &str = "merge_layer";
pub const CMD_SET_LAYER_VISIBLE: &str = "set_layer_visible";
pub const CMD_SET_LAYER_LOCKED: &str = "set_layer_locked";
pub const CMD_DUPLICATE_LAYER: &str = "duplicate_layer";
pub const CMD_SET_LAYER_GROUP: &str = "set_layer_group";

// # Palette
pub const CMD_SET_PALETTE: &str = "set_palette";
pub const CMD_SET_COLOR_INDEX: &str = "set_color_index";
pub const CMD_REMAP_PALETTE: &str = "remap_palette";

// # Animation
pub const CMD_ADD_FRAME: &str = "add_frame";
pub const CMD_DELETE_FRAME: &str = "delete_frame";
pub const CMD_DUPLICATE_FRAME: &str = "duplicate_frame";
pub const CMD_SET_ACTIVE_FRAME: &str = "set_active_frame";
pub const CMD_SET_FRAME_DURATION: &str = "set_frame_duration";
pub const CMD_SET_ONION_SKIN: &str = "set_onion_skin";
pub const CMD_ADD_FRAME_TAG: &str = "add_frame_tag";
pub const CMD_LINK_CEL: &str = "link_cel";
pub const CMD_REORDER_FRAME: &str = "reorder_frame";

// # History
pub const CMD_UNDO: &str = "undo";
pub const CMD_REDO: &str = "redo";

// # Reads (MCP tool names; RO per capability table)
pub const CMD_GET_CANVAS_INFO: &str = "get_canvas_info";
pub const CMD_GET_PIXELS: &str = "get_pixels";
pub const CMD_GET_LAYERS: &str = "get_layers";
pub const CMD_GET_FRAMES: &str = "get_frames";
pub const CMD_GET_PALETTE: &str = "get_palette";

// # Document lifecycle
pub const CMD_OPEN_DOCUMENT: &str = "open_document";
pub const CMD_SAVE_DOCUMENT: &str = "save_document";
pub const CMD_SAVE_DOCUMENT_AS: &str = "save_document_as";
pub const CMD_CLOSE_DOCUMENT: &str = "close_document";
pub const CMD_RECENT_LIST: &str = "recent_list";
pub const CMD_IMPORT_PNG: &str = "import_png";
pub const CMD_IMPORT_IMAGE_LAYER: &str = "import_image_layer";
pub const CMD_EXPORT_IMAGE: &str = "export_image";
pub const CMD_IMPORT_PALETTE: &str = "import_palette";
pub const CMD_EXPORT_PALETTE: &str = "export_palette";

// # Macros
pub const CMD_RECORD_MACRO: &str = "record_macro";
pub const CMD_PLAY_MACRO: &str = "play_macro";
pub const CMD_LIST_MACROS: &str = "list_macros";
pub const CMD_SAVE_MACRO: &str = "save_macro";
pub const CMD_DELETE_MACRO: &str = "delete_macro";

// # Governance / MCP controls
pub const CMD_MCP_SET_ENABLED: &str = "mcp_set_enabled";
pub const CMD_GET_SERVER_STATUS: &str = "get_server_status";
pub const CMD_CONSENT_GRANT: &str = "consent_grant";
pub const CMD_CONSENT_DENY: &str = "consent_deny";
pub const CMD_CONSENT_REVOKE: &str = "consent_revoke";
pub const CMD_CONSENT_ESCALATE: &str = "consent_escalate";
pub const CMD_AUDIT_QUERY: &str = "audit_query";
pub const CMD_SETTINGS_GET: &str = "settings_get";
pub const CMD_SETTINGS_SET: &str = "settings_set";
pub const CMD_PANIC: &str = "panic";
pub const CMD_ACK_PRIVACY: &str = "ack_privacy_notice";

// # Events (§6) — emitted by the backend, consumed by the frontend
/// Emitted whenever the canvas revision advances. Payload: `{ revision: u64, dirty?: {x,y,w,h} }`.
pub const EVT_DOC_UPDATED: &str = "doc-updated";
/// Emitted when the frame/tag timeline changes.
pub const EVT_TIMELINE_UPDATED: &str = "timeline-updated";
/// Emitted when the MCP layer requests human consent. Payload: `{ client_id, client_name }`.
pub const EVT_CONSENT_REQUEST: &str = "consent-request";
/// Emitted when a new audit entry is appended.
pub const EVT_AUDIT_APPENDED: &str = "audit-appended";
