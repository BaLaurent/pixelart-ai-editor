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
    height: var(--header-h, 27px);
    padding: 0 8px;
    background: linear-gradient(var(--header-bg-2, #3a3a42), var(--header-bg, #323239));
    border-bottom: 1px solid var(--border, #141417);
    flex-shrink: 0;
  }

  .transport-btn {
    width: 26px;
    height: 22px;
    background: var(--btn-bg, #36363d);
    border: 1px solid var(--border-soft, #3b3b44);
    border-radius: 3px;
    color: var(--text, #d2d2d7);
    cursor: pointer;
    font-size: 13px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: background 0.1s, border-color 0.1s, color 0.1s;
    padding: 0;
  }

  .transport-btn:hover { background: var(--btn-hover, #43434c); }

  .transport-btn.active {
    background: var(--accent-soft, #2f4d72);
    border-color: var(--accent, #5293d6);
    color: var(--focus-ring, #5b9dd9);
  }

  .speed-group {
    display: inline-flex;
    align-items: center;
    margin-left: auto;
  }

  .speed-select {
    background: var(--btn-bg, #36363d);
    color: var(--value-fg, #e2e2e6);
    border: 1px solid var(--border-soft, #3b3b44);
    border-radius: 3px;
    padding: 0 4px;
    font-size: 11px;
    font-family: var(--font-mono, monospace);
    cursor: pointer;
    height: 22px;
  }

  .speed-select:hover { background: var(--btn-hover, #43434c); }
</style>
