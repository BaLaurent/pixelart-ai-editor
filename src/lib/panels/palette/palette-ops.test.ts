import { describe, it, expect } from 'vitest';
import type { PaletteInfo } from '$lib/contract';
import {
  buildSetPaletteCmd,
  buildSetColorIndexCmd,
  buildRemapPaletteCmd,
  buildFileIntent,
  generatePiecewiseGradient,
  extractPaletteColors,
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

// ---------------------------------------------------------------------------
// generatePiecewiseGradient
// ---------------------------------------------------------------------------

describe('generatePiecewiseGradient', () => {
  const BLACK: [number, number, number, number] = [0, 0, 0, 255];
  const WHITE: [number, number, number, number] = [255, 255, 255, 255];
  const RED:   [number, number, number, number] = [255, 0, 0, 255];
  const BLUE:  [number, number, number, number] = [0, 0, 255, 255];

  it('returns empty array when fewer than 2 stops given', () => {
    expect(generatePiecewiseGradient([], 4)).toEqual([]);
    expect(generatePiecewiseGradient([BLACK], 4)).toEqual([]);
  });

  it('returns empty array when count is 0', () => {
    expect(generatePiecewiseGradient([BLACK, WHITE], 0)).toEqual([]);
  });

  it('2-stop gradient: first entry equals stop A, last entry equals stop B', () => {
    const result = generatePiecewiseGradient([BLACK, WHITE], 5);
    expect(result[0]).toEqual(BLACK);
    expect(result[4]).toEqual(WHITE);
    expect(result).toHaveLength(5);
  });

  it('2-stop gradient: mid entry is the correct interpolated midpoint', () => {
    // BLACK=[0,0,0,255] → WHITE=[255,255,255,255], count=5, mid index=2 => t=0.5
    const result = generatePiecewiseGradient([BLACK, WHITE], 5);
    expect(result[2]).toEqual([128, 128, 128, 255]);
  });

  it('2-stop gradient with count=1: single entry equals stop A (t=0)', () => {
    const result = generatePiecewiseGradient([BLACK, WHITE], 1);
    expect(result).toHaveLength(1);
    expect(result[0]).toEqual(BLACK);
  });

  it('3-stop piecewise gradient: first=A, mid=B, last=C', () => {
    // A=BLACK, B=RED, C=WHITE; count=5 → indices 0,1,2,3,4
    // t=0.0 → seg0, local=0 → BLACK
    // t=0.5 → seg1, local=0 → RED (boundary between seg 0 and seg 1)
    // t=1.0 → seg1, local=1 → WHITE
    const result = generatePiecewiseGradient([BLACK, RED, WHITE], 5);
    expect(result[0]).toEqual(BLACK);
    expect(result[4]).toEqual(WHITE);
    expect(result).toHaveLength(5);
  });

  it('3-stop piecewise gradient: midpoint is exactly stop B at t=0.5', () => {
    // count=5 → t values: 0, 0.25, 0.5, 0.75, 1.0
    // index=2 → t=0.5 → rawSeg=1.0 → seg=min(floor(1.0),1)=1? No:
    // Actually: rawSeg = 0.5 * 2 = 1.0, seg = min(floor(1.0),1) = min(1,1) = 1,
    // but seg+1 = 2 which is out of bounds for 2 segments [0..1].
    // Wait: for 3 stops, segments=2. seg = min(floor(rawSeg), segments-1) = min(1,1) = 1.
    // localT = 1.0 - 1 = 0.0 → result = stops[1] + 0*(stops[2]-stops[1]) = RED.
    const result = generatePiecewiseGradient([BLACK, RED, WHITE], 5);
    expect(result[2]).toEqual(RED);
  });

  it('3-stop: quarter-way point is midpoint of A→B', () => {
    // index=1 → t=0.25 → rawSeg=0.5 → seg=0, localT=0.5
    // BLACK=[0,0,0,255] → RED=[255,0,0,255]: r=128, g=0, b=0, a=255
    const result = generatePiecewiseGradient([BLACK, RED, WHITE], 5);
    expect(result[1]).toEqual([128, 0, 0, 255]);
  });

  it('3-stop: three-quarter point is midpoint of B→C', () => {
    // index=3 → t=0.75 → rawSeg=1.5 → seg=1, localT=0.5
    // RED=[255,0,0,255] → WHITE=[255,255,255,255]: r=255, g=128, b=128, a=255
    const result = generatePiecewiseGradient([BLACK, RED, WHITE], 5);
    expect(result[3]).toEqual([255, 128, 128, 255]);
  });

  it('2-stop gradient with alpha interpolation', () => {
    const transparent: [number, number, number, number] = [0, 0, 0, 0];
    const opaque:      [number, number, number, number] = [0, 0, 0, 255];
    const result = generatePiecewiseGradient([transparent, opaque], 3);
    expect(result[0]).toEqual([0, 0, 0, 0]);
    expect(result[1]).toEqual([0, 0, 0, 128]);
    expect(result[2]).toEqual([0, 0, 0, 255]);
  });

  it('does not mutate the input stops array', () => {
    const stops: [number, number, number, number][] = [[BLACK[0],BLACK[1],BLACK[2],BLACK[3]], [WHITE[0],WHITE[1],WHITE[2],WHITE[3]]];
    const copy = stops.map(s => [...s]);
    generatePiecewiseGradient(stops, 4);
    expect(stops).toEqual(copy);
  });

  it('2-stop: RED → BLUE over 3 slots', () => {
    const result = generatePiecewiseGradient([RED, BLUE], 3);
    expect(result[0]).toEqual(RED);
    expect(result[2]).toEqual(BLUE);
    // mid: r=128, g=0, b=128, a=255
    expect(result[1]).toEqual([128, 0, 128, 255]);
  });
});

// ---------------------------------------------------------------------------
// extractPaletteColors
// ---------------------------------------------------------------------------

describe('extractPaletteColors', () => {
  it('collects unique opaque colors from a single buffer', () => {
    const buf = new Uint8Array([255, 0, 0, 255, 0, 255, 0, 255, 255, 0, 0, 255]);
    expect(extractPaletteColors([buf])).toEqual([
      [255, 0, 0, 255], // red (2x) first
      [0, 255, 0, 255], // green (1x)
    ]);
  });

  it('skips fully transparent pixels (alpha === 0)', () => {
    const buf = new Uint8Array([255, 0, 0, 255, 0, 0, 0, 0, 0, 255, 0, 255]);
    expect(extractPaletteColors([buf])).toEqual([
      [255, 0, 0, 255],
      [0, 255, 0, 255],
    ]);
  });

  it('orders by descending frequency, not first appearance', () => {
    const buf = new Uint8Array([
      0, 0, 255, 255, // blue x1 (appears first)
      255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, // red x3
      0, 255, 0, 255, 0, 255, 0, 255, // green x2
    ]);
    expect(extractPaletteColors([buf])).toEqual([
      [255, 0, 0, 255], // red (3)
      [0, 255, 0, 255], // green (2)
      [0, 0, 255, 255], // blue (1)
    ]);
  });

  it('breaks frequency ties by first appearance', () => {
    const buf = new Uint8Array([10, 0, 0, 255, 20, 0, 0, 255]);
    expect(extractPaletteColors([buf])).toEqual([
      [10, 0, 0, 255],
      [20, 0, 0, 255],
    ]);
  });

  it('dedupes colors across multiple cels', () => {
    const a = new Uint8Array([255, 0, 0, 255]);
    const b = new Uint8Array([255, 0, 0, 255, 0, 255, 0, 255]);
    expect(extractPaletteColors([a, b])).toEqual([
      [255, 0, 0, 255], // red (2 across cels)
      [0, 255, 0, 255],
    ]);
  });

  it('caps the result at max, keeping the most frequent', () => {
    const buf = new Uint8Array([
      1, 0, 0, 255, 1, 0, 0, 255, // c1 x2
      2, 0, 0, 255, 2, 0, 0, 255, // c2 x2
      3, 0, 0, 255, // c3 x1
    ]);
    expect(extractPaletteColors([buf], 2)).toEqual([
      [1, 0, 0, 255],
      [2, 0, 0, 255],
    ]);
  });

  it('preserves the exact alpha of semi-transparent colors', () => {
    const buf = new Uint8Array([255, 0, 0, 128]);
    expect(extractPaletteColors([buf])).toEqual([[255, 0, 0, 128]]);
  });

  it('ignores a trailing partial pixel (length not a multiple of 4)', () => {
    const buf = new Uint8Array([255, 0, 0, 255, 0, 255]); // 6 bytes
    expect(extractPaletteColors([buf])).toEqual([[255, 0, 0, 255]]);
  });

  it('returns an empty array for no cels or empty buffers', () => {
    expect(extractPaletteColors([])).toEqual([]);
    expect(extractPaletteColors([new Uint8Array(0)])).toEqual([]);
  });

  it('returns an empty array when max <= 0', () => {
    const buf = new Uint8Array([255, 0, 0, 255]);
    expect(extractPaletteColors([buf], 0)).toEqual([]);
  });
});
