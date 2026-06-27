import type { Color } from '$lib/contract';

export const MAX_RECENTS = 16;

/**
 * Push a color to the front of the recents list.
 * - Normalizes both the new color and existing entries to lowercase before comparing
 *   (deduplication is case-insensitive).
 * - Removes any existing occurrence of the color before prepending.
 * - Caps the result at MAX_RECENTS entries.
 * - Returns a new array (pure — does not mutate the input).
 */
export function pushRecent(recents: Color[], color: Color): Color[] {
  const normalized = color.toLowerCase();
  return [normalized, ...recents.filter(c => c.toLowerCase() !== normalized)].slice(0, MAX_RECENTS);
}
