import { describe, it, expect } from 'vitest';
import {
  parseColor,
  formatColor,
  rgbToHsv,
  hsvToRgb,
  isIndexedColor,
  parseIndexedColor,
  indexedColor,
  quadToRgba,
  rgbaToQuad,
  indexToHexColor,
} from './convert';

describe('parseColor', () => {
  it('parses 6-digit hex with default alpha 255', () => {
    expect(parseColor('#ff0000')).toEqual({ r: 255, g: 0, b: 0, a: 255 });
  });

  it('parses 8-digit hex with explicit alpha', () => {
    expect(parseColor('#ff000080')).toEqual({ r: 255, g: 0, b: 0, a: 128 });
  });

  it('is case-insensitive', () => {
    expect(parseColor('#FF0000FF')).toEqual(parseColor('#ff0000ff'));
  });

  it('parses black fully transparent', () => {
    expect(parseColor('#00000000')).toEqual({ r: 0, g: 0, b: 0, a: 0 });
  });

  it('returns null for wrong length', () => {
    expect(parseColor('#fff')).toBeNull();
    expect(parseColor('#ffff')).toBeNull();
    expect(parseColor('#fffffffff')).toBeNull();
  });

  it('returns null for invalid hex characters', () => {
    expect(parseColor('#xxyyzz')).toBeNull();
    expect(parseColor('')).toBeNull();
  });

  it('strips leading whitespace', () => {
    expect(parseColor('  #ff0000ff')).toEqual({ r: 255, g: 0, b: 0, a: 255 });
  });
});

describe('formatColor', () => {
  it('produces lowercase #rrggbbaa', () => {
    expect(formatColor({ r: 255, g: 0, b: 0, a: 255 })).toBe('#ff0000ff');
  });

  it('always includes alpha channel', () => {
    expect(formatColor({ r: 0, g: 128, b: 64, a: 200 })).toBe('#008040c8');
  });

  it('clamps values above 255', () => {
    expect(formatColor({ r: 300, g: 0, b: 0, a: 255 })).toBe('#ff0000ff');
  });

  it('clamps values below 0', () => {
    expect(formatColor({ r: 0, g: -10, b: 0, a: 255 })).toBe('#000000ff');
  });

  it('rounds fractional values', () => {
    // 127.6 rounds to 128 = 0x80
    expect(formatColor({ r: 127.6, g: 0, b: 0, a: 255 })).toBe('#800000ff');
  });
});

describe('parseColor / formatColor round-trip', () => {
  const cases = ['#ff0000ff', '#00ff00ff', '#0000ffff', '#ffffff80', '#00000000', '#1a2b3c4d'];

  for (const hex of cases) {
    it(`round-trips ${hex}`, () => {
      expect(formatColor(parseColor(hex)!)).toBe(hex);
    });
  }

  it('normalizes #rrggbb to #rrggbbff', () => {
    expect(formatColor(parseColor('#ff0000')!)).toBe('#ff0000ff');
  });
});

describe('rgbToHsv', () => {
  it('pure red → H=0, S=1, V=1', () => {
    const { h, s, v } = rgbToHsv(255, 0, 0);
    expect(h).toBeCloseTo(0, 5);
    expect(s).toBeCloseTo(1, 5);
    expect(v).toBeCloseTo(1, 5);
  });

  it('pure green → H=120', () => {
    expect(rgbToHsv(0, 255, 0).h).toBeCloseTo(120, 5);
  });

  it('pure blue → H=240', () => {
    expect(rgbToHsv(0, 0, 255).h).toBeCloseTo(240, 5);
  });

  it('white → S=0, V=1', () => {
    const { s, v } = rgbToHsv(255, 255, 255);
    expect(s).toBeCloseTo(0, 5);
    expect(v).toBeCloseTo(1, 5);
  });

  it('black → V=0', () => {
    expect(rgbToHsv(0, 0, 0).v).toBeCloseTo(0, 5);
  });
});

describe('hsvToRgb', () => {
  it('H=0 S=1 V=1 → pure red', () => {
    expect(hsvToRgb(0, 1, 1)).toEqual({ r: 255, g: 0, b: 0 });
  });

  it('H=120 S=1 V=1 → pure green', () => {
    expect(hsvToRgb(120, 1, 1)).toEqual({ r: 0, g: 255, b: 0 });
  });

  it('H=240 S=1 V=1 → pure blue', () => {
    expect(hsvToRgb(240, 1, 1)).toEqual({ r: 0, g: 0, b: 255 });
  });

  it('S=0 → gray (all channels equal)', () => {
    const { r, g, b } = hsvToRgb(90, 0, 0.5);
    expect(r).toBe(g);
    expect(g).toBe(b);
  });

  it('V=0 → black', () => {
    expect(hsvToRgb(180, 1, 0)).toEqual({ r: 0, g: 0, b: 0 });
  });
});

describe('rgbToHsv / hsvToRgb round-trip', () => {
  const TOLERANCE = 2; // max integer rounding error

  function roundTrip(r: number, g: number, b: number) {
    const hsv = rgbToHsv(r, g, b);
    const back = hsvToRgb(hsv.h, hsv.s, hsv.v);
    expect(Math.abs(back.r - r)).toBeLessThanOrEqual(TOLERANCE);
    expect(Math.abs(back.g - g)).toBeLessThanOrEqual(TOLERANCE);
    expect(Math.abs(back.b - b)).toBeLessThanOrEqual(TOLERANCE);
  }

  it('round-trips red', () => roundTrip(255, 0, 0));
  it('round-trips green', () => roundTrip(0, 255, 0));
  it('round-trips blue', () => roundTrip(0, 0, 255));
  it('round-trips white', () => roundTrip(255, 255, 255));
  it('round-trips black', () => roundTrip(0, 0, 0));
  it('round-trips mid gray', () => roundTrip(128, 128, 128));
  it('round-trips arbitrary teal', () => roundTrip(100, 150, 200));
  it('round-trips dark green', () => roundTrip(0, 100, 50));
  it('round-trips magenta-ish', () => roundTrip(200, 50, 170));
  it('round-trips yellow-ish', () => roundTrip(240, 220, 30));
});

describe('indexed-color helpers', () => {
  it('isIndexedColor: detects bare decimals', () => {
    expect(isIndexedColor('0')).toBe(true);
    expect(isIndexedColor('15')).toBe(true);
    expect(isIndexedColor('255')).toBe(true);
  });

  it('isIndexedColor: rejects hex colors', () => {
    expect(isIndexedColor('#ff0000ff')).toBe(false);
    expect(isIndexedColor('')).toBe(false);
    expect(isIndexedColor('red')).toBe(false);
  });

  it('parseIndexedColor extracts the integer', () => {
    expect(parseIndexedColor('5')).toBe(5);
    expect(parseIndexedColor('0')).toBe(0);
    expect(parseIndexedColor('255')).toBe(255);
  });

  it('parseIndexedColor returns null for hex', () => {
    expect(parseIndexedColor('#ff0000')).toBeNull();
    expect(parseIndexedColor('')).toBeNull();
  });

  it('indexedColor converts index to bare string', () => {
    expect(indexedColor(7)).toBe('7');
    expect(indexedColor(0)).toBe('0');
    expect(indexedColor(255)).toBe('255');
  });
});

describe('quad helpers', () => {
  it('quadToRgba converts quad to RGBA', () => {
    expect(quadToRgba([255, 0, 0, 128])).toEqual({ r: 255, g: 0, b: 0, a: 128 });
  });

  it('rgbaToQuad converts RGBA to quad', () => {
    expect(rgbaToQuad({ r: 255, g: 0, b: 0, a: 128 })).toEqual([255, 0, 0, 128]);
  });

  it('rgbaToQuad clamps and rounds', () => {
    expect(rgbaToQuad({ r: -5, g: 300, b: 127.6, a: 255 })).toEqual([0, 255, 128, 255]);
  });

  it('indexToHexColor looks up a palette entry', () => {
    const colors: [number, number, number, number][] = [
      [255, 0, 0, 255],
      [0, 255, 0, 255],
    ];
    expect(indexToHexColor(0, colors)).toBe('#ff0000ff');
    expect(indexToHexColor(1, colors)).toBe('#00ff00ff');
  });

  it('indexToHexColor returns #00000000 for out-of-range index', () => {
    const colors: [number, number, number, number][] = [[255, 0, 0, 255]];
    expect(indexToHexColor(99, colors)).toBe('#00000000');
    expect(indexToHexColor(-1, colors)).toBe('#00000000');
  });
});
