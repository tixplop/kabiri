import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { afterEach, test } from 'node:test';
import { coutDe, lireCommandes, sommeDesCouts } from './commandes.js';
import {
  ecrireTaux,
  enEuros,
  eurosPourUnDollar,
  montant,
  prix,
  reglerLeTaux,
  tauxUtilise,
  total,
} from './format.js';

const TAUX = { valeur: 0.9, date: '2026-12-31' };
afterEach(() => reglerLeTaux());

const page = new URL('./', import.meta.url);
const sources = () =>
  readdirSync(page, { recursive: true })
    .filter((f) => f.endsWith('.js') && !f.endsWith('.test.mjs'))
    .map((f) => [f, readFileSync(new URL(f, page), 'utf8')]);

test('REQ106_AC2 : le coût en dollars, multiplié par le taux utilisé, puis arrondi', () => {
  reglerLeTaux(TAUX);
  assert.equal(montant(8.8794), '7,99\u00a0€');
  assert.equal(total(8.8794), '7,99\u00a0€');
  assert.equal(enEuros(10), 9);
});

test('REQ106_AC3 : les seuils se jugent après la conversion', () => {
  reglerLeTaux(TAUX);
  assert.equal(montant(0), '0,00\u00a0€');
  // Plus d'un centime en dollars, moins en euros.
  assert.equal(montant(0.0105), '< 0,01\u00a0€');
  assert.equal(montant(0.012), '0,01\u00a0€');
  // Mille dollars ne font pas mille euros.
  assert.equal(total(1100), '990,00\u00a0€');
  assert.equal(total(1111.2), '1\u202f000\u00a0€');
  assert.equal(montant(1111.2), '1\u202f000,08\u00a0€');
});

test('REQ106_AC4 : les coûts restent en dollars, convertis à un seul endroit, sans réseau', () => {
  reglerLeTaux(TAUX);
  const agents = [{ usd: 2, sans_tarif: 0 }];
  const [lue] = lireCommandes(
    `demande(${JSON.stringify({ debut: 'd', fin: 'f', commande: 'build', agents })});`,
  );
  assert.equal(lue.usd, 2);
  assert.equal(montant(lue.usd), '1,80\u00a0€');
  for (const [fichier, texte] of sources()) {
    if (fichier === 'format.js') assert.doesNotMatch(texte, /fetch\(|XMLHttpRequest|WebSocket/);
    else assert.doesNotMatch(texte, /€|\.valeur \*|\* *taux/, fichier);
  }
});

test('REQ106_AC5 : un coût avec des appels sans tarif garde son « + », sommes comprises', () => {
  reglerLeTaux(TAUX);
  const complet = coutDe([{ usd: 1, sans_tarif: 0 }]);
  const partiel = coutDe([{ usd: 1, sans_tarif: 0 }, { usd: 2, sans_tarif: 3 }]);
  assert.deepEqual(partiel, { usd: 3, sans: 3 });
  assert.equal(prix(complet), '0,90\u00a0€');
  assert.equal(prix(partiel), '2,70\u00a0€ +');
  assert.equal(prix(sommeDesCouts([complet, partiel])), '3,60\u00a0€ +');
  // Un coût lu sans ce compte n'efface pas le « + » des autres.
  assert.equal(prix(sommeDesCouts([coutDe([{ usd: 1 }]), partiel])), '3,60\u00a0€ +');
  assert.equal(prix(coutDe()), '0,00\u00a0€');
});

test('REQ106_AC6 : le « + » suit le montant, avant la suite ; une estimation n’en a pas', () => {
  reglerLeTaux(TAUX);
  assert.equal(prix({ usd: 8.8794, sans: 1 }), '7,99\u00a0€ +');
  assert.equal(prix({ usd: 4 / 3, sans: 2 }, { suite: 'à ce jour' }), '1,20\u00a0€ + à ce jour');
  assert.equal(prix({ usd: 4 / 3, sans: 0 }, { suite: 'à ce jour' }), '1,20\u00a0€ à ce jour');
  assert.equal(prix({ usd: 2000, sans: 1 }, { ecrire: total }), '1\u202f800\u00a0€ +');
  // Les estimations s'écrivent avec le montant seul.
  assert.equal(montant(4), '3,60\u00a0€');
});

test('REQ109_AC1 : sans choix, le taux de Kabiri, sa date et sa source notées dans le code', () => {
  assert.deepEqual(tauxUtilise(), { valeur: 0.9437, date: '2026-12-30', choisi: false });
  assert.equal(montant(10), '9,44\u00a0€');
  assert.equal(eurosPourUnDollar(), '0,9437\u00a0€ pour 1 dollar');
  const code = readFileSync(new URL('format.js', page), 'utf8');
  assert.match(code, /Banque centrale européenne[\s\S]*30\/12\/2026[\s\S]*ecb\.europa\.eu[\s\S]*0\.9437/);
});

test('REQ109_AC7 : réglages illisibles, sans taux, celui de Kabiri sert', () => {
  reglerLeTaux(TAUX);
  assert.deepEqual(tauxUtilise(), { ...TAUX, choisi: true });
  const illisibles = { etat: 'illisible' };
  reglerLeTaux(illisibles.taux);
  assert.equal(tauxUtilise().choisi, false);
  assert.equal(tauxUtilise().date, '2026-12-30');
  assert.notEqual(montant(10), '9,00\u00a0€');
});

test('un taux s’écrit avec deux décimales au moins, sans en perdre', () => {
  assert.equal(ecrireTaux(0.9), '0,90');
  assert.equal(ecrireTaux(0.9437), '0,9437');
  assert.equal(ecrireTaux(1), '1,00');
  assert.equal(ecrireTaux(0.000012), '0,000012');
});
