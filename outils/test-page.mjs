// Lance les tests de la page (page/**/*.test.mjs) avec node --test ; réussit s'il n'y en a aucun.
import { spawnSync } from 'node:child_process';
import { globSync, mkdirSync } from 'node:fs';

const fichiers = globSync('page/**/*.test.mjs');
if (fichiers.length === 0) {
  console.log('Aucun test de page.');
  process.exit(0);
}

mkdirSync('.test-data/junit', { recursive: true });
const { status } = spawnSync(
  process.execPath,
  [
    '--test',
    '--test-timeout=10000',
    '--test-concurrency=2',
    '--test-reporter=dot',
    '--test-reporter-destination=stdout',
    '--test-reporter=junit',
    '--test-reporter-destination=.test-data/junit/page.xml',
    ...fichiers,
  ],
  { stdio: 'inherit' },
);
process.exit(status ?? 1);
