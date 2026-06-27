/**
 * ColorPicker component tests.
 *
 * Covers: input cross-sync (hex ↔ RGB ↔ HSV) and onColorPick emission.
 * Canvas drawing is silently skipped in jsdom (getContext is not implemented).
 *
 * Uses `flushSync` from svelte to drive Svelte 5's reactive scheduler
 * synchronously — required whenever we fire events and want DOM side-effects
 * to be visible immediately without polling.
 */

import { describe, it, expect, vi, afterEach } from 'vitest';
import { render, screen, fireEvent, cleanup, waitFor } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import ColorPicker from './ColorPicker.svelte';

afterEach(cleanup);

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function inputVal(label: string): string {
  return (screen.getByLabelText(label) as HTMLInputElement).value;
}

/**
 * Set a labelled input's value and fire a change event, then flush
 * Svelte's update queue so DOM side-effects are immediately visible.
 */
function changeInput(label: string, value: string) {
  const el = screen.getByLabelText(label) as HTMLInputElement;
  el.value = value;
  flushSync(() => fireEvent.change(el));
}

// ---------------------------------------------------------------------------
// RGBA mode — initialization
// ---------------------------------------------------------------------------

describe('ColorPicker (RGBA mode)', () => {
  it('initializes hex input from the color prop', async () => {
    render(ColorPicker, { color: '#ff0000ff', colorMode: 'rgba', onColorPick: vi.fn() });

    // $effect runs as a microtask after mount; waitFor polls until it fires
    await waitFor(() => expect(inputVal('Hex')).toBe('#ff0000ff'));
  });

  it('initializes RGB inputs from the color prop', async () => {
    render(ColorPicker, { color: '#ff0000ff', colorMode: 'rgba', onColorPick: vi.fn() });

    await waitFor(() => {
      expect(inputVal('Red')).toBe('255');
      expect(inputVal('Green')).toBe('0');
      expect(inputVal('Blue')).toBe('0');
      expect(inputVal('Alpha')).toBe('255');
    });
  });

  it('initializes HSV inputs from the color prop (pure red: H=0 S=100 V=100)', async () => {
    render(ColorPicker, { color: '#ff0000ff', colorMode: 'rgba', onColorPick: vi.fn() });

    await waitFor(() => {
      expect(inputVal('Hue')).toBe('0');
      expect(inputVal('Saturation')).toBe('100');
      expect(inputVal('Value')).toBe('100');
    });
  });

  // ---------------------------------------------------------------------------
  // Hex input → RGB + HSV sync
  // ---------------------------------------------------------------------------

  it('changing hex input updates RGB inputs', async () => {
    render(ColorPicker, { color: '#ff0000ff', colorMode: 'rgba', onColorPick: vi.fn() });
    await waitFor(() => expect(inputVal('Hex')).toBe('#ff0000ff'));

    changeInput('Hex', '#0000ffff');

    expect(inputVal('Red')).toBe('0');
    expect(inputVal('Green')).toBe('0');
    expect(inputVal('Blue')).toBe('255');
  });

  it('changing hex input updates HSV Hue to ~120 for pure green', async () => {
    render(ColorPicker, { color: '#ff0000ff', colorMode: 'rgba', onColorPick: vi.fn() });
    await waitFor(() => expect(inputVal('Hex')).toBe('#ff0000ff'));

    changeInput('Hex', '#00ff00ff');

    expect(parseInt(inputVal('Hue'), 10)).toBeCloseTo(120, 0);
  });

  it('changing hex input calls onColorPick with lowercase #rrggbbaa', async () => {
    const onColorPick = vi.fn();
    render(ColorPicker, { color: '#ff0000ff', colorMode: 'rgba', onColorPick });
    await waitFor(() => expect(inputVal('Hex')).toBe('#ff0000ff'));

    changeInput('Hex', '#00FF00FF');

    expect(onColorPick).toHaveBeenCalledWith('#00ff00ff');
  });

  // ---------------------------------------------------------------------------
  // RGB inputs → hex + HSV sync
  // ---------------------------------------------------------------------------

  it('changing Red input to 0 updates hex to #000000ff', async () => {
    render(ColorPicker, { color: '#ff0000ff', colorMode: 'rgba', onColorPick: vi.fn() });
    await waitFor(() => expect(inputVal('Hex')).toBe('#ff0000ff'));

    changeInput('Red', '0');

    expect(inputVal('Hex')).toBe('#000000ff');
  });

  it('changing Green input to 255 from black updates hex to #00ff00ff', async () => {
    render(ColorPicker, { color: '#000000ff', colorMode: 'rgba', onColorPick: vi.fn() });
    await waitFor(() => expect(inputVal('Hex')).toBe('#000000ff'));

    changeInput('Green', '255');

    expect(inputVal('Hex')).toBe('#00ff00ff');
  });

  it('changing Blue input calls onColorPick with 8-digit hex', async () => {
    const onColorPick = vi.fn();
    render(ColorPicker, { color: '#ff0000ff', colorMode: 'rgba', onColorPick });
    await waitFor(() => expect(inputVal('Hex')).toBe('#ff0000ff'));

    changeInput('Blue', '128');

    expect(onColorPick).toHaveBeenLastCalledWith(
      expect.stringMatching(/^#[0-9a-f]{8}$/),
    );
  });

  it('changing Red updates HSV Saturation to 0 when all channels equal', async () => {
    render(ColorPicker, { color: '#ff0000ff', colorMode: 'rgba', onColorPick: vi.fn() });
    await waitFor(() => expect(inputVal('Red')).toBe('255'));

    // Make a gray: R=G=B=128 → S=0
    changeInput('Red', '128');
    changeInput('Green', '128');
    changeInput('Blue', '128');

    expect(inputVal('Saturation')).toBe('0');
  });

  // ---------------------------------------------------------------------------
  // HSV inputs → hex + RGB sync
  // ---------------------------------------------------------------------------

  it('changing Hue to 120 with S=100 V=100 produces pure green hex', async () => {
    render(ColorPicker, { color: '#ff0000ff', colorMode: 'rgba', onColorPick: vi.fn() });
    await waitFor(() => expect(inputVal('Saturation')).toBe('100'));

    changeInput('Hue', '120');

    expect(inputVal('Hex')).toBe('#00ff00ff');
  });

  it('changing Value to 50 calls onColorPick with 8-digit hex', async () => {
    const onColorPick = vi.fn();
    render(ColorPicker, { color: '#ff0000ff', colorMode: 'rgba', onColorPick });
    await waitFor(() => expect(inputVal('Hex')).toBe('#ff0000ff'));

    changeInput('Value', '50');

    expect(onColorPick).toHaveBeenCalled();
    const emitted = onColorPick.mock.calls.at(-1)?.[0] as string;
    expect(emitted).toMatch(/^#[0-9a-f]{8}$/);
  });

  it('changing Saturation to 0 produces gray hex', async () => {
    render(ColorPicker, { color: '#ff0000ff', colorMode: 'rgba', onColorPick: vi.fn() });
    await waitFor(() => expect(inputVal('Hex')).toBe('#ff0000ff'));

    changeInput('Saturation', '0');

    // Saturation=0 → R=G=B (gray), all channels should be equal in the hex
    const hex = inputVal('Hex');
    expect(hex).toMatch(/^#(..)(..)(..)ff$/);
    const [, rr, gg, bb] = hex.match(/^#(..)(..)(..)ff$/)!;
    expect(rr).toBe(gg);
    expect(gg).toBe(bb);
  });

  // ---------------------------------------------------------------------------
  // Alpha channel
  // ---------------------------------------------------------------------------

  it('changing Alpha to 128 reflects as 80 in hex', async () => {
    render(ColorPicker, { color: '#ff0000ff', colorMode: 'rgba', onColorPick: vi.fn() });
    await waitFor(() => expect(inputVal('Hex')).toBe('#ff0000ff'));

    changeInput('Alpha', '128');

    expect(inputVal('Hex')).toBe('#ff000080');
  });

  it('all onColorPick calls produce 8-digit lowercase hex', async () => {
    const onColorPick = vi.fn();
    render(ColorPicker, { color: '#ff0000ff', colorMode: 'rgba', onColorPick });
    await waitFor(() => expect(inputVal('Hex')).toBe('#ff0000ff'));

    changeInput('Alpha', '0');
    changeInput('Red', '100');
    changeInput('Hue', '200');

    onColorPick.mock.calls.forEach(([c]) => {
      expect(c).toMatch(/^#[0-9a-f]{8}$/);
    });
  });

  // ---------------------------------------------------------------------------
  // Indexed mode
  // ---------------------------------------------------------------------------

  it('renders palette listbox in indexed mode', async () => {
    const palette = {
      id: 'p1', name: 'Test', indexed: true,
      colors: [
        [255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255],
      ] as [number, number, number, number][],
    };

    render(ColorPicker, { color: '0', colorMode: 'indexed', palette, onColorPick: vi.fn() });

    await waitFor(() => {
      expect(screen.getByRole('listbox', { name: 'Palette' })).toBeTruthy();
      expect(screen.getAllByRole('option')).toHaveLength(3);
    });
  });

  it('clicking a palette swatch calls onColorPick with the index string', async () => {
    const onColorPick = vi.fn();
    const palette = {
      id: 'p1', name: 'Test', indexed: true,
      colors: [[255, 0, 0, 255], [0, 255, 0, 255]] as [number, number, number, number][],
    };

    render(ColorPicker, { color: '0', colorMode: 'indexed', palette, onColorPick });
    await waitFor(() => screen.getAllByRole('option'));

    flushSync(() => fireEvent.click(screen.getAllByRole('option')[1]));

    expect(onColorPick).toHaveBeenCalledWith('1');
  });
});
