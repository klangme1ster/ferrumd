import { defineConfig } from 'vitest/config';

export default defineConfig({
  root: 'packages/app',
  server: { port: 5173, strictPort: true },
  preview: { port: 4173, strictPort: true },
  build: { outDir: '../../dist', target: 'es2022' },
  test: {
    dir: new URL('./packages', import.meta.url).pathname,
    include: ['*/src/**/*.test.ts'],
  },
});
