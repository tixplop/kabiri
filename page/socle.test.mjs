// Test minimal : montre que les tests de la page sont trouvés et lancés comme modules JavaScript.
import assert from 'node:assert/strict';
import { test } from 'node:test';

test('socle : un test de page s’exécute comme module', () => {
  assert.ok(import.meta.url.endsWith('/page/socle.test.mjs'));
});
