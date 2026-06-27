/**
 * GLSL 300 es shader sources for layer compositing.
 *
 * GPU twin of the `drawkov-render` Rust compositor.
 *
 * Blend-mode mapping table
 * ========================
 * BlendMode (TS/Rust)  | GLSL branch  | Formula (src=layer, dst=accumulated)
 * ---------------------|--------------|-------------------------------------------
 * normal               | BLEND_NORMAL   | blended = src.rgb  (Porter-Duff over)
 * multiply             | BLEND_MULTIPLY | blended = src.rgb * dst.rgb
 * screen               | BLEND_SCREEN   | blended = 1-(1-src.rgb)*(1-dst.rgb)
 * overlay              | BLEND_OVERLAY  | if dst<.5: 2*src*dst; else 1-2*(1-src)*(1-dst)
 * add                  | BLEND_ADD      | blended = clamp(src.rgb+dst.rgb, 0,1)
 * subtract             | BLEND_SUBTRACT | blended = clamp(dst.rgb-src.rgb, 0,1)
 * darken               | BLEND_DARKEN   | blended = min(src.rgb, dst.rgb)
 * lighten              | BLEND_LIGHTEN  | blended = max(src.rgb, dst.rgb)
 *
 * All modes feed the per-component blended RGB into the Porter-Duff "src over
 * dst" alpha-compositing formula:
 *   out.a   = src.a + dst.a*(1-src.a)
 *   out.rgb = (blended*src.a + dst.rgb*dst.a*(1-src.a)) / out.a
 *
 * This matches the Rust compositor in `drawkov-render/src/blend.rs`.
 */

// Integer constants used as values of the u_blend uniform (must match
// the BLEND_MODE_* constants exported below).
export const BLEND_MODE_NORMAL = 0;
export const BLEND_MODE_MULTIPLY = 1;
export const BLEND_MODE_SCREEN = 2;
export const BLEND_MODE_OVERLAY = 3;
export const BLEND_MODE_ADD = 4;
export const BLEND_MODE_SUBTRACT = 5;
export const BLEND_MODE_DARKEN = 6;
export const BLEND_MODE_LIGHTEN = 7;

import type { BlendMode } from '$lib/contract';

/**
 * Map a contract BlendMode string to the integer constant used in the GLSL
 * uniform.
 */
export function blendModeIndex(mode: BlendMode): number {
  switch (mode) {
    case 'normal':   return BLEND_MODE_NORMAL;
    case 'multiply': return BLEND_MODE_MULTIPLY;
    case 'screen':   return BLEND_MODE_SCREEN;
    case 'overlay':  return BLEND_MODE_OVERLAY;
    case 'add':      return BLEND_MODE_ADD;
    case 'subtract': return BLEND_MODE_SUBTRACT;
    case 'darken':   return BLEND_MODE_DARKEN;
    case 'lighten':  return BLEND_MODE_LIGHTEN;
  }
}

// ---------------------------------------------------------------------------
// Vertex shader — shared by FBO compositing and screen output passes.
// a_pos: document pixel coordinates [0..docW, 0..docH]
// a_uv:  texture coordinates [0..1]
// u_proj: pixel → clip projection (see view.ts buildProjectionMatrix)
// ---------------------------------------------------------------------------
export const COMPOSITE_VERT = /* glsl */ `#version 300 es
// Explicit layout locations so all programs that share this vertex shader
// can safely share VAOs (locations are driver-assigned otherwise).
layout(location=0) in vec2 a_pos;
layout(location=1) in vec2 a_uv;
uniform mat4 u_proj;
out vec2 v_uv;
void main() {
  gl_Position = u_proj * vec4(a_pos, 0.0, 1.0);
  v_uv = a_uv;
}
`;

// ---------------------------------------------------------------------------
// Fragment shader — layer blend + Porter-Duff compositing.
//
// Uniforms:
//   u_src      — the layer texture being composited in
//   u_dst      — the accumulated composite so far (ping-pong FBO)
//   u_opacity  — layer opacity [0,1]
//   u_blend    — blend mode integer (BLEND_MODE_* constants above)
//   u_visible  — whether the layer is visible
//   u_onion    — whether this is an onion-skin pass
//   u_tint     — onion tint colour (rgb 0..1, ignored when u_onion=false)
//   u_tint_str — onion tint strength [0,1]
// ---------------------------------------------------------------------------
export const COMPOSITE_FRAG = /* glsl */ `#version 300 es
precision highp float;

uniform sampler2D u_src;
uniform sampler2D u_dst;
uniform float u_opacity;
uniform int   u_blend;
uniform bool  u_visible;
uniform bool  u_onion;
uniform vec3  u_tint;
uniform float u_tint_str;

in  vec2 v_uv;
out vec4 fragColor;

// Blend-mode integer constants (must match the TS exports in this file)
const int BLEND_NORMAL   = 0;
const int BLEND_MULTIPLY = 1;
const int BLEND_SCREEN   = 2;
const int BLEND_OVERLAY  = 3;
const int BLEND_ADD      = 4;
const int BLEND_SUBTRACT = 5;
const int BLEND_DARKEN   = 6;
const int BLEND_LIGHTEN  = 7;

// Individual blend functions operate on linear-light RGB [0,1].
vec3 blendNormal  (vec3 s, vec3 d) { return s; }
vec3 blendMultiply(vec3 s, vec3 d) { return s * d; }
vec3 blendScreen  (vec3 s, vec3 d) { return 1.0 - (1.0 - s) * (1.0 - d); }
vec3 blendAdd     (vec3 s, vec3 d) { return clamp(s + d, 0.0, 1.0); }
vec3 blendSubtract(vec3 s, vec3 d) { return clamp(d - s, 0.0, 1.0); }
vec3 blendDarken  (vec3 s, vec3 d) { return min(s, d); }
vec3 blendLighten (vec3 s, vec3 d) { return max(s, d); }

// Overlay: Aseprite / Photoshop convention — base = dst, blend = src.
// Per-channel: dst<0.5 → 2*s*d; dst≥0.5 → 1-2*(1-s)*(1-d)
vec3 blendOverlay(vec3 s, vec3 d) {
  vec3 lt = 2.0 * s * d;
  vec3 ge = 1.0 - 2.0 * (1.0 - s) * (1.0 - d);
  // step(edge,x)=1 if x>=edge; selects ge where d>=0.5
  return mix(lt, ge, step(0.5, d));
}

void main() {
  vec4 srcPx = texture(u_src, v_uv);
  vec4 dstPx = texture(u_dst, v_uv);

  if (!u_visible) {
    fragColor = dstPx;
    return;
  }

  // Apply layer opacity.
  srcPx.a *= u_opacity;

  // Dispatch blend mode.
  vec3 blended;
  if      (u_blend == BLEND_NORMAL)   blended = blendNormal  (srcPx.rgb, dstPx.rgb);
  else if (u_blend == BLEND_MULTIPLY) blended = blendMultiply(srcPx.rgb, dstPx.rgb);
  else if (u_blend == BLEND_SCREEN)   blended = blendScreen  (srcPx.rgb, dstPx.rgb);
  else if (u_blend == BLEND_OVERLAY)  blended = blendOverlay (srcPx.rgb, dstPx.rgb);
  else if (u_blend == BLEND_ADD)      blended = blendAdd     (srcPx.rgb, dstPx.rgb);
  else if (u_blend == BLEND_SUBTRACT) blended = blendSubtract(srcPx.rgb, dstPx.rgb);
  else if (u_blend == BLEND_DARKEN)   blended = blendDarken  (srcPx.rgb, dstPx.rgb);
  else if (u_blend == BLEND_LIGHTEN)  blended = blendLighten (srcPx.rgb, dstPx.rgb);
  else                                blended = blendNormal  (srcPx.rgb, dstPx.rgb);

  // Porter-Duff "src over dst":
  //   out.a   = src.a + dst.a·(1-src.a)
  //   out.rgb = (blended·src.a + dst.rgb·dst.a·(1-src.a)) / out.a
  float outA = srcPx.a + dstPx.a * (1.0 - srcPx.a);
  vec3  outRgb;
  if (outA < 0.00001) {
    outRgb = vec3(0.0);
  } else {
    outRgb = (blended * srcPx.a + dstPx.rgb * dstPx.a * (1.0 - srcPx.a)) / outA;
  }

  // Onion-skin tint: lerp composited RGB towards the tint colour.
  if (u_onion && outA > 0.0) {
    outRgb = mix(outRgb, u_tint, u_tint_str);
  }

  fragColor = vec4(outRgb, outA);
}
`;

// ---------------------------------------------------------------------------
// Blit shader — copy an RGBA texture to the default framebuffer unchanged.
// Used for the final screen-output pass.
// ---------------------------------------------------------------------------
export const BLIT_FRAG = /* glsl */ `#version 300 es
precision highp float;
uniform sampler2D u_tex;
uniform float u_opacity;
in  vec2 v_uv;
out vec4 fragColor;
void main() {
  vec4 c = texture(u_tex, v_uv);
  fragColor = vec4(c.rgb, c.a * u_opacity);
}
`;
