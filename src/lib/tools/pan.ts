import type { Command } from '$lib/contract';
import type { ToolHandler } from './types.js';

/**
 * Pan tool — drags the viewport instead of editing pixels.
 *
 * Panning mutates the view transform (panX/panY), which tool handlers cannot
 * touch: they only receive a read-only ViewState and communicate by returning
 * Commands. So the actual drag-to-pan is performed by the shell's pointer
 * router (App.svelte), and this handler is the null-object that keeps the tool
 * registry uniform — it emits no commands and holds no gesture state.
 */
export class PanTool implements ToolHandler {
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
