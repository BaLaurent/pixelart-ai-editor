import { describe, it, expect } from 'vitest';
import { SHORTCUT_ACTIONS, effectiveKey, buildKeyMap } from './actions.js';
import { TOOLS } from '$lib/tools/registry.js';

describe('SHORTCUT_ACTIONS registry', () => {
  it('includes one action per tool with the registry default key', () => {
    for (const tool of TOOLS) {
      const action = SHORTCUT_ACTIONS.find((a) => a.id === `tool.${tool.name}`);
      expect(action).toBeTruthy();
      expect(action!.defaultKey).toBe((tool.shortcut ?? '').toUpperCase());
    }
  });

  it('covers tool-option toggles and patterns', () => {
    expect(SHORTCUT_ACTIONS.find((a) => a.id === 'option.filled')).toBeTruthy();
    expect(SHORTCUT_ACTIONS.find((a) => a.id === 'pattern.dots')?.defaultKey).toBe('3');
  });

  it('has unique ids', () => {
    const ids = SHORTCUT_ACTIONS.map((a) => a.id);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it('has no colliding default keys', () => {
    const keys = SHORTCUT_ACTIONS.map((a) => a.defaultKey).filter((k) => k !== '');
    expect(new Set(keys).size).toBe(keys.length);
  });
});

describe('effectiveKey', () => {
  const fill = SHORTCUT_ACTIONS.find((a) => a.id === 'option.filled')!;

  it('uses the default when no override is present', () => {
    expect(effectiveKey(fill, {})).toBe('F');
  });

  it('uses a non-empty override to rebind', () => {
    expect(effectiveKey(fill, { 'option.filled': 'K' })).toBe('K');
  });

  it('treats an empty-string override as explicitly unbound', () => {
    expect(effectiveKey(fill, { 'option.filled': '' })).toBe('');
  });
});

describe('buildKeyMap', () => {
  it('maps effective keys back to action ids and skips unbound', () => {
    const map = buildKeyMap({ 'tool.eraser': 'X', 'option.dithering': '' });
    expect(map.get('X')).toBe('tool.eraser');     // override
    expect(map.get('E')).toBe(undefined);          // eraser default 'E' was overridden away
    expect(map.get('P')).toBe('tool.pencil');      // untouched default
    expect(map.get('D')).toBe(undefined);          // dithering explicitly unbound
  });
});
