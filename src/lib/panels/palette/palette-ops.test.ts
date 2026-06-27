import { describe, it, expect } from 'vitest';
import type { PaletteInfo } from '$lib/contract';
import {
  reorderPalette,
  buildReorderMapping,
  buildSetPaletteCmd,
  buildSetColorIndexCmd,
  buildRemapPaletteCmd,
  buildFileIntent,
} from './palette-ops';

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

function makePalette(): PaletteInfo {
  return {
    id: 'p1',
    name: 'Test',
    indexed: true,
    colors: [
      [255, 0, 0, 255],   // 0 red
      [0, 255, 0, 255],   // 1 green
      [0, 0, 255, 255],   // 2 blue
      [255, 255, 0, 255], // 3 yellow
      [0, 255, 255, 255], // 4 cyan
    ],
  };
}

// ---------------------------------------------------------------------------
// reorderPalette
// ---------------------------------------------------------------------------

describe('reorderPalette', () => {
  it('moves entry forward (from < to)', () => {
    const { colors } = makePalette();
    // Move green (1) to position 3 → [R, B, Y, G, C]
    const result = reorderPalette(colors, 1, 3);
    expect(result[0]).toEqual([255, 0, 0, 255]);   // red stays
    expect(result[1]).toEqual([0, 0, 255, 255]);   // blue shifted to 1
    expect(result[2]).toEqual([255, 255, 0, 255]); // yellow shifted to 2
    expect(result[3]).toEqual([0, 255, 0, 255]);   // green moved to 3
    expect(result[4]).toEqual([0, 255, 255, 255]); // cyan stays
  });

  it('moves entry backward (from > to)', () => {
    const { colors } = makePalette();
    // Move yellow (3) to position 1 → [R, Y, G, B, C]
    const result = reorderPalette(colors, 3, 1);
    expect(result[1]).toEqual([255, 255, 0, 255]); // yellow moved to 1
    expect(result[2]).toEqual([0, 255, 0, 255]);   // green shifted to 2
    expect(result[3]).toEqual([0, 0, 255, 255]);   // blue shifted to 3
  });

  it('no-op when from === to', () => {
    const { colors } = makePalette();
    expect(reorderPalette(colors, 2, 2)).toEqual(colors);
  });

  it('no-op when index is out of range', () => {
    const { colors } = makePalette();
    expect(reorderPalette(colors, -1, 2)).toBe(colors);
    expect(reorderPalette(colors, 0, 99)).toBe(colors);
  });

  it('does not mutate the original array', () => {
    const { colors } = makePalette();
    const snapshot = colors.map(c => [...c] as [number, number, number, number]);
    reorderPalette(colors, 0, 4);
    expect(colors).toEqual(snapshot);
  });

  it('result has the same length as input', () => {
    const { colors } = makePalette();
    expect(reorderPalette(colors, 0, 4)).toHaveLength(colors.length);
  });
});

// ---------------------------------------------------------------------------
// buildReorderMapping
// ---------------------------------------------------------------------------

describe('buildReorderMapping', () => {
  it('identity mapping when from === to', () => {
    expect(buildReorderMapping(5, 2, 2)).toEqual([0, 1, 2, 3, 4]);
  });

  it('forward move (from=1, to=3) mapping is correct', () => {
    // old 0→0, old 1→3, old 2→1, old 3→2, old 4→4
    expect(buildReorderMapping(5, 1, 3)).toEqual([0, 3, 1, 2, 4]);
  });

  it('backward move (from=3, to=1) mapping is correct', () => {
    // old 0→0, old 1→2, old 2→3, old 3→1, old 4→4
    expect(buildReorderMapping(5, 3, 1)).toEqual([0, 2, 3, 1, 4]);
  });

  it('move to first position', () => {
    // Move index 4 to 0 in a 5-item list
    // old 4→0, old 0→1, old 1→2, old 2→3, old 3→4
    expect(buildReorderMapping(5, 4, 0)).toEqual([1, 2, 3, 4, 0]);
  });

  it('move to last position', () => {
    // Move index 0 to 4 in a 5-item list
    // old 0→4, old 1→0, old 2→1, old 3→2, old 4→3
    expect(buildReorderMapping(5, 0, 4)).toEqual([4, 0, 1, 2, 3]);
  });

  it('mapping length equals paletteSize', () => {
    expect(buildReorderMapping(8, 2, 5)).toHaveLength(8);
  });
});

// ---------------------------------------------------------------------------
// buildSetPaletteCmd
// ---------------------------------------------------------------------------

describe('buildSetPaletteCmd', () => {
  it('type is set_palette', () => {
    const pal = makePalette();
    const cmd = buildSetPaletteCmd(pal, []);
    expect(cmd.type).toBe('set_palette');
  });

  it('replaces the colors array', () => {
    const pal = makePalette();
    const newColors: [number, number, number, number][] = [[100, 100, 100, 255]];
    const cmd = buildSetPaletteCmd(pal, newColors);
    expect(cmd.palette.colors).toEqual(newColors);
  });

  it('preserves palette id and name', () => {
    const pal = makePalette();
    const cmd = buildSetPaletteCmd(pal, []);
    expect(cmd.palette.id).toBe(pal.id);
    expect(cmd.palette.name).toBe(pal.name);
  });

  it('does not mutate the original palette', () => {
    const pal = makePalette();
    const original = { ...pal, colors: pal.colors.map(c => [...c] as [number,number,number,number]) };
    buildSetPaletteCmd(pal, []);
    expect(pal.colors).toEqual(original.colors);
  });
});

// ---------------------------------------------------------------------------
// buildSetColorIndexCmd
// ---------------------------------------------------------------------------

describe('buildSetColorIndexCmd', () => {
  it('produces the correct command', () => {
    const cmd = buildSetColorIndexCmd(3, '#ff000080');
    expect(cmd).toEqual({ type: 'set_color_index', index: 3, color: '#ff000080' });
  });

  it('works with indexed color strings', () => {
    const cmd = buildSetColorIndexCmd(0, '5');
    expect(cmd.type).toBe('set_color_index');
    expect(cmd.index).toBe(0);
    expect(cmd.color).toBe('5');
  });
});

// ---------------------------------------------------------------------------
// buildRemapPaletteCmd
// ---------------------------------------------------------------------------

describe('buildRemapPaletteCmd', () => {
  it('produces the correct command', () => {
    const mapping = [0, 3, 1, 2, 4];
    const cmd = buildRemapPaletteCmd(mapping);
    expect(cmd).toEqual({ type: 'remap_palette', mapping });
  });

  it('stores the mapping reference unchanged', () => {
    const mapping = [1, 0];
    expect(buildRemapPaletteCmd(mapping).mapping).toEqual(mapping);
  });
});

// ---------------------------------------------------------------------------
// buildFileIntent
// ---------------------------------------------------------------------------

describe('buildFileIntent', () => {
  it('builds an import intent', () => {
    expect(buildFileIntent('import_palette', 'gpl')).toEqual({
      kind: 'import_palette',
      format: 'gpl',
    });
  });

  it('builds an export intent', () => {
    expect(buildFileIntent('export_palette', 'ase')).toEqual({
      kind: 'export_palette',
      format: 'ase',
    });
  });

  it('all supported formats produce valid intents', () => {
    const formats = ['pal', 'gpl', 'ase', 'png'] as const;
    for (const format of formats) {
      const intent = buildFileIntent('export_palette', format);
      expect(intent.kind).toBe('export_palette');
      expect(intent.format).toBe(format);
    }
  });
});
