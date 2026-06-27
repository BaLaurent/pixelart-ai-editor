/**
 * Vitest configuration.
 *
 * Extends the main vite.config.ts and adds `resolve.conditions: ['browser']`
 * so that Svelte 5 components resolve to their client-side implementation
 * (not the SSR server build) when running in the jsdom test environment.
 */
import { defineConfig, mergeConfig } from 'vitest/config';
import viteConfig from './vite.config';

export default mergeConfig(
  viteConfig,
  defineConfig({
    resolve: {
      conditions: ['browser'],
    },
  }),
);
