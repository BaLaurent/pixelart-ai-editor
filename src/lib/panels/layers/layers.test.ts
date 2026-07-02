/**
 * Unit tests for the layers panel pure logic.
 * Covers TASK-261 (CRUD commands), TASK-262 (opacity/blend/visibility/lock),
 * and TASK-263 (groups / merge / flatten).
 */

import { describe, it, expect } from 'vitest';
import type { LayerInfo, BlendMode } from '$lib/contract';
import {
  BLEND_MODES,
  BLEND_MODE_LABELS,
  sortedAsc,
  panelOrder,
  buildNewLayerCmd,
  buildDeleteLayerCmd,
  buildRenameLayerCmd,
  buildReorderLayerCmd,
  buildSetActiveLayerCmd,
  pctToOpacity,
  opacityToPct,
  buildSetOpacityCmd,
  buildSetBlendModeCmd,
  buildMergeLayerCmd,
  groupedPanelLayers,
  layerBelow,
  calcDropZOrder,
} from './layers.js';

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

function makeLayer(partial: Partial<LayerInfo> & { id: string; z_order: number }): LayerInfo {
  return {
    name: `Layer ${partial.z_order}`,
    opacity: 1,
    blend_mode: 'normal',
    visible: true,
    locked: false,
    group_id: null,
    ...partial,
  };
}

const L0 = makeLayer({ id: 'a', z_order: 0 });
const L1 = makeLayer({ id: 'b', z_order: 1 });
const L2 = makeLayer({ id: 'c', z_order: 2 });
const L3 = makeLayer({ id: 'd', z_order: 3 });

// ---------------------------------------------------------------------------
// TASK-261: Layer list + CRUD
// ---------------------------------------------------------------------------

describe('sortedAsc', () => {
  it('returns layers in ascending z_order (bottom to top)', () => {
    const sorted = sortedAsc([L2, L0, L3, L1]);
    expect(sorted.map((l) => l.z_order)).toEqual([0, 1, 2, 3]);
  });

  it('does not mutate the input array', () => {
    const input = [L2, L0];
    sortedAsc(input);
    expect(input[0]).toBe(L2);
  });
});

describe('panelOrder', () => {
  it('returns layers in descending z_order (top to bottom for panel)', () => {
    const ordered = panelOrder([L0, L2, L1]);
    expect(ordered.map((l) => l.z_order)).toEqual([2, 1, 0]);
  });
});

describe('buildNewLayerCmd', () => {
  it('emits type new_layer with no extra fields by default', () => {
    const cmd = buildNewLayerCmd();
    expect(cmd.type).toBe('new_layer');
    expect(cmd.name).toBeUndefined();
    expect(cmd.above).toBeUndefined();
  });

  it('includes name when provided', () => {
    const cmd = buildNewLayerCmd({ name: 'Background' });
    expect(cmd.name).toBe('Background');
  });

  it('includes above when provided', () => {
    const cmd = buildNewLayerCmd({ above: 3 });
    expect(cmd.above).toBe(3);
  });

  it('sets above to null to insert at top', () => {
    const cmd = buildNewLayerCmd({ above: null });
    expect(cmd.above).toBeNull();
  });
});

describe('buildDeleteLayerCmd', () => {
  it('emits type delete_layer with the layer z_order', () => {
    const cmd = buildDeleteLayerCmd('c');
    expect(cmd).toEqual({ type: 'delete_layer', layer_id: 'c' });
  });
});

describe('buildRenameLayerCmd', () => {
  it('emits type rename_layer with the layer id and new name', () => {
    const cmd = buildRenameLayerCmd('b', 'Foreground');
    expect(cmd).toEqual({ type: 'rename_layer', layer_id: 'b', name: 'Foreground' });
  });
});

describe('buildReorderLayerCmd', () => {
  it('emits type reorder_layer with layer id and new z_order', () => {
    const cmd = buildReorderLayerCmd('d', 0);
    expect(cmd).toEqual({ type: 'reorder_layer', layer_id: 'd', z_order: 0 });
  });

  it('carries the new z_order, not a delta', () => {
    const cmd = buildReorderLayerCmd('b', 3);
    expect(cmd.z_order).toBe(3);
    expect(cmd.layer_id).toBe('b');
  });
});

describe('buildSetActiveLayerCmd', () => {
  it('emits type set_active_layer with the layer id', () => {
    const cmd = buildSetActiveLayerCmd('c');
    expect(cmd).toEqual({ type: 'set_active_layer', layer_id: 'c' });
  });
});

describe('calcDropZOrder', () => {
  it('returns null when source equals target (no-op)', () => {
    expect(calcDropZOrder([L0, L1, L2], 1, 1)).toBeNull();
  });

  it('returns the target z_order for a valid move', () => {
    const result = calcDropZOrder([L0, L1, L2], 2, 0);
    expect(result).toBe(0);
  });
});

// ---------------------------------------------------------------------------
// TASK-262: Opacity / blend mode / visibility / lock
// ---------------------------------------------------------------------------

describe('pctToOpacity', () => {
  it('converts 100% → 1.0', () => expect(pctToOpacity(100)).toBeCloseTo(1.0));
  it('converts 0% → 0.0', () => expect(pctToOpacity(0)).toBeCloseTo(0.0));
  it('converts 50% → 0.5', () => expect(pctToOpacity(50)).toBeCloseTo(0.5));
  it('clamps above 100', () => expect(pctToOpacity(200)).toBeCloseTo(1.0));
  it('clamps below 0', () => expect(pctToOpacity(-10)).toBeCloseTo(0.0));
});

describe('opacityToPct', () => {
  it('converts 1.0 → 100', () => expect(opacityToPct(1.0)).toBe(100));
  it('converts 0.0 → 0', () => expect(opacityToPct(0.0)).toBe(0));
  it('converts 0.5 → 50', () => expect(opacityToPct(0.5)).toBe(50));
  it('rounds fractional values', () => expect(opacityToPct(0.333)).toBe(33));
  it('clamps above 1.0', () => expect(opacityToPct(1.5)).toBe(100));
  it('clamps below 0.0', () => expect(opacityToPct(-0.1)).toBe(0));
});

describe('pctToOpacity ↔ opacityToPct roundtrip', () => {
  it('is a roundtrip for multiples of 1%', () => {
    for (let pct = 0; pct <= 100; pct++) {
      expect(opacityToPct(pctToOpacity(pct))).toBe(pct);
    }
  });
});

describe('buildSetOpacityCmd', () => {
  it('emits type set_layer_opacity with correct layer and opacity', () => {
    const cmd = buildSetOpacityCmd('c', 75);
    expect(cmd.type).toBe('set_layer_opacity');
    expect(cmd.layer_id).toBe('c');
    expect(cmd.opacity).toBeCloseTo(0.75);
  });

  it('converts slider 0% → opacity 0.0', () => {
    expect(buildSetOpacityCmd('a', 0).opacity).toBeCloseTo(0.0);
  });

  it('converts slider 100% → opacity 1.0', () => {
    expect(buildSetOpacityCmd('a', 100).opacity).toBeCloseTo(1.0);
  });
});

describe('buildSetBlendModeCmd', () => {
  it('emits type set_blend_mode with correct layer and blend_mode', () => {
    const cmd = buildSetBlendModeCmd('b', 'multiply');
    expect(cmd).toEqual({ type: 'set_blend_mode', layer_id: 'b', blend_mode: 'multiply' });
  });

  it('covers every BlendMode value in BLEND_MODES', () => {
    const modes: BlendMode[] = ['normal', 'multiply', 'screen', 'overlay', 'add', 'subtract', 'darken', 'lighten'];
    for (const mode of modes) {
      const cmd = buildSetBlendModeCmd('a', mode);
      expect(cmd.blend_mode).toBe(mode);
    }
  });
});

describe('BLEND_MODES', () => {
  it('contains all 8 blend modes', () => {
    expect(BLEND_MODES).toHaveLength(8);
    expect(BLEND_MODES).toContain('normal');
    expect(BLEND_MODES).toContain('multiply');
    expect(BLEND_MODES).toContain('overlay');
  });

  it('every mode has a human label', () => {
    for (const mode of BLEND_MODES) {
      expect(BLEND_MODE_LABELS[mode]).toBeTruthy();
    }
  });
});

// ---------------------------------------------------------------------------
// TASK-263: Groups + merge
// ---------------------------------------------------------------------------

describe('buildMergeLayerCmd', () => {
  it('emits type merge_layer with the layer id', () => {
    const cmd = buildMergeLayerCmd('c');
    expect(cmd).toEqual({ type: 'merge_layer', layer_id: 'c' });
  });
});

describe('layerBelow', () => {
  it('returns the layer with z_order one below', () => {
    const below = layerBelow([L0, L1, L2], 2);
    expect(below?.z_order).toBe(1);
  });

  it('returns null for the bottommost layer', () => {
    expect(layerBelow([L0, L1, L2], 0)).toBeNull();
  });

  it('returns null when the z_order is not found', () => {
    expect(layerBelow([L0, L1], 99)).toBeNull();
  });
});

describe('groupedPanelLayers', () => {
  it('returns ungrouped layers as single-member sections', () => {
    const sections = groupedPanelLayers([L0, L1]);
    expect(sections).toHaveLength(2);
    for (const s of sections) {
      expect(s.group).toBeNull();
      expect(s.members).toHaveLength(1);
    }
  });

  it('orders sections by descending z_order (panel top-to-bottom)', () => {
    const sections = groupedPanelLayers([L0, L1, L2]);
    const zOrders = sections.flatMap((s) => s.members.map((m) => m.z_order));
    expect(zOrders).toEqual([2, 1, 0]);
  });

  it('groups children under their group-root layer', () => {
    const groupRoot = makeLayer({ id: 'g1', z_order: 3 });
    const child1 = makeLayer({ id: 'c1', z_order: 2, group_id: 'g1' });
    const child2 = makeLayer({ id: 'c2', z_order: 1, group_id: 'g1' });
    const lone = makeLayer({ id: 'lone', z_order: 0 });

    const sections = groupedPanelLayers([groupRoot, child1, child2, lone]);

    // Expect 2 sections: group and lone
    expect(sections).toHaveLength(2);

    const groupSection = sections.find((s) => s.group !== null);
    expect(groupSection?.group?.id).toBe('g1');
    expect(groupSection?.members).toHaveLength(2);
    expect(groupSection?.members.map((m) => m.id).sort()).toEqual(['c1', 'c2'].sort());

    const loneSection = sections.find((s) => s.group === null);
    expect(loneSection?.members[0].id).toBe('lone');
  });

  it('group members appear in descending z_order within their group', () => {
    const groupRoot = makeLayer({ id: 'g1', z_order: 10 });
    const child1 = makeLayer({ id: 'ch1', z_order: 5, group_id: 'g1' });
    const child2 = makeLayer({ id: 'ch2', z_order: 8, group_id: 'g1' });

    const sections = groupedPanelLayers([groupRoot, child1, child2]);
    const groupSection = sections.find((s) => s.group !== null)!;
    expect(groupSection.members.map((m) => m.z_order)).toEqual([8, 5]);
  });

  it('handles empty layers array', () => {
    expect(groupedPanelLayers([])).toHaveLength(0);
  });

  it('group opacity command uses group root z_order', () => {
    const groupRoot = makeLayer({ id: 'g1', z_order: 5 });
    const child = makeLayer({ id: 'c1', z_order: 2, group_id: 'g1' });

    const sections = groupedPanelLayers([groupRoot, child]);
    const root = sections[0].group!;
    // Opacity command targets the group root's id
    const cmd = buildSetOpacityCmd(root.id, 50);
    expect(cmd).toEqual({ type: 'set_layer_opacity', layer_id: 'g1', opacity: 0.5 });
  });

  it('group visibility uses the group root layer (via onVisibilityToggle with its z_order)', () => {
    // Contract gap: no CmdSetLayerVisible. Caller uses onVisibilityToggle(zOrder, visible).
    // A layer is only a group root when other layers reference it via group_id.
    const groupRoot = makeLayer({ id: 'g1', z_order: 4, visible: true });
    const child = makeLayer({ id: 'c1', z_order: 2, group_id: 'g1' });
    const sections = groupedPanelLayers([groupRoot, child]);
    const root = sections[0].group!;
    // Confirms the group root z_order is what FeShell would receive
    expect(root.z_order).toBe(4);
    expect(root.visible).toBe(true);
  });

  it('merge-down targets the correct layer id', () => {
    // merge_layer command on layer at z_order 2 merges it into z_order 1
    const cmd = buildMergeLayerCmd('c');
    expect(cmd).toEqual({ type: 'merge_layer', layer_id: 'c' });
    // layerBelow confirms z_order 1 is the merge target
    const below = layerBelow([L1, L2], 2);
    expect(below?.z_order).toBe(1);
  });
});
