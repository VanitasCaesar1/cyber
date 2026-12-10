// Two builds (docs/designs/landing.md): the client, one classic script
// (landing.js, IIFE, loaded in <head>) and one stylesheet (landing.css),
// written beside landing.html in docs/site; and the server render, used once
// by scripts/prerender.mjs to write landing.html with the whole page in it.
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { fileURLToPath } from 'node:url';

const site = fileURLToPath(new URL('../..', import.meta.url));

export default defineConfig(({ isSsrBuild }) => ({
  plugins: [react()],
  define: { 'process.env.NODE_ENV': JSON.stringify('production') },
  build: isSsrBuild
    ? { outDir: '.ssr', emptyOutDir: true, minify: false }
    : {
        outDir: site,
        emptyOutDir: false,
        copyPublicDir: false,
        minify: true,
        cssMinify: false,
        lib: { entry: 'src/main.tsx', name: 'CyberLanding', formats: ['iife'], fileName: () => 'landing.js', cssFileName: 'landing' },
      },
}));
