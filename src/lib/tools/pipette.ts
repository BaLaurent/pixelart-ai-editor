import type { Command } from '$lib/contract';
import type { PointerEventData, ToolCtx, ToolHandler } from './types.js';
import { mapPointerToCoord } from './viewMapping.js';

/**
 * Pipette / color-picker tool.
 *
 * On pointer down, fires ctx.onPickColor(coord) with the canvas coordinate.
 * FeShell is responsible for resolving the actual pixel color (via get_pixels IPC
 * or from FeRender's composited pixel buffer) and updating the active color state.
 *
 * Emits no Commands — this is a pure UI intent, not a document mutation.
 * No drag state.
 */
export class PipetteTool implements ToolHandler {
  onPointerDown(ev: PointerEventData, ctx: ToolCtx): Command[] {
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!at) return [];
    ctx.onPickColor?.(at);
    return [];
  }

  onPointerMove(_ev: PointerEventData, _ctx: ToolCtx): Command[] {
    return [];
  }

  onPointerUp(_ev: PointerEventData, _ctx: ToolCtx): Command[] {
    return [];
  }

  cancel(): void {}
}
