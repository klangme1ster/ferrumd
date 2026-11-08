import init, { version } from '../pkg/tbd_core_wasm.js';

let initPromise: Promise<unknown> | undefined;

export async function coreVersion(): Promise<string> {
  if (!initPromise) {
    initPromise = init();
  }
  await initPromise;
  return version();
}
