//! Draw shape commands: DrawLine, DrawRect, DrawEllipse, DrawCurve, FillBucket.
//!
//! ## Bounds policy (§3.9)
//!
//! - **Anchor out of bounds → reject** (`CoreError::InvalidParams`).
//! - In-bounds pixels only: pixels that fall outside the canvas are silently skipped.
//!
//! ## Linked-cel semantics
//!
//! All write paths follow `linked_cel_id` via `get_cel_buffer_linked`.

use std::collections::{HashSet, VecDeque};

use drawkov_model::{Color, Coord, CoreError, Document};

use crate::history::{Patch, PixelPatch};
use crate::ops::pixels::{color_to_raw, read_pixel_at_linked, write_raw_pixels_on_layer};
use crate::validate;

// ─── DrawLine (Bresenham) ──────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
pub fn apply_draw_line_raw(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    frame: usize,
    from: Coord,
    to: Coord,
    color: Color,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer_idx = validate::resolve_layer_ref(layer, layer_id, layer_name, true, doc)?;
    validate::validate_coord(from.x, from.y, doc)?;
    validate::validate_color_for_mode(color, doc.color_mode)?;
    validate::validate_layer_unlocked(layer_idx, doc)?;

    let raw = color_to_raw(color, doc.color_mode)?;
    let frame_idx = frame;
    let (w, h) = (doc.width, doc.height);

    let pts = bresenham_line(from.x as i64, from.y as i64, to.x as i64, to.y as i64);
    let writes: Vec<(u32, u32, [u8; 4])> = pts
        .into_iter()
        .filter_map(|(x, y)| {
            if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
                Some((x as u32, y as u32, raw))
            } else {
                None
            }
        })
        .collect();

    let (inv, dir, affected) = write_raw_pixels_on_layer(doc, layer_idx, frame_idx, &writes)?;
    Ok((Patch::Pixel(inv), Patch::Pixel(dir), affected))
}

fn bresenham_line(mut x0: i64, mut y0: i64, x1: i64, y1: i64) -> Vec<(i64, i64)> {
    let mut pts = Vec::new();
    let dx = (x1 - x0).abs();
    let dy = -(y1 - y0).abs();
    let sx: i64 = if x0 < x1 { 1 } else { -1 };
    let sy: i64 = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        pts.push((x0, y0));
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
    pts
}

// ─── DrawRect ──────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
pub fn apply_draw_rect_raw(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    frame: usize,
    from: Coord,
    to: Coord,
    color: Color,
    filled: bool,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer_idx = validate::resolve_layer_ref(layer, layer_id, layer_name, true, doc)?;
    validate::validate_coord(from.x, from.y, doc)?;
    validate::validate_color_for_mode(color, doc.color_mode)?;
    validate::validate_layer_unlocked(layer_idx, doc)?;

    let raw = color_to_raw(color, doc.color_mode)?;
    let frame_idx = frame;
    let (w, h) = (doc.width, doc.height);

    let x_min = from.x.min(to.x);
    let y_min = from.y.min(to.y);
    let x_max = from.x.max(to.x);
    let y_max = from.y.max(to.y);
    let in_canvas = |x: u32, y: u32| x < w && y < h;

    let mut unique: HashSet<(u32, u32)> = HashSet::new();
    if filled {
        for y in y_min..=y_max {
            for x in x_min..=x_max {
                if in_canvas(x, y) {
                    unique.insert((x, y));
                }
            }
        }
    } else {
        for x in x_min..=x_max {
            if in_canvas(x, y_min) {
                unique.insert((x, y_min));
            }
            if in_canvas(x, y_max) {
                unique.insert((x, y_max));
            }
        }
        for y in y_min..=y_max {
            if in_canvas(x_min, y) {
                unique.insert((x_min, y));
            }
            if in_canvas(x_max, y) {
                unique.insert((x_max, y));
            }
        }
    }

    let writes: Vec<(u32, u32, [u8; 4])> = unique.into_iter().map(|(x, y)| (x, y, raw)).collect();
    let (inv, dir, affected) = write_raw_pixels_on_layer(doc, layer_idx, frame_idx, &writes)?;
    Ok((Patch::Pixel(inv), Patch::Pixel(dir), affected))
}

// ─── DrawEllipse ───────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
pub fn apply_draw_ellipse_raw(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    frame: usize,
    center: Coord,
    rx: u32,
    ry: u32,
    color: Color,
    filled: bool,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer_idx = validate::resolve_layer_ref(layer, layer_id, layer_name, true, doc)?;
    validate::validate_coord(center.x, center.y, doc)?;
    validate::validate_color_for_mode(color, doc.color_mode)?;
    validate::validate_layer_unlocked(layer_idx, doc)?;

    let raw = color_to_raw(color, doc.color_mode)?;
    let frame_idx = frame;
    let (w, h) = (doc.width, doc.height);

    let cx = center.x as i64;
    let cy = center.y as i64;
    let rxs = rx as i64;
    let rys = ry as i64;
    let in_canvas = |x: i64, y: i64| x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h;

    let mut unique: HashSet<(u32, u32)> = HashSet::new();

    if rx == 0 && ry == 0 {
        if in_canvas(cx, cy) {
            unique.insert((cx as u32, cy as u32));
        }
    } else if rx == 0 {
        for dy in -rys..=rys {
            let (px, py) = (cx, cy + dy);
            if in_canvas(px, py) {
                unique.insert((px as u32, py as u32));
            }
        }
    } else if ry == 0 {
        for dx in -rxs..=rxs {
            let (px, py) = (cx + dx, cy);
            if in_canvas(px, py) {
                unique.insert((px as u32, py as u32));
            }
        }
    } else if filled {
        let rx2 = rxs * rxs;
        let ry2 = rys * rys;
        for dy in -rys..=rys {
            let ratio = 1.0 - (dy as f64 * dy as f64) / (rys as f64 * rys as f64);
            if ratio < 0.0 {
                continue;
            }
            let x_ext = (rxs as f64 * ratio.sqrt()) as i64;
            for dx in -x_ext..=x_ext {
                if dx * dx * ry2 + dy * dy * rx2 <= rx2 * ry2 {
                    let (px, py) = (cx + dx, cy + dy);
                    if in_canvas(px, py) {
                        unique.insert((px as u32, py as u32));
                    }
                }
            }
        }
    } else {
        for (px, py) in midpoint_ellipse(cx, cy, rxs, rys) {
            if in_canvas(px, py) {
                unique.insert((px as u32, py as u32));
            }
        }
    }

    let writes: Vec<(u32, u32, [u8; 4])> = unique.into_iter().map(|(x, y)| (x, y, raw)).collect();
    let (inv, dir, affected) = write_raw_pixels_on_layer(doc, layer_idx, frame_idx, &writes)?;
    Ok((Patch::Pixel(inv), Patch::Pixel(dir), affected))
}

/// Midpoint ellipse algorithm (Bresenham for ellipses), returning border pixels.
fn midpoint_ellipse(cx: i64, cy: i64, rx: i64, ry: i64) -> Vec<(i64, i64)> {
    let mut pts = Vec::new();
    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let two_rx2 = 2 * rx2;
    let two_ry2 = 2 * ry2;

    let mut x = 0i64;
    let mut y = ry;
    let mut px = 0i64;
    let mut py = two_rx2 * y;

    plot4(&mut pts, cx, cy, x, y);

    // Region 1: |slope| < 1
    let mut p = ry2 - rx2 * ry + (rx2 + 2) / 4;
    while px < py {
        x += 1;
        px += two_ry2;
        if p < 0 {
            p += ry2 + px;
        } else {
            y -= 1;
            py -= two_rx2;
            p += ry2 + px - py;
        }
        plot4(&mut pts, cx, cy, x, y);
    }

    // Region 2: |slope| > 1
    let mut p2 = (((ry as f64) * (x as f64 + 0.5)).powi(2)
        + ((rx as f64) * (y as f64 - 1.0)).powi(2)
        - (rx as f64 * ry as f64).powi(2))
    .round() as i64;

    while y > 0 {
        y -= 1;
        py -= two_rx2;
        if p2 > 0 {
            p2 += rx2 - py;
        } else {
            x += 1;
            px += two_ry2;
            p2 += rx2 - py + px;
        }
        plot4(&mut pts, cx, cy, x, y);
    }
    pts
}

#[inline]
fn plot4(pts: &mut Vec<(i64, i64)>, cx: i64, cy: i64, x: i64, y: i64) {
    pts.push((cx + x, cy + y));
    pts.push((cx - x, cy + y));
    pts.push((cx + x, cy - y));
    pts.push((cx - x, cy - y));
}

// ─── DrawCurve ─────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
pub fn apply_draw_curve_raw(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    frame: usize,
    points: Vec<Coord>,
    color: Color,
) -> Result<(Patch, Patch, u64), CoreError> {
    if points.len() < 2 {
        return Err(CoreError::InvalidParams(
            "DrawCurve requires at least 2 points".into(),
        ));
    }
    let layer_idx = validate::resolve_layer_ref(layer, layer_id, layer_name, true, doc)?;
    validate::validate_coord(points[0].x, points[0].y, doc)?;
    validate::validate_color_for_mode(color, doc.color_mode)?;
    validate::validate_layer_unlocked(layer_idx, doc)?;

    let raw = color_to_raw(color, doc.color_mode)?;
    let frame_idx = frame;
    let (w, h) = (doc.width, doc.height);

    let mut unique: HashSet<(u32, u32)> = HashSet::new();
    for pair in points.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        for (x, y) in bresenham_line(a.x as i64, a.y as i64, b.x as i64, b.y as i64) {
            if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
                unique.insert((x as u32, y as u32));
            }
        }
    }

    let writes: Vec<(u32, u32, [u8; 4])> = unique.into_iter().map(|(x, y)| (x, y, raw)).collect();
    let (inv, dir, affected) = write_raw_pixels_on_layer(doc, layer_idx, frame_idx, &writes)?;
    Ok((Patch::Pixel(inv), Patch::Pixel(dir), affected))
}

// ─── FillBucket (4-connectivity BFS) ─────────────────────────────────────

#[allow(clippy::too_many_arguments)]
pub fn apply_fill_bucket_raw(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    frame: usize,
    at: Coord,
    color: Color,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer_idx = validate::resolve_layer_ref(layer, layer_id, layer_name, true, doc)?;
    validate::validate_coord(at.x, at.y, doc)?;
    validate::validate_color_for_mode(color, doc.color_mode)?;
    validate::validate_layer_unlocked(layer_idx, doc)?;

    let fill_raw = color_to_raw(color, doc.color_mode)?;
    let frame_idx = frame;
    let (w, h) = (doc.width, doc.height);

    let target_raw = read_pixel_at_linked(doc, layer_idx, frame_idx, at.x, at.y);
    if target_raw == fill_raw {
        return Ok((
            Patch::Pixel(PixelPatch::empty(layer_idx, frame_idx)),
            Patch::Pixel(PixelPatch::empty(layer_idx, frame_idx)),
            0,
        ));
    }

    let mut to_fill: Vec<(u32, u32)> = Vec::new();
    let mut visited: HashSet<(u32, u32)> = HashSet::new();
    let mut queue: VecDeque<(u32, u32)> = VecDeque::new();
    queue.push_back((at.x, at.y));

    while let Some((x, y)) = queue.pop_front() {
        if visited.contains(&(x, y)) {
            continue;
        }
        if read_pixel_at_linked(doc, layer_idx, frame_idx, x, y) != target_raw {
            continue;
        }
        visited.insert((x, y));
        to_fill.push((x, y));
        if x > 0 {
            queue.push_back((x - 1, y));
        }
        if x + 1 < w {
            queue.push_back((x + 1, y));
        }
        if y > 0 {
            queue.push_back((x, y - 1));
        }
        if y + 1 < h {
            queue.push_back((x, y + 1));
        }
    }

    let writes: Vec<(u32, u32, [u8; 4])> = to_fill.iter().map(|&(x, y)| (x, y, fill_raw)).collect();
    let (inv, dir, affected) = write_raw_pixels_on_layer(doc, layer_idx, frame_idx, &writes)?;
    Ok((Patch::Pixel(inv), Patch::Pixel(dir), affected))
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{BlendMode, Cel, ColorMode, Document, Frame, Layer, Palette, PixelBuffer};
    use uuid::Uuid;

    fn make_rgba_doc(w: u32, h: u32) -> Document {
        let layer = Layer {
            id: Uuid::new_v4(),
            z_order: 0,
            name: "L1".into(),
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            visible: true,
            locked: false,
            group_id: None,
        };
        let frame = Frame {
            id: Uuid::new_v4(),
            index: 0,
            duration_ms: 100,
        };
        let cel = Cel {
            id: Uuid::new_v4(),
            frame_id: frame.id,
            layer_id: layer.id,
            linked_cel_id: None,
            buffer: PixelBuffer::new(w, h),
        };
        Document {
            id: Uuid::new_v4(),
            name: "t".into(),
            width: w,
            height: h,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![layer],
            frames: vec![frame],
            tags: vec![],
            cels: vec![cel],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "p".into(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    fn red() -> Color {
        Color::Rgba(255, 0, 0, 255)
    }
    fn blue() -> Color {
        Color::Rgba(0, 0, 255, 255)
    }

    #[test]
    fn draw_line_horizontal() {
        let mut doc = make_rgba_doc(16, 16);
        let (_, _, affected) = apply_draw_line_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 0, y: 4 },
            Coord { x: 5, y: 4 },
            red(),
        )
        .unwrap();
        assert_eq!(affected, 6);
        for x in 0u32..=5 {
            assert_eq!(doc.cels[0].buffer.get(x, 4), Some([255, 0, 0, 255]));
        }
    }

    #[test]
    fn draw_line_oob_anchor_rejected() {
        let mut doc = make_rgba_doc(8, 8);
        assert!(matches!(
            apply_draw_line_raw(
                &mut doc,
                None,
                None,
                None,
                0,
                Coord { x: 10, y: 0 },
                Coord { x: 3, y: 3 },
                red()
            ),
            Err(CoreError::InvalidParams(_))
        ));
    }

    #[test]
    fn draw_line_clips_oob_tail() {
        let mut doc = make_rgba_doc(4, 4);
        let (_, _, affected) = apply_draw_line_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 2, y: 2 },
            Coord { x: 8, y: 2 },
            red(),
        )
        .unwrap();
        assert_eq!(affected, 2);
    }

    #[test]
    fn draw_rect_filled() {
        let mut doc = make_rgba_doc(8, 8);
        let (_, _, affected) = apply_draw_rect_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 1, y: 1 },
            Coord { x: 3, y: 3 },
            red(),
            true,
        )
        .unwrap();
        assert_eq!(affected, 9);
        for y in 1u32..=3 {
            for x in 1u32..=3 {
                assert_eq!(doc.cels[0].buffer.get(x, y), Some([255, 0, 0, 255]));
            }
        }
    }

    #[test]
    fn draw_rect_outline_no_interior() {
        let mut doc = make_rgba_doc(8, 8);
        apply_draw_rect_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 1, y: 1 },
            Coord { x: 4, y: 4 },
            red(),
            false,
        )
        .unwrap();
        assert_eq!(
            doc.cels[0].buffer.get(2, 2),
            None,
            "interior should be empty"
        );
        assert!(doc.cels[0].buffer.get(1, 1).is_some(), "corner must be set");
    }

    #[test]
    fn draw_ellipse_filled_center_set() {
        let mut doc = make_rgba_doc(16, 16);
        let (_, _, affected) = apply_draw_ellipse_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 7, y: 7 },
            3,
            3,
            red(),
            true,
        )
        .unwrap();
        assert!(affected > 0);
        assert_eq!(doc.cels[0].buffer.get(7, 7), Some([255, 0, 0, 255]));
    }

    #[test]
    fn draw_ellipse_outline_produces_pixels() {
        let mut doc = make_rgba_doc(16, 16);
        let (_, _, affected) = apply_draw_ellipse_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 7, y: 7 },
            3,
            2,
            red(),
            false,
        )
        .unwrap();
        assert!(affected > 0);
    }

    #[test]
    fn draw_ellipse_oob_anchor_rejected() {
        let mut doc = make_rgba_doc(8, 8);
        assert!(matches!(
            apply_draw_ellipse_raw(
                &mut doc,
                None,
                None,
                None,
                0,
                Coord { x: 20, y: 20 },
                2,
                2,
                red(),
                false
            ),
            Err(CoreError::InvalidParams(_))
        ));
    }

    #[test]
    fn draw_curve_too_few_points() {
        let mut doc = make_rgba_doc(8, 8);
        assert!(matches!(
            apply_draw_curve_raw(
                &mut doc,
                None,
                None,
                None,
                0,
                vec![Coord { x: 0, y: 0 }],
                red()
            ),
            Err(CoreError::InvalidParams(_))
        ));
    }

    #[test]
    fn draw_curve_l_shape() {
        let mut doc = make_rgba_doc(16, 16);
        let pts = vec![
            Coord { x: 0, y: 0 },
            Coord { x: 4, y: 0 },
            Coord { x: 4, y: 4 },
        ];
        let (_, _, affected) =
            apply_draw_curve_raw(&mut doc, None, None, None, 0, pts, blue()).unwrap();
        assert!(affected >= 8, "L-shape: got {affected}");
        assert_eq!(doc.cels[0].buffer.get(0, 0), Some([0, 0, 255, 255]));
        assert_eq!(doc.cels[0].buffer.get(4, 4), Some([0, 0, 255, 255]));
    }

    #[test]
    fn fill_bucket_bounded_region() {
        let mut doc = make_rgba_doc(4, 4);
        apply_draw_rect_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 0, y: 0 },
            Coord { x: 3, y: 3 },
            blue(),
            false,
        )
        .unwrap();
        apply_fill_bucket_raw(&mut doc, None, None, None, 0, Coord { x: 1, y: 1 }, red()).unwrap();
        assert_eq!(doc.cels[0].buffer.get(1, 1), Some([255, 0, 0, 255]));
        assert_eq!(doc.cels[0].buffer.get(2, 2), Some([255, 0, 0, 255]));
        assert_eq!(doc.cels[0].buffer.get(0, 0), Some([0, 0, 255, 255]));
    }

    #[test]
    fn fill_bucket_empty_canvas_fills_all() {
        let mut doc = make_rgba_doc(4, 4);
        let (_, _, affected) =
            apply_fill_bucket_raw(&mut doc, None, None, None, 0, Coord { x: 0, y: 0 }, red())
                .unwrap();
        assert_eq!(affected, 16);
    }

    #[test]
    fn fill_bucket_noop_same_color() {
        let mut doc = make_rgba_doc(4, 4);
        apply_draw_line_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 0, y: 0 },
            Coord { x: 0, y: 0 },
            red(),
        )
        .unwrap();
        let (_, _, affected) =
            apply_fill_bucket_raw(&mut doc, None, None, None, 0, Coord { x: 0, y: 0 }, red())
                .unwrap();
        assert_eq!(affected, 0);
    }

    #[test]
    fn fill_bucket_oob_rejected() {
        let mut doc = make_rgba_doc(4, 4);
        assert!(matches!(
            apply_fill_bucket_raw(&mut doc, None, None, None, 0, Coord { x: 10, y: 0 }, red()),
            Err(CoreError::InvalidParams(_))
        ));
    }

    #[test]
    fn draw_line_invertible_history() {
        let mut doc = make_rgba_doc(8, 8);
        let (inv, _, _) = apply_draw_line_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 0, y: 0 },
            Coord { x: 3, y: 0 },
            red(),
        )
        .unwrap();
        if let Patch::Pixel(pp) = &inv {
            for &(x, y, rgba) in &pp.pixels {
                doc.cels[0].buffer.set(x, y, rgba);
            }
        }
        assert_eq!(doc.cels[0].buffer.get(0, 0), None);
        assert_eq!(doc.cels[0].buffer.get(3, 0), None);
    }

    #[test]
    fn locked_layer_rejects_all_shapes() {
        let mut doc = make_rgba_doc(8, 8);
        doc.layers[0].locked = true;
        assert!(matches!(
            apply_draw_line_raw(
                &mut doc,
                None,
                None,
                None,
                0,
                Coord { x: 0, y: 0 },
                Coord { x: 1, y: 1 },
                red()
            ),
            Err(CoreError::LockedLayer)
        ));
        assert!(matches!(
            apply_fill_bucket_raw(&mut doc, None, None, None, 0, Coord { x: 0, y: 0 }, red()),
            Err(CoreError::LockedLayer)
        ));
    }
}
