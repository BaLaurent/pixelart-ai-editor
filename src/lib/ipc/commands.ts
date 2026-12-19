/**
 * Drawkov typed IPC command wrappers.
 *
 * Every public function here calls Tauri's `invoke` with the correct command
 * name (from contract CMD_* constants) and a typed payload.  No business logic
 * lives here — it is a thin but fully-typed translation layer.
 */

import { invoke } from '@tauri-apps/api/core';
import type {
  Command,
  Receipt,
  DocInfo,
  LayerInfo,
  FrameInfo,
  PaletteInfo,
  SelectionMask,
  ColorMode,
  Mode,
} from '$lib/contract';
import {
  CMD_NEW_DOCUMENT,
  CMD_GET_CANVAS_INFO,
  CMD_GET_LAYERS,
  CMD_GET_FRAMES,
  CMD_GET_PALETTE,
  CMD_GET_SELECTION,
  CMD_OPEN_DOCUMENT,
  CMD_SAVE_DOCUMENT,
  CMD_SAVE_DOCUMENT_AS,
  CMD_CLOSE_DOCUMENT,
  CMD_RECENT_LIST,
  CMD_IMPORT_PNG,
  CMD_IMPORT_IMAGE_LAYER,
  CMD_EXPORT_IMAGE,
  CMD_IMPORT_PALETTE,
  CMD_EXPORT_PALETTE,
  CMD_RECORD_MACRO,
  CMD_PLAY_MACRO,
  CMD_LIST_MACROS,
  CMD_SAVE_MACRO,
  CMD_DELETE_MACRO,
  CMD_MCP_SET_ENABLED,
  CMD_GET_SERVER_STATUS,
  CMD_GET_MCP_TOKEN,
  CMD_SET_MCP_TOKEN,
  CMD_REGENERATE_MCP_TOKEN,
  CMD_CONSENT_GRANT,
  CMD_CONSENT_DENY,
  CMD_CONSENT_REVOKE,
  CMD_CONSENT_ESCALATE,
  CMD_AUDIT_QUERY,
  CMD_SETTINGS_GET,
  CMD_SETTINGS_SET,
  CMD_PANIC,
  CMD_ACK_PRIVACY,
} from '$lib/contract';
import type { GovernanceSettings, AuditEntry } from '$lib/panels/governance/types.js';

// ---------------------------------------------------------------------------
// Draw / edit / layer / palette / animation / history
// ---------------------------------------------------------------------------

/**
 * Submit any engine Command (draw, layer, palette, animation, history).
 * The backend dispatches on `cmd.type`.
 */
export function submitCommand(cmd: Command): Promise<Receipt> {
  return invoke<Receipt>('submit_command', { cmd });
}

// ---------------------------------------------------------------------------
// Document lifecycle
// ---------------------------------------------------------------------------

export function newDocument(width: number, height: number, mode: ColorMode): Promise<void> {
  return invoke<void>(CMD_NEW_DOCUMENT, { width, height, mode });
}

export function openDocument(path: string): Promise<void> {
  return invoke<void>(CMD_OPEN_DOCUMENT, { path });
}

export function saveDocument(): Promise<void> {
  return invoke<void>(CMD_SAVE_DOCUMENT);
}

export function saveDocumentAs(path: string): Promise<void> {
  return invoke<void>(CMD_SAVE_DOCUMENT_AS, { path });
}

export function closeDocument(): Promise<void> {
  return invoke<void>(CMD_CLOSE_DOCUMENT);
}

export function recentList(): Promise<string[]> {
  return invoke<string[]>(CMD_RECENT_LIST);
}

export function importPng(path: string): Promise<Receipt> {
  return invoke<Receipt>(CMD_IMPORT_PNG, { path });
}

export function importImageLayer(path: string): Promise<Receipt> {
  return invoke<Receipt>(CMD_IMPORT_IMAGE_LAYER, { path });
}

export interface ExportImageArgs {
  path: string;
  format: 'png' | 'gif' | 'spritesheet' | 'ora' | 'aseprite';
  scale?: number;
  frame?: number;
}

export function exportImage(args: ExportImageArgs): Promise<void> {
  return invoke<void>(CMD_EXPORT_IMAGE, { ...args } as Record<string, unknown>);
}

export type PaletteFileFormat = 'pal' | 'gpl' | 'ase' | 'png';

export function importPalette(format: PaletteFileFormat, path: string): Promise<void> {
  return invoke<void>(CMD_IMPORT_PALETTE, { format, path });
}

export function exportPalette(format: PaletteFileFormat, path: string): Promise<void> {
  return invoke<void>(CMD_EXPORT_PALETTE, { format, path });
}

// ---------------------------------------------------------------------------
// Reads
// ---------------------------------------------------------------------------

export function getCanvasInfo(): Promise<DocInfo> {
  return invoke<DocInfo>(CMD_GET_CANVAS_INFO);
}

/**
 * Fetch raw RGBA8 pixel data for one full cel (layer index × frame index).
 * Returns an `ArrayBuffer` of `docWidth * docHeight * 4` bytes (raw IPC payload,
 * not a JSON number array).
 */
export function getCelPixels(layer: number, frame: number): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>('get_cel_pixels', { layer, frame });
}

/**
 * Fetch raw RGBA8 pixel data for one rectangular window of a cel — backs the
 * incremental dirty-rect commit path. Returns an `ArrayBuffer` of
 * `rect.w * rect.h * 4` bytes, row-major.
 */
export function getCelPixelsRect(
  layer: number,
  frame: number,
  rect: { x: number; y: number; w: number; h: number },
): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>('get_cel_pixels_rect', {
    layer,
    frame,
    x: rect.x,
    y: rect.y,
    w: rect.w,
    h: rect.h,
  });
}

export function getLayers(): Promise<LayerInfo[]> {
  return invoke<LayerInfo[]>(CMD_GET_LAYERS);
}

export function getFrames(): Promise<FrameInfo[]> {
  return invoke<FrameInfo[]>(CMD_GET_FRAMES);
}

export function getPalette(): Promise<PaletteInfo> {
  return invoke<PaletteInfo>(CMD_GET_PALETTE);
}

export function getSelection(): Promise<SelectionMask | null> {
  return invoke<SelectionMask | null>(CMD_GET_SELECTION);
}

// ---------------------------------------------------------------------------
// Macros
// ---------------------------------------------------------------------------

export function recordMacro(name: string): Promise<void> {
  return invoke<void>(CMD_RECORD_MACRO, { name });
}

export function playMacro(name: string): Promise<Receipt> {
  return invoke<Receipt>(CMD_PLAY_MACRO, { name });
}

export function listMacros(): Promise<string[]> {
  return invoke<string[]>(CMD_LIST_MACROS);
}

export function saveMacro(name: string): Promise<void> {
  return invoke<void>(CMD_SAVE_MACRO, { name });
}

export function deleteMacro(name: string): Promise<void> {
  return invoke<void>(CMD_DELETE_MACRO, { name });
}

// ---------------------------------------------------------------------------
// Governance
// ---------------------------------------------------------------------------

export interface ServerStatus {
  enabled: boolean;
  port: number | null;
  url: string;
  token: string;
}

export function mcpSetEnabled(enabled: boolean): Promise<ServerStatus> {
  return invoke<ServerStatus>(CMD_MCP_SET_ENABLED, { enabled });
}

export function getServerStatus(): Promise<ServerStatus> {
  return invoke<ServerStatus>(CMD_GET_SERVER_STATUS);
}

export function getMcpToken(): Promise<string> {
  return invoke<string>(CMD_GET_MCP_TOKEN);
}

export function setMcpToken(token: string): Promise<void> {
  return invoke<void>(CMD_SET_MCP_TOKEN, { token });
}

export function regenerateMcpToken(): Promise<string> {
  return invoke<string>(CMD_REGENERATE_MCP_TOKEN);
}

export function consentGrant(mode: Mode, clientId: string): Promise<void> {
  return invoke<void>(CMD_CONSENT_GRANT, { mode, clientId });
}

export function consentDeny(clientId: string): Promise<void> {
  return invoke<void>(CMD_CONSENT_DENY, { clientId });
}

export function consentRevoke(): Promise<void> {
  return invoke<void>(CMD_CONSENT_REVOKE);
}

export function consentEscalate(): Promise<void> {
  return invoke<void>(CMD_CONSENT_ESCALATE);
}

export interface AuditQueryFilter {
  kind?: string;
  since?: number;
  limit?: number;
}

export function auditQuery(filter?: AuditQueryFilter): Promise<AuditEntry[]> {
  return invoke<AuditEntry[]>(CMD_AUDIT_QUERY, { filter: filter ?? {} });
}

export function settingsGet(): Promise<GovernanceSettings> {
  return invoke<GovernanceSettings>(CMD_SETTINGS_GET);
}

export function settingsSet(settings: GovernanceSettings): Promise<void> {
  return invoke<void>(CMD_SETTINGS_SET, { settings });
}

export function panicStop(): Promise<void> {
  return invoke<void>(CMD_PANIC);
}

export function ackPrivacy(): Promise<void> {
  return invoke<void>(CMD_ACK_PRIVACY);
}
