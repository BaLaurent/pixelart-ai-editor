import type { Command } from '$lib/contract';
import type { PointerEventData, ToolCtx, ToolHandler } from './types.js';
import { mapPointerToCoord } from './viewMapping.js';

/**
 * Fill bucket tool (4-connectivity flood fill intent).
 *
 * Emits a single fill_bucket command on pointer down.
 * The actual flood fill is performed by the backend engine (F-02 / M-03).
 * No drag state — pointer move and up are no-ops.
 */
export class BucketTool implements ToolHandler {
  onPointerDown(ev: PointerEventData, ctx: ToolCtx): Command[] {
    const at = mapPointerToCoord(ev.clientX, ev.clientY, ctx.view);
    if (!at) return [];
    return [{ type: 'fill_bucket', layer_id: ctx.layer_id ?? null, layer_name: null, at, color: ctx.color }];
  }

  onPointerMove(_ev: PointerEventData, _ctx: ToolCtx): Command[] {
    return [];
  }

  onPointerUp(_ev: PointerEventData, _ctx: ToolCtx): Command[] {
    return [];
  }

  cancel(): void {}
}
