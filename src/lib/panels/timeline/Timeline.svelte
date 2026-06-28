<script lang="ts">
  /**
   * Animation timeline panel.
   *
   * Props (all required unless noted):
   *   frames         FrameInfo[]       — ordered frame list from the engine
   *   tags           TagInfo[]         — tag list from the engine
   *   activeFrame    number            — currently selected frame index
   *   onionSettings  OnionSettings     — current onion-skin settings
   *   activeLayer    number?           — currently active layer (default 0); used for LinkCel
   *   onCommand      (cmd) => void     — route to IPC; called for all engine mutations
   *   onPlayback     (intent) => void  — route to fe-render's playback engine
   *   onOnionChange  (settings) => void — called with full OnionSettings on every change;
   *                                       FeShell forwards this to fe-render and persists it
   *
   * Contract gaps (reported, not worked around):
   *   • No CmdReorderFrame in model.ts — drag-reorder UI omitted until contract is extended.
   *   • FrameInfo.linked_frames is absent — linked-cel state is tracked locally (best-effort)
   *     and resets on full re-render. fe-render should expose linked cel info in a future
   *     contract revision.
   *   • CmdAddFrameTag has no `loop` field — loop checkbox omitted; ping_pong covers cyclical
   *     playback intent.
   */

  import type { FrameInfo, TagInfo, Command, TagDirection } from '$lib/contract';
  import type { OnionSettings, PlaybackIntent } from './types.js';
  import FrameCell from './FrameCell.svelte';
  import PlaybackControls from './PlaybackControls.svelte';
  import TagEditor from './TagEditor.svelte';
  import OnionControls from './OnionControls.svelte';
  import {
    cmdAddFrame,
    cmdDeleteFrame,
    cmdDuplicateFrame,
    cmdSetActiveFrame,
    cmdSetFrameDuration,
    cmdSetOnionSkin,
    cmdAddFrameTag,
    cmdLinkCel,
    tagsForFrame,
    buildPlaybackIntent,
  } from './timeline.js';

  interface Props {
    frames: FrameInfo[];
    tags: TagInfo[];
    activeFrame: number;
    onionSettings: OnionSettings;
    activeLayer?: number;
    onCommand: (cmd: Command) => void;
    onPlayback: (intent: PlaybackIntent) => void;
    onOnionChange: (settings: OnionSettings) => void;
  }

  let {
    frames,
    tags,
    activeFrame,
    onionSettings,
    activeLayer = 0,
    onCommand,
    onPlayback,
    onOnionChange,
  }: Props = $props();

  // --- Local playback state --------------------------------------------------
  let isPlaying = $state(false);
  let loop = $state(false);
  let speed = $state(1.0);

  // --- Linked-cel tracking (local best-effort until contract exposes it) -----
  // Key: `${frameIndex}_${layerIndex}` — presence means that cel is linked.
  let linkedKeys = $state<ReadonlySet<string>>(new Set());

  function markLinked(frameIndex: number, layerIndex: number) {
    const k = `${frameIndex}_${layerIndex}`;
    if (!linkedKeys.has(k)) {
      linkedKeys = new Set([...linkedKeys, k]);
    }
  }

  function isFrameLinked(frameIndex: number): boolean {
    for (const k of linkedKeys) {
      if (k.startsWith(`${frameIndex}_`)) return true;
    }
    return false;
  }

  // --- Frame actions ---------------------------------------------------------

  function handleSelect(index: number) {
    onCommand(cmdSetActiveFrame(index));
  }

  function handleAddAfter(index: number) {
    onCommand(cmdAddFrame(index));
  }

  function handleDelete(index: number) {
    onCommand(cmdDeleteFrame(index));
  }

  function handleDuplicate(index: number) {
    onCommand(cmdDuplicateFrame(index));
  }

  function handleDurationChange(index: number, ms: number) {
    onCommand(cmdSetFrameDuration(index, ms));
  }

  function handleLinkCel(frameIndex: number) {
    if (frames.length < 2) return;
    // Link to the previous frame (or next if this is frame 0).
    const linkedFrame = frameIndex > 0 ? frameIndex - 1 : frameIndex + 1;
    markLinked(frameIndex, activeLayer);
    onCommand(cmdLinkCel(frameIndex, activeLayer, linkedFrame));
  }

  function handleAddFirst() {
    onCommand(cmdAddFrame(null));
  }

  // --- Playback transport ----------------------------------------------------

  function handlePlay() {
    isPlaying = true;
    onPlayback(buildPlaybackIntent('play', loop, speed));
  }

  function handlePause() {
    isPlaying = false;
    onPlayback(buildPlaybackIntent('pause', loop, speed));
  }

  function handleStop() {
    isPlaying = false;
    onPlayback(buildPlaybackIntent('stop', loop, speed));
  }

  function handleLoopToggle() {
    loop = !loop;
    // Re-emit so fe-render can pick up the new loop flag mid-playback.
    if (isPlaying) onPlayback(buildPlaybackIntent('play', loop, speed));
  }

  function handleSpeedChange(newSpeed: number) {
    speed = newSpeed;
    if (isPlaying) onPlayback(buildPlaybackIntent('play', loop, speed));
  }

  // --- Onion skin ------------------------------------------------------------

  function handleOnionChange(settings: OnionSettings) {
    // 1. Persist to the engine (enabled / prev / next, no opacity).
    onCommand(cmdSetOnionSkin(settings));
    // 2. Propagate full settings (incl. opacity) to FeShell → fe-render.
    onOnionChange(settings);
  }

  // --- Tags ------------------------------------------------------------------

  function handleAddTag(
    name: string,
    from_frame: number,
    to_frame: number,
    direction: TagDirection,
  ) {
    onCommand(cmdAddFrameTag(name, from_frame, to_frame, direction));
  }
</script>

<div class="timeline" role="region" aria-label="Animation timeline">
  <PlaybackControls
    {isPlaying}
    {loop}
    {speed}
    onPlay={handlePlay}
    onPause={handlePause}
    onStop={handleStop}
    onLoopToggle={handleLoopToggle}
    onSpeedChange={handleSpeedChange}
  />

  <!-- Scrollable horizontal frame strip -->
  <div class="strip-wrapper">
    <div
      class="frame-strip"
      role="listbox"
      aria-label="Animation frames"
      aria-orientation="horizontal"
    >
      {#if frames.length === 0}
        <div class="empty-strip">
          <button class="add-first-btn" onclick={handleAddFirst} aria-label="Add first frame">
            + Add frame
          </button>
        </div>
      {:else}
        {#each frames as frame (frame.id)}
          <FrameCell
            {frame}
            isActive={frame.index === activeFrame}
            isLinked={isFrameLinked(frame.index)}
            tags={tagsForFrame(tags, frame.index)}
            onSelect={() => handleSelect(frame.index)}
            onDelete={() => handleDelete(frame.index)}
            onDuplicate={() => handleDuplicate(frame.index)}
            onAddAfter={() => handleAddAfter(frame.index)}
            onDurationChange={(ms) => handleDurationChange(frame.index, ms)}
            onLinkCel={() => handleLinkCel(frame.index)}
          />
        {/each}
      {/if}
    </div>
  </div>

  <!-- Tags + onion skin side-by-side -->
  <div class="bottom-bar">
    <TagEditor {tags} frameCount={frames.length} onAddTag={handleAddTag} />
    <OnionControls settings={onionSettings} onChange={handleOnionChange} />
  </div>
</div>

<style>
  .timeline {
    display: flex;
    flex-direction: column;
    background: var(--panel-bg, #26262b);
    color: var(--text, #d2d2d7);
    font-family: var(--font-ui, system-ui, sans-serif);
    border-top: 1px solid var(--border, #141417);
    overflow: hidden;
    min-width: 320px;
  }

  /* Recessed horizontal frame strip — sits darker than the panel face. */
  .strip-wrapper {
    overflow-x: auto;
    overflow-y: hidden;
    border-top: 1px solid var(--border, #141417);
    border-bottom: 1px solid var(--border, #141417);
    background: var(--bg-app, #1c1c1f);
    flex-shrink: 0;
  }

  .frame-strip {
    display: flex;
    flex-direction: row;
    align-items: stretch;
    padding: 5px 6px;
    gap: 4px;
    min-height: 96px;
  }

  .empty-strip {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px 24px;
    width: 100%;
  }

  .add-first-btn {
    background: var(--btn-bg, #36363d);
    border: 1px dashed var(--border-soft, #3b3b44);
    color: var(--text-muted, #8a8a93);
    border-radius: 3px;
    padding: 6px 14px;
    font-size: 12px;
    font-family: var(--font-ui, system-ui, sans-serif);
    cursor: pointer;
    transition: border-color 0.1s, color 0.1s, background 0.1s;
  }

  .add-first-btn:hover {
    border-color: var(--accent, #5293d6);
    color: var(--text, #d2d2d7);
    background: var(--btn-hover, #43434c);
  }

  /* Tidy footer holding tags + onion controls. */
  .bottom-bar {
    display: flex;
    flex-direction: row;
    align-items: stretch;
    flex-shrink: 0;
    background: var(--panel-bg, #26262b);
  }
</style>
