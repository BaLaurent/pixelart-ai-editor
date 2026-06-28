<script lang="ts">
  import type { Color, ColorMode, PaletteInfo } from '$lib/contract';
  import {
    parseColor,
    formatColor,
    rgbToHsv,
    hsvToRgb,
    indexedColor,
    indexToHexColor,
  } from '$lib/color/convert';

  // ---------------------------------------------------------------------------
  // Props
  // ---------------------------------------------------------------------------

  type Props = {
    /** Current active color — `#rrggbbaa` in RGBA mode, bare index string in indexed mode. */
    color: Color;
    colorMode: ColorMode;
    /** Required in indexed mode to show palette swatches. */
    palette?: PaletteInfo | undefined;
    /** Called whenever the user commits a new color selection. */
    onColorPick: (color: Color) => void;
  };

  let { color, colorMode, palette, onColorPick }: Props = $props();

  // ---------------------------------------------------------------------------
  // Canonical state (HSV + alpha for RGBA mode; palette index for indexed)
  // ---------------------------------------------------------------------------

  let h = $state(0);     // 0–360
  let s = $state(1);     // 0–1
  let v = $state(1);     // 0–1
  let a = $state(255);   // 0–255
  let selectedIndex = $state(0);

  // "Last color we emitted" — plain let (NOT $state) so mutations here
  // do not trigger the prop-sync $effect to re-run.
  let lastEmitted = '';

  // ---------------------------------------------------------------------------
  // Displayed values (synced from canonical state whenever it changes)
  // ---------------------------------------------------------------------------

  let hexInput   = $state('#ff0000ff');
  let rInput     = $state(255);
  let gInput     = $state(0);
  let bInput     = $state(0);
  let aInput     = $state(255);
  let hInput     = $state(0);
  let sInput     = $state(100);
  let vInput     = $state(100);

  // ---------------------------------------------------------------------------
  // Canvas refs
  // ---------------------------------------------------------------------------

  let wheelCanvas: HTMLCanvasElement | undefined = $state();
  let svCanvas: HTMLCanvasElement | undefined = $state();

  const WHEEL_SIZE  = 200;
  const WHEEL_R     = 90;
  const WHEEL_INNER = 64;
  const SV_SIZE     = 120;

  // ---------------------------------------------------------------------------
  // Helpers
  // ---------------------------------------------------------------------------

  function clamp(n: number, lo: number, hi: number): number {
    return n < lo ? lo : n > hi ? hi : n;
  }

  /** Update all displayed inputs from the current canonical h/s/v/a. */
  function refreshInputs() {
    const { r, g, b } = hsvToRgb(h, s, v);
    rInput = r; gInput = g; bInput = b; aInput = a;
    hInput = Math.round(h);
    sInput = Math.round(s * 100);
    vInput = Math.round(v * 100);
    hexInput = formatColor({ r, g, b, a });
  }

  function commitCurrent() {
    const { r, g, b } = hsvToRgb(h, s, v);
    const c = formatColor({ r, g, b, a });
    lastEmitted = c;
    hexInput = c;
    onColorPick(c);
  }

  // ---------------------------------------------------------------------------
  // Sync from color prop (runs on mount + whenever the prop changes externally)
  // ---------------------------------------------------------------------------

  $effect(() => {
    const incoming = color;    // tracked: re-runs only when this changes
    const mode = colorMode;    // tracked: re-runs only when this changes

    if (mode === 'indexed') {
      const idx = parseInt(incoming, 10);
      if (!isNaN(idx)) selectedIndex = idx;
      return;
    }

    if (incoming === lastEmitted) return; // plain let — not tracked

    const rgba = parseColor(incoming); // local variable, not reactive
    if (!rgba) return;

    // Compute from local rgba/hsv — do NOT call refreshInputs() here because
    // that function reads the reactive h/s/v state vars, which would add them
    // as $effect dependencies and cause this effect to re-run whenever the
    // handler changes those values (creating a reset loop).
    const hsv = rgbToHsv(rgba.r, rgba.g, rgba.b); // local, not reactive
    h = hsv.h; s = hsv.s; v = hsv.v; a = rgba.a;
    rInput = rgba.r; gInput = rgba.g; bInput = rgba.b; aInput = rgba.a;
    hInput = Math.round(hsv.h);
    sInput = Math.round(hsv.s * 100);
    vInput = Math.round(hsv.v * 100);
    hexInput = formatColor(rgba);
    lastEmitted = incoming;
  });

  // ---------------------------------------------------------------------------
  // Canvas drawing (reactive on h, s, v)
  // ---------------------------------------------------------------------------

  $effect(() => {
    drawWheel(h);
    drawSV(h, s, v);
  });

  function drawWheel(hue: number) {
    const canvas = wheelCanvas;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const cx = WHEEL_SIZE / 2, cy = WHEEL_SIZE / 2;
    ctx.clearRect(0, 0, WHEEL_SIZE, WHEEL_SIZE);

    for (let i = 0; i < 360; i++) {
      const start = (i / 360) * Math.PI * 2 - Math.PI / 2;
      const end   = ((i + 1) / 360) * Math.PI * 2 - Math.PI / 2;
      ctx.beginPath();
      ctx.moveTo(cx, cy);
      ctx.arc(cx, cy, WHEEL_R, start, end);
      ctx.closePath();
      ctx.fillStyle = `hsl(${i},100%,50%)`;
      ctx.fill();
    }

    ctx.beginPath();
    ctx.arc(cx, cy, WHEEL_INNER, 0, Math.PI * 2);
    ctx.fillStyle = '#1e1e1e';
    ctx.fill();

    const hAngle = (hue / 360) * Math.PI * 2 - Math.PI / 2;
    const indicatorR = (WHEEL_R + WHEEL_INNER) / 2;
    ctx.beginPath();
    ctx.arc(cx + Math.cos(hAngle) * indicatorR, cy + Math.sin(hAngle) * indicatorR, 6, 0, Math.PI * 2);
    ctx.strokeStyle = '#ffffff';
    ctx.lineWidth = 2;
    ctx.stroke();
  }

  function drawSV(hue: number, sat: number, val: number) {
    const canvas = svCanvas;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    ctx.clearRect(0, 0, SV_SIZE, SV_SIZE);

    const satGrad = ctx.createLinearGradient(0, 0, SV_SIZE, 0);
    satGrad.addColorStop(0, 'rgba(255,255,255,1)');
    satGrad.addColorStop(1, `hsl(${hue},100%,50%)`);
    ctx.fillStyle = satGrad;
    ctx.fillRect(0, 0, SV_SIZE, SV_SIZE);

    const valGrad = ctx.createLinearGradient(0, 0, 0, SV_SIZE);
    valGrad.addColorStop(0, 'rgba(0,0,0,0)');
    valGrad.addColorStop(1, 'rgba(0,0,0,1)');
    ctx.fillStyle = valGrad;
    ctx.fillRect(0, 0, SV_SIZE, SV_SIZE);

    ctx.beginPath();
    ctx.arc(sat * SV_SIZE, (1 - val) * SV_SIZE, 5, 0, Math.PI * 2);
    ctx.strokeStyle = '#ffffff';
    ctx.lineWidth = 2;
    ctx.stroke();
  }

  // ---------------------------------------------------------------------------
  // Canvas pointer interaction
  // ---------------------------------------------------------------------------

  function onWheelPointer(e: MouseEvent) {
    const canvas = wheelCanvas;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const cx = rect.width / 2, cy = rect.height / 2;
    const scaleX = WHEEL_SIZE / (rect.width  || WHEEL_SIZE);
    const scaleY = WHEEL_SIZE / (rect.height || WHEEL_SIZE);
    const dx = (e.clientX - rect.left - cx) * scaleX;
    const dy = (e.clientY - rect.top  - cy) * scaleY;
    const dist = Math.sqrt(dx * dx + dy * dy);

    if (dist >= WHEEL_INNER && dist <= WHEEL_R) {
      let angle = Math.atan2(dy, dx) + Math.PI / 2;
      if (angle < 0) angle += Math.PI * 2;
      h = (angle / (Math.PI * 2)) * 360;
      refreshInputs();
      commitCurrent();
    }
  }

  function onSVPointer(e: MouseEvent) {
    const canvas = svCanvas;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    s = clamp((e.clientX - rect.left) / (rect.width  || 1), 0, 1);
    v = clamp(1 - (e.clientY - rect.top) / (rect.height || 1), 0, 1);
    refreshInputs();
    commitCurrent();
  }

  // ---------------------------------------------------------------------------
  // Input handlers — all read from e.target.value so tests work with
  //                  fireEvent.change / fireEvent.input without bind:value.
  // ---------------------------------------------------------------------------

  function handleHexChange(raw: string) {
    const rgba = parseColor(raw.trim());
    if (!rgba) return;
    const hsv = rgbToHsv(rgba.r, rgba.g, rgba.b);
    h = hsv.h; s = hsv.s; v = hsv.v; a = rgba.a;
    rInput = rgba.r; gInput = rgba.g; bInput = rgba.b; aInput = rgba.a;
    hInput = Math.round(h); sInput = Math.round(s * 100); vInput = Math.round(v * 100);
    const formatted = formatColor(rgba);
    hexInput = formatted;
    lastEmitted = formatted;
    onColorPick(formatted);
  }

  function handleRGBChange(r: number, g: number, b: number, alpha: number) {
    const rr = clamp(Math.round(r), 0, 255);
    const gg = clamp(Math.round(g), 0, 255);
    const bb = clamp(Math.round(b), 0, 255);
    const aa = clamp(Math.round(alpha), 0, 255);
    rInput = rr; gInput = gg; bInput = bb; aInput = aa;
    const hsv = rgbToHsv(rr, gg, bb);
    h = hsv.h; s = hsv.s; v = hsv.v; a = aa;
    hInput = Math.round(h); sInput = Math.round(s * 100); vInput = Math.round(v * 100);
    const c = formatColor({ r: rr, g: gg, b: bb, a: aa });
    hexInput = c; lastEmitted = c;
    onColorPick(c);
  }

  function handleHSVChange(hh: number, ss: number, vv: number) {
    h = clamp(hh, 0, 360);
    s = clamp(ss / 100, 0, 1);
    v = clamp(vv / 100, 0, 1);
    const { r, g, b } = hsvToRgb(h, s, v);
    rInput = r; gInput = g; bInput = b;
    hInput = Math.round(h); sInput = Math.round(s * 100); vInput = Math.round(v * 100);
    const c = formatColor({ r, g, b, a });
    hexInput = c; lastEmitted = c;
    onColorPick(c);
  }

  function handleIndexedPick(index: number) {
    selectedIndex = index;
    onColorPick(indexedColor(index));
  }

  // Preview swatch style
  let previewStyle = $derived.by(() => {
    const { r, g, b } = hsvToRgb(h, s, v);
    return `background:rgba(${r},${g},${b},${a / 255});`;
  });
</script>

<div class="color-picker" data-mode={colorMode}>

  {#if colorMode === 'indexed' && palette}
    <!-- Indexed mode: show palette grid for selection -->
    <div class="indexed-grid" role="listbox" aria-label="Palette">
      {#each palette.colors as quad, i}
        {@const hex = indexToHexColor(i, palette.colors)}
        <button
          class="swatch"
          class:selected={i === selectedIndex}
          role="option"
          aria-selected={i === selectedIndex}
          aria-label={`Color ${i}`}
          style={`background:${hex.slice(0, 7)};opacity:${parseInt(hex.slice(7), 16) / 255};`}
          onclick={() => handleIndexedPick(i)}
        ></button>
      {/each}
    </div>
  {:else}
    <!-- RGBA mode: hue wheel + SV square + inputs -->

    <canvas
      bind:this={wheelCanvas}
      width={WHEEL_SIZE}
      height={WHEEL_SIZE}
      aria-label="Hue wheel"
      onmousedown={onWheelPointer}
      onmousemove={(e) => { if (e.buttons === 1) onWheelPointer(e); }}
    ></canvas>

    <canvas
      bind:this={svCanvas}
      width={SV_SIZE}
      height={SV_SIZE}
      aria-label="Saturation and value"
      onmousedown={onSVPointer}
      onmousemove={(e) => { if (e.buttons === 1) onSVPointer(e); }}
    ></canvas>

    <div class="preview-swatch" style={previewStyle} aria-label="Color preview"></div>

    <!-- HSV inputs -->
    <div class="input-row">
      <label class="input-label">
        H
        <input
          aria-label="Hue"
          type="number" min="0" max="360"
          value={hInput}
          onchange={(e) => handleHSVChange(
            parseInt((e.target as HTMLInputElement).value, 10) || 0,
            sInput, vInput,
          )}
        />
      </label>
      <label class="input-label">
        S
        <input
          aria-label="Saturation"
          type="number" min="0" max="100"
          value={sInput}
          onchange={(e) => handleHSVChange(
            hInput,
            parseInt((e.target as HTMLInputElement).value, 10) || 0,
            vInput,
          )}
        />
      </label>
      <label class="input-label">
        V
        <input
          aria-label="Value"
          type="number" min="0" max="100"
          value={vInput}
          onchange={(e) => handleHSVChange(
            hInput, sInput,
            parseInt((e.target as HTMLInputElement).value, 10) || 0,
          )}
        />
      </label>
    </div>

    <!-- RGB inputs -->
    <div class="input-row">
      <label class="input-label">
        R
        <input
          aria-label="Red"
          type="number" min="0" max="255"
          value={rInput}
          onchange={(e) => handleRGBChange(
            parseInt((e.target as HTMLInputElement).value, 10) || 0,
            gInput, bInput, aInput,
          )}
        />
      </label>
      <label class="input-label">
        G
        <input
          aria-label="Green"
          type="number" min="0" max="255"
          value={gInput}
          onchange={(e) => handleRGBChange(
            rInput,
            parseInt((e.target as HTMLInputElement).value, 10) || 0,
            bInput, aInput,
          )}
        />
      </label>
      <label class="input-label">
        B
        <input
          aria-label="Blue"
          type="number" min="0" max="255"
          value={bInput}
          onchange={(e) => handleRGBChange(
            rInput, gInput,
            parseInt((e.target as HTMLInputElement).value, 10) || 0,
            aInput,
          )}
        />
      </label>
      <label class="input-label">
        A
        <input
          aria-label="Alpha"
          type="number" min="0" max="255"
          value={aInput}
          onchange={(e) => handleRGBChange(
            rInput, gInput, bInput,
            parseInt((e.target as HTMLInputElement).value, 10) || 0,
          )}
        />
      </label>
    </div>

    <!-- Hex input -->
    <div class="input-row">
      <label class="input-label hex-label">
        Hex
        <input
          aria-label="Hex"
          type="text"
          value={hexInput}
          onchange={(e) => handleHexChange((e.target as HTMLInputElement).value)}
          spellcheck={false}
        />
      </label>
    </div>
  {/if}
</div>

<style>
  .color-picker {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px;
    background: var(--panel-bg, #2a2a2a);
    color: var(--panel-fg, #e0e0e0);
    user-select: none;
  }

  canvas {
    display: block;
    cursor: crosshair;
    border-radius: 4px;
  }

  canvas[aria-label="Hue wheel"] {
    width: 160px;
    height: 160px;
    margin: 0 auto;
  }

  canvas[aria-label="Saturation and value"] {
    width: 104px;
    height: 104px;
    margin: 0 auto;
  }

  .preview-swatch {
    width: 100%;
    height: 24px;
    border-radius: 4px;
    border: 1px solid rgba(255,255,255,0.15);
    background-image: linear-gradient(45deg, #555 25%, transparent 25%),
                      linear-gradient(-45deg, #555 25%, transparent 25%),
                      linear-gradient(45deg, transparent 75%, #555 75%),
                      linear-gradient(-45deg, transparent 75%, #555 75%);
    background-size: 8px 8px;
    background-position: 0 0, 0 4px, 4px -4px, -4px 0px;
    position: relative;
  }

  .preview-swatch::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: inherit;
  }

  .input-row {
    display: flex;
    gap: 6px;
    align-items: center;
  }

  .input-label {
    display: flex;
    flex-direction: column;
    font-size: 10px;
    color: var(--panel-fg-dim, #999);
    gap: 2px;
  }

  .input-label input {
    width: 52px;
    padding: 2px 4px;
    background: var(--input-bg, #1e1e1e);
    color: var(--panel-fg, #e0e0e0);
    border: 1px solid rgba(255,255,255,0.1);
    border-radius: 3px;
    font-size: 12px;
    font-family: monospace;
  }

  .hex-label input {
    width: 110px;
  }

  .indexed-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
    max-height: 160px;
    overflow-y: auto;
  }

  .swatch {
    width: 20px;
    height: 20px;
    border: 2px solid transparent;
    border-radius: 3px;
    cursor: pointer;
    padding: 0;
  }

  .swatch.selected {
    border-color: #ffffff;
    outline: 1px solid #000;
  }
</style>
