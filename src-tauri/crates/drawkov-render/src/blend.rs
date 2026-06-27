//! Canonical CPU blend math — the twin of the WebGL fragment shader (F-L3 goldens).
//!
//! All channel values are in `[0.0, 1.0]`.  Alpha pre/unmultiplication is handled
//! by [`composite_pixel`]; these per-channel functions operate on straight colour.
//!
//! Formula: W3C CSS Compositing Level 1 §9–10.

use drawkov_model::BlendMode;

/// Per-channel blend function B(Cb, Cs) per W3C CSS Compositing Level 1 §9.
///
/// - `cb` — backdrop (existing composite) channel in `[0.0, 1.0]`.
/// - `cs` — source (current layer) channel in `[0.0, 1.0]`.
///
/// The return value is unclamped for Overlay/Darken/Lighten correctness; the
/// caller's alpha-composition step implicitly clamps via the `[0..1]` output range.
#[inline]
pub fn blend_channel(mode: BlendMode, cb: f32, cs: f32) -> f32 {
    match mode {
        BlendMode::Normal => cs,
        BlendMode::Multiply => cb * cs,
        BlendMode::Screen => 1.0 - (1.0 - cb) * (1.0 - cs),
        BlendMode::Overlay => {
            if cb < 0.5 {
                2.0 * cb * cs
            } else {
                1.0 - 2.0 * (1.0 - cb) * (1.0 - cs)
            }
        }
        BlendMode::Add => (cb + cs).min(1.0),
        BlendMode::Subtract => (cb - cs).max(0.0),
        BlendMode::Darken => cb.min(cs),
        BlendMode::Lighten => cb.max(cs),
    }
}

/// Composite `src` over `dst` using `mode` and `layer_opacity`.
///
/// Implements W3C CSS Compositing Level 1 §10 (Porter-Duff *Over* with blending):
///
/// ```text
/// αs  = src.a × layer_opacity
/// αb  = dst.a
/// Ao  = αs + αb × (1 − αs)
/// Cm  = (1 − αb) × Cs + αb × B(Cb, Cs)     [per channel]
/// Co  = αs × Cm + (1 − αs) × αb × Cb       [per channel, then ÷ Ao]
/// ```
///
/// `src` and `dst` are straight-alpha `[r, g, b, a]` in `0..=255`.
/// Returns transparent `[0, 0, 0, 0]` when the output alpha is effectively zero.
pub fn composite_pixel(dst: [u8; 4], src: [u8; 4], mode: BlendMode, layer_opacity: f32) -> [u8; 4] {
    let alpha_s = (src[3] as f32 / 255.0) * layer_opacity.clamp(0.0, 1.0);
    let alpha_b = dst[3] as f32 / 255.0;

    let alpha_out = alpha_s + alpha_b * (1.0 - alpha_s);
    if alpha_out < f32::EPSILON {
        return [0, 0, 0, 0];
    }

    let mut out = [0u8; 4];
    for i in 0..3 {
        let cs = src[i] as f32 / 255.0;
        let cb = dst[i] as f32 / 255.0;
        let b = blend_channel(mode, cb, cs);
        // W3C §10 formula
        let cm = (1.0 - alpha_b) * cs + alpha_b * b;
        let co = (alpha_s * cm + (1.0 - alpha_s) * alpha_b * cb) / alpha_out;
        out[i] = (co * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    out[3] = (alpha_out * 255.0).round().clamp(0.0, 255.0) as u8;
    out
}

// ─── Tests (F-L3 goldens) ──────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn px(r: u8, g: u8, b: u8, a: u8) -> [u8; 4] {
        [r, g, b, a]
    }

    fn assert_ch(mode: BlendMode, cb: f32, cs: f32, expected: f32) {
        let result = blend_channel(mode, cb, cs);
        assert!(
            (result - expected).abs() < 1e-5,
            "{mode:?}: blend_channel(cb={cb}, cs={cs}) = {result:.6}, expected {expected:.6}"
        );
    }

    // ── Per-channel golden tests ───────────────────────────────────────────

    #[test]
    fn ch_normal() {
        assert_ch(BlendMode::Normal, 0.3, 0.8, 0.8);
        assert_ch(BlendMode::Normal, 0.5, 0.0, 0.0);
        assert_ch(BlendMode::Normal, 0.0, 1.0, 1.0);
    }

    #[test]
    fn ch_multiply() {
        assert_ch(BlendMode::Multiply, 0.5, 0.5, 0.25);
        assert_ch(BlendMode::Multiply, 1.0, 0.5, 0.5);
        assert_ch(BlendMode::Multiply, 0.0, 0.8, 0.0);
        assert_ch(BlendMode::Multiply, 1.0, 1.0, 1.0);
    }

    #[test]
    fn ch_screen() {
        assert_ch(BlendMode::Screen, 0.5, 0.5, 0.75);
        assert_ch(BlendMode::Screen, 1.0, 0.5, 1.0);
        assert_ch(BlendMode::Screen, 0.0, 0.0, 0.0);
        assert_ch(BlendMode::Screen, 0.0, 0.5, 0.5);
    }

    #[test]
    fn ch_overlay() {
        // cb < 0.5: 2 × cb × cs
        assert_ch(BlendMode::Overlay, 0.25, 0.5, 2.0 * 0.25 * 0.5);
        assert_ch(BlendMode::Overlay, 0.0, 1.0, 0.0);
        // cb ≥ 0.5: 1 − 2 × (1−cb) × (1−cs)
        assert_ch(BlendMode::Overlay, 0.75, 0.5, 1.0 - 2.0 * 0.25 * 0.5);
        assert_ch(BlendMode::Overlay, 1.0, 0.0, 1.0 - 2.0 * 0.0 * 1.0);
    }

    #[test]
    fn ch_add() {
        assert_ch(BlendMode::Add, 0.3, 0.5, 0.8);
        assert_ch(BlendMode::Add, 0.8, 0.5, 1.0); // clamped
        assert_ch(BlendMode::Add, 0.0, 0.0, 0.0);
    }

    #[test]
    fn ch_subtract() {
        assert_ch(BlendMode::Subtract, 0.8, 0.3, 0.5);
        assert_ch(BlendMode::Subtract, 0.2, 0.5, 0.0); // clamped
        assert_ch(BlendMode::Subtract, 1.0, 1.0, 0.0);
    }

    #[test]
    fn ch_darken() {
        assert_ch(BlendMode::Darken, 0.3, 0.7, 0.3);
        assert_ch(BlendMode::Darken, 0.7, 0.3, 0.3);
        assert_ch(BlendMode::Darken, 0.5, 0.5, 0.5);
    }

    #[test]
    fn ch_lighten() {
        assert_ch(BlendMode::Lighten, 0.3, 0.7, 0.7);
        assert_ch(BlendMode::Lighten, 0.7, 0.3, 0.7);
        assert_ch(BlendMode::Lighten, 0.5, 0.5, 0.5);
    }

    // ── Composite-pixel golden tests ───────────────────────────────────────

    #[test]
    fn composite_normal_opaque_wins() {
        // Fully opaque red over fully opaque green → red
        let out = composite_pixel(
            px(0, 255, 0, 255),
            px(255, 0, 0, 255),
            BlendMode::Normal,
            1.0,
        );
        assert_eq!(out, px(255, 0, 0, 255));
    }

    #[test]
    fn composite_normal_half_opacity() {
        // Half-opacity white over opaque black → 50% grey
        // αs=0.5, αb=1.0 → Ao=1.0; Cm=Cs=1.0; Co=(0.5*1 + 0.5*1*0)/1=0.5
        let out = composite_pixel(
            px(0, 0, 0, 255),
            px(255, 255, 255, 255),
            BlendMode::Normal,
            0.5,
        );
        assert_eq!(out[3], 255);
        assert!((out[0] as i32 - 128).abs() <= 1, "r={}", out[0]);
    }

    #[test]
    fn composite_transparent_src_noop() {
        let dst = px(200, 100, 50, 180);
        let out = composite_pixel(dst, px(0, 0, 0, 0), BlendMode::Normal, 1.0);
        assert_eq!(out, dst);
    }

    #[test]
    fn composite_src_onto_transparent_backdrop() {
        // Source over empty canvas → source straight through
        let out = composite_pixel(
            px(0, 0, 0, 0),
            px(100, 150, 200, 255),
            BlendMode::Multiply,
            1.0,
        );
        assert_eq!(out, px(100, 150, 200, 255));
    }

    #[test]
    fn composite_multiply_opaque() {
        // src=[128,0,0,255] over dst=[128,128,128,255]
        // Both fully opaque: Cm = B(Cb,Cs); B_r=0.5*0.5=0.25→64; B_g=0.5*0=0; B_b=same
        let out = composite_pixel(
            px(128, 128, 128, 255),
            px(128, 0, 0, 255),
            BlendMode::Multiply,
            1.0,
        );
        assert!((out[0] as i32 - 64).abs() <= 1, "r={}", out[0]);
        assert_eq!(out[1], 0);
        assert_eq!(out[2], 0);
        assert_eq!(out[3], 255);
    }

    #[test]
    fn composite_screen_opaque() {
        // src=[128,0,0,255] over dst=[128,128,128,255]
        // B_r=1−(1−0.5)(1−0.5)=0.75→191; B_g=1−0.5*1=0.5→128; B_b=same
        let out = composite_pixel(
            px(128, 128, 128, 255),
            px(128, 0, 0, 255),
            BlendMode::Screen,
            1.0,
        );
        assert!((out[0] as i32 - 191).abs() <= 1, "r={}", out[0]);
        assert!((out[1] as i32 - 128).abs() <= 1, "g={}", out[1]);
        assert!((out[2] as i32 - 128).abs() <= 1, "b={}", out[2]);
        assert_eq!(out[3], 255);
    }

    #[test]
    fn composite_add_clamps() {
        // src=[200,0,0,255] over dst=[100,0,0,255] → r=min(1, 0.784+0.392)=1→255
        let out = composite_pixel(px(100, 0, 0, 255), px(200, 0, 0, 255), BlendMode::Add, 1.0);
        assert_eq!(out[0], 255);
        assert_eq!(out[3], 255);
    }

    #[test]
    fn composite_subtract_clamps() {
        // src=[200,0,0,255] over dst=[100,0,0,255] → r=max(0, 0.392−0.784)=0
        let out = composite_pixel(
            px(100, 0, 0, 255),
            px(200, 0, 0, 255),
            BlendMode::Subtract,
            1.0,
        );
        assert_eq!(out[0], 0);
        assert_eq!(out[3], 255);
    }

    #[test]
    fn composite_darken_opaque() {
        // darken picks min channel
        let out = composite_pixel(
            px(200, 50, 100, 255),
            px(100, 150, 80, 255),
            BlendMode::Darken,
            1.0,
        );
        assert!((out[0] as i32 - 100).abs() <= 1, "r={}", out[0]);
        assert!((out[1] as i32 - 50).abs() <= 1, "g={}", out[1]);
        assert!((out[2] as i32 - 80).abs() <= 1, "b={}", out[2]);
    }

    #[test]
    fn composite_lighten_opaque() {
        // lighten picks max channel
        let out = composite_pixel(
            px(200, 50, 100, 255),
            px(100, 150, 80, 255),
            BlendMode::Lighten,
            1.0,
        );
        assert!((out[0] as i32 - 200).abs() <= 1, "r={}", out[0]);
        assert!((out[1] as i32 - 150).abs() <= 1, "g={}", out[1]);
        assert!((out[2] as i32 - 100).abs() <= 1, "b={}", out[2]);
    }

    #[test]
    fn composite_overlay_opaque() {
        // dst=[64,192,128,255] (cb_r=0.25<0.5, cb_g=0.75≥0.5, cb_b=0.5≥0.5)
        // src=[128,128,128,255] (cs=0.5)
        // B_r = 2*0.25*0.5 = 0.25
        // B_g = 1-2*(1-0.75)*(1-0.5) = 1-2*0.25*0.5 = 0.75
        // B_b = 1-2*(1-0.5)*(1-0.5) = 1-0.5 = 0.5
        let out = composite_pixel(
            px(64, 192, 128, 255),
            px(128, 128, 128, 255),
            BlendMode::Overlay,
            1.0,
        );
        assert!((out[0] as i32 - 64).abs() <= 1, "r={}", out[0]);
        assert!((out[1] as i32 - 192).abs() <= 1, "g={}", out[1]);
        assert!((out[2] as i32 - 128).abs() <= 1, "b={}", out[2]);
    }
}
