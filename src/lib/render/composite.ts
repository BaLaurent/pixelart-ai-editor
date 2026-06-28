/**
 * WebGL2 layer compositor for the Drawkov renderer.
 *
 * Pipeline per rendered frame
 * ===========================
 * 1. Draw checkerboard background (transparency indicator) into screen rect.
 * 2. For each onion-skin frame (prev/next):
 *    a. Composite all layers of that frame into FBO-A (ping-pong).
 *    b. Blit the result to the screen with tint + opacity.
 * 3. Composite all layers of the current frame into FBO-A.
 * 4. Blit the current-frame result to the screen.
 * 5. Draw the pixel grid overlay (when zoom ≥ 2 and grid enabled).
 *
 * Per-layer compositing (ping-pong)
 * ==================================
 * FBO-A starts transparent.  For each layer (ascending z_order):
 *   a. Blit FBO-A → FBO-B (copy the accumulated result into FBO-B).
 *   b. For each tile of the layer:
 *      - src = layer tile texture, dst = FBO-A (read-only in that region)
 *      - Composite → FBO-B (overwrite that tile region in FBO-B).
 *   c. Swap A ↔ B (FBO-A now holds the updated accumulation).
 * After all layers, FBO-A.tex is the composited frame.
 *
 * Blend-mode GPU twin mapping
 * ============================
 * See shaders/composite.ts for the full table tying each GLSL branch to the
 * Rust compositor in drawkov-render.
 */

import type { LayerInfo } from '$lib/contract';
import {
  COMPOSITE_VERT,
  COMPOSITE_FRAG,
  BLIT_FRAG,
  blendModeIndex,
} from './shaders/composite.js';
import { GRID_VERT, GRID_FRAG, CHECKER_FRAG } from './shaders/grid.js';
import type { TextureManager } from './textures.js';
import { TILE_SIZE } from './tiles.js';
import type { ViewState } from './view.js';
import { buildProjectionMatrix } from './view.js';
import type { OnionFrame } from './onion.js';

// ---------------------------------------------------------------------------
// GL compilation helpers
// ---------------------------------------------------------------------------

function compileShader(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader {
  const s = gl.createShader(type);
  if (!s) throw new Error('GL: createShader failed');
  gl.shaderSource(s, src);
  gl.compileShader(s);
  if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(s) ?? '(no log)';
    gl.deleteShader(s);
    throw new Error(`GL shader compile: ${log}`);
  }
  return s;
}

function linkProgram(gl: WebGL2RenderingContext, vert: string, frag: string): WebGLProgram {
  const vs = compileShader(gl, gl.VERTEX_SHADER, vert);
  const fs = compileShader(gl, gl.FRAGMENT_SHADER, frag);
  const p = gl.createProgram();
  if (!p) throw new Error('GL: createProgram failed');
  gl.attachShader(p, vs);
  gl.attachShader(p, fs);
  gl.linkProgram(p);
  gl.deleteShader(vs);
  gl.deleteShader(fs);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
    const log = gl.getProgramInfoLog(p) ?? '(no log)';
    gl.deleteProgram(p);
    throw new Error(`GL program link: ${log}`);
  }
  return p;
}

function loc(gl: WebGL2RenderingContext, p: WebGLProgram, name: string): WebGLUniformLocation {
  const l = gl.getUniformLocation(p, name);
  if (l === null) throw new Error(`GL: missing uniform "${name}"`);
  return l;
}

// ---------------------------------------------------------------------------
// Framebuffer pair
// ---------------------------------------------------------------------------

interface Fbo {
  fb: WebGLFramebuffer;
  tex: WebGLTexture;
}

function createFbo(gl: WebGL2RenderingContext, w: number, h: number): Fbo {
  const tex = gl.createTexture()!;
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  const fb = gl.createFramebuffer()!;
  gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  return { fb, tex };
}

// ---------------------------------------------------------------------------
// Uniform location caches (named interfaces keep TS honest about shapes)
// ---------------------------------------------------------------------------

interface CompUniforms {
  proj: WebGLUniformLocation;
  src: WebGLUniformLocation;
  dst: WebGLUniformLocation;
  opacity: WebGLUniformLocation;
  blend: WebGLUniformLocation;
  visible: WebGLUniformLocation;
  onion: WebGLUniformLocation;
  tint: WebGLUniformLocation;
  tintStr: WebGLUniformLocation;
}

interface BlitUniforms {
  proj: WebGLUniformLocation;
  tex: WebGLUniformLocation;
  opacity: WebGLUniformLocation;
}

interface GridUniforms {
  proj: WebGLUniformLocation;
  zoom: WebGLUniformLocation;
  color: WebGLUniformLocation;
  docSize: WebGLUniformLocation;
}

interface CheckerUniforms {
  proj: WebGLUniformLocation;
  colorA: WebGLUniformLocation;
  colorB: WebGLUniformLocation;
  cellPx: WebGLUniformLocation;
  docSize: WebGLUniformLocation;
}

// ---------------------------------------------------------------------------
// GLCompositor
// ---------------------------------------------------------------------------

export class GLCompositor {
  private readonly compProg:    WebGLProgram;
  private readonly blitProg:    WebGLProgram;
  private readonly gridProg:    WebGLProgram;
  private readonly checkerProg: WebGLProgram;

  private readonly compUni:    CompUniforms;
  private readonly blitUni:    BlitUniforms;
  private readonly gridUni:    GridUniforms;
  private readonly checkerUni: CheckerUniforms;

  /** Ping-pong FBO pair — both sized docWidth × docHeight. */
  private fboA: Fbo;
  private fboB: Fbo;

  /** FBO-space orthographic projection (no pan/zoom). */
  private readonly fboProj: Float32Array;

  /**
   * Shared dynamic VBO + VAO for tile quads.  We update geometry each draw
   * with `bufferSubData` to avoid allocating per-tile GPU objects.
   */
  private readonly tileVao: WebGLVertexArrayObject;
  private readonly tileVbo: WebGLBuffer;

  /** Full-doc VAO for blit, checker, and grid passes. */
  private readonly docVao:     { vao: WebGLVertexArrayObject; vbo: WebGLBuffer };
  private readonly blitVao:    { vao: WebGLVertexArrayObject; vbo: WebGLBuffer };
  private readonly gridDocVao: { vao: WebGLVertexArrayObject; vbo: WebGLBuffer };

  constructor(
    private readonly gl: WebGL2RenderingContext,
    private readonly docWidth: number,
    private readonly docHeight: number,
  ) {
    this.compProg    = linkProgram(gl, COMPOSITE_VERT, COMPOSITE_FRAG);
    this.blitProg    = linkProgram(gl, COMPOSITE_VERT, BLIT_FRAG);
    this.gridProg    = linkProgram(gl, GRID_VERT, GRID_FRAG);
    this.checkerProg = linkProgram(gl, COMPOSITE_VERT, CHECKER_FRAG);

    this.compUni = {
      proj: loc(gl, this.compProg, 'u_proj'),
      src:  loc(gl, this.compProg, 'u_src'),
      dst:  loc(gl, this.compProg, 'u_dst'),
      opacity: loc(gl, this.compProg, 'u_opacity'),
      blend:   loc(gl, this.compProg, 'u_blend'),
      visible: loc(gl, this.compProg, 'u_visible'),
      onion:   loc(gl, this.compProg, 'u_onion'),
      tint:    loc(gl, this.compProg, 'u_tint'),
      tintStr: loc(gl, this.compProg, 'u_tint_str'),
    };
    this.blitUni = {
      proj:    loc(gl, this.blitProg, 'u_proj'),
      tex:     loc(gl, this.blitProg, 'u_tex'),
      opacity: loc(gl, this.blitProg, 'u_opacity'),
    };
    this.gridUni = {
      proj:    loc(gl, this.gridProg, 'u_proj'),
      zoom:    loc(gl, this.gridProg, 'u_zoom'),
      color:   loc(gl, this.gridProg, 'u_color'),
      docSize: loc(gl, this.gridProg, 'u_doc_size'),
    };
    this.checkerUni = {
      proj:    loc(gl, this.checkerProg, 'u_proj'),
      colorA:  loc(gl, this.checkerProg, 'u_color_a'),
      colorB:  loc(gl, this.checkerProg, 'u_color_b'),
      cellPx:  loc(gl, this.checkerProg, 'u_cell_px'),
      docSize: loc(gl, this.checkerProg, 'u_doc_size'),
    };

    this.fboA = createFbo(gl, docWidth, docHeight);
    this.fboB = createFbo(gl, docWidth, docHeight);

    // FBO-space projection mapping doc pixels [0,docW]×[0,docH] → clip [-1,1].
    // Deliberately NOT Y-flipped: the FBO is an intermediate doc-space target
    // and the final screen blit applies the Y-flip (via screenProj).  Using a
    // flipped projection here too would net one extra flip, rendering cels
    // upside-down relative to the top-left-origin pointer mapping.
    // prettier-ignore
    this.fboProj = new Float32Array([
      2 / docWidth, 0,             0, 0,
      0,            2 / docHeight, 0, 0,
      0,            0,             1, 0,
      -1,           -1,            0, 1,
    ]);

    // Dynamic tile quad VBO (updated per draw with bufferSubData).
    // Attribute locations 0 (a_pos) and 1 (a_uv) match the layout qualifiers
    // in COMPOSITE_VERT, so this VAO is safe to use with any program that
    // shares that vertex shader.
    this.tileVbo = gl.createBuffer()!;
    this.tileVao = gl.createVertexArray()!;
    gl.bindVertexArray(this.tileVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.tileVbo);
    gl.bufferData(gl.ARRAY_BUFFER, 4 * 4 * 4, gl.DYNAMIC_DRAW); // 4 verts × 4 floats × 4 bytes
    gl.enableVertexAttribArray(0); // a_pos
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 16, 0);
    gl.enableVertexAttribArray(1); // a_uv
    gl.vertexAttribPointer(1, 2, gl.FLOAT, false, 16, 8);
    gl.bindVertexArray(null);

    this.docVao     = this.makeStaticQuad(this.compProg,    0, 0, docWidth, docHeight, 0, 0, 1, 1);
    this.blitVao    = this.makeStaticQuad(this.blitProg,    0, 0, docWidth, docHeight, 0, 0, 1, 1);
    this.gridDocVao = this.makeStaticQuad(this.gridProg,    0, 0, docWidth, docHeight, 0, 0, 1, 1);
  }

  // ---- public render API -----------------------------------------------

  /**
   * Render the full frame composite to the currently bound default framebuffer.
   *
   * @param layers      Sorted by ascending z_order (bottom-to-top).
   * @param frameIndex  Active frame being rendered.
   * @param textures    Holds all uploaded cel tiles.
   * @param view        Current zoom / pan.
   * @param cssW        Canvas CSS width.
   * @param cssH        Canvas CSS height.
   * @param physW       Canvas physical width (canvas.width).
   * @param physH       Canvas physical height.
   * @param gridVisible Show pixel grid overlay.
   * @param onionFrames Pre-resolved onion skin frames (see onion.ts).
   */
  renderFrame(
    layers: LayerInfo[],
    frameIndex: number,
    textures: TextureManager,
    view: ViewState,
    cssW: number,
    cssH: number,
    physW: number,
    physH: number,
    gridVisible: boolean,
    onionFrames: OnionFrame[],
  ): void {
    const gl = this.gl;
    gl.viewport(0, 0, physW, physH);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.clearColor(0.18, 0.18, 0.18, 1.0);
    gl.clear(gl.COLOR_BUFFER_BIT);

    const screenProj = buildProjectionMatrix(view, cssW, cssH);

    // Checkerboard background in the document region.
    this.drawCheckerboard(screenProj);

    // Onion skin frames — composited and blitted with tint.
    const sorted = [...layers].sort((a, b) => a.z_order - b.z_order);
    for (const onionFrame of onionFrames) {
      this.compositeFrame(sorted, onionFrame.frameIndex, textures);
      this.blitToScreen(this.fboA.tex, screenProj, onionFrame.opacity, onionFrame.tint);
    }

    // Current frame.
    this.compositeFrame(sorted, frameIndex, textures);
    this.blitToScreen(this.fboA.tex, screenProj, 1.0, null);

    // Grid overlay.
    if (gridVisible && view.zoom >= 2) this.drawGrid(screenProj, view.zoom);
  }

  dispose(): void {
    const gl = this.gl;
    gl.deleteProgram(this.compProg);
    gl.deleteProgram(this.blitProg);
    gl.deleteProgram(this.gridProg);
    gl.deleteProgram(this.checkerProg);
    gl.deleteFramebuffer(this.fboA.fb); gl.deleteTexture(this.fboA.tex);
    gl.deleteFramebuffer(this.fboB.fb); gl.deleteTexture(this.fboB.tex);
    gl.deleteVertexArray(this.tileVao); gl.deleteBuffer(this.tileVbo);
    gl.deleteVertexArray(this.docVao.vao);     gl.deleteBuffer(this.docVao.vbo);
    gl.deleteVertexArray(this.blitVao.vao);    gl.deleteBuffer(this.blitVao.vbo);
    gl.deleteVertexArray(this.gridDocVao.vao); gl.deleteBuffer(this.gridDocVao.vbo);
  }

  // ---- internal compositing --------------------------------------------

  /**
   * Composite all `layers` for `frameIndex` into FBO-A using ping-pong.
   * After this call `this.fboA.tex` is the composited result.
   */
  private compositeFrame(
    sortedLayers: LayerInfo[],
    frameIndex: number,
    textures: TextureManager,
  ): void {
    const gl = this.gl;

    // Clear FBO-A (accumulator).
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.fboA.fb);
    gl.viewport(0, 0, this.docWidth, this.docHeight);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);

    gl.disable(gl.BLEND); // shader handles Porter-Duff manually

    for (const layer of sortedLayers) {
      const celTiles = textures.getCelTiles(layer.id, frameIndex);
      if (!celTiles || celTiles.size === 0) continue;

      // a. Copy FBO-A → FBO-B (preserve accumulated result for non-tile regions).
      this.fboBlitAtoB();

      // b. For each layer tile: composite(layer_tile, FBO-A) → FBO-B tile region.
      gl.useProgram(this.compProg);
      gl.uniformMatrix4fv(this.compUni.proj,    false, this.fboProj);
      gl.uniform1i(this.compUni.src,    0);
      gl.uniform1i(this.compUni.dst,    1);
      gl.uniform1f(this.compUni.opacity, layer.opacity);
      gl.uniform1i(this.compUni.blend,   blendModeIndex(layer.blend_mode));
      gl.uniform1i(this.compUni.visible, layer.visible ? 1 : 0);
      gl.uniform1i(this.compUni.onion,   0);

      gl.bindFramebuffer(gl.FRAMEBUFFER, this.fboB.fb);
      gl.viewport(0, 0, this.docWidth, this.docHeight);

      for (const [k, entry] of celTiles) {
        const comma = k.indexOf(',');
        const tx = parseInt(k.slice(0, comma), 10);
        const ty = parseInt(k.slice(comma + 1), 10);
        const tileX = tx * TILE_SIZE;
        const tileY = ty * TILE_SIZE;

        gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, entry.tex);
        gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, this.fboA.tex);

        this.drawTileQuad(tileX, tileY, entry.w, entry.h);
      }

      // c. Swap: FBO-B becomes the new accumulator.
      const tmp = this.fboA; this.fboA = this.fboB; this.fboB = tmp;
    }

    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }

  /** Copy FBO-A texture into FBO-B with a full-doc blit. */
  private fboBlitAtoB(): void {
    const gl = this.gl;
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.fboB.fb);
    gl.viewport(0, 0, this.docWidth, this.docHeight);
    gl.useProgram(this.blitProg);
    gl.uniformMatrix4fv(this.blitUni.proj, false, this.fboProj);
    gl.uniform1i(this.blitUni.tex, 0);
    gl.uniform1f(this.blitUni.opacity, 1.0);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.fboA.tex);
    gl.bindVertexArray(this.blitVao.vao);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.bindVertexArray(null);
  }

  /** Update the dynamic tile VBO and issue one TRIANGLE_STRIP draw. */
  private drawTileQuad(x: number, y: number, w: number, h: number): void {
    const gl = this.gl;
    // prettier-ignore
    const v = new Float32Array([
      x,   y,   0, 0,
      x+w, y,   1, 0,
      x,   y+h, 0, 1,
      x+w, y+h, 1, 1,
    ]);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.tileVbo);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, v);
    gl.bindVertexArray(this.tileVao);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.bindVertexArray(null);
  }

  /**
   * Blit a composited FBO texture to the screen.
   * @param tint  If non-null, lerp the texture RGB towards this tint ([r,g,b] 0-255).
   */
  private blitToScreen(
    tex: WebGLTexture,
    screenProj: Float32Array,
    opacity: number,
    tint: [number, number, number] | null,
  ): void {
    const gl = this.gl;
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    // compositeFrame() leaves the viewport sized to the doc-space FBO
    // (docWidth × docHeight); restore the full drawing-buffer viewport so the
    // composited document blits across the whole canvas, not a doc-sized
    // bottom-left corner.
    gl.viewport(0, 0, gl.drawingBufferWidth, gl.drawingBufferHeight);

    if (tint !== null) {
      // Use the composite shader to apply tinting: render as an onion layer
      // over a transparent dst using normal blend.
      gl.useProgram(this.compProg);
      gl.uniformMatrix4fv(this.compUni.proj, false, screenProj);
      gl.uniform1i(this.compUni.src,  0);
      gl.uniform1i(this.compUni.dst,  1);  // unit 1 = transparent black texture
      gl.uniform1f(this.compUni.opacity, opacity);
      gl.uniform1i(this.compUni.blend,   0); // normal
      gl.uniform1i(this.compUni.visible, 1);
      gl.uniform1i(this.compUni.onion,   1);
      gl.uniform3f(this.compUni.tint, tint[0] / 255, tint[1] / 255, tint[2] / 255);
      gl.uniform1f(this.compUni.tintStr, 0.55);
      // Bind FBO-B as "transparent dst" — we just cleared it, so it's transparent.
      gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, this.fboB.tex);
    } else {
      gl.useProgram(this.blitProg);
      gl.uniformMatrix4fv(this.blitUni.proj, false, screenProj);
      gl.uniform1i(this.blitUni.tex, 0);
      gl.uniform1f(this.blitUni.opacity, opacity);
      gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, tex);
    }

    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.bindVertexArray(tint !== null ? this.docVao.vao : this.blitVao.vao);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.bindVertexArray(null);
    gl.disable(gl.BLEND);
  }

  private drawCheckerboard(screenProj: Float32Array): void {
    const gl = this.gl;
    gl.useProgram(this.checkerProg);
    gl.uniformMatrix4fv(this.checkerUni.proj, false, screenProj);
    gl.uniform4f(this.checkerUni.colorA, 0.75, 0.75, 0.75, 1.0);
    gl.uniform4f(this.checkerUni.colorB, 1.0,  1.0,  1.0,  1.0);
    gl.uniform1f(this.checkerUni.cellPx, 8.0);
    gl.uniform2f(this.checkerUni.docSize, this.docWidth, this.docHeight);
    gl.bindVertexArray(this.docVao.vao);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.bindVertexArray(null);
  }

  private drawGrid(screenProj: Float32Array, zoom: number): void {
    const gl = this.gl;
    gl.useProgram(this.gridProg);
    gl.uniformMatrix4fv(this.gridUni.proj, false, screenProj);
    gl.uniform1f(this.gridUni.zoom, zoom);
    gl.uniform4f(this.gridUni.color, 0.0, 0.0, 0.0, 0.28);
    gl.uniform2f(this.gridUni.docSize, this.docWidth, this.docHeight);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.bindVertexArray(this.gridDocVao.vao);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.bindVertexArray(null);
    gl.disable(gl.BLEND);
  }

  // ---- geometry helpers ------------------------------------------------

  private makeStaticQuad(
    _prog: WebGLProgram,
    x0: number, y0: number,
    x1: number, y1: number,
    u0: number, v0: number,
    u1: number, v1: number,
  ): { vao: WebGLVertexArrayObject; vbo: WebGLBuffer } {
    const gl = this.gl;
    // prettier-ignore
    const v = new Float32Array([
      x0, y0, u0, v0,
      x1, y0, u1, v0,
      x0, y1, u0, v1,
      x1, y1, u1, v1,
    ]);
    const vbo = gl.createBuffer()!;
    const vao = gl.createVertexArray()!;
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.bufferData(gl.ARRAY_BUFFER, v, gl.STATIC_DRAW);
    // layout(location=0)=a_pos, layout(location=1)=a_uv — stable across programs.
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 16, 0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 2, gl.FLOAT, false, 16, 8);
    gl.bindVertexArray(null);
    return { vao, vbo };
  }
}

// Re-export for FeShell convenience.
export type { OnionFrame } from './onion.js';
