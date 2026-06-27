/**
 * Animation playback state machine for the Drawkov renderer.
 *
 * Pure state functions are exported at the top for unit testing.
 * The `PlaybackController` class wraps them in a rAF loop and coalesces
 * repaints with the GL compositor.
 */

import type { FrameInfo, TagInfo, TagDirection } from '$lib/contract';

// ---------------------------------------------------------------------------
// Pure state helpers (unit-testable without DOM)
// ---------------------------------------------------------------------------

/**
 * Build the ordered sequence of frame *indices* for a tag, respecting its
 * direction.
 *
 * | direction  | example (from=0, to=3)        |
 * |------------|-------------------------------|
 * | forward    | [0, 1, 2, 3]                  |
 * | reverse    | [3, 2, 1, 0]                  |
 * | ping_pong  | [0, 1, 2, 3, 2, 1]  (Aseprite convention — endpoints not repeated) |
 */
export function tagFrameSequence(tag: TagInfo): number[] {
  const forward: number[] = [];
  for (let i = tag.from_frame; i <= tag.to_frame; i++) forward.push(i);

  switch (tag.direction as TagDirection) {
    case 'forward':
      return forward;
    case 'reverse':
      return [...forward].reverse();
    case 'ping_pong': {
      // bounce: [0,1,2,3,2,1]  — no endpoint duplication
      const back = forward.slice(1, forward.length - 1).reverse();
      return [...forward, ...back];
    }
  }
}

export interface PlaybackState {
  frames: FrameInfo[]; // all frames, indexed by FrameInfo.index
  activeTag: TagInfo | null; // null = play all frames
  /** Sequence of frame indices derived from frames/tag. */
  sequence: number[];
  /** Position within sequence[]. */
  seqPos: number;
  playing: boolean;
  loop: boolean;
  /** Speed multiplier applied to time delta (1 = real time). */
  speed: number;
  /** Accumulated time (ms) within the current frame. */
  accumulated: number;
  /** Direction flag for ping-pong within the sequence (redundant when
   *  sequence is pre-computed, kept for external introspection). */
  pingPongForward: boolean;
}

/** Build a fresh PlaybackState ready for use. */
export function makePlaybackState(
  frames: FrameInfo[],
  activeTag: TagInfo | null,
  startFrameIndex: number,
): PlaybackState {
  const sequence =
    activeTag !== null
      ? tagFrameSequence(activeTag)
      : frames.map((f) => f.index);

  const seqPos = Math.max(0, sequence.indexOf(startFrameIndex));
  return {
    frames,
    activeTag,
    sequence,
    seqPos,
    playing: false,
    loop: true,
    speed: 1,
    accumulated: 0,
    pingPongForward: true,
  };
}

/** Duration (ms) of the frame at sequence position pos. */
function frameDurationAt(state: PlaybackState, pos: number): number {
  const idx = state.sequence[pos];
  return state.frames[idx]?.duration_ms ?? 100;
}

export interface AdvanceResult {
  newSeqPos: number;
  accumulated: number;
  /** True if the rAF loop should stop (non-looping playback reached the end). */
  reachedEnd: boolean;
}

/**
 * Advance playback by `deltaMs` wall-clock milliseconds (pre-multiplied by
 * speed by the caller).
 *
 * The function never mutates `state`; it returns a new result record.
 * The rAF controller owns mutation.
 */
export function advancePlayback(state: PlaybackState, deltaMs: number): AdvanceResult {
  if (!state.playing || state.sequence.length === 0) {
    return { newSeqPos: state.seqPos, accumulated: state.accumulated, reachedEnd: false };
  }

  let acc = state.accumulated + deltaMs;
  let pos = state.seqPos;
  let reachedEnd = false;

  while (acc >= frameDurationAt(state, pos)) {
    acc -= frameDurationAt(state, pos);
    const next = pos + 1;

    if (next >= state.sequence.length) {
      if (state.loop) {
        pos = 0;
      } else {
        pos = state.sequence.length - 1;
        acc = 0;
        reachedEnd = true;
        break;
      }
    } else {
      pos = next;
    }
  }

  return { newSeqPos: pos, accumulated: acc, reachedEnd };
}

// ---------------------------------------------------------------------------
// PlaybackController — rAF integration
// ---------------------------------------------------------------------------

export interface PlaybackCallbacks {
  /** Called whenever the active frame index changes. */
  onFrameChange: (frameIndex: number) => void;
  /** Called each tick so the renderer can coalesce the repaint. */
  onRepaint: () => void;
}

/**
 * Drives the rAF loop, owns PlaybackState, and fires callbacks on frame
 * transitions.
 *
 * Designed so the `Renderer` holds exactly one `PlaybackController` and
 * forwards `play/pause/setLoop/setSpeed` calls to it.
 */
export class PlaybackController {
  private state: PlaybackState = makePlaybackState([], null, 0);
  private rafId = 0;
  private lastTs = 0;

  /**
   * Optional external callback fired alongside `cbs.onFrameChange`.
   * Set by the Renderer to forward frame changes to FeShell.
   */
  onExternalFrameChange: ((frameIndex: number) => void) | null = null;

  constructor(private readonly cbs: PlaybackCallbacks) {}

  // ---- public API -------------------------------------------------------

  play(
    frames: FrameInfo[],
    activeTag: TagInfo | null,
    startFrameIndex: number,
  ): void {
    const prev = this.state;
    this.state = {
      ...makePlaybackState(frames, activeTag, startFrameIndex),
      playing: true,
      loop: prev.loop,
      speed: prev.speed,
    };
    this.startLoop();
  }

  pause(): void {
    this.state = { ...this.state, playing: false };
    this.stopLoop();
  }

  setLoop(loop: boolean): void {
    this.state = { ...this.state, loop };
  }

  setSpeed(speed: number): void {
    this.state = { ...this.state, speed: Math.max(0.1, speed) };
  }

  /** Current frame index (FrameInfo.index value). */
  get currentFrame(): number {
    return this.state.sequence[this.state.seqPos] ?? 0;
  }

  get playing(): boolean {
    return this.state.playing;
  }

  dispose(): void {
    this.stopLoop();
  }

  // ---- rAF loop ---------------------------------------------------------

  private tick = (ts: number): void => {
    const deltaMs = ts - this.lastTs;
    this.lastTs = ts;

    const result = advancePlayback(this.state, deltaMs * this.state.speed);

    const prevFrame = this.currentFrame;
    this.state = {
      ...this.state,
      seqPos: result.newSeqPos,
      accumulated: result.accumulated,
    };

    if (result.reachedEnd) {
      this.state = { ...this.state, playing: false };
    }

    if (this.currentFrame !== prevFrame) {
      this.cbs.onFrameChange(this.currentFrame);
      this.onExternalFrameChange?.(this.currentFrame);
    }

    this.cbs.onRepaint();

    if (this.state.playing) {
      this.rafId = requestAnimationFrame(this.tick);
    } else {
      this.rafId = 0;
    }
  };

  private startLoop(): void {
    if (this.rafId !== 0) return;
    this.lastTs = performance.now();
    this.rafId = requestAnimationFrame(this.tick);
  }

  private stopLoop(): void {
    if (this.rafId !== 0) {
      cancelAnimationFrame(this.rafId);
      this.rafId = 0;
    }
  }
}
