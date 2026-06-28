/**
 * Native file-dialog wrappers.
 *
 * Every file intent (open, save, import, export) routes through the OS file
 * picker provided by `@tauri-apps/plugin-dialog` instead of asking the user to
 * type an absolute path. Each helper returns the chosen path, or `null` when
 * the user cancels the dialog.
 *
 * File-type knowledge (which extensions belong to which intent) lives here, so
 * callers only express *what* they want to pick, never *how*.
 */

import { open, save } from '@tauri-apps/plugin-dialog';
import type { ExportImageArgs, PaletteFileFormat } from './commands.js';

export interface FileFilter {
  name: string;
  extensions: string[];
}

/**
 * Ensure `path` ends with `.${ext}`.
 *
 * The native *save* dialog does not reliably append the filter extension on
 * every platform (notably Linux/GTK), and several backend loaders dispatch on
 * the file extension — `open_document` / `import_palette` pick their parser
 * from it, so a missing extension would make the saved file unopenable.
 */
function ensureExtension(path: string, ext: string): string {
  return path.toLowerCase().endsWith(`.${ext.toLowerCase()}`) ? path : `${path}.${ext}`;
}

/** Collapse the polymorphic `open()` result to a single path or `null`. */
function singlePath(result: string | string[] | null): string | null {
  if (Array.isArray(result)) return result[0] ?? null;
  return result ?? null;
}

// --- Documents -------------------------------------------------------------

/** Extensions accepted by `open_document` (see doc_lifecycle.rs). */
const DOCUMENT_OPEN_FILTERS: FileFilter[] = [
  { name: 'Sprite files', extensions: ['drawkov', 'ora', 'aseprite', 'ase'] },
  { name: 'Drawkov project', extensions: ['drawkov'] },
  { name: 'OpenRaster', extensions: ['ora'] },
  { name: 'Aseprite', extensions: ['aseprite', 'ase'] },
];

export function pickOpenDocumentPath(): Promise<string | null> {
  return open({ multiple: false, directory: false, filters: DOCUMENT_OPEN_FILTERS }).then(singlePath);
}

export async function pickSaveDocumentPath(defaultName = 'untitled'): Promise<string | null> {
  const path = await save({
    defaultPath: `${defaultName}.drawkov`,
    filters: [{ name: 'Drawkov project', extensions: ['drawkov'] }],
  });
  return path == null ? null : ensureExtension(path, 'drawkov');
}

// --- PNG import ------------------------------------------------------------

export function pickImportPngPath(): Promise<string | null> {
  return open({
    multiple: false,
    directory: false,
    filters: [{ name: 'PNG image', extensions: ['png'] }],
  }).then(singlePath);
}

// --- Image-as-layer import -------------------------------------------------

/** Raster formats the backend `import_image_layer` command can decode. */
const IMAGE_LAYER_FILTERS: FileFilter[] = [
  { name: 'Image', extensions: ['png', 'jpg', 'jpeg', 'bmp', 'gif', 'webp'] },
];

export function pickImportImageLayerPath(): Promise<string | null> {
  return open({ multiple: false, directory: false, filters: IMAGE_LAYER_FILTERS }).then(singlePath);
}

// --- Image export ----------------------------------------------------------

type ExportFormat = ExportImageArgs['format'];

/** Filter + canonical extension for each export format the backend supports. */
const IMAGE_EXPORT_FILTER: Record<ExportFormat, FileFilter> = {
  png: { name: 'PNG image', extensions: ['png'] },
  gif: { name: 'Animated GIF', extensions: ['gif'] },
  spritesheet: { name: 'Sprite sheet (PNG)', extensions: ['png'] },
  ora: { name: 'OpenRaster', extensions: ['ora'] },
  aseprite: { name: 'Aseprite', extensions: ['aseprite'] },
};

export async function pickExportImagePath(
  format: ExportFormat,
  defaultName = 'export',
): Promise<string | null> {
  const filter = IMAGE_EXPORT_FILTER[format];
  const ext = filter.extensions[0];
  const path = await save({ defaultPath: `${defaultName}.${ext}`, filters: [filter] });
  return path == null ? null : ensureExtension(path, ext);
}

// --- Palette import / export ----------------------------------------------

const PALETTE_FILTER: Record<PaletteFileFormat, FileFilter> = {
  pal: { name: 'JASC palette', extensions: ['pal'] },
  gpl: { name: 'GIMP palette', extensions: ['gpl'] },
  ase: { name: 'Adobe Swatch Exchange', extensions: ['ase'] },
  png: { name: 'PNG palette', extensions: ['png'] },
};

export function pickImportPalettePath(format: PaletteFileFormat): Promise<string | null> {
  return open({ multiple: false, directory: false, filters: [PALETTE_FILTER[format]] }).then(singlePath);
}

export async function pickExportPalettePath(
  format: PaletteFileFormat,
  defaultName = 'palette',
): Promise<string | null> {
  const filter = PALETTE_FILTER[format];
  const ext = filter.extensions[0];
  const path = await save({ defaultPath: `${defaultName}.${ext}`, filters: [filter] });
  return path == null ? null : ensureExtension(path, ext);
}
