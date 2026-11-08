import { coreVersion } from '@tbd/editor';
import { versionLabel } from './label';

async function main(): Promise<void> {
  const el = document.getElementById('core-version');
  if (!el) return;

  try {
    const v = await coreVersion();
    el.textContent = versionLabel(v);
  } catch (err: unknown) {
    const message = err instanceof Error ? err.message : String(err);
    el.textContent = `error: ${message}`;
  }
}

main();
