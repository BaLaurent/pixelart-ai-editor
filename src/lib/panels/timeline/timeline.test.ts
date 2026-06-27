/**
 * Vitest tests for the animation timeline panel.
 *
 * Coverage:
 *  TASK-264 — frame CRUD + selection command shapes
 *  TASK-265 — duration editing + playback transport intents
 *  TASK-266 — tag creation, onion skin, link-cel
 */

import { describe, it, expect, vi } from 'vitest';
import { render, fireEvent, screen } from '@testing-library/svelte';

// Pure logic — no DOM needed for these
import {
  cmdAddFrame,
  cmdDeleteFrame,
  cmdDuplicateFrame,
  cmdSetActiveFrame,
  cmdSetFrameDuration,
  cmdSetOnionSkin,
  cmdAddFrameTag,
  cmdLinkCel,
  buildPlaybackIntent,
  tagsForFrame,
  clampDuration,
} from './timeline.js';

// Types
import type { FrameInfo, TagInfo } from '$lib/contract';
import type { OnionSettings } from './types.js';

// Components
import FrameCell from './FrameCell.svelte';
import PlaybackControls from './PlaybackControls.svelte';
import OnionControls from './OnionControls.svelte';
import TagEditor from './TagEditor.svelte';

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

function makeFrame(index: number, duration_ms = 100): FrameInfo {
  return { id: `frame-${index}`, index, duration_ms };
}

const DEFAULT_ONION: OnionSettings = {
  enabled: false,
  prevFrames: 1,
  nextFrames: 1,
  opacity: 0.5,
};

// ---------------------------------------------------------------------------
// TASK-264: Pure command shape assertions
// ---------------------------------------------------------------------------

describe('cmdAddFrame', () => {
  it('produces add_frame with after index', () => {
    expect(cmdAddFrame(2)).toEqual({ type: 'add_frame', after: 2 });
  });

  it('produces add_frame with null (append)', () => {
    expect(cmdAddFrame(null)).toEqual({ type: 'add_frame', after: null });
  });
});

describe('cmdDeleteFrame', () => {
  it('produces delete_frame with correct index', () => {
    expect(cmdDeleteFrame(3)).toEqual({ type: 'delete_frame', index: 3 });
  });
});

describe('cmdDuplicateFrame', () => {
  it('produces duplicate_frame with correct index', () => {
    expect(cmdDuplicateFrame(1)).toEqual({ type: 'duplicate_frame', index: 1 });
  });
});

describe('cmdSetActiveFrame', () => {
  it('produces set_active_frame with correct index', () => {
    expect(cmdSetActiveFrame(4)).toEqual({ type: 'set_active_frame', index: 4 });
  });
});

// ---------------------------------------------------------------------------
// TASK-264: FrameCell component interaction
// ---------------------------------------------------------------------------

describe('FrameCell — interactions', () => {
  function renderCell(overrides: Partial<{
    frame: FrameInfo;
    isActive: boolean;
    isLinked: boolean;
    tags: TagInfo[];
    onSelect: () => void;
    onDelete: () => void;
    onDuplicate: () => void;
    onAddAfter: () => void;
    onDurationChange: (ms: number) => void;
    onLinkCel: () => void;
  }> = {}) {
    const defaults = {
      frame: makeFrame(0),
      isActive: false,
      isLinked: false,
      tags: [] as TagInfo[],
      onSelect: vi.fn(),
      onDelete: vi.fn(),
      onDuplicate: vi.fn(),
      onAddAfter: vi.fn(),
      onDurationChange: vi.fn(),
      onLinkCel: vi.fn(),
    };
    const props = { ...defaults, ...overrides };
    const result = render(FrameCell, props);
    return { ...result, props };
  }

  it('clicking the cell calls onSelect', async () => {
    const onSelect = vi.fn();
    renderCell({ onSelect });
    await fireEvent.click(screen.getByRole('option', { name: /Frame 1/i }));
    expect(onSelect).toHaveBeenCalledOnce();
  });

  it('clicking Delete button calls onDelete', async () => {
    const onDelete = vi.fn();
    renderCell({ onDelete });
    await fireEvent.click(screen.getByRole('button', { name: 'Delete frame' }));
    expect(onDelete).toHaveBeenCalledOnce();
  });

  it('clicking Duplicate button calls onDuplicate', async () => {
    const onDuplicate = vi.fn();
    renderCell({ onDuplicate });
    await fireEvent.click(screen.getByRole('button', { name: 'Duplicate frame' }));
    expect(onDuplicate).toHaveBeenCalledOnce();
  });

  it('clicking Add After button calls onAddAfter', async () => {
    const onAddAfter = vi.fn();
    renderCell({ onAddAfter });
    await fireEvent.click(screen.getByRole('button', { name: 'Add frame after' }));
    expect(onAddAfter).toHaveBeenCalledOnce();
  });

  it('Delete button click does NOT propagate to onSelect', async () => {
    const onSelect = vi.fn();
    const onDelete = vi.fn();
    renderCell({ onSelect, onDelete });
    await fireEvent.click(screen.getByRole('button', { name: 'Delete frame' }));
    expect(onDelete).toHaveBeenCalledOnce();
    expect(onSelect).not.toHaveBeenCalled();
  });

  it('clicking Link Cel button calls onLinkCel', async () => {
    const onLinkCel = vi.fn();
    renderCell({ onLinkCel });
    await fireEvent.click(screen.getByRole('button', { name: 'Link cel' }));
    expect(onLinkCel).toHaveBeenCalledOnce();
  });

  it('shows linked indicator when isLinked = true', () => {
    renderCell({ isLinked: true });
    // aria-label on the cell contains "(linked)"
    expect(screen.getByRole('option', { name: /linked/i })).toBeTruthy();
  });
});

// ---------------------------------------------------------------------------
// TASK-265: cmdSetFrameDuration shape
// ---------------------------------------------------------------------------

describe('cmdSetFrameDuration', () => {
  it('produces set_frame_duration with index and duration_ms', () => {
    expect(cmdSetFrameDuration(2, 150)).toEqual({
      type: 'set_frame_duration',
      index: 2,
      duration_ms: 150,
    });
  });
});

describe('clampDuration', () => {
  it('clamps below 1 to 1', () => {
    expect(clampDuration(0)).toBe(1);
    expect(clampDuration(-10)).toBe(1);
  });

  it('clamps above 60000 to 60000', () => {
    expect(clampDuration(99_999)).toBe(60_000);
  });

  it('rounds to nearest integer', () => {
    expect(clampDuration(100.6)).toBe(101);
  });

  it('passes valid values through unchanged', () => {
    expect(clampDuration(200)).toBe(200);
  });
});

// ---------------------------------------------------------------------------
// TASK-265: FrameCell duration editing
// ---------------------------------------------------------------------------

describe('FrameCell — duration editing', () => {
  it('double-clicking duration and pressing Enter calls onDurationChange with clamped ms', async () => {
    const onDurationChange = vi.fn();
    render(FrameCell, {
      frame: makeFrame(0, 100),
      isActive: false,
      isLinked: false,
      tags: [],
      onSelect: vi.fn(),
      onDelete: vi.fn(),
      onDuplicate: vi.fn(),
      onAddAfter: vi.fn(),
      onDurationChange,
      onLinkCel: vi.fn(),
    });

    const durationEl = screen.getByLabelText(/Duration/i);
    await fireEvent.dblClick(durationEl);

    const input = screen.getByRole('spinbutton', { name: /duration in ms/i });
    await fireEvent.input(input, { target: { value: '250' } });
    await fireEvent.keyDown(input, { key: 'Enter' });

    expect(onDurationChange).toHaveBeenCalledOnce();
    expect(onDurationChange).toHaveBeenCalledWith(250);
  });
});

// ---------------------------------------------------------------------------
// TASK-265: buildPlaybackIntent shape
// ---------------------------------------------------------------------------

describe('buildPlaybackIntent', () => {
  it('constructs intent with all fields', () => {
    expect(buildPlaybackIntent('play', true, 2.0)).toEqual({
      action: 'play',
      loop: true,
      speed: 2.0,
    });
  });

  it('constructs pause intent', () => {
    expect(buildPlaybackIntent('pause', false, 1.0)).toEqual({
      action: 'pause',
      loop: false,
      speed: 1.0,
    });
  });

  it('constructs stop intent', () => {
    expect(buildPlaybackIntent('stop', false, 0.5)).toEqual({
      action: 'stop',
      loop: false,
      speed: 0.5,
    });
  });
});

// ---------------------------------------------------------------------------
// TASK-265: PlaybackControls transport buttons
// ---------------------------------------------------------------------------

describe('PlaybackControls — transport', () => {
  function renderControls(overrides: Partial<{
    isPlaying: boolean;
    loop: boolean;
    speed: number;
    onPlay: () => void;
    onPause: () => void;
    onStop: () => void;
    onLoopToggle: () => void;
    onSpeedChange: (s: number) => void;
  }> = {}) {
    const defaults = {
      isPlaying: false,
      loop: false,
      speed: 1.0,
      onPlay: vi.fn(),
      onPause: vi.fn(),
      onStop: vi.fn(),
      onLoopToggle: vi.fn(),
      onSpeedChange: vi.fn(),
    };
    const props = { ...defaults, ...overrides };
    return { ...render(PlaybackControls, props), props };
  }

  it('clicking Play calls onPlay', async () => {
    const onPlay = vi.fn();
    renderControls({ isPlaying: false, onPlay });
    await fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    expect(onPlay).toHaveBeenCalledOnce();
  });

  it('clicking Pause calls onPause when isPlaying=true', async () => {
    const onPause = vi.fn();
    renderControls({ isPlaying: true, onPause });
    await fireEvent.click(screen.getByRole('button', { name: 'Pause' }));
    expect(onPause).toHaveBeenCalledOnce();
  });

  it('clicking Stop calls onStop', async () => {
    const onStop = vi.fn();
    renderControls({ onStop });
    await fireEvent.click(screen.getByRole('button', { name: 'Stop' }));
    expect(onStop).toHaveBeenCalledOnce();
  });

  it('clicking Loop toggles and calls onLoopToggle', async () => {
    const onLoopToggle = vi.fn();
    renderControls({ loop: false, onLoopToggle });
    await fireEvent.click(screen.getByRole('button', { name: 'Loop' }));
    expect(onLoopToggle).toHaveBeenCalledOnce();
  });

  it('changing speed select calls onSpeedChange with numeric value', async () => {
    const onSpeedChange = vi.fn();
    renderControls({ onSpeedChange });
    await fireEvent.change(screen.getByRole('combobox', { name: 'Speed' }), {
      target: { value: '2' },
    });
    expect(onSpeedChange).toHaveBeenCalledWith(2);
  });
});

// ---------------------------------------------------------------------------
// TASK-266: cmdAddFrameTag shape
// ---------------------------------------------------------------------------

describe('cmdAddFrameTag', () => {
  it('produces add_frame_tag with forward direction', () => {
    expect(cmdAddFrameTag('Run', 0, 3, 'forward')).toEqual({
      type: 'add_frame_tag',
      name: 'Run',
      from_frame: 0,
      to_frame: 3,
      direction: 'forward',
    });
  });

  it('produces add_frame_tag with reverse direction', () => {
    expect(cmdAddFrameTag('Rewind', 2, 5, 'reverse')).toEqual({
      type: 'add_frame_tag',
      name: 'Rewind',
      from_frame: 2,
      to_frame: 5,
      direction: 'reverse',
    });
  });

  it('produces add_frame_tag with ping_pong direction', () => {
    expect(cmdAddFrameTag('Bounce', 0, 7, 'ping_pong')).toEqual({
      type: 'add_frame_tag',
      name: 'Bounce',
      from_frame: 0,
      to_frame: 7,
      direction: 'ping_pong',
    });
  });
});

// ---------------------------------------------------------------------------
// TASK-266: TagEditor component — tag creation
// ---------------------------------------------------------------------------

describe('TagEditor — adding tags', () => {
  function renderTagEditor(onAddTag = vi.fn()) {
    return render(TagEditor, {
      tags: [] as TagInfo[],
      frameCount: 8,
      onAddTag,
    });
  }

  it('Add Tag button is disabled when frameCount=0', () => {
    render(TagEditor, { tags: [], frameCount: 0, onAddTag: vi.fn() });
    expect((screen.getByRole('button', { name: 'Add tag' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('opening form and submitting calls onAddTag with correct fields', async () => {
    const onAddTag = vi.fn();
    renderTagEditor(onAddTag);

    // Open form
    await fireEvent.click(screen.getByRole('button', { name: 'Add tag' }));

    // Fill name
    await fireEvent.input(screen.getByRole('textbox', { name: 'Tag name' }), {
      target: { value: 'Walk' },
    });

    // from_frame and to_frame inputs already default to 0 / frameCount-1
    // change direction
    await fireEvent.change(screen.getByRole('combobox', { name: 'Direction' }), {
      target: { value: 'ping_pong' },
    });

    await fireEvent.click(screen.getByRole('button', { name: 'Confirm add tag' }));

    expect(onAddTag).toHaveBeenCalledOnce();
    const [name, from, to, dir] = onAddTag.mock.calls[0];
    expect(name).toBe('Walk');
    expect(from).toBe(0);
    expect(to).toBe(7);
    expect(dir).toBe('ping_pong');
  });

  it('Cancel button closes the form without calling onAddTag', async () => {
    const onAddTag = vi.fn();
    renderTagEditor(onAddTag);

    await fireEvent.click(screen.getByRole('button', { name: 'Add tag' }));
    // Form is visible
    expect(screen.getByRole('textbox', { name: 'Tag name' })).toBeTruthy();

    await fireEvent.click(screen.getByRole('button', { name: 'Cancel add tag' }));
    expect(onAddTag).not.toHaveBeenCalled();
  });
});

// ---------------------------------------------------------------------------
// TASK-266: tagsForFrame helper
// ---------------------------------------------------------------------------

describe('tagsForFrame', () => {
  const tags: TagInfo[] = [
    { id: 't1', name: 'Walk', from_frame: 0, to_frame: 3, direction: 'forward' },
    { id: 't2', name: 'Run', from_frame: 4, to_frame: 7, direction: 'forward' },
    { id: 't3', name: 'All', from_frame: 0, to_frame: 7, direction: 'ping_pong' },
  ];

  it('returns tags that span the given frame', () => {
    const result = tagsForFrame(tags, 2);
    expect(result.map(t => t.id).sort()).toEqual(['t1', 't3']);
  });

  it('returns empty array for a frame with no covering tags', () => {
    const sparse: TagInfo[] = [
      { id: 'x', name: 'Span', from_frame: 2, to_frame: 4, direction: 'forward' },
    ];
    expect(tagsForFrame(sparse, 0)).toHaveLength(0);
  });

  it('includes tag when frame is exactly at to_frame boundary', () => {
    expect(tagsForFrame(tags, 3).map(t => t.id)).toContain('t1');
  });
});

// ---------------------------------------------------------------------------
// TASK-266: cmdSetOnionSkin — shape + opacity exclusion
// ---------------------------------------------------------------------------

describe('cmdSetOnionSkin', () => {
  it('maps enabled + prevFrames + nextFrames; omits opacity', () => {
    const settings: OnionSettings = {
      enabled: true,
      prevFrames: 3,
      nextFrames: 2,
      opacity: 0.7, // must NOT appear in the command
    };
    expect(cmdSetOnionSkin(settings)).toEqual({
      type: 'set_onion_skin',
      enabled: true,
      prev_frames: 3,
      next_frames: 2,
    });
    // Opacity is a UI-only setting; the command object must not carry it.
    expect(cmdSetOnionSkin(settings)).not.toHaveProperty('opacity');
  });

  it('produces disabled onion skin command', () => {
    const settings: OnionSettings = {
      enabled: false,
      prevFrames: 1,
      nextFrames: 1,
      opacity: 0.5,
    };
    expect(cmdSetOnionSkin(settings)).toEqual({
      type: 'set_onion_skin',
      enabled: false,
      prev_frames: 1,
      next_frames: 1,
    });
  });
});

// ---------------------------------------------------------------------------
// TASK-266: OnionControls component
// ---------------------------------------------------------------------------

describe('OnionControls', () => {
  it('calls onChange with enabled=true when checkbox is ticked', async () => {
    const onChange = vi.fn();
    render(OnionControls, {
      settings: { ...DEFAULT_ONION, enabled: false },
      onChange,
    });

    await fireEvent.change(screen.getByRole('checkbox', { name: 'Enable onion skin' }), {
      target: { checked: true },
    });

    expect(onChange).toHaveBeenCalledOnce();
    expect(onChange.mock.calls[0][0]).toMatchObject({ enabled: true });
  });

  it('calls onChange with enabled=false when checkbox is unticked', async () => {
    const onChange = vi.fn();
    render(OnionControls, {
      settings: { ...DEFAULT_ONION, enabled: true },
      onChange,
    });

    await fireEvent.change(screen.getByRole('checkbox', { name: 'Enable onion skin' }), {
      target: { checked: false },
    });

    expect(onChange).toHaveBeenCalledOnce();
    expect(onChange.mock.calls[0][0]).toMatchObject({ enabled: false });
  });

  it('calls onChange with updated prevFrames', async () => {
    const onChange = vi.fn();
    render(OnionControls, {
      settings: { ...DEFAULT_ONION, enabled: true, prevFrames: 1 },
      onChange,
    });

    await fireEvent.change(screen.getByRole('spinbutton', { name: 'Previous frames' }), {
      target: { value: '3' },
    });

    expect(onChange).toHaveBeenCalledOnce();
    expect(onChange.mock.calls[0][0]).toMatchObject({ prevFrames: 3 });
  });

  it('calls onChange with updated nextFrames', async () => {
    const onChange = vi.fn();
    render(OnionControls, {
      settings: { ...DEFAULT_ONION, enabled: true, nextFrames: 1 },
      onChange,
    });

    await fireEvent.change(screen.getByRole('spinbutton', { name: 'Next frames' }), {
      target: { value: '2' },
    });

    expect(onChange).toHaveBeenCalledOnce();
    expect(onChange.mock.calls[0][0]).toMatchObject({ nextFrames: 2 });
  });

  it('calls onChange with updated opacity', async () => {
    const onChange = vi.fn();
    render(OnionControls, {
      settings: { ...DEFAULT_ONION, enabled: true, opacity: 0.5 },
      onChange,
    });

    await fireEvent.input(screen.getByRole('slider', { name: 'Onion opacity' }), {
      target: { value: '0.8' },
    });

    expect(onChange).toHaveBeenCalledOnce();
    expect(onChange.mock.calls[0][0]).toMatchObject({ opacity: 0.8 });
  });

  it('does not show frame count controls when disabled', () => {
    render(OnionControls, {
      settings: { ...DEFAULT_ONION, enabled: false },
      onChange: vi.fn(),
    });
    expect(screen.queryByRole('spinbutton', { name: 'Previous frames' })).toBeNull();
  });
});

// ---------------------------------------------------------------------------
// TASK-266: cmdLinkCel shape
// ---------------------------------------------------------------------------

describe('cmdLinkCel', () => {
  it('produces link_cel with correct frame, layer, linked_frame', () => {
    expect(cmdLinkCel(3, 0, 2)).toEqual({
      type: 'link_cel',
      frame: 3,
      layer: 0,
      linked_frame: 2,
    });
  });

  it('supports linking to a later frame', () => {
    expect(cmdLinkCel(0, 1, 1)).toEqual({
      type: 'link_cel',
      frame: 0,
      layer: 1,
      linked_frame: 1,
    });
  });
});
