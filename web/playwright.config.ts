import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: './tests',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
  webServer: {
    command: 'pnpm exec vite build && pnpm exec vite preview',
    url: 'http://localhost:4173',
    reuseExistingServer: false,
  },
  use: { baseURL: 'http://localhost:4173' },
});
