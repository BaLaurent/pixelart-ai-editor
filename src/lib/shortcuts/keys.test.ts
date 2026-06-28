import { describe, it, expect } from 'vitest';
import { eventToKey, formatKey } from './keys.js';

function kd(init: KeyboardEventInit): KeyboardEvent {
  return new KeyboardEvent('keydown', init);
}

describe('eventToKey', () => {
  it('uppercases a lowercase letter', () => {
    expect(eventToKey(kd({ key: 'e' }))).toBe('E');
  });

  it('treats a capslock/shift uppercase letter the same as plain when no shift held', () => {
    expect(eventToKey(kd({ key: 'E' }))).toBe('E');
  });

  it('keeps the digit as-is', () => {
    expect(eventToKey(kd({ key: '3' }))).toBe('3');
  });

  it('prefixes modifiers in Ctrl, Alt, Shift order', () => {
    expect(eventToKey(kd({ key: 'k', ctrlKey: true, altKey: true, shiftKey: true }))).toBe('Ctrl+Alt+Shift+K');
  });

  it('distinguishes a shifted combo from the plain key', () => {
    expect(eventToKey(kd({ key: 'F', shiftKey: true }))).toBe('Shift+F');
    expect(eventToKey(kd({ key: 'f' }))).toBe('F');
  });

  it('returns empty string for a modifier-only press', () => {
    expect(eventToKey(kd({ key: 'Shift', shiftKey: true }))).toBe('');
    expect(eventToKey(kd({ key: 'Control', ctrlKey: true }))).toBe('');
  });

  it('keeps multi-char named keys verbatim', () => {
    expect(eventToKey(kd({ key: 'ArrowUp' }))).toBe('ArrowUp');
  });
});

describe('formatKey', () => {
  it('renders an empty binding as an em-dash', () => {
    expect(formatKey('')).toBe('—');
  });

  it('passes a real binding through', () => {
    expect(formatKey('Ctrl+K')).toBe('Ctrl+K');
  });
});
