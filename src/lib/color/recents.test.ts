import { describe, it, expect } from 'vitest';
import { pushRecent, MAX_RECENTS } from './recents';

describe('pushRecent', () => {
  it('adds a color to the front of an empty list', () => {
    expect(pushRecent([], '#ff0000ff')).toEqual(['#ff0000ff']);
  });

  it('prepends new color before existing entries', () => {
    const result = pushRecent(['#00ff00ff'], '#ff0000ff');
    expect(result[0]).toBe('#ff0000ff');
    expect(result[1]).toBe('#00ff00ff');
    expect(result).toHaveLength(2);
  });

  it('deduplicates: removes existing occurrence of the pushed color', () => {
    const result = pushRecent(['#ff0000ff', '#00ff00ff', '#0000ffff'], '#00ff00ff');
    expect(result).toEqual(['#00ff00ff', '#ff0000ff', '#0000ffff']);
  });

  it('deduplication is case-insensitive', () => {
    const result = pushRecent(['#ff0000ff', '#00ff00ff'], '#FF0000FF');
    expect(result).toHaveLength(2);
    // normalized to lowercase and moved to front
    expect(result[0]).toBe('#ff0000ff');
    expect(result[1]).toBe('#00ff00ff');
  });

  it('normalizes new color to lowercase', () => {
    expect(pushRecent([], '#AABBCCDD')[0]).toBe('#aabbccdd');
  });

  it('caps at MAX_RECENTS entries', () => {
    const full = Array.from({ length: MAX_RECENTS }, (_, i) =>
      `#${i.toString(16).padStart(6, '0')}ff`,
    );
    const result = pushRecent(full, '#ffffffff');
    expect(result).toHaveLength(MAX_RECENTS);
    expect(result[0]).toBe('#ffffffff');
  });

  it('does not mutate the original array', () => {
    const initial = ['#ff0000ff', '#00ff00ff'];
    const copy = [...initial];
    pushRecent(initial, '#0000ffff');
    expect(initial).toEqual(copy);
  });

  it('pushing duplicate when list is at max does not grow it', () => {
    const full = Array.from({ length: MAX_RECENTS }, (_, i) =>
      `#${i.toString(16).padStart(6, '0')}ff`,
    );
    const result = pushRecent(full, full[MAX_RECENTS - 1]);
    expect(result).toHaveLength(MAX_RECENTS);
  });
});
