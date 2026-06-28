import { describe, it, expect, vi, afterEach } from 'vitest';
import { render, cleanup, fireEvent } from '@testing-library/svelte';
import { tick } from 'svelte';
import KeyboardShortcutsDialog from './KeyboardShortcutsDialog.svelte';

afterEach(cleanup);

describe('KeyboardShortcutsDialog', () => {
  it('renders nothing when closed', () => {
    const { queryByTestId } = render(KeyboardShortcutsDialog, {
      props: { open: false, bindings: {}, onSave: vi.fn(), onCancel: vi.fn() },
    });
    expect(queryByTestId('shortcuts-dialog')).toBeNull();
  });

  it('shows the default key for a tool action', () => {
    const { getByTestId } = render(KeyboardShortcutsDialog, {
      props: { open: true, bindings: {}, onSave: vi.fn(), onCancel: vi.fn() },
    });
    expect(getByTestId('rec-tool.pencil').textContent?.trim()).toBe('P');
  });

  it('reflects an existing override', () => {
    const { getByTestId } = render(KeyboardShortcutsDialog, {
      props: { open: true, bindings: { 'tool.pencil': 'K' }, onSave: vi.fn(), onCancel: vi.fn() },
    });
    expect(getByTestId('rec-tool.pencil').textContent?.trim()).toBe('K');
  });

  it('captures a pressed key and saves it', async () => {
    const onSave = vi.fn();
    const { getByTestId } = render(KeyboardShortcutsDialog, {
      props: { open: true, bindings: {}, onSave, onCancel: vi.fn() },
    });
    await tick();
    await fireEvent.click(getByTestId('rec-tool.pencil'));
    expect(getByTestId('rec-tool.pencil').textContent?.trim()).toBe('Press a key…');

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k' }));
    await tick();
    expect(getByTestId('rec-tool.pencil').textContent?.trim()).toBe('K');

    await fireEvent.click(getByTestId('ks-save'));
    expect(onSave).toHaveBeenCalledTimes(1);
    expect(onSave.mock.calls[0][0]['tool.pencil']).toBe('K');
  });

  it('steals a key from the action that already holds it', async () => {
    const { getByTestId, queryByTestId } = render(KeyboardShortcutsDialog, {
      props: { open: true, bindings: {}, onSave: vi.fn(), onCancel: vi.fn() },
    });
    await tick();
    // Bind the eraser to 'P', which pencil holds by default.
    await fireEvent.click(getByTestId('rec-tool.eraser'));
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'p' }));
    await tick();

    expect(getByTestId('rec-tool.eraser').textContent?.trim()).toBe('P');
    expect(getByTestId('rec-tool.pencil').textContent?.trim()).toBe('—'); // stolen → unbound
    expect(queryByTestId('ks-notice')?.textContent).toContain('Pencil');
  });

  it('cancels on backdrop click', async () => {
    const onCancel = vi.fn();
    const { container } = render(KeyboardShortcutsDialog, {
      props: { open: true, bindings: {}, onSave: vi.fn(), onCancel },
    });
    const backdrop = container.querySelector('.ks-backdrop') as HTMLElement;
    await fireEvent.click(backdrop);
    expect(onCancel).toHaveBeenCalledTimes(1);
  });
});
