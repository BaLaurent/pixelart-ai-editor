/**
 * MenuBar component tests — verifies dropdown open/close behaviour, that menu
 * items invoke their wired `onClick`, and that the quick-action cluster
 * (undo/redo/zoom) calls its callbacks.
 */
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, cleanup, fireEvent } from '@testing-library/svelte';

import MenuBar from './MenuBar.svelte';
import type { MenuGroup } from './types';

beforeEach(() => cleanup());

function setup(serverEnabled = false) {
  const fileNew = vi.fn();
  const editUndo = vi.fn();
  const onUndo = vi.fn();
  const onRedo = vi.fn();
  const onZoomIn = vi.fn();
  const onZoomOut = vi.fn();
  const onZoomReset = vi.fn();
  const onToggleServer = vi.fn();
  const onOpenAiControls = vi.fn();

  const menus: MenuGroup[] = [
    { label: 'File', items: [{ label: 'New…', shortcut: 'Ctrl+N', onClick: fileNew }] },
    { label: 'Edit', items: [{ label: 'Undo', shortcut: 'Ctrl+Z', onClick: editUndo }] },
  ];

  const utils = render(MenuBar, {
    menus,
    title: 'Untitled',
    subtitle: '32 × 32 · RGBA',
    zoom: 1,
    onUndo,
    onRedo,
    onZoomIn,
    onZoomOut,
    onZoomReset,
    serverEnabled,
    onToggleServer,
    onOpenAiControls,
  });

  return { ...utils, fileNew, editUndo, onUndo, onRedo, onZoomIn, onZoomOut, onZoomReset, onToggleServer, onOpenAiControls };
}

describe('MenuBar', () => {
  it('renders menu group labels and the document title', () => {
    const { getByRole, getByText } = setup();
    expect(getByRole('button', { name: 'File' })).toBeTruthy();
    expect(getByRole('button', { name: 'Edit' })).toBeTruthy();
    expect(getByText('Untitled')).toBeTruthy();
  });

  it('keeps dropdowns closed until a menu is clicked', () => {
    const { queryByRole } = setup();
    expect(queryByRole('menuitem')).toBeNull();
  });

  it('opens a dropdown when its menu button is clicked', async () => {
    const { getByRole, queryByRole } = setup();
    await fireEvent.click(getByRole('button', { name: 'File' }));
    expect(queryByRole('menuitem', { name: /New/ })).toBeTruthy();
  });

  it('invokes the item onClick and closes the dropdown when an item is chosen', async () => {
    const { getByRole, queryByRole, fileNew } = setup();
    await fireEvent.click(getByRole('button', { name: 'File' }));
    await fireEvent.click(getByRole('menuitem', { name: /New/ }));
    expect(fileNew).toHaveBeenCalledTimes(1);
    expect(queryByRole('menuitem')).toBeNull();
  });

  it('shows the current zoom percentage and resets zoom on click', async () => {
    const { getByRole, onZoomReset } = setup();
    const zoomBtn = getByRole('button', { name: 'Reset zoom' });
    expect(zoomBtn.textContent).toContain('100%');
    await fireEvent.click(zoomBtn);
    expect(onZoomReset).toHaveBeenCalledTimes(1);
  });

  it('wires the undo/redo/zoom quick actions', async () => {
    const { getByRole, onUndo, onRedo, onZoomIn, onZoomOut } = setup();
    await fireEvent.click(getByRole('button', { name: 'Undo' }));
    await fireEvent.click(getByRole('button', { name: 'Redo' }));
    await fireEvent.click(getByRole('button', { name: 'Zoom in' }));
    await fireEvent.click(getByRole('button', { name: 'Zoom out' }));
    expect(onUndo).toHaveBeenCalledTimes(1);
    expect(onRedo).toHaveBeenCalledTimes(1);
    expect(onZoomIn).toHaveBeenCalledTimes(1);
    expect(onZoomOut).toHaveBeenCalledTimes(1);
  });

  it('reflects a running MCP server and wires the toggle', async () => {
    const { getByTestId, onToggleServer } = setup(true);
    const btn = getByTestId('mcp-toggle');
    expect(btn.getAttribute('aria-pressed')).toBe('true');
    await fireEvent.click(btn);
    expect(onToggleServer).toHaveBeenCalledTimes(1);
  });

  it('shows the MCP toggle as off when the server is disabled', () => {
    const { getByTestId } = setup(false);
    expect(getByTestId('mcp-toggle').getAttribute('aria-pressed')).toBe('false');
  });

  it('opens AI controls from the top bar', async () => {
    const { getByRole, onOpenAiControls } = setup();
    await fireEvent.click(getByRole('button', { name: 'Toggle governance panel' }));
    expect(onOpenAiControls).toHaveBeenCalledTimes(1);
  });
});
