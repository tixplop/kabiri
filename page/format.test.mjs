import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { afterEach, test } from 'node:test';
import { coutDe, lireCommandes, sommeDesCouts } from './commandes.js';
import {
  ecrireTaux,
  enEuros,
  eurosPourUnDollar,
  lireTaux,
  montant,
  nTokens,
  prix,
  prixEtTokens,
  reglerLeTaux,
  tauxUtilise,
  tokens,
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
  assert.deepEqual(partiel, { usd: 3, sans: 3, tokens: null });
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

test('REQ109_AC3 : « 0,92 » et « 0.92 » sont acceptés ; vide, zéro, négatif ou texte sont refusés', () => {
  for (const texte of ['0,92', '0.92', ' 0,92 ']) assert.equal(lireTaux(texte), 0.92, texte);
  assert.equal(lireTaux('1'), 1);
  assert.equal(lireTaux(',5'), 0.5);
  const refuses = ['', '  ', '0', '0,0', '-0,9', 'zéro', '0,92 €', '1 000', '0,9,2', '1e3', '0x1'];
  for (const texte of [...refuses, 'Infinity', '9'.repeat(400)])
    assert.equal(lireTaux(texte), null, texte);
});

test('un taux s’écrit avec deux décimales au moins, sans en perdre', () => {
  assert.equal(ecrireTaux(0.9), '0,90');
  assert.equal(ecrireTaux(0.9437), '0,9437');
  assert.equal(ecrireTaux(1), '1,00');
  assert.equal(ecrireTaux(0.000012), '0,000012');
});

// Un appel : ses quatre nombres de tokens.
const appel = (usd, [entree, cache_ecriture, cache_lecture, sortie], sans_tarif = 0) => ({
  usd,
  sans_tarif,
  entree,
  cache_ecriture,
  cache_lecture,
  sortie,
});

test('REQ107_AC1 : le coût, puis le total des quatre sortes de tokens', () => {
  reglerLeTaux(TAUX);
  const agents = [appel(8, [1_000_000, 2_000_000, 6_000_000, 600_000]), appel(0.8794, [40_000, 3000, 600, 85])];
  const [lue] = lireCommandes(
    `demande(${JSON.stringify({ debut: 'd', commande: 'build', agents, taches: [{ agents }] })});`,
  );
  assert.equal(lue.tokens, 9_643_685);
  assert.equal(lue.taches[0].tokens, 9_643_685);
  assert.equal(prixEtTokens(lue), '7,99\u00a0€\u00a0· 9,6\u00a0M\u00a0tokens');
  assert.equal(sommeDesCouts([lue, lue]).tokens, 19_287_370);
  assert.equal(nTokens(850), '850\u00a0tokens');
  assert.equal(nTokens(420_000), '420\u00a0k\u00a0tokens');
});

test('REQ107_AC2 : mille milliers arrondis s’écrivent en millions', () => {
  assert.equal(tokens(999_999), '1,0\u00a0M');
  assert.equal(tokens(999_500), '1,0\u00a0M');
  assert.equal(tokens(999_499), '999\u00a0k');
});

test('REQ107_AC8 : tokens inconnus ou coût à zéro, le coût seul, jamais « 0 token »', () => {
  reglerLeTaux(TAUX);
  for (const inconnus of [null, undefined]) {
    assert.equal(prixEtTokens({ usd: 2, sans: 0, tokens: inconnus }), '1,80\u00a0€');
  }
  assert.equal(prixEtTokens({ usd: 2, sans: 1 }, { suite: 'à ce jour' }), '1,80\u00a0€ + à ce jour');
  // Un appel d'avant, sans ses quatre nombres.
  assert.equal(coutDe([{ usd: 1, entree: 10 }]).tokens, null);
  assert.equal(prixEtTokens(coutDe()), '0,00\u00a0€');
  assert.equal(prixEtTokens({ usd: 0, sans: 0, tokens: 0 }), '0,00\u00a0€');
  assert.equal(prixEtTokens({ usd: 0, sans: 0, tokens: 500 }), '0,00\u00a0€');
  // Un coût à zéro parce que ses appels n'ont pas de tarif montre ses tokens.
  assert.equal(
    prixEtTokens({ usd: 0, sans: 2, tokens: 500 }),
    '0,00\u00a0€\u00a0+\u00a0· 500\u00a0tokens',
  );
});

test('REQ107_AC10 : une somme dont une partie a des tokens inconnus n’a pas de total', () => {
  reglerLeTaux(TAUX);
  const connu = coutDe([appel(1, [1000, 0, 0, 0])]);
  const inconnu = coutDe([{ usd: 1, sans_tarif: 0 }]);
  assert.equal(sommeDesCouts([connu, connu]).tokens, 2000);
  const somme = sommeDesCouts([connu, inconnu]);
  assert.equal(somme.tokens, null);
  assert.equal(prixEtTokens(somme), '1,80\u00a0€');
  assert.equal(coutDe([appel(1, [1000, 0, 0, 0]), { usd: 1 }]).tokens, null);
});

test('REQ107_AC11 : les tokens d’un modèle sans tarif sont comptés, pas son prix', () => {
  reglerLeTaux(TAUX);
  const cout = coutDe([appel(1, [1000, 0, 0, 0]), appel(0, [2000, 0, 0, 0], 3)]);
  assert.deepEqual(cout, { usd: 1, sans: 3, tokens: 3000 });
  assert.equal(prixEtTokens(cout), '0,90\u00a0€\u00a0+\u00a0· 3\u00a0k\u00a0tokens');
});

test('REQ107_AC13 : la ligne ne se coupe qu’avant les tokens', () => {
  reglerLeTaux(TAUX);
  assert.equal(
    prixEtTokens({ usd: 4 / 3, sans: 1, tokens: 1_500_000 }, { suite: 'à ce jour' }),
    '1,20\u00a0€\u00a0+\u00a0à\u00a0ce\u00a0jour\u00a0· 1,5\u00a0M\u00a0tokens',
  );
});
