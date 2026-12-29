import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: 'e2e',
  outputDir: '.test-data/playwright',
  timeout: 60_000,
  // Les tests d'un même fichier se répartissent aussi entre les workers (REQ-066).
  fullyParallel: true,
  // Chromium complet : la version allégée refuse les notifications (DEC-003).
  use: { channel: 'chromium', ignoreHTTPSErrors: true },
});
