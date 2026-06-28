/**
 * TransformPanel tests — verifies the flip / rotate buttons invoke onTransform
 * with the right op, that the scale Apply button gates on a changed field and
 * passes rounded dimensions, and that no controls render without a selection.
 */
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, cleanup, fireEvent } from '@testing-library/svelte';
import { tick } from 'svelte';

import TransformPanel from './TransformPanel.svelte';

beforeEach(() => cleanup());

function setup(active = true, width = 4, height = 3) {
  const onTransform = vi.fn();
  const onScale = vi.fn();
  const onIntegerSnapChange = vi.fn();
  const utils = render(TransformPanel, {
    active,
    width,
    height,
    onTransform,
    onScale,
    integerSnap: true,
    onIntegerSnapChange,
  });
  return { ...utils, onTransform, onScale, onIntegerSnapChange };
}

describe('TransformPanel', () => {
  it('shows the empty state and no controls when no selection is active', () => {
    const { queryByLabelText, getByText } = setup(false, 0, 0);
    expect(getByText('Select a region to transform it.')).toBeTruthy();
    expect(queryByLabelText('Flip Horizontal')).toBeNull();
  });

  it('invokes onTransform with the op for each flip / rotate button', async () => {
    const { getByLabelText, onTransform } = setup();
    await fireEvent.click(getByLabelText('Flip Horizontal'));
    await fireEvent.click(getByLabelText('Flip Vertical'));
    await fireEvent.click(getByLabelText('Rotate 90° clockwise'));
    await fireEvent.click(getByLabelText('Rotate 90° counter-clockwise'));
    await fireEvent.click(getByLabelText('Rotate 180°'));
    expect(onTransform.mock.calls.map((c) => c[0])).toEqual([
      'flip_h',
      'flip_v',
      'rotate_cw',
      'rotate_ccw',
      'rotate_180',
    ]);
  });

  it('Apply gates on a changed field and passes rounded dimensions', async () => {
    const { getByText, getByLabelText, onScale } = setup(true, 4, 3);
    await tick();
    const apply = getByText('Apply') as HTMLButtonElement;
    expect(apply.disabled).toBe(true);

    const wInput = getByLabelText('Scale width in pixels') as HTMLInputElement;
    await fireEvent.input(wInput, { target: { value: '8' } });
    expect(apply.disabled).toBe(false);

    await fireEvent.click(apply);
    expect(onScale).toHaveBeenCalledWith(8, 3);
  });

  it('toggling pixel-perfect calls onIntegerSnapChange', async () => {
    const { getByLabelText, onIntegerSnapChange } = setup(true, 4, 3);
    await fireEvent.click(getByLabelText('Pixel-perfect (integer) scaling'));
    expect(onIntegerSnapChange).toHaveBeenCalledWith(false);
  });
});
