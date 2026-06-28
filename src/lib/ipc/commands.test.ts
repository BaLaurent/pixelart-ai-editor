/**
 * TASK-430 — IPC commands.ts tests.
 *
 * Mocks `@tauri-apps/api/core` at the module edge and verifies that each
 * typed wrapper calls `invoke` with the correct command name and payload.
 */

import { describe, it, expect, vi, beforeEach } from 'vitest';

const mockInvoke = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/core', () => ({ invoke: mockInvoke }));

import {
  submitCommand,
  newDocument,
  openDocument,
  saveDocument,
  saveDocumentAs,
  closeDocument,
  recentList,
  importPng,
  importImageLayer,
  exportImage,
  importPalette,
  exportPalette,
  getCanvasInfo,
  getCelPixels,
  getLayers,
  getFrames,
  getPalette,
  recordMacro,
  playMacro,
  listMacros,
  saveMacro,
  deleteMacro,
  mcpSetEnabled,
  getServerStatus,
  getMcpToken,
  setMcpToken,
  regenerateMcpToken,
  consentGrant,
  consentDeny,
  consentRevoke,
  consentEscalate,
  auditQuery,
  settingsGet,
  settingsSet,
  panicStop,
  ackPrivacy,
} from './commands.js';
import type { GovernanceSettings } from '$lib/panels/governance/types.js';

beforeEach(() => { mockInvoke.mockReset(); mockInvoke.mockResolvedValue(undefined); });

// ---------------------------------------------------------------------------
describe('submitCommand', () => {
  it('calls invoke("submit_command", { cmd }) with the command object', async () => {
    const cmd = { type: 'draw_pixel' as const, at: { x: 1, y: 2 }, color: '#ff0000ff' };
    await submitCommand(cmd);
    expect(mockInvoke).toHaveBeenCalledWith('submit_command', { cmd });
  });
});

// ---------------------------------------------------------------------------
describe('lifecycle commands', () => {
  it('newDocument passes width, height, mode', async () => {
    await newDocument(32, 32, 'rgba');
    expect(mockInvoke).toHaveBeenCalledWith('new_document', { width: 32, height: 32, mode: 'rgba' });
  });

  it('openDocument passes path', async () => {
    await openDocument('/tmp/test.drawkov');
    expect(mockInvoke).toHaveBeenCalledWith('open_document', { path: '/tmp/test.drawkov' });
  });

  it('saveDocument calls the right command', async () => {
    await saveDocument();
    expect(mockInvoke).toHaveBeenCalledWith('save_document');
  });

  it('saveDocumentAs passes path', async () => {
    await saveDocumentAs('/tmp/out.drawkov');
    expect(mockInvoke).toHaveBeenCalledWith('save_document_as', { path: '/tmp/out.drawkov' });
  });

  it('closeDocument calls the right command', async () => {
    await closeDocument();
    expect(mockInvoke).toHaveBeenCalledWith('close_document');
  });

  it('recentList calls the right command', async () => {
    await recentList();
    expect(mockInvoke).toHaveBeenCalledWith('recent_list');
  });

  it('importPng passes path', async () => {
    await importPng('/tmp/sprite.png');
    expect(mockInvoke).toHaveBeenCalledWith('import_png', { path: '/tmp/sprite.png' });
  });

  it('importImageLayer passes path', async () => {
    await importImageLayer('/tmp/ref.jpg');
    expect(mockInvoke).toHaveBeenCalledWith('import_image_layer', { path: '/tmp/ref.jpg' });
  });

  it('exportImage passes all args', async () => {
    await exportImage({ path: '/tmp/out.png', format: 'png', scale: 2 });
    expect(mockInvoke).toHaveBeenCalledWith('export_image', expect.objectContaining({ path: '/tmp/out.png', format: 'png', scale: 2 }));
  });

  it('importPalette passes format and path', async () => {
    await importPalette('gpl', '/tmp/palette.gpl');
    expect(mockInvoke).toHaveBeenCalledWith('import_palette', { format: 'gpl', path: '/tmp/palette.gpl' });
  });

  it('exportPalette passes format and path', async () => {
    await exportPalette('pal', '/tmp/out.pal');
    expect(mockInvoke).toHaveBeenCalledWith('export_palette', { format: 'pal', path: '/tmp/out.pal' });
  });
});

// ---------------------------------------------------------------------------
describe('read commands', () => {
  it('getCanvasInfo calls the right command', async () => {
    await getCanvasInfo();
    expect(mockInvoke).toHaveBeenCalledWith('get_canvas_info');
  });

  it('getCelPixels passes layer and frame', async () => {
    await getCelPixels(0, 1);
    expect(mockInvoke).toHaveBeenCalledWith('get_cel_pixels', { layer: 0, frame: 1 });
  });

  it('getLayers calls the right command', async () => {
    await getLayers();
    expect(mockInvoke).toHaveBeenCalledWith('get_layers');
  });

  it('getFrames calls the right command', async () => {
    await getFrames();
    expect(mockInvoke).toHaveBeenCalledWith('get_frames');
  });

  it('getPalette calls the right command', async () => {
    await getPalette();
    expect(mockInvoke).toHaveBeenCalledWith('get_palette');
  });
});

// ---------------------------------------------------------------------------
describe('macro commands', () => {
  it('recordMacro passes name', async () => {
    await recordMacro('my-macro');
    expect(mockInvoke).toHaveBeenCalledWith('record_macro', { name: 'my-macro' });
  });

  it('playMacro passes name', async () => {
    await playMacro('my-macro');
    expect(mockInvoke).toHaveBeenCalledWith('play_macro', { name: 'my-macro' });
  });

  it('listMacros calls the right command', async () => {
    await listMacros();
    expect(mockInvoke).toHaveBeenCalledWith('list_macros');
  });

  it('saveMacro passes name', async () => {
    await saveMacro('my-macro');
    expect(mockInvoke).toHaveBeenCalledWith('save_macro', { name: 'my-macro' });
  });

  it('deleteMacro passes name', async () => {
    await deleteMacro('my-macro');
    expect(mockInvoke).toHaveBeenCalledWith('delete_macro', { name: 'my-macro' });
  });
});

// ---------------------------------------------------------------------------
describe('governance commands', () => {
  it('mcpSetEnabled passes enabled flag and returns the server status', async () => {
    const status = { enabled: true, port: 7717, url: 'http://127.0.0.1:7717/mcp', token: 'secret-token' };
    mockInvoke.mockResolvedValueOnce(status);
    const result = await mcpSetEnabled(true);
    expect(mockInvoke).toHaveBeenCalledWith('mcp_set_enabled', { enabled: true });
    expect(result).toEqual(status);
  });

  it('getServerStatus calls the right command', async () => {
    await getServerStatus();
    expect(mockInvoke).toHaveBeenCalledWith('get_server_status');
  });

  it('consentGrant passes mode and clientId', async () => {
    await consentGrant('rw', 'client-abc');
    expect(mockInvoke).toHaveBeenCalledWith('consent_grant', { mode: 'rw', clientId: 'client-abc' });
  });

  it('consentDeny passes clientId', async () => {
    await consentDeny('client-abc');
    expect(mockInvoke).toHaveBeenCalledWith('consent_deny', { clientId: 'client-abc' });
  });

  it('consentRevoke calls the right command', async () => {
    await consentRevoke();
    expect(mockInvoke).toHaveBeenCalledWith('consent_revoke');
  });

  it('consentEscalate calls the right command', async () => {
    await consentEscalate();
    expect(mockInvoke).toHaveBeenCalledWith('consent_escalate');
  });

  it('auditQuery passes filter', async () => {
    await auditQuery({ kind: 'tool_call', limit: 50 });
    expect(mockInvoke).toHaveBeenCalledWith('audit_query', { filter: { kind: 'tool_call', limit: 50 } });
  });

  it('auditQuery with no args passes empty filter', async () => {
    await auditQuery();
    expect(mockInvoke).toHaveBeenCalledWith('audit_query', { filter: {} });
  });

  it('settingsGet calls the right command', async () => {
    await settingsGet();
    expect(mockInvoke).toHaveBeenCalledWith('settings_get');
  });

  it('settingsSet passes settings object', async () => {
    const s: GovernanceSettings = {
      port_mode: { fixed: 7717 },
      autosave_interval_secs: 10,
      feedback_verbosity: 'full',
      default_onion: { enabled: true, count: 2, opacity: 0.5 },
      history_limit: 200,
      privacy_acked: false,
      keybindings: {},
    };
    await settingsSet(s);
    expect(mockInvoke).toHaveBeenCalledWith('settings_set', { settings: s });
  });

  it('panicStop calls the right command', async () => {
    await panicStop();
    expect(mockInvoke).toHaveBeenCalledWith('panic');
  });

  it('ackPrivacy calls the right command', async () => {
    await ackPrivacy();
    expect(mockInvoke).toHaveBeenCalledWith('ack_privacy_notice');
  });
});

// ---------------------------------------------------------------------------
describe('mcp token commands', () => {
  it('getMcpToken calls get_mcp_token and resolves the token string', async () => {
    mockInvoke.mockResolvedValueOnce('my-stable-token-abc123');
    const result = await getMcpToken();
    expect(mockInvoke).toHaveBeenCalledWith('get_mcp_token');
    expect(result).toBe('my-stable-token-abc123');
  });

  it('setMcpToken calls set_mcp_token with the token payload', async () => {
    await setMcpToken('my-custom-token-xyz789');
    expect(mockInvoke).toHaveBeenCalledWith('set_mcp_token', { token: 'my-custom-token-xyz789' });
  });

  it('regenerateMcpToken calls regenerate_mcp_token and returns the new token', async () => {
    mockInvoke.mockResolvedValueOnce('freshly-generated-token-99');
    const result = await regenerateMcpToken();
    expect(mockInvoke).toHaveBeenCalledWith('regenerate_mcp_token');
    expect(result).toBe('freshly-generated-token-99');
  });
});
