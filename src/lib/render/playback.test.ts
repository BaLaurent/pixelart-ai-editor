/**
 * TASK-253 — playback state machine + onion skin unit tests.
 *
 * Covers:
 *  - tagFrameSequence for forward / reverse / ping_pong
 *  - advancePlayback advances at correct cumulative durations
 *  - Loop / non-loop boundary behaviour
 *  - Onion skin frame resolution (resolveOnionFrames)
 */

import { describe, it, expect } from 'vitest';
import {
  tagFrameSequence,
  advancePlayback,
  makePlaybackState,
} from './playback.js';
import type { PlaybackState } from './playback.js';
import { resolveOnionFrames, frameSequenceFor } from './onion.js';
import type { TagInfo, FrameInfo } from '$lib/contract';

// ---------------------------------------------------------------------------
// Test helpers
// ---------------------------------------------------------------------------

function makeFrames(count: number, durationMs = 100): FrameInfo[] {
  return Array.from({ length: count }, (_, i) => ({
    id: `f${i}`,
    index: i,
    duration_ms: durationMs,
  }));
}

function makeTag(
  from: number,
  to: number,
  direction: TagInfo['direction'] = 'forward',
): TagInfo {
  return { id: 't0', name: 'test', from_frame: from, to_frame: to, direction };
}

// ---------------------------------------------------------------------------
// tagFrameSequence
// ---------------------------------------------------------------------------

describe('tagFrameSequence', () => {
  it('forward: returns frames in ascending order', () => {
    expect(tagFrameSequence(makeTag(0, 3, 'forward'))).toEqual([0, 1, 2, 3]);
  });

  it('reverse: returns frames in descending order', () => {
    expect(tagFrameSequence(makeTag(0, 3, 'reverse'))).toEqual([3, 2, 1, 0]);
  });

  it('ping_pong: bounces without repeating endpoints', () => {
    // Aseprite convention: [0,1,2,3,2,1]
    expect(tagFrameSequence(makeTag(0, 3, 'ping_pong'))).toEqual([0, 1, 2, 3, 2, 1]);
  });

  it('ping_pong with a 2-frame tag: [0,1]', () => {
    // Only 2 frames — no middle bounce frames.
    expect(tagFrameSequence(makeTag(0, 1, 'ping_pong'))).toEqual([0, 1]);
  });

  it('single-frame tag returns a single-element sequence', () => {
    expect(tagFrameSequence(makeTag(2, 2, 'forward'))).toEqual([2]);
  });

  it('reverse single-frame tag returns the same single element', () => {
    expect(tagFrameSequence(makeTag(5, 5, 'reverse'))).toEqual([5]);
  });
});

// ---------------------------------------------------------------------------
// advancePlayback — frame advancement timing
// ---------------------------------------------------------------------------

describe('advancePlayback timing', () => {
  function state(frames: FrameInfo[], activeTag: TagInfo | null = null): PlaybackState {
    return { ...makePlaybackState(frames, activeTag, 0), playing: true };
  }

  it('stays on frame 0 when deltaMs < frame duration', () => {
    const s = state(makeFrames(3, 100));
    const r = advancePlayback(s, 50);
    expect(r.newSeqPos).toBe(0);
    expect(r.accumulated).toBeCloseTo(50);
  });

  it('advances exactly one frame when deltaMs equals frame duration', () => {
    const s = state(makeFrames(3, 100));
    const r = advancePlayback(s, 100);
    expect(r.newSeqPos).toBe(1);
    expect(r.accumulated).toBeCloseTo(0);
  });

  it('advances two frames when deltaMs equals two frame durations', () => {
    const s = state(makeFrames(4, 100));
    const r = advancePlayback(s, 200);
    expect(r.newSeqPos).toBe(2);
    expect(r.accumulated).toBeCloseTo(0);
  });

  it('wraps around to frame 0 when looping past the last frame', () => {
    const frames = makeFrames(3, 100); // frames 0,1,2
    const s = { ...state(frames), loop: true };
    // 300ms = 3 × 100ms → wraps back to seqPos 0
    const r = advancePlayback(s, 300);
    expect(r.newSeqPos).toBe(0);
    expect(r.reachedEnd).toBe(false);
  });

  it('holds on last frame and sets reachedEnd=true when not looping', () => {
    const frames = makeFrames(3, 100);
    const s = { ...state(frames), loop: false };
    const r = advancePlayback(s, 300);
    expect(r.newSeqPos).toBe(2); // last frame
    expect(r.reachedEnd).toBe(true);
    expect(r.accumulated).toBeCloseTo(0);
  });

  it('no-ops when playing=false', () => {
    const frames = makeFrames(3, 100);
    const s = { ...state(frames), playing: false };
    const r = advancePlayback(s, 500);
    expect(r.newSeqPos).toBe(0);
    expect(r.accumulated).toBe(0);
  });

  it('advances correctly through variable-duration frames', () => {
    const frames: FrameInfo[] = [
      { id: 'f0', index: 0, duration_ms: 200 },
      { id: 'f1', index: 1, duration_ms: 50  },
      { id: 'f2', index: 2, duration_ms: 100 },
    ];
    // After 250ms: consume frame0 (200ms), leave 50ms; advance to frame1;
    // consume frame1 (50ms exactly); advance to frame2.
    const s = state(frames);
    const r = advancePlayback(s, 250);
    expect(r.newSeqPos).toBe(2);
    expect(r.accumulated).toBeCloseTo(0);
  });

  it('accumulates partial milliseconds across calls', () => {
    // Simulate 3 ticks of 33ms each against 100ms frames.
    const frames = makeFrames(4, 100);
    let s = { ...state(frames) };
    let r = advancePlayback(s, 33);
    s = { ...s, seqPos: r.newSeqPos, accumulated: r.accumulated };
    r = advancePlayback(s, 33);
    s = { ...s, seqPos: r.newSeqPos, accumulated: r.accumulated };
    r = advancePlayback(s, 34);
    expect(r.newSeqPos).toBe(1);   // 100ms elapsed total
    expect(r.accumulated).toBeCloseTo(0);
  });
});

// ---------------------------------------------------------------------------
// advancePlayback — tag direction sequencing
// ---------------------------------------------------------------------------

describe('advancePlayback tag direction', () => {
  it('forward tag advances through sequence in order', () => {
    const frames = makeFrames(4, 100);
    const tag    = makeTag(0, 3, 'forward');
    const seq    = tagFrameSequence(tag); // [0,1,2,3]
    let s: PlaybackState = {
      ...makePlaybackState(frames, tag, 0),
      playing: true,
    };
    // Advance 250ms: covers frames 0 (100ms), 1 (100ms), enters 2 (50ms remaining).
    const r = advancePlayback(s, 250);
    expect(r.newSeqPos).toBe(2);
    expect(seq[r.newSeqPos]).toBe(2);
  });

  it('reverse tag plays frames in reverse sequence', () => {
    const frames = makeFrames(4, 100);
    const tag    = makeTag(0, 3, 'reverse');
    let s: PlaybackState = {
      ...makePlaybackState(frames, tag, 3), // start at last (seqPos=0, frame=3)
      playing: true,
    };
    const r = advancePlayback(s, 100); // advance past first frame
    expect(r.newSeqPos).toBe(1);
    // sequence is [3,2,1,0]; index 1 = frame 2
    expect(tagFrameSequence(tag)[r.newSeqPos]).toBe(2);
  });

  it('ping_pong tag traverses bounce sequence correctly', () => {
    const frames = makeFrames(4, 100);
    const tag    = makeTag(0, 3, 'ping_pong');
    const seq    = tagFrameSequence(tag); // [0,1,2,3,2,1]

    let s: PlaybackState = {
      ...makePlaybackState(frames, tag, 0),
      playing: true,
    };

    // After 400ms (4 frames), seqPos should be 4 → frame 2 (bounce back).
    const r = advancePlayback(s, 400);
    expect(r.newSeqPos).toBe(4);
    expect(seq[r.newSeqPos]).toBe(2);
  });

  it('ping_pong loops back to start after a full bounce cycle', () => {
    const frames = makeFrames(4, 100);
    const tag    = makeTag(0, 3, 'ping_pong');
    const seq    = tagFrameSequence(tag); // [0,1,2,3,2,1] — length 6
    let s: PlaybackState = {
      ...makePlaybackState(frames, tag, 0),
      playing: true,
      loop: true,
    };
    // 600ms = 6 frames × 100ms → wraps back to seqPos 0 → frame 0
    const r = advancePlayback(s, 600);
    expect(r.newSeqPos).toBe(0);
    expect(seq[r.newSeqPos]).toBe(0);
  });
});

// ---------------------------------------------------------------------------
// resolveOnionFrames (TASK-253 onion params)
// ---------------------------------------------------------------------------

describe('resolveOnionFrames', () => {
  const allFrames = [0, 1, 2, 3, 4];

  it('returns empty when onion is disabled', () => {
    const result = resolveOnionFrames(2, allFrames, {
      enabled: false,
      prevCount: 2, nextCount: 2,
      prevOpacity: 0.5, nextOpacity: 0.5,
      prevTint: [255, 0, 0], nextTint: [0, 0, 255],
    });
    expect(result).toHaveLength(0);
  });

  it('returns the correct prev and next frames', () => {
    const result = resolveOnionFrames(2, allFrames, {
      enabled: true,
      prevCount: 1, nextCount: 1,
      prevOpacity: 0.5, nextOpacity: 0.4,
      prevTint: [255, 0, 0], nextTint: [0, 0, 255],
    });
    const indices = result.map(f => f.frameIndex);
    expect(indices).toContain(1); // 1 prev
    expect(indices).toContain(3); // 1 next
    expect(indices).not.toContain(2); // not the current frame
  });

  it('applies prev tint to previous frames', () => {
    const result = resolveOnionFrames(2, allFrames, {
      enabled: true,
      prevCount: 1, nextCount: 0,
      prevOpacity: 0.5, nextOpacity: 0.5,
      prevTint: [255, 64, 0], nextTint: [0, 128, 255],
    });
    expect(result).toHaveLength(1);
    expect(result[0].tint).toEqual([255, 64, 0]);
  });

  it('applies next tint to next frames', () => {
    const result = resolveOnionFrames(2, allFrames, {
      enabled: true,
      prevCount: 0, nextCount: 1,
      prevOpacity: 0.5, nextOpacity: 0.5,
      prevTint: [255, 64, 0], nextTint: [0, 128, 255],
    });
    expect(result).toHaveLength(1);
    expect(result[0].tint).toEqual([0, 128, 255]);
  });

  it('does not exceed the available prev frames at the start', () => {
    // current = 0, no prev frames available
    const result = resolveOnionFrames(0, allFrames, {
      enabled: true,
      prevCount: 3, nextCount: 0,
      prevOpacity: 0.5, nextOpacity: 0.5,
      prevTint: [255, 0, 0], nextTint: [0, 0, 255],
    });
    expect(result).toHaveLength(0);
  });

  it('does not exceed the available next frames at the end', () => {
    const result = resolveOnionFrames(4, allFrames, {
      enabled: true,
      prevCount: 0, nextCount: 3,
      prevOpacity: 0.5, nextOpacity: 0.5,
      prevTint: [255, 0, 0], nextTint: [0, 0, 255],
    });
    expect(result).toHaveLength(0);
  });

  it('opacity decreases linearly with distance for multiple prev frames', () => {
    const result = resolveOnionFrames(3, allFrames, {
      enabled: true,
      prevCount: 2, nextCount: 0,
      prevOpacity: 1.0, nextOpacity: 0.5,
      prevTint: [255, 0, 0], nextTint: [0, 0, 255],
    });
    // result is sorted: further frame first
    // frame at distance 2 (index 1) has lower opacity than distance 1 (index 2)
    expect(result).toHaveLength(2);
    const opacities = result.map(f => f.opacity);
    expect(opacities[0]).toBeLessThan(opacities[1]);
  });
});

// ---------------------------------------------------------------------------
// frameSequenceFor
// ---------------------------------------------------------------------------

describe('frameSequenceFor', () => {
  it('returns all frame indices when no tag is given', () => {
    expect(frameSequenceFor(4, null)).toEqual([0, 1, 2, 3]);
  });

  it('returns the tag sequence when a tag is given', () => {
    const tag = makeTag(1, 3, 'reverse');
    expect(frameSequenceFor(5, tag)).toEqual(tagFrameSequence(tag));
  });
});
