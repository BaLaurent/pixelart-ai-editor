//! Brush stroke rasterizer — the AI's pencil.
//!
//! A faithful Rust port of the frontend brush (`src/lib/tools/brushShape.ts` +
//! `bresenham.ts`): a stroke is a path of points joined by Bresenham segments,
//! each point stamped with a circular brush footprint of `size`, optionally
//! filtered by a dither pattern. The result is the exact pixel set the human
//! pencil produces, so AI and human strokes are identical. The caller submits it
//! as a single `set_pixels` (one undo step).

use std::collections::HashSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use drawkov_model::Coord;

/// Dither pattern applied to a brush footprint (mirrors the frontend `BrushPattern`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BrushPattern {
    Checkerboard,
    Dots,
    Horizontal,
    Vertical,
    DiagonalDown,
    DiagonalUp,
}

/// Dither configuration for a brush stroke.
#[derive(Debug, Clone, Copy)]
pub struct DitherOpts {
    pub pattern: BrushPattern,
    /// Pattern repeat period in pixels (>= 1).
    pub spacing: u32,
    /// Pattern band width in pixels (1..=spacing).
    pub thickness: u32,
    /// Invert the mask: paint the cells the pattern would otherwise skip.
    pub invert: bool,
}

/// All canvas pixels painted by a stroke through `points`.
///
/// Consecutive points are joined with a Bresenham segment; every resulting
/// centre is stamped with a `size` footprint. Out-of-bounds pixels are clipped;
/// duplicates are removed (first-seen order preserved).
pub fn stroke_pixels(
    points: &[Coord],
    size: u32,
    dither: Option<&DitherOpts>,
    width: u32,
    height: u32,
) -> Vec<Coord> {
    let size = size.max(1);
    let mut centers: Vec<Coord> = Vec::new();
    if let Some(&first) = points.first() {
        centers.push(first);
        for win in points.windows(2) {
            for c in bresenham(win[0], win[1]) {
                centers.push(c);
            }
        }
    }

    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    let mut out: Vec<Coord> = Vec::new();
    for center in centers {
        for p in brush_footprint(center, size, dither, width, height) {
            if seen.insert((p.x, p.y)) {
                out.push(p);
            }
        }
    }
    out
}

/// Footprint of a single brush stamp at `center` (port of `getBrushPixels`).
fn brush_footprint(
    center: Coord,
    size: u32,
    dither: Option<&DitherOpts>,
    width: u32,
    height: u32,
) -> Vec<Coord> {
    let (w, h) = (width as i64, height as i64);
    let (ccx, ccy) = (center.x as i64, center.y as i64);

    if size <= 1 {
        // size 1 ignores the pattern (single-pixel brush always paints).
        if ccx >= 0 && ccy >= 0 && ccx < w && ccy < h {
            return vec![center];
        }
        return vec![];
    }

    let r = size as i64;
    let r2 = r * r;
    let mut pixels: Vec<Coord> = Vec::new();
    for dy in -(r - 1)..=(r - 1) {
        for dx in -(r - 1)..=(r - 1) {
            if dx * dx + dy * dy >= r2 {
                continue;
            }
            let x = ccx + dx;
            let y = ccy + dy;
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            if let Some(d) = dither {
                if pattern_hit(x, y, d.pattern, d.spacing as i64, d.thickness as i64) == d.invert {
                    continue;
                }
            }
            pixels.push(Coord {
                x: x as u32,
                y: y as u32,
            });
        }
    }

    // Fallback: if the pattern filtered out every pixel, keep the centre.
    if pixels.is_empty() && ccx >= 0 && ccy >= 0 && ccx < w && ccy < h {
        return vec![center];
    }
    pixels
}

/// True when `(x, y)` falls on the pattern's "on" cells.
fn pattern_hit(x: i64, y: i64, pattern: BrushPattern, spacing: i64, thickness: i64) -> bool {
    match pattern {
        BrushPattern::Checkerboard => {
            (x.div_euclid(spacing) + y.div_euclid(spacing)).rem_euclid(2) == 0
        }
        BrushPattern::Dots => band(x, spacing, thickness) && band(y, spacing, thickness),
        BrushPattern::Horizontal => band(y, spacing, thickness),
        BrushPattern::Vertical => band(x, spacing, thickness),
        BrushPattern::DiagonalDown => band(x - y, spacing, thickness),
        BrushPattern::DiagonalUp => band(x + y, spacing, thickness),
    }
}

/// True when `v` lies within the first `thickness` cells of each `spacing` period.
fn band(v: i64, spacing: i64, thickness: i64) -> bool {
    v.rem_euclid(spacing) < thickness
}

/// Bresenham line, both endpoints inclusive (port of `bresenhamLine`).
fn bresenham(from: Coord, to: Coord) -> Vec<Coord> {
    let mut result: Vec<Coord> = Vec::new();
    let (mut x0, mut y0) = (from.x as i64, from.y as i64);
    let (x1, y1) = (to.x as i64, to.y as i64);
    let dx = (x1 - x0).abs();
    let dy = (y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx - dy;
    loop {
        result.push(Coord {
            x: x0 as u32,
            y: y0 as u32,
        });
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 > -dy {
            err -= dy;
            x0 += sx;
        }
        if e2 < dx {
            err += dx;
            y0 += sy;
        }
    }
    result
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn c(x: u32, y: u32) -> Coord {
        Coord { x, y }
    }

    #[test]
    fn size_one_is_a_single_pixel() {
        assert_eq!(stroke_pixels(&[c(3, 4)], 1, None, 10, 10), vec![c(3, 4)]);
    }

    #[test]
    fn out_of_bounds_pixels_are_clipped() {
        // size-2 stamp at the corner keeps only the in-bounds quadrant.
        let px = stroke_pixels(&[c(0, 0)], 2, None, 10, 10);
        let set: HashSet<(u32, u32)> = px.iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(set, HashSet::from([(0, 0), (1, 0), (0, 1), (1, 1)]));
    }

    #[test]
    fn size_two_interior_is_full_3x3() {
        let px = stroke_pixels(&[c(5, 5)], 2, None, 16, 16);
        assert_eq!(px.len(), 9, "size-2 footprint covers a 3x3 block");
    }

    #[test]
    fn stroke_joins_points_with_a_connected_line() {
        // A 1px horizontal stroke from (0,0) to (4,0) paints every cell between.
        let px = stroke_pixels(&[c(0, 0), c(4, 0)], 1, None, 10, 10);
        let xs: Vec<u32> = px.iter().map(|p| p.x).collect();
        assert_eq!(xs, vec![0, 1, 2, 3, 4]);
        assert!(px.iter().all(|p| p.y == 0));
    }

    #[test]
    fn duplicates_are_removed_across_overlapping_stamps() {
        // Two identical points must not produce duplicate pixels.
        let px = stroke_pixels(&[c(5, 5), c(5, 5)], 2, None, 16, 16);
        let set: HashSet<(u32, u32)> = px.iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(px.len(), set.len());
    }

    #[test]
    fn checkerboard_pattern_keeps_only_even_cells() {
        let dither = DitherOpts {
            pattern: BrushPattern::Checkerboard,
            spacing: 1,
            thickness: 1,
            invert: false,
        };
        let px = stroke_pixels(&[c(8, 8)], 4, Some(&dither), 32, 32);
        assert!(!px.is_empty());
        assert!(
            px.iter().all(|p| (p.x + p.y) % 2 == 0),
            "checkerboard(spacing=1) paints only cells where x+y is even"
        );
    }

    #[test]
    fn invert_flips_the_pattern_mask() {
        let base = DitherOpts {
            pattern: BrushPattern::Checkerboard,
            spacing: 1,
            thickness: 1,
            invert: false,
        };
        let inv = DitherOpts {
            invert: true,
            ..base
        };
        let on: HashSet<(u32, u32)> = stroke_pixels(&[c(8, 8)], 4, Some(&base), 32, 32)
            .iter()
            .map(|p| (p.x, p.y))
            .collect();
        let off: HashSet<(u32, u32)> = stroke_pixels(&[c(8, 8)], 4, Some(&inv), 32, 32)
            .iter()
            .map(|p| (p.x, p.y))
            .collect();
        assert!(
            on.is_disjoint(&off),
            "inverted mask paints the complementary cells"
        );
    }

    #[test]
    fn empty_path_paints_nothing() {
        assert!(stroke_pixels(&[], 3, None, 10, 10).is_empty());
    }
}
