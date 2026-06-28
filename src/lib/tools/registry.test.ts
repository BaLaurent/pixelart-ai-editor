import { describe, it, expect, beforeEach } from 'vitest';
import { ToolRegistry, TOOLS, TOOL_NAMES } from './registry.js';

describe('ToolRegistry', () => {
  let reg: ToolRegistry;

  beforeEach(() => {
    reg = new ToolRegistry();
  });

  it('starts with pencil as the active tool', () => {
    expect(reg.activeTool).toBe('pencil');
  });

  it('setActiveTool updates activeTool', () => {
    reg.setActiveTool('eraser');
    expect(reg.activeTool).toBe('eraser');
  });

  it('setActiveTool accepts every known tool name', () => {
    for (const name of TOOL_NAMES) {
      reg.setActiveTool(name);
      expect(reg.activeTool).toBe(name);
    }
  });

  it('exposes all registered tools via .tools', () => {
    expect(reg.tools).toHaveLength(TOOLS.length);
    // Every TOOL_NAME appears exactly once
    const exposed = reg.tools.map((t) => t.name);
    for (const name of TOOL_NAMES) {
      expect(exposed).toContain(name);
    }
  });

  it('isValidTool returns true for all TOOL_NAMES', () => {
    for (const name of TOOL_NAMES) {
      expect(reg.isValidTool(name)).toBe(true);
    }
  });

  it('isValidTool returns false for unknown strings', () => {
    expect(reg.isValidTool('unknown')).toBe(false);
    expect(reg.isValidTool('')).toBe(false);
    expect(reg.isValidTool('Pencil')).toBe(false); // case-sensitive
  });

  it('each tool meta has required fields', () => {
    for (const tool of reg.tools) {
      expect(tool.name).toBeTruthy();
      expect(tool.label).toBeTruthy();
      expect(tool.icon).toBeTruthy();
      expect(['draw', 'shape', 'select', 'fill', 'view']).toContain(tool.group);
    }
  });

  it('instances are independent (fresh state per instance)', () => {
    const a = new ToolRegistry();
    const b = new ToolRegistry();
    a.setActiveTool('eraser');
    expect(b.activeTool).toBe('pencil'); // b unaffected
  });
});
