import { test, expect } from '@playwright/test';

test('shows core version', async ({ page }) => {
  await page.goto('/');
  const el = page.locator('#core-version');
  await expect(el).toContainText('TBD-Editor 0.1.0');
});
