/**
 * PalettePanel component tests.
 *
 * Covers: reorder/remap command emission, indexed remap UI, import/export intents.
 */

import { describe, it, expect, vi, afterEach } from 'vitest';
import { render, screen, fireEvent, cleanup, waitFor } from '@testing-library/svelte';
import PalettePanel from './PalettePanel.svelte';
import type { PaletteInfo } from '$lib/contract';

afterEach(cleanup);

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

function makePalette(indexed = false): PaletteInfo {
  return {
    id: 'p1',
    name: 'Test Palette',
    indexed,
    colors: [
      [255, 0, 0, 255],   // 0 red
      [0, 255, 0, 255],   // 1 green
      [0, 0, 255, 255],   // 2 blue
      [255, 255, 0, 255], // 3 yellow
    ],
  };
}

function defaultProps(overrides: Record<string, unknown> = {}) {
  return {
    palette: makePalette(),
    colorMode: 'rgba' as const,
    onCommand: vi.fn(),
    onFileIntent: vi.fn(),
    onColorPick: vi.fn(),
    ...overrides,
  };
}

// ---------------------------------------------------------------------------
// Basic rendering
// ---------------------------------------------------------------------------

describe('PalettePanel — rendering', () => {
  it('renders one swatch button per color (RGBA mode)', async () => {
    render(PalettePanel, defaultProps());

    await waitFor(() => {
      expect(screen.getAllByRole('button', { name: /^Color #/ })).toHaveLength(4);
    });
  });

  it('shows palette name', async () => {
    render(PalettePanel, defaultProps());

    await waitFor(() => expect(screen.getByText('Test Palette')).toBeTruthy());
  });

  it('shows RGBA mode badge', async () => {
    render(PalettePanel, defaultProps());

    await waitFor(() => expect(screen.getByText('RGBA')).toBeTruthy());
  });

  it('shows Indexed mode badge', async () => {
    render(PalettePanel, defaultProps({ colorMode: 'indexed' }));

    await waitFor(() => expect(screen.getByText('Indexed')).toBeTruthy());
  });

  it('shows index badges in indexed mode', async () => {
    render(PalettePanel, defaultProps({ colorMode: 'indexed', palette: makePalette(true) }));

    await waitFor(() => {
      expect(screen.getByLabelText('Index 0')).toBeTruthy();
      expect(screen.getByLabelText('Index 3')).toBeTruthy();
    });
  });
});

// ---------------------------------------------------------------------------
// Reorder: emit SetPalette + RemapPalette
// ---------------------------------------------------------------------------

describe('PalettePanel — reorder', () => {
  it('move-down button emits set_palette command', async () => {
    const onCommand = vi.fn();
    render(PalettePanel, defaultProps({ onCommand }));

    await waitFor(() => screen.getByLabelText('Move swatch 0 down'));
    fireEvent.click(screen.getByLabelText('Move swatch 0 down'));

    await waitFor(() => {
      expect(onCommand.mock.calls.some(([c]) => c.type === 'set_palette')).toBe(true);
    });
  });

  it('move-down button emits remap_palette command', async () => {
    const onCommand = vi.fn();
    render(PalettePanel, defaultProps({ onCommand }));

    await waitFor(() => screen.getByLabelText('Move swatch 0 down'));
    fireEvent.click(screen.getByLabelText('Move swatch 0 down'));

    await waitFor(() => {
      const remapCall = onCommand.mock.calls.find(([c]) => c.type === 'remap_palette');
      expect(remapCall).toBeDefined();
      expect(Array.isArray(remapCall![0].mapping)).toBe(true);
      expect(remapCall![0].mapping).toHaveLength(4);
    });
  });

  it('move-down swaps adjacent colors in set_palette payload', async () => {
    const onCommand = vi.fn();
    render(PalettePanel, defaultProps({ onCommand }));

    await waitFor(() => screen.getByLabelText('Move swatch 0 down'));
    fireEvent.click(screen.getByLabelText('Move swatch 0 down'));

    await waitFor(() => {
      const setPalette = onCommand.mock.calls.find(([c]) => c.type === 'set_palette');
      expect(setPalette).toBeDefined();
      const { palette } = setPalette![0];
      // red (originally at 0) should now be at index 1
      expect(palette.colors[1]).toEqual([255, 0, 0, 255]);
      // green (originally at 1) should now be at index 0
      expect(palette.colors[0]).toEqual([0, 255, 0, 255]);
    });
  });

  it('move-up button is disabled for the first swatch', async () => {
    render(PalettePanel, defaultProps());

    await waitFor(() => screen.getByLabelText('Move swatch 0 up'));
    expect((screen.getByLabelText('Move swatch 0 up') as HTMLButtonElement).disabled).toBe(true);
  });

  it('move-down button is disabled for the last swatch', async () => {
    render(PalettePanel, defaultProps());

    await waitFor(() => screen.getByLabelText('Move swatch 3 down'));
    expect((screen.getByLabelText('Move swatch 3 down') as HTMLButtonElement).disabled).toBe(true);
  });

  it('move-up emits correct remap_palette mapping (old[1]→0, old[0]→1)', async () => {
    const onCommand = vi.fn();
    render(PalettePanel, defaultProps({ onCommand }));

    await waitFor(() => screen.getByLabelText('Move swatch 1 up'));
    fireEvent.click(screen.getByLabelText('Move swatch 1 up'));

    await waitFor(() => {
      const remapCall = onCommand.mock.calls.find(([c]) => c.type === 'remap_palette');
      expect(remapCall).toBeDefined();
      // Moving index 1 to 0: old[0]→1, old[1]→0, rest unchanged
      expect(remapCall![0].mapping).toEqual([1, 0, 2, 3]);
    });
  });
});

// ---------------------------------------------------------------------------
// Remap mode UI
// ---------------------------------------------------------------------------

describe('PalettePanel — remap UI', () => {
  it('clicking Remap button shows remap panel with Apply/Cancel', async () => {
    render(PalettePanel, defaultProps());

    await waitFor(() => screen.getByLabelText('Remap palette'));
    fireEvent.click(screen.getByLabelText('Remap palette'));

    await waitFor(() => {
      expect(screen.getByLabelText('Apply remap')).toBeTruthy();
      expect(screen.getByLabelText('Cancel remap')).toBeTruthy();
    });
  });

  it('shows one index-mapping input per palette color', async () => {
    render(PalettePanel, defaultProps());

    await waitFor(() => screen.getByLabelText('Remap palette'));
    fireEvent.click(screen.getByLabelText('Remap palette'));

    await waitFor(() => {
      expect(screen.getAllByLabelText(/New index for old /)).toHaveLength(4);
    });
  });

  it('shows Old index N labels in indexed mode', async () => {
    render(PalettePanel, defaultProps({ colorMode: 'indexed', palette: makePalette(true) }));

    await waitFor(() => screen.getByLabelText('Remap palette'));
    fireEvent.click(screen.getByLabelText('Remap palette'));

    await waitFor(() => {
      expect(screen.getByLabelText('Old index 0')).toBeTruthy();
      expect(screen.getByLabelText('Old index 3')).toBeTruthy();
    });
  });

  it('apply remap emits remap_palette with correct mapping', async () => {
    const onCommand = vi.fn();
    render(PalettePanel, defaultProps({ onCommand }));

    await waitFor(() => screen.getByLabelText('Remap palette'));
    fireEvent.click(screen.getByLabelText('Remap palette'));

    await waitFor(() => screen.getAllByLabelText(/New index for old /));

    // Change mapping for old index 0 → new index 2
    const input0 = screen.getByLabelText('New index for old 0') as HTMLInputElement;
    input0.value = '2';
    fireEvent.change(input0);

    await waitFor(() => screen.getByLabelText('Apply remap'));
    fireEvent.click(screen.getByLabelText('Apply remap'));

    await waitFor(() => {
      const remapCalls = onCommand.mock.calls.filter(([c]) => c.type === 'remap_palette');
      expect(remapCalls.length).toBeGreaterThan(0);
      expect(remapCalls.at(-1)![0].mapping[0]).toBe(2);
    });
  });

  it('cancel remap hides the remap panel and restores normal buttons', async () => {
    render(PalettePanel, defaultProps());

    await waitFor(() => screen.getByLabelText('Remap palette'));
    fireEvent.click(screen.getByLabelText('Remap palette'));

    await waitFor(() => screen.getByLabelText('Cancel remap'));
    fireEvent.click(screen.getByLabelText('Cancel remap'));

    await waitFor(() => {
      expect(screen.queryByLabelText('Apply remap')).toBeNull();
      expect(screen.getByLabelText('Add color')).toBeTruthy();
    });
  });
});

// ---------------------------------------------------------------------------
// Import / export file intents
// ---------------------------------------------------------------------------

describe('PalettePanel — import/export file intents', () => {
  /** Open the <details> Import/Export section. */
  async function openIO() {
    const summary = screen.getByText('Import / Export');
    fireEvent.click(summary);
    await waitFor(() => screen.getByLabelText('Import PAL'));
  }

  it('Import PAL emits { kind:"import_palette", format:"pal" }', async () => {
    const onFileIntent = vi.fn();
    render(PalettePanel, defaultProps({ onFileIntent }));
    await waitFor(() => screen.getByText('Import / Export'));
    await openIO();
    fireEvent.click(screen.getByLabelText('Import PAL'));
    await waitFor(() => {
      expect(onFileIntent).toHaveBeenCalledWith({ kind: 'import_palette', format: 'pal' });
    });
  });

  it('Import GPL emits { kind:"import_palette", format:"gpl" }', async () => {
    const onFileIntent = vi.fn();
    render(PalettePanel, defaultProps({ onFileIntent }));
    await waitFor(() => screen.getByText('Import / Export'));
    await openIO();
    fireEvent.click(screen.getByLabelText('Import GPL'));
    await waitFor(() => {
      expect(onFileIntent).toHaveBeenCalledWith({ kind: 'import_palette', format: 'gpl' });
    });
  });

  it('Import ASE emits { kind:"import_palette", format:"ase" }', async () => {
    const onFileIntent = vi.fn();
    render(PalettePanel, defaultProps({ onFileIntent }));
    await waitFor(() => screen.getByText('Import / Export'));
    await openIO();
    fireEvent.click(screen.getByLabelText('Import ASE'));
    await waitFor(() => {
      expect(onFileIntent).toHaveBeenCalledWith({ kind: 'import_palette', format: 'ase' });
    });
  });

  it('Import PNG emits { kind:"import_palette", format:"png" }', async () => {
    const onFileIntent = vi.fn();
    render(PalettePanel, defaultProps({ onFileIntent }));
    await waitFor(() => screen.getByText('Import / Export'));
    await openIO();
    fireEvent.click(screen.getByLabelText('Import PNG'));
    await waitFor(() => {
      expect(onFileIntent).toHaveBeenCalledWith({ kind: 'import_palette', format: 'png' });
    });
  });

  it('Export PAL emits { kind:"export_palette", format:"pal" }', async () => {
    const onFileIntent = vi.fn();
    render(PalettePanel, defaultProps({ onFileIntent }));
    await waitFor(() => screen.getByText('Import / Export'));
    await openIO();
    fireEvent.click(screen.getByLabelText('Export PAL'));
    await waitFor(() => {
      expect(onFileIntent).toHaveBeenCalledWith({ kind: 'export_palette', format: 'pal' });
    });
  });

  it('Export GPL emits { kind:"export_palette", format:"gpl" }', async () => {
    const onFileIntent = vi.fn();
    render(PalettePanel, defaultProps({ onFileIntent }));
    await waitFor(() => screen.getByText('Import / Export'));
    await openIO();
    fireEvent.click(screen.getByLabelText('Export GPL'));
    await waitFor(() => {
      expect(onFileIntent).toHaveBeenCalledWith({ kind: 'export_palette', format: 'gpl' });
    });
  });

  it('Export ASE emits { kind:"export_palette", format:"ase" }', async () => {
    const onFileIntent = vi.fn();
    render(PalettePanel, defaultProps({ onFileIntent }));
    await waitFor(() => screen.getByText('Import / Export'));
    await openIO();
    fireEvent.click(screen.getByLabelText('Export ASE'));
    await waitFor(() => {
      expect(onFileIntent).toHaveBeenCalledWith({ kind: 'export_palette', format: 'ase' });
    });
  });

  it('Export PNG emits { kind:"export_palette", format:"png" }', async () => {
    const onFileIntent = vi.fn();
    render(PalettePanel, defaultProps({ onFileIntent }));
    await waitFor(() => screen.getByText('Import / Export'));
    await openIO();
    fireEvent.click(screen.getByLabelText('Export PNG'));
    await waitFor(() => {
      expect(onFileIntent).toHaveBeenCalledWith({ kind: 'export_palette', format: 'png' });
    });
  });
});

// ---------------------------------------------------------------------------
// Color pick
// ---------------------------------------------------------------------------

describe('PalettePanel — color pick', () => {
  it('clicking a swatch calls onColorPick with hex color in RGBA mode', async () => {
    const onColorPick = vi.fn();
    render(PalettePanel, defaultProps({ onColorPick }));

    await waitFor(() => screen.getAllByRole('button', { name: /^Color #/ }));
    fireEvent.click(screen.getAllByRole('button', { name: /^Color #/ })[0]); // red

    await waitFor(() => {
      expect(onColorPick).toHaveBeenCalledWith('#ff0000ff');
    });
  });

  it('clicking a swatch calls onColorPick with index string in indexed mode', async () => {
    const onColorPick = vi.fn();
    render(PalettePanel, defaultProps({
      onColorPick,
      colorMode: 'indexed',
      palette: makePalette(true),
    }));

    await waitFor(() => screen.getAllByRole('button', { name: /Palette slot/ }));
    fireEvent.click(screen.getAllByRole('button', { name: /Palette slot/ })[2]); // index 2

    await waitFor(() => {
      expect(onColorPick).toHaveBeenCalledWith('2');
    });
  });
});

// ---------------------------------------------------------------------------
// SetColorIndex (indexed mode swatch edit)
// ---------------------------------------------------------------------------

describe('PalettePanel — indexed mode swatch edit', () => {
  it('double-clicking a swatch opens hex edit input', async () => {
    render(PalettePanel, defaultProps({ colorMode: 'indexed', palette: makePalette(true) }));

    await waitFor(() => screen.getAllByRole('button', { name: /Palette slot/ }));
    fireEvent.dblClick(screen.getAllByRole('button', { name: /Palette slot/ })[1]);

    await waitFor(() => expect(screen.getByLabelText('Edit color 1')).toBeTruthy());
  });

  it('editing a swatch in indexed mode emits set_color_index with the new color', async () => {
    const onCommand = vi.fn();
    render(PalettePanel, defaultProps({ onCommand, colorMode: 'indexed', palette: makePalette(true) }));

    await waitFor(() => screen.getAllByRole('button', { name: /Palette slot/ }));
    fireEvent.dblClick(screen.getAllByRole('button', { name: /Palette slot/ })[1]);

    await waitFor(() => screen.getByLabelText('Edit color 1'));

    const editInput = screen.getByLabelText('Edit color 1') as HTMLInputElement;
    // Use oninput to update editHex, then blur to commit
    editInput.value = '#aabbccdd';
    fireEvent.input(editInput);
    fireEvent.blur(editInput);

    await waitFor(() => {
      const setIndexCalls = onCommand.mock.calls.filter(([c]) => c.type === 'set_color_index');
      expect(setIndexCalls.length).toBeGreaterThan(0);
      const cmd = setIndexCalls[0][0];
      expect(cmd.index).toBe(1);
      expect(cmd.color).toBe('#aabbccdd');
    });
  });

  it('editing a swatch also emits set_palette with updated colors', async () => {
    const onCommand = vi.fn();
    render(PalettePanel, defaultProps({ onCommand, colorMode: 'indexed', palette: makePalette(true) }));

    await waitFor(() => screen.getAllByRole('button', { name: /Palette slot/ }));
    fireEvent.dblClick(screen.getAllByRole('button', { name: /Palette slot/ })[0]);

    await waitFor(() => screen.getByLabelText('Edit color 0'));

    const editInput = screen.getByLabelText('Edit color 0') as HTMLInputElement;
    editInput.value = '#112233ff';
    fireEvent.input(editInput);
    fireEvent.blur(editInput);

    await waitFor(() => {
      const setPaletteCalls = onCommand.mock.calls.filter(([c]) => c.type === 'set_palette');
      expect(setPaletteCalls.length).toBeGreaterThan(0);
      const { palette } = setPaletteCalls[0][0];
      expect(palette.colors[0]).toEqual([0x11, 0x22, 0x33, 0xff]);
    });
  });
});
