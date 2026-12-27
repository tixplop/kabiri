// REQ-048 : paramètres et erreurs d'un modèle, avec les cas de `src/modeles.rs`. REQ-049 : les
// valeurs saisies et leur remplacement.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { erreursModele, lireValeur, parametresDe, parNom, remplir } from './modeles.js';

const malEcrit = (passage) =>
  `« ${passage} » est mal écrit. Utilise des lettres sans accent, des chiffres et _, sans commencer par un chiffre.`;
const PRIS = 'Ce nom est déjà pris. Choisis-en un autre.';
// Les erreurs de ce qui diffère d'un modèle valable.
const erreurs = (autre, autres) =>
  erreursModele({ nom: 'n', titre: '', texte: 'texte', ...autre }, autres);

test('REQ048_AC3 : les paramètres sont les noms bien écrits, une fois chacun', () => {
  assert.deepEqual(parametresDe('${site}', '${site} ${_a} ${B_2}\n${site}$${x}} $ {y} {z} $'), [
    'site',
    '_a',
    'B_2',
    'x',
  ]);
  for (const nom of ['', '2a', 'é', 'a-b', 'a b', ' a', 'a ']) {
    const passage = `\${${nom}}`;
    assert.deepEqual(parametresDe('', passage), [], passage);
    assert.deepEqual(erreurs({ texte: passage }), { texte: malEcrit(passage) }, passage);
  }
});

test("REQ048_AC4 : l'ordre de première apparition, le titre avant le texte", () => {
  assert.deepEqual(parametresDe('${a}', '${b} ${c} ${a} ${d}'), ['a', 'b', 'c', 'd']);
  // Retiré du titre et du texte, il n'y est plus.
  assert.deepEqual(parametresDe('', '${b}'), ['b']);
  // Un passage mal écrit n'y figure pas, sans cacher ceux qui le suivent.
  assert.deepEqual(parametresDe('${x y} ${t}', '${a\n} ${b}'), ['t', 'b']);
});

test('REQ048_AC5 : les limites, les noms pris et le modèle accepté', () => {
  // Les longueurs se comptent comme le serveur, en unités UTF-16.
  const aux = { nom: 'n'.repeat(80), titre: 't'.repeat(80), texte: 'x'.repeat(4000) };
  assert.deepEqual(erreurs(aux), {});
  assert.deepEqual(erreurs({ nom: `  ${'n'.repeat(80)} `, texte: ` ${'x'.repeat(4000)}\n` }), {});
  // Le titre compte une fois mis sur une ligne.
  assert.deepEqual(erreurs({ titre: `  ${'t'.repeat(40)}    ${'t'.repeat(39)} ` }), {});
  assert.deepEqual(Object.keys(erreurs({ nom: '😀'.repeat(41) })), ['nom']);
  assert.deepEqual(erreurs({ nom: '😀'.repeat(40) }), {});
  assert.deepEqual(erreurs({ nom: ' éTÉ ' }, ['Autre', 'Été']), { nom: PRIS });
  assert.deepEqual(erreurs({ nom: 'Étés' }, ['Été']), {});
  // Tous les champs en faute ensemble.
  assert.deepEqual(Object.keys(erreurs({ nom: '', titre: '${1}', texte: ' ' })), [
    'nom',
    'titre',
    'texte',
  ]);
});

test('REQ048_AC14 : les sept messages', () => {
  assert.deepEqual(erreurs({ nom: ' \n' }), { nom: 'Donne un nom au modèle.' });
  assert.deepEqual(erreurs({ nom: 'é'.repeat(81) }), {
    nom: 'Nom trop long : 80 caractères au plus.',
  });
  assert.deepEqual(erreurs({ nom: 'été' }, ['ÉTÉ']), { nom: PRIS });
  assert.deepEqual(erreurs({ titre: 'é'.repeat(81) }), {
    titre: 'Titre trop long : 80 caractères au plus.',
  });
  assert.deepEqual(erreurs({ texte: ' \n ' }), { texte: 'Écris la demande du modèle.' });
  assert.deepEqual(erreurs({ texte: 'é'.repeat(4001) }), {
    texte: 'Demande trop longue : 4 000 caractères au plus.',
  });
  // Le premier passage fautif, jusqu'à `}` ou la fin de la ligne, 40 caractères au plus.
  const cites = [
    ['à ${date limite} près ${x y}', '${date limite}'],
    ['${a\n} fin', '${a'],
    ['${a\r\n} fin', '${a'],
    ['${a${b}', '${a${b}'],
    [`\${${'é'.repeat(60)}`, `\${${'é'.repeat(38)}`],
    // En caractères Unicode, sans couper une paire.
    [`\${${'😀'.repeat(60)}`, `\${${'😀'.repeat(38)}`],
  ];
  for (const [texte, passage] of cites) {
    assert.deepEqual(erreurs({ texte }), { texte: malEcrit(passage) }, texte);
  }
  assert.deepEqual(erreurs({ titre: '${a\tb}' }), { titre: malEcrit('${a b}') });
});

const lire = (type, saisie, incomplete) => lireValeur({ nom: 'p', type }, saisie, incomplete);
const A_REMPLIR = { erreur: 'Remplis « p ».' };
const PAS_UN_NOMBRE = { erreur: '« p » doit être un nombre, par exemple 12 ou -2,5.' };
const PAS_UNE_DATE = { erreur: '« p » doit être une date complète.' };

test('REQ049_AC3 : chaque paramètre est remplacé, dans le titre et le texte, partout', () => {
  const valeurs = new Map([
    ['site', 'a.example'],
    ['__proto__', '1'],
    ['constructor', '2026-01-15'],
  ]);
  assert.deepEqual(
    remplir({ titre: '${site}', texte: '${site}, $${site}}\n${__proto__} ${constructor}' }, valeurs),
    { titre: 'a.example', texte: 'a.example, $a.example}\n1 2026-01-15' },
  );
});

test("REQ049_AC4 : une valeur est reprise telle quelle, rien n'y est relu", () => {
  const brut = ' ${b} $& $1 $$ <b>gras</b>\n ';
  assert.deepEqual(lire('long', brut), { valeur: brut });
  assert.deepEqual(lire('court', brut), { valeur: brut });
  const valeurs = new Map([
    ['a', brut],
    ['b', 'deux'],
  ]);
  assert.deepEqual(remplir({ titre: '${a}', texte: '${a} ${b}' }, valeurs), {
    titre: brut,
    texte: `${brut} deux`,
  });
});

test('REQ049_AC5_AC12 : un champ vide ou mal rempli est refusé, avec son nom', () => {
  for (const type of ['court', 'long', 'nombre', 'date']) {
    assert.deepEqual(lire(type, ''), A_REMPLIR, type);
    assert.deepEqual(lire(type, ' \n\t '), A_REMPLIR, type);
  }
  // Une date commencée a une valeur vide : elle n'est pas « à remplir ».
  assert.deepEqual(lire('date', '', true), PAS_UNE_DATE);
  assert.deepEqual(lire('date', '20270-01-15'), PAS_UNE_DATE);
  assert.deepEqual(lire('date', '2027-01-15'), { valeur: '2027-01-15' });
});

test('REQ049_AC13 : les nombres acceptés, repris tels quels, et les refusés', () => {
  for (const nombre of ['-2,5', '3.14', '12', '0', '007']) {
    assert.deepEqual(lire('nombre', nombre), { valeur: nombre }, nombre);
  }
  assert.deepEqual(lire('nombre', '  -2,5 '), { valeur: '-2,5' });
  for (const texte of ['deux', '1e3', '12 kg', '+2', '1 000', '2,', ',5', '1,2,3', '--2', '-']) {
    assert.deepEqual(lire('nombre', texte), PAS_UN_NOMBRE, texte);
  }
});

test('REQ049_AC9 : les modèles par ordre alphabétique, accents et majuscules compris', () => {
  const modeles = ['Zéro', 'été', 'Abri', 'mise à jour'].map((nom) => ({ nom }));
  assert.deepEqual(
    parNom(modeles).map((m) => m.nom),
    ['Abri', 'été', 'mise à jour', 'Zéro'],
  );
  assert.equal(modeles[0].nom, 'Zéro');
});
