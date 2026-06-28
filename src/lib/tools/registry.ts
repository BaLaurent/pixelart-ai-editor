export const TOOL_NAMES = [
  'pencil',
  'eraser',
  'bucket',
  'pipette',
  'line',
  'rect',
  'ellipse',
  'curve',
  'select_rect',
  'select_lasso',
  'select_wand',
  'move',
  'transform',
  'pan',
] as const;

export type ToolName = (typeof TOOL_NAMES)[number];

export interface ToolMeta {
  name: ToolName;
  label: string;
  /** Icon identifier: CSS class / SVG symbol id used by Toolbar. */
  icon: string;
  group: 'draw' | 'shape' | 'select' | 'fill' | 'view';
  shortcut?: string;
}

export const TOOLS: ToolMeta[] = [
  { name: 'pencil',       label: 'Pencil',      icon: 'tool-pencil',       group: 'draw',   shortcut: 'P' },
  { name: 'eraser',       label: 'Eraser',      icon: 'tool-eraser',       group: 'draw',   shortcut: 'E' },
  { name: 'bucket',       label: 'Fill Bucket', icon: 'tool-bucket',       group: 'fill',   shortcut: 'G' },
  { name: 'pipette',      label: 'Pipette',     icon: 'tool-pipette',      group: 'draw',   shortcut: 'I' },
  { name: 'line',         label: 'Line',        icon: 'tool-line',         group: 'shape',  shortcut: 'L' },
  { name: 'rect',         label: 'Rectangle',   icon: 'tool-rect',         group: 'shape',  shortcut: 'R' },
  { name: 'ellipse',      label: 'Ellipse',     icon: 'tool-ellipse',      group: 'shape',  shortcut: 'O' },
  { name: 'curve',        label: 'Curve',       icon: 'tool-curve',        group: 'shape',  shortcut: 'B' },
  { name: 'select_rect',  label: 'Rect Select', icon: 'tool-select-rect',  group: 'select', shortcut: 'M' },
  { name: 'select_lasso', label: 'Lasso',       icon: 'tool-select-lasso', group: 'select', shortcut: 'Q' },
  { name: 'select_wand',  label: 'Magic Wand',  icon: 'tool-select-wand',  group: 'select', shortcut: 'W' },
  { name: 'move',         label: 'Move',        icon: 'tool-move',         group: 'select', shortcut: 'V' },
  { name: 'transform',    label: 'Transform',   icon: 'tool-transform',    group: 'select', shortcut: 'T' },
  { name: 'pan',          label: 'Pan',         icon: 'tool-pan',          group: 'view',   shortcut: 'H' },
];

/**
 * Tool registry — tracks active-tool state.
 * Instantiate once per editor; create fresh instances in tests for isolation.
 */
export class ToolRegistry {
  #active: ToolName = 'pencil';

  get activeTool(): ToolName {
    return this.#active;
  }

  setActiveTool(name: ToolName): void {
    this.#active = name;
  }

  get tools(): readonly ToolMeta[] {
    return TOOLS;
  }

  isValidTool(name: string): name is ToolName {
    return (TOOL_NAMES as readonly string[]).includes(name);
  }
}
