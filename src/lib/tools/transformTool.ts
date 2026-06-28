import type { Command } from '$lib/contract';
import type { ToolHandler } from './types.js';

/**
 * Transform tool — flips / rotates / scales the active selection.
 *
 * Like the move and pan tools, the interactive scale-handle drag needs state the
 * tool handlers cannot see (the live selection mask, the pixel cache for the
 * lifted ghost, and the renderer for the source-clear preview), so the gesture
 * is performed by the shell's pointer router (App.svelte). Flip / rotate are
 * dispatched as one-shot commands from the TransformPanel and keyboard. This
 * handler is the null-object that keeps the tool registry uniform.
 */
export class TransformTool implements ToolHandler {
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
