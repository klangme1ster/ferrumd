// Vitest config for the golden exporter. Copied into the temporary upstream checkout
// as packages/muya/test/golden/golden.config.ts by `xtask golden refresh`.
import { defineConfig } from 'vitest/config';

export default defineConfig({
    test: {
        include: ['test/golden/**/*.spec.ts'],
        environment: 'happy-dom',
        testTimeout: 600000,
    },
});
