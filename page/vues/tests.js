// V-012 — la durée des tests, que la factory consigne dans tests.js, et le ticket qui les allège.
import { bouton, enTete, h, tableau } from '../composants.js';
import { dateHeureSeconde, duree, nombre, pourcentage } from '../format.js';
import { ouvrirNouveau } from './ticket.js';

// Les tests cochés pour les alléger, gardés d'une lecture à l'autre.
const choisis = new Set();

const titre = () => h('h2', null, 'Durée des tests');
const secondes = (ms) => `${nombre(ms / 1000, 1)} s`;
// Une ligne qui sépare deux parties d'un tableau.
export const section = (texte, colonnes) =>
  h('tr', { class: 'section' }, h('th', { colspan: colonnes, scope: 'colgroup' }, texte));

// Le bouton et la ligne d'aide disent ce qui est choisi.
function majChoix(etat, creer, aide) {
  creer.disabled = !choisis.size || etat.arrete;
  const n = choisis.size;
  if (!n) aide.textContent = 'Coche un ou plusieurs tests\u00a0: ils iront dans un même ticket.';
  else aide.textContent = n === 1 ? '1 test choisi.' : `${n} tests choisis, pour un seul ticket.`;
}

// Les tests cochés deviennent la demande d'un nouveau ticket, décochés une fois celui-ci créé.
function alleger(etat, redessiner) {
  // `;` sépare des commandes dans la demande d'une session.
  const noms = [...choisis].map((n) => `« ${n.replace(/;/g, ',')} »`).join(', ');
  ouvrirNouveau(etat, `Alléger la suite : ${noms}`, () => {
    choisis.clear();
    redessiner();
  });
}

function phraseDe(suites) {
  const premiere = suites[0];
  const derniere = suites[suites.length - 1];
  let phrase = `Dernière suite verte\u00a0: ${duree(derniere.duree * 1000)}`;
  if (derniere.tests) phrase += ` · ${derniere.tests} tests`;
  phrase += ` · ${dateHeureSeconde(derniere.date)}`;
  if (derniere.facteur >= 1.1) {
    phrase += ` · machine ${nombre(derniere.facteur, 1)} fois plus lente que d'habitude (${duree(derniere.corrigee * 1000)} à vitesse habituelle)`;
  }
  if (suites.length > 1 && premiere.corrigee) {
    const ecart = Math.round(((derniere.corrigee - premiere.corrigee) * 100) / premiere.corrigee);
    phrase += ` · ${ecart > 0 ? '+' : ''}${pourcentage(ecart)} depuis le ${new Date(premiere.date).toLocaleDateString('fr-FR')}`;
    if (derniere.tests && premiere.tests) {
      const de = derniere.tests - premiere.tests;
      phrase += ` (${de >= 0 ? '+' : ''}${de} tests)`;
    }
  }
  return phrase;
}

function durees(etat, redessiner) {
  const { suites, hausses, lents } = etat.tests;
  const derniere = suites[suites.length - 1];
  const carte = (...contenu) =>
    h(
      'section',
      null,
      titre(),
      h('div', { class: 'carte tableau tests' }, h('p', null, phraseDe(suites)), ...contenu),
    );
  if (!derniere.tests) {
    choisis.clear();
    return carte(
      h(
        'p',
        { class: 'note' },
        "Durée de chaque test inconnue\u00a0: les commandes de test n'écrivent pas de rapport JUnit dans .test-data/junit/.",
      ),
    );
  }
  const enHausse = new Set(hausses.map((t) => t.nom));
  const autres = lents.filter((t) => !enHausse.has(t.nom));
  const noms = new Set([...enHausse, ...autres.map((t) => t.nom)]);
  for (const n of choisis) if (!noms.has(n)) choisis.delete(n);
  const creer = bouton('Créer le ticket', {
    principal: true,
    action: () => alleger(etat, redessiner),
  });
  creer.dataset.cle = 'alleger';
  creer.setAttribute('aria-describedby', 'choix-tests');
  const aide = h('p', { class: 'aide', id: 'choix-tests', role: 'status' });
  majChoix(etat, creer, aide);
  const caseDe = (t) =>
    h(
      'label',
      null,
      h('input', {
        type: 'checkbox',
        checked: choisis.has(t.nom),
        'data-cle': `test-${t.nom}`,
        on: {
          change: (e) => {
            if (e.target.checked) choisis.add(t.nom);
            else choisis.delete(t.nom);
            // Le bloc reste celui qu'un nouveau dessin rendrait : il n'est pas remplacé.
            e.target.toggleAttribute('checked', e.target.checked);
            majChoix(etat, creer, aide);
          },
        },
      }),
      h('span', null, t.nom),
    );
  const ligne = (t) =>
    h(
      'tr',
      null,
      h('td', null, caseDe(t)),
      h('td', null, t.avant == null ? '' : secondes(t.avant)),
      h('td', null, secondes(t.apres ?? t.duree)),
      h('td', { class: 'hausse' }, t.pct == null ? '' : `+${pourcentage(t.pct)}`),
    );
  return carte(
    tableau(
      ['Test', 'Avant', 'Maintenant', 'Hausse'].map((t) => enTete(t)),
      [
        section('En hausse', 4),
        hausses.length
          ? hausses.map(ligne)
          : h(
              'tr',
              null,
              h('td', { class: 'vide', colspan: 4 }, "Aucun test n'a nettement ralenti."),
            ),
        autres.length ? [section('Les plus lents', 4), autres.map(ligne)] : null,
      ],
      'couts durees',
    ),
    h('div', { class: 'actions' }, creer),
    aide,
    h(
      'p',
      { class: 'note' },
      "En hausse\u00a0: au moins 30\u00a0% et 0,3 s de plus que la durée habituelle du test (médiane des dernières suites vertes). La vitesse de la machine est corrigée d'après le ralentissement commun à tous les tests\u00a0: un ralentissement général du produit n'apparaît donc pas ici.",
    ),
  );
}

export function vueTests(etat, redessiner) {
  if (etat.tests?.suites?.length) return [durees(etat, redessiner)];
  return [
    h(
      'section',
      null,
      titre(),
      h(
        'p',
        { class: 'vide' },
        "Aucune suite de tests mesurée pour l'instant. Les durées apparaîtront ici dès qu'une construction ou un ticket aura passé tous les tests.",
      ),
    ),
  ];
}
