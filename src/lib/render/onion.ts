/**
 * Onion-skin configuration and frame index resolution for the Drawkov renderer.
 *
 * Pure module — no GL/DOM dependency.
 */

import type { TagInfo } from '$lib/contract';
import { tagFrameSequence } from './playback.js';

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/** RGB colour as [r, g, b] in 0..255. */
export type RgbTuple = [number, number, number];

export interface OnionParams {
  enabled: boolean;
  /** Number of frames before the current to show as onion skins. */
  prevCount: number;
  /** Number of frames after the current to show as onion skins. */
  nextCount: number;
  /** Opacity of the previous-frame skins (0..1). */
  prevOpacity: number;
  /** Opacity of the next-frame skins (0..1). */
  nextOpacity: number;
  /** Tint colour applied to previous-frame skins. */
  prevTint: RgbTuple;
  /** Tint colour applied to next-frame skins. */
  nextTint: RgbTuple;
}

export const DEFAULT_ONION_PARAMS: OnionParams = {
  enabled: false,
  prevCount: 1,
  nextCount: 1,
  prevOpacity: 0.5,
  nextOpacity: 0.5,
  prevTint: [255, 64, 0],
  nextTint: [0, 128, 255],
};

// ---------------------------------------------------------------------------
// Frame resolution
// ---------------------------------------------------------------------------

export interface OnionFrame {
  frameIndex: number;
  /** Normalised opacity for this individual skin layer (0..1). */
  opacity: number;
  /** Tint colour as [r,g,b] in 0..255. */
  tint: RgbTuple;
}

/**
 * Resolve the onion-skin frame list for a given current frame position.
 *
 * Frames are drawn in the order they appear in the returned array: previous
 * frames first (furthest from current first), then next frames (furthest last)
 * so that closer frames always composite on top.
 *
 * @param currentFrameIndex  FrameInfo.index of the active frame.
 * @param allFrameIndices    Ordered frame indices in the playback context
 *                           (full document frame list, or tag sequence).
 * @param params             Onion skin settings.
 */
export function resolveOnionFrames(
  currentFrameIndex: number,
  allFrameIndices: number[],
  params: OnionParams,
): OnionFrame[] {
  if (!params.enabled || (params.prevCount === 0 && params.nextCount === 0)) return [];

  const pos = allFrameIndices.indexOf(currentFrameIndex);
  if (pos === -1) return [];

  const result: OnionFrame[] = [];

  // Previous frames: further ones have lower opacity.
  for (let i = params.prevCount; i >= 1; i--) {
    const idx = pos - i;
    if (idx < 0) continue;
    result.push({
      frameIndex: allFrameIndices[idx],
      // Linear fade: frame 1 back → full prevOpacity, frame N → 1/N of it.
      opacity: (params.prevOpacity * (params.prevCount - i + 1)) / params.prevCount,
      tint: params.prevTint,
    });
  }

  // Next frames: closer ones are drawn last (on top).
  for (let i = 1; i <= params.nextCount; i++) {
    const idx = pos + i;
    if (idx >= allFrameIndices.length) continue;
    result.push({
      frameIndex: allFrameIndices[idx],
      opacity: (params.nextOpacity * (params.nextCount - i + 1)) / params.nextCount,
      tint: params.nextTint,
    });
  }

  return result;
}

/**
 * Convenience: derive `allFrameIndices` from either a tag sequence or a flat
 * list of all frame indices.
 */
export function frameSequenceFor(
  frameCount: number,
  activeTag: TagInfo | null,
): number[] {
  if (activeTag) return tagFrameSequence(activeTag);
  return Array.from({ length: frameCount }, (_, i) => i);
}
