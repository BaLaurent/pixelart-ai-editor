import { describe, it, expect } from 'vitest';
import { rasterizeShapePreview } from './rasterizeShape.js';
import { EllipseTool } from './ellipse.js';
import type { ShapePreview, ToolCtx } from './types.js';

const COLOR = '#ff0000ff';

/** Rasterise a preview on a `w×h` canvas and collapse to a set of "x,y" keys. */
function keys(preview: ShapePreview, w = 16, h = 16): Set<string> {
  return new Set(rasterizeShapePreview(preview, w, h).map((p) => `${p.x},${p.y}`));
}

describe('rasterizeShapePreview', () => {
  it('rasterises a horizontal line with both endpoints inclusive', () => {
    const k = keys({ kind: 'line', from: { x: 0, y: 4 }, to: { x: 5, y: 4 }, color: COLOR, filled: false });
    expect(k.size).toBe(6);
    for (let x = 0; x <= 5; x++) expect(k.has(`${x},4`)).toBe(true);
  });

  it('clips a line that runs off the canvas (backend skips out-of-bounds pixels)', () => {
    // (2,2)→(8,2) on a 4×4 canvas keeps only the two in-bounds pixels.
    const k = keys({ kind: 'line', from: { x: 2, y: 2 }, to: { x: 8, y: 2 }, color: COLOR, filled: false }, 4, 4);
    expect(k).toEqual(new Set(['2,2', '3,2']));
  });

  it('fills the whole bounding box for a filled rectangle', () => {
    const k = keys({ kind: 'rect', from: { x: 1, y: 1 }, to: { x: 3, y: 3 }, color: COLOR, filled: true });
    expect(k.size).toBe(9);
    expect(k.has('2,2')).toBe(true);
  });

  it('draws a rectangle outline with corners but no interior', () => {
    const k = keys({ kind: 'rect', from: { x: 1, y: 1 }, to: { x: 4, y: 4 }, color: COLOR, filled: false });
    expect(k.size).toBe(12); // 4×4 perimeter
    expect(k.has('1,1')).toBe(true); // corner kept
    expect(k.has('2,2')).toBe(false); // interior empty
  });

  it('normalises rectangle drag direction', () => {
    const forward = keys({ kind: 'rect', from: { x: 1, y: 1 }, to: { x: 4, y: 4 }, color: COLOR, filled: false });
    const reverse = keys({ kind: 'rect', from: { x: 4, y: 4 }, to: { x: 1, y: 1 }, color: COLOR, filled: false });
    expect(reverse).toEqual(forward);
  });

  it('covers the centre for a filled ellipse', () => {
    const k = keys({ kind: 'ellipse', center: { x: 7, y: 7 }, rx: 3, ry: 3, color: COLOR, filled: true });
    expect(k.size).toBeGreaterThan(0);
    expect(k.has('7,7')).toBe(true);
  });

  it('draws an ellipse outline rim through the four axis extrema, hollow centre', () => {
    const k = keys({ kind: 'ellipse', center: { x: 7, y: 7 }, rx: 3, ry: 2, color: COLOR, filled: false });
    expect(k.size).toBeGreaterThan(0);
    expect(k.has('10,7')).toBe(true); // +rx
    expect(k.has('4,7')).toBe(true); // -rx
    expect(k.has('7,9')).toBe(true); // +ry
    expect(k.has('7,5')).toBe(true); // -ry
    expect(k.has('7,7')).toBe(false); // hollow
  });

  it('unions a curve\u2019s segment lines and dedupes the shared corner', () => {
    const k = keys({
      kind: 'curve',
      points: [{ x: 0, y: 0 }, { x: 4, y: 0 }, { x: 4, y: 4 }],
      color: COLOR,
      filled: false,
    });
    expect(k.size).toBe(9); // 5 + 5 − 1 shared corner
    expect(k.has('0,0')).toBe(true);
    expect(k.has('4,0')).toBe(true);
    expect(k.has('4,4')).toBe(true);
  });

  it('yields no pixels for a single-point curve', () => {
    const k = keys({ kind: 'curve', points: [{ x: 1, y: 1 }], color: COLOR, filled: false });
    expect(k.size).toBe(0);
  });

  it('returns nothing when required geometry is missing', () => {
    expect(keys({ kind: 'line', color: COLOR, filled: false })).toEqual(new Set());
    expect(keys({ kind: 'ellipse', center: { x: 5, y: 5 }, color: COLOR, filled: false })).toEqual(new Set());
  });
});

/** Identity-mapped 16×16 context: client px == canvas px (zoom 1, no pan). */
function ctx16(): ToolCtx {
  return {
    view: { zoom: 1, panX: 0, panY: 0, canvasWidth: 16, canvasHeight: 16, rect: { left: 0, top: 0, width: 16, height: 16 } },
    color: COLOR,
    layer_id: null,
    brush: { size: 1, dithering: false, pattern: null, invert: false },
  };
}

describe('shape preview pipeline (tool → rasterise)', () => {
  it('rasterises an ellipse-tool drag into a hollow rim preview', () => {
    const tool = new EllipseTool();
    const c = ctx16();
    // Drag (4,5)\u2192(10,9): centre (7,7), rx 3, ry 2 (axis-aligned bounding box).
    tool.onPointerDown({ clientX: 4, clientY: 5, buttons: 1 }, c);
    tool.onPointerMove({ clientX: 10, clientY: 9, buttons: 1 }, c);
    const preview = tool.getPreview();
    expect(preview).not.toBeNull();

    const pixels = rasterizeShapePreview(preview as ShapePreview, 16, 16);
    expect(pixels.length).toBeGreaterThan(0);

    // The rasterised preview is the hollow ellipse rim App blits into the live-
    // stroke buffer; assert the rim extrema are present and the centre is hollow.
    const filled = new Set(pixels.map((p) => `${p.x},${p.y}`));
    expect(filled.has('10,7')).toBe(true); // +rx
    expect(filled.has('4,7')).toBe(true); // -rx
    expect(filled.has('7,9')).toBe(true); // +ry
    expect(filled.has('7,5')).toBe(true); // -ry
    expect(filled.has('7,7')).toBe(false); // hollow centre
  });
});
