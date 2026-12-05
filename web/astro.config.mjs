import { defineConfig } from 'astro/config';

// The logo lives in ../assets (shared with the app build), outside this folder.
export default defineConfig({
  vite: { server: { fs: { allow: ['..'] } } },
});
