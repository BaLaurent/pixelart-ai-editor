/**
 * dialogs.ts tests.
 *
 * Mocks `@tauri-apps/plugin-dialog` at the module edge and verifies that each
 * picker requests the right filters and normalises the dialog result:
 *  - open() returns the chosen path (and collapses the multi-select array form)
 *  - save() forces the correct extension even when the dialog omits it
 *  - cancellation (null) propagates as null
 */

import { describe, it, expect, vi, beforeEach } from 'vitest';

const mockOpen = vi.hoisted(() => vi.fn());
const mockSave = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: mockOpen, save: mockSave }));

import {
  pickOpenDocumentPath,
  pickSaveDocumentPath,
  pickImportPngPath,
  pickImportImageLayerPath,
  pickExportImagePath,
  pickImportPalettePath,
  pickExportPalettePath,
} from './dialogs.js';

beforeEach(() => {
  vi.clearAllMocks();
});

// --- open() helpers --------------------------------------------------------

describe('pickOpenDocumentPath', () => {
  it('opens a single-select dialog filtered to sprite formats', async () => {
    mockOpen.mockResolvedValue('/home/me/sprite.drawkov');
    const path = await pickOpenDocumentPath();

    expect(path).toBe('/home/me/sprite.drawkov');
    const args = mockOpen.mock.calls[0][0];
    expect(args.multiple).toBe(false);
    expect(args.directory).toBe(false);
    expect(args.filters[0].extensions).toEqual(['drawkov', 'ora', 'aseprite', 'ase']);
  });

  it('collapses a multi-select array result to its first entry', async () => {
    mockOpen.mockResolvedValue(['/a.ora', '/b.ora']);
    expect(await pickOpenDocumentPath()).toBe('/a.ora');
  });

  it('returns null when the dialog is cancelled', async () => {
    mockOpen.mockResolvedValue(null);
    expect(await pickOpenDocumentPath()).toBeNull();
  });
});

describe('pickImportPngPath', () => {
  it('filters to .png', async () => {
    mockOpen.mockResolvedValue('/x.png');
    expect(await pickImportPngPath()).toBe('/x.png');
    expect(mockOpen.mock.calls[0][0].filters[0].extensions).toEqual(['png']);
  });
});

describe('pickImportImageLayerPath', () => {
  it('filters to common raster image formats', async () => {
    mockOpen.mockResolvedValue('/ref.jpg');
    expect(await pickImportImageLayerPath()).toBe('/ref.jpg');
    expect(mockOpen.mock.calls[0][0].filters[0].extensions).toEqual([
      'png',
      'jpg',
      'jpeg',
      'bmp',
      'gif',
      'webp',
    ]);
  });

  it('returns null when the dialog is cancelled', async () => {
    mockOpen.mockResolvedValue(null);
    expect(await pickImportImageLayerPath()).toBeNull();
  });
});

describe('pickImportPalettePath', () => {
  it('uses the filter matching the requested format', async () => {
    mockOpen.mockResolvedValue('/p.gpl');
    await pickImportPalettePath('gpl');
    expect(mockOpen.mock.calls[0][0].filters[0].extensions).toEqual(['gpl']);
  });

  it('returns null on cancel', async () => {
    mockOpen.mockResolvedValue(null);
    expect(await pickImportPalettePath('pal')).toBeNull();
  });
});

// --- save() helpers --------------------------------------------------------

describe('pickSaveDocumentPath', () => {
  it('defaults the filename to <name>.drawkov and filters to .drawkov', async () => {
    mockSave.mockResolvedValue('/out/hero.drawkov');
    const path = await pickSaveDocumentPath('hero');

    expect(path).toBe('/out/hero.drawkov');
    const args = mockSave.mock.calls[0][0];
    expect(args.defaultPath).toBe('hero.drawkov');
    expect(args.filters[0].extensions).toEqual(['drawkov']);
  });

  it('appends the .drawkov extension when the dialog returns a bare path', async () => {
    mockSave.mockResolvedValue('/out/hero');
    expect(await pickSaveDocumentPath('hero')).toBe('/out/hero.drawkov');
  });

  it('keeps a path that already has the extension (case-insensitive)', async () => {
    mockSave.mockResolvedValue('/out/hero.DRAWKOV');
    expect(await pickSaveDocumentPath()).toBe('/out/hero.DRAWKOV');
  });

  it('returns null on cancel', async () => {
    mockSave.mockResolvedValue(null);
    expect(await pickSaveDocumentPath()).toBeNull();
  });
});

describe('pickExportImagePath', () => {
  it('maps each format to its canonical extension', async () => {
    const cases: Array<[Parameters<typeof pickExportImagePath>[0], string]> = [
      ['png', 'png'],
      ['gif', 'gif'],
      ['spritesheet', 'png'],
      ['ora', 'ora'],
      ['aseprite', 'aseprite'],
    ];
    for (const [format, ext] of cases) {
      mockSave.mockResolvedValue(`/x.${ext}`);
      const path = await pickExportImagePath(format, 'x');
      expect(path).toBe(`/x.${ext}`);
      expect(mockSave.mock.lastCall?.[0].defaultPath).toBe(`x.${ext}`);
      expect(mockSave.mock.lastCall?.[0].filters[0].extensions[0]).toBe(ext);
    }
  });

  it('appends the missing extension', async () => {
    mockSave.mockResolvedValue('/frames/sheet');
    expect(await pickExportImagePath('gif', 'sheet')).toBe('/frames/sheet.gif');
  });
});

describe('pickExportPalettePath', () => {
  it('appends the format extension when missing', async () => {
    mockSave.mockResolvedValue('/pal/swatch');
    expect(await pickExportPalettePath('ase', 'swatch')).toBe('/pal/swatch.ase');
    expect(mockSave.mock.calls[0][0].filters[0].extensions).toEqual(['ase']);
  });

  it('returns null on cancel', async () => {
    mockSave.mockResolvedValue(null);
    expect(await pickExportPalettePath('png')).toBeNull();
  });
});
