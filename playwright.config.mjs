import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: 'e2e',
  outputDir: '.test-data/playwright',
  timeout: 60_000,
  // Chromium complet : la version allégée refuse les notifications (DEC-003).
  use: { channel: 'chromium', ignoreHTTPSErrors: true },
});
