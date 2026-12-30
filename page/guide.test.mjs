// REQ-034 : le guide nomme les onglets, boutons et réglages comme la page.
import assert from 'node:assert/strict';
import { globSync, readFileSync } from 'node:fs';
import { test } from 'node:test';

// Le source sans ses commentaires de ligne, espaces insécables et apostrophes échappées normalisées.
const lire = (fichier) =>
  readFileSync(new URL(fichier, import.meta.url), 'utf8')
    .replace(/^\s*\/\/.*$/gm, '')
    .replace(/\\u00a0|&nbsp;|\u00a0|\u202f/g, ' ')
    .replaceAll("\\'", "'");
// Absents de la page mot pour mot : un choix posé par l'atelier, le titre d'un ticket, un nombre
// calculé.
const AILLEURS = ['Approuver', 'Préparer le projet', 'Créer les 3 tickets', 'Attend #41'];

test('REQ034_AC31 : le guide nomme chaque onglet, et chaque nom cité est celui de la page', () => {
  const guide = lire('vues/guide.js');

  const onglets = [...lire('composants.js').matchAll(/\['[^']*', '#\/[^']*', '([^']+)'\]/g)].map(
    ([, nom]) => nom,
  );
  assert.equal(onglets.length, 10, onglets.join());
  const absents = onglets.filter(
    (nom) => !guide.includes(`« ${nom} »`) && !guide.includes(`gras('${nom}.')`),
  );
  assert.deepEqual(absents, [], 'onglets que le guide ne nomme pas');

  const page = globSync('**/*.{js,html}', {
    cwd: new URL('.', import.meta.url),
  })
    .filter((fichier) => fichier.replaceAll('\\', '/') !== 'vues/guide.js')
    .map(lire)
    .join('\n');
  const cites = [...guide.matchAll(/« ([^«»]+) »/g)].map(([, nom]) => nom);
  assert.ok(cites.includes('Lire le journal'), cites.join());
  const inconnus = cites.filter((nom) => !AILLEURS.includes(nom) && !page.includes(nom));
  assert.deepEqual(inconnus, [], 'noms cités que la page ne porte pas');
});
