import { expect, test } from '@playwright/test';

test('socle : Chromium complet ouvre la page de référence', async ({ page }) => {
  await page.goto(new URL('./reference/projet.html', import.meta.url).href);
  await expect(page).toHaveTitle('Projet · Kanban');
});
