/**
 * Shared types for the animation timeline panel.
 * These are not part of the frozen contract — they are UI-layer contracts
 * between Timeline, FeShell, and fe-render.
 */

/**
 * Onion-skin display settings.
 *
 * - `enabled`, `prevFrames`, `nextFrames` → map to `CmdSetOnionSkin` for engine persistence.
 * - `opacity` → local visual setting fed to fe-render only; NOT sent to the engine
 *   (CmdSetOnionSkin has no opacity field).
 *
 * FeShell should maintain this as its own state, pass it to both Timeline (as prop)
 * and fe-render (as prop), and update it whenever Timeline calls `onOnionChange`.
 */
export interface OnionSettings {
  /** Whether onion skin is active. */
  enabled: boolean;
  /** Number of preceding frames to ghost. Range: 0–8. */
  prevFrames: number;
  /** Number of following frames to ghost. Range: 0–8. */
  nextFrames: number;
  /**
   * Composite opacity for ghost frames. Range: 0.0–1.0.
   * Purely visual; fe-render reads this; the engine ignores it.
   */
  opacity: number;
}

/** Playback transport action. */
export type PlaybackAction = 'play' | 'pause' | 'stop';

/**
 * Playback intent emitted by Timeline's transport controls via `onPlayback`.
 * fe-render's playback engine consumes this; FeShell forwards it verbatim.
 *
 * Every intent carries the FULL current state (action + loop + speed) so
 * fe-render can react to any combination without holding stale local copies.
 */
export interface PlaybackIntent {
  /** What the transport should do. */
  action: PlaybackAction;
  /** Whether to loop at the end of the animation. */
  loop: boolean;
  /**
   * Playback speed multiplier applied to each frame's `duration_ms`.
   * Supported values: 0.25 | 0.5 | 1.0 | 2.0 | 4.0
   */
  speed: number;
}
