<script lang="ts">
  /**
   * Stateless playback transport bar.
   * All state lives in Timeline.svelte; this component only displays props
   * and fires callbacks.
   */

  interface Props {
    isPlaying: boolean;
    loop: boolean;
    /** Current speed multiplier — one of SPEEDS. */
    speed: number;
    onPlay: () => void;
    onPause: () => void;
    onStop: () => void;
    onLoopToggle: () => void;
    onSpeedChange: (speed: number) => void;
  }

  let { isPlaying, loop, speed, onPlay, onPause, onStop, onLoopToggle, onSpeedChange }: Props =
    $props();

  const SPEEDS = [0.25, 0.5, 1.0, 2.0, 4.0] as const;

  function handleSpeedChange(e: Event) {
    onSpeedChange(Number((e.target as HTMLSelectElement).value));
  }
</script>

<div class="playback-controls" role="toolbar" aria-label="Playback controls">
  <button
    class="transport-btn"
    onclick={onStop}
    title="Stop"
    aria-label="Stop"
    aria-disabled={!isPlaying}
  >⏹</button>

  {#if isPlaying}
    <button
      class="transport-btn active"
      onclick={onPause}
      title="Pause"
      aria-label="Pause"
    >⏸</button>
  {:else}
    <button
      class="transport-btn"
      onclick={onPlay}
      title="Play"
      aria-label="Play"
    >▶</button>
  {/if}

  <button
    class="transport-btn"
    class:active={loop}
    onclick={onLoopToggle}
    title="Loop"
    aria-label="Loop"
    aria-pressed={loop}
  >⟳</button>

  <div class="speed-group" role="group" aria-label="Playback speed">
    <select
      class="speed-select"
      value={speed}
      onchange={handleSpeedChange}
      aria-label="Speed"
    >
      {#each SPEEDS as s}
        <option value={s}>{s}×</option>
      {/each}
    </select>
  </div>
</div>

<style>
  .playback-controls {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 4px 8px;
    background: #1e1e1e;
    border-bottom: 1px solid #333;
    flex-shrink: 0;
  }

  .transport-btn {
    width: 28px;
    height: 28px;
    background: #2e2e2e;
    border: 1px solid #444;
    border-radius: 3px;
    color: #ccc;
    cursor: pointer;
    font-size: 13px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: background 0.1s;
    padding: 0;
  }

  .transport-btn:hover { background: #3e3e3e; }

  .transport-btn.active {
    background: #1a3450;
    border-color: #4a90d9;
    color: #7ab8f5;
  }

  .speed-select {
    background: #2e2e2e;
    color: #ccc;
    border: 1px solid #444;
    border-radius: 3px;
    padding: 2px 4px;
    font-size: 12px;
    cursor: pointer;
    height: 28px;
  }

  .speed-select:hover { background: #3e3e3e; }
</style>
