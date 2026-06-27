/**
 * GLSL 300 es shader sources for the pixel grid overlay.
 *
 * The grid is drawn as a full-document quad in a separate pass after
 * compositing.  The fragment shader receives interpolated document pixel
 * coordinates and colours any fragment that lies within half a screen pixel
 * of an integer boundary.
 *
 * Only drawn when zoom ≥ 2 (< 2 the grid density exceeds useful resolution).
 */

// Vertex shader reused from composite (same projection approach).
export { COMPOSITE_VERT as GRID_VERT } from './composite.js';

/**
 * Grid fragment shader.
 *
 * Uniforms:
 *   u_zoom       — current zoom level (CSS pixels per doc pixel)
 *   u_color      — RGBA grid line colour (default near-black with alpha ~0.3)
 *   u_doc_size   — vec2(docWidth, docHeight) in pixels
 *
 * v_uv from the vertex shader ranges [0,1]² over the document rectangle.
 * The shader computes doc pixel coords = v_uv * u_doc_size, then tests
 * distance to nearest integer boundary vs. half a screen pixel (0.5/zoom).
 */
export const GRID_FRAG = /* glsl */ `#version 300 es
precision highp float;

uniform float u_zoom;
uniform vec4  u_color;
uniform vec2  u_doc_size;

in  vec2 v_uv;
out vec4 fragColor;

void main() {
  // Document pixel coordinate (fractional).
  vec2 docPos = v_uv * u_doc_size;

  // Distance to nearest integer boundary per axis.
  //   fract(docPos) ∈ [0,1)  →  min(f, 1-f) ∈ [0, 0.5]
  vec2 f = fract(docPos);
  vec2 d = min(f, 1.0 - f);

  // Half the width of one screen pixel expressed in doc-pixel units.
  float half_line = 0.5 / u_zoom;

  // A fragment is "on a grid line" if it is within half_line of any boundary.
  // step(edge, x) = 1 when x >= edge, 0 otherwise.
  // NOT on grid x: d.x >= half_line  → step(half_line, d.x) = 1
  // On grid x: step(half_line, d.x) = 0
  float notOnGrid = step(half_line, d.x) * step(half_line, d.y);
  float onGrid    = 1.0 - notOnGrid;

  fragColor = vec4(u_color.rgb, onGrid * u_color.a);
}
`;

/**
 * Checkerboard background fragment shader.
 *
 * Drawn first (before layers) to represent transparent regions.
 * u_proj must map the document quad to screen; v_uv comes from the vertex shader.
 *
 * Uniforms:
 *   u_color_a  — first checker colour (e.g. light grey)
 *   u_color_b  — second checker colour (e.g. white)
 *   u_cell_px  — checker cell size in doc pixels (e.g. 8)
 */
export const CHECKER_FRAG = /* glsl */ `#version 300 es
precision mediump float;

uniform vec4  u_color_a;
uniform vec4  u_color_b;
uniform float u_cell_px;
uniform vec2  u_doc_size;

in  vec2 v_uv;
out vec4 fragColor;

void main() {
  vec2 docPos = v_uv * u_doc_size;
  // Integer cell index per axis.
  ivec2 cell = ivec2(floor(docPos / u_cell_px));
  // XOR parity of the two cell indices selects colour.
  bool even = ((cell.x ^ cell.y) & 1) == 0;
  fragColor = even ? u_color_a : u_color_b;
}
`;
