/**
 * Pure interaction logic for the animation timeline panel.
 * No DOM, no Svelte — unit-testable in isolation.
 */

import type {
  Command,
  FrameInfo,
  TagInfo,
  TagDirection,
  CmdAddFrame,
  CmdDeleteFrame,
  CmdDuplicateFrame,
  CmdSetActiveFrame,
  CmdSetFrameDuration,
  CmdSetOnionSkin,
  CmdAddFrameTag,
  CmdLinkCel,
} from '$lib/contract';
import type { OnionSettings, PlaybackIntent, PlaybackAction } from './types.js';

// ---------------------------------------------------------------------------
// Command builders — each returns the exact discriminated union variant
// ---------------------------------------------------------------------------

/** Add a frame. `afterIndex = null` appends to the end. */
export function cmdAddFrame(afterIndex: number | null): CmdAddFrame {
  return { type: 'add_frame', after: afterIndex };
}

export function cmdDeleteFrame(index: number): CmdDeleteFrame {
  return { type: 'delete_frame', index };
}

export function cmdDuplicateFrame(index: number): CmdDuplicateFrame {
  return { type: 'duplicate_frame', index };
}

export function cmdSetActiveFrame(index: number): CmdSetActiveFrame {
  return { type: 'set_active_frame', index };
}

export function cmdSetFrameDuration(index: number, duration_ms: number): CmdSetFrameDuration {
  return { type: 'set_frame_duration', index, duration_ms };
}

/**
 * Build a SetOnionSkin command from OnionSettings.
 * Note: `opacity` is intentionally omitted — it lives only in the UI layer.
 */
export function cmdSetOnionSkin(settings: OnionSettings): CmdSetOnionSkin {
  return {
    type: 'set_onion_skin',
    enabled: settings.enabled,
    prev_frames: settings.prevFrames,
    next_frames: settings.nextFrames,
  };
}

export function cmdAddFrameTag(
  name: string,
  from_frame: number,
  to_frame: number,
  direction: TagDirection,
): CmdAddFrameTag {
  return { type: 'add_frame_tag', name, from_frame, to_frame, direction };
}

export function cmdLinkCel(frame: number, layer: number, linked_frame: number): CmdLinkCel {
  return { type: 'link_cel', frame, layer, linked_frame };
}

// ---------------------------------------------------------------------------
// Playback intent builder
// ---------------------------------------------------------------------------

export function buildPlaybackIntent(
  action: PlaybackAction,
  loop: boolean,
  speed: number,
): PlaybackIntent {
  return { action, loop, speed };
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/** Returns all tags that cover `frameIndex` (from_frame ≤ index ≤ to_frame). */
export function tagsForFrame(tags: TagInfo[], frameIndex: number): TagInfo[] {
  return tags.filter(t => frameIndex >= t.from_frame && frameIndex <= t.to_frame);
}

/**
 * Clamp a raw duration value to the valid range [1, 60000] ms and round to integer.
 * Use before emitting SetFrameDuration.
 */
export function clampDuration(ms: number): number {
  return Math.max(1, Math.min(60_000, Math.round(ms)));
}

/**
 * Default onion skin settings — safe fallback for FeShell to use before
 * any user interaction.
 */
export const DEFAULT_ONION_SETTINGS: OnionSettings = {
  enabled: false,
  prevFrames: 1,
  nextFrames: 1,
  opacity: 0.5,
};
