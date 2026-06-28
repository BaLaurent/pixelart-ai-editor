import type { Command } from '$lib/contract';
import type { ToolHandler } from './types.js';

/**
 * Move tool — drags the active selection (content + mask) instead of editing
 * pixels.
 *
 * Like the pan tool, the actual drag math needs state the tool handlers cannot
 * see (the live selection mask, the pixel cache for the lift ghost, and the
 * renderer for the source-clear preview). So the gesture is performed by the
 * shell's pointer router (App.svelte), and this handler is the null-object that
 * keeps the tool registry uniform — it emits no commands and holds no state.
 */
export class MoveTool implements ToolHandler {
  onPointerDown(): Command[] {
    return [];
  }

  onPointerMove(): Command[] {
    return [];
  }

  onPointerUp(): Command[] {
    return [];
  }

  cancel(): void {
    /* no gesture state to clear */
  }
}
