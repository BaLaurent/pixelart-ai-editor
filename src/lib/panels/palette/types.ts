/**
 * File-intent payload shape.
 *
 * FeColor components emit these instead of calling IPC directly.
 * FeShell listens via `onFileIntent` and translates them into the appropriate
 * `invoke(CMD_IMPORT_PALETTE | CMD_EXPORT_PALETTE, { format, path })` calls.
 */

export type FileIntentFormat = 'pal' | 'gpl' | 'ase' | 'png';

export interface FileIntent {
  kind: 'import_palette' | 'export_palette';
  format: FileIntentFormat;
}
