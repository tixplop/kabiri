// Contrastes des paires de tokens dans les deux thèmes (design-system.md, WCAG AA).
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const css = readFileSync(new URL('./styles/tokens.css', import.meta.url), 'utf8');

// Variables d'un bloc, en lisant tous les blocs qui portent ce sélecteur.
function variables(selecteur) {
  const blocs = css.replace(/\/\*.*?\*\//gs, '').matchAll(/([^{}]+)\{([^}]*)\}/g);
  const paires = [...blocs]
    .filter(([, s]) => s.trim() === selecteur)
    .flatMap(([, , corps]) => [...corps.matchAll(/(--[\w-]+)\s*:\s*([^;]+)/g)]);
  return Object.fromEntries(paires.map(([, nom, v]) => [nom, v.trim()]));
}

const rgb = (hex) => {
  assert.match(hex ?? '', /^#([0-9a-f]{3}|[0-9a-f]{6})$/i);
  const h = hex.length === 4 ? hex.replace(/[0-9a-f]/gi, '$&$&') : hex;
  return [1, 3, 5].map((i) => Number.parseInt(h.slice(i, i + 2), 16));
};
const luminance = (c) => {
  const [r, v, b] = c.map((x) =>
    x / 255 <= 0.04045 ? x / 255 / 12.92 : ((x / 255 + 0.055) / 1.055) ** 2.4,
  );
  return 0.2126 * r + 0.7152 * v + 0.0722 * b;
};
const contraste = (a, b) => {
  const [haut, bas] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (haut + 0.05) / (bas + 0.05);
};

// [premier plan, fond, sombre, clair, minimum]
const PAIRES = [
  ['texte', 'fond', 16.61, 14.85, 4.5],
  ['texte', 'carte', 14.11, 16.1, 4.5],
  ['texte', 'fond-alerte', 12.57, 14.31, 4.5],
  ['texte', 'fond-attente', 11.18, 13.5, 4.5],
  ['texte', 'piste', 15.4, 13.43, 4.5],
  ['doux', 'fond', 8.47, 6.03, 4.5],
  ['doux', 'carte', 7.19, 6.54, 4.5],
  ['doux', 'fond-attente', 5.7, 5.48, 4.5],
  ['accent', 'fond', 10.07, 5.12, 4.5],
  ['accent', 'carte', 8.56, 5.55, 4.5],
  ['sur-plein', 'accent', 9.55, 5.55, 4.5],
  ['sur-plein', 'ok', 10.47, 5.14, 4.5],
  ['sur-plein', 'alerte', 11.07, 4.88, 4.5],
  ['sur-plein', 'erreur', 7.72, 5.66, 4.5],
  ['alerte-texte', 'fond-alerte', 8.84, 5.88, 4.5],
  ['erreur', 'carte', 6.92, 5.66, 4.5],
  ['erreur', 'fond-erreur', 6.63, 4.79, 4.5],
  ['ok-texte', 'fond-ok', 7.97, 5.65, 4.5],
  ['neutre', 'carte', 4.13, 4.76, 3],
  ['accent', 'fond-attente', 6.78, 4.65, 3],
  ['accent', 'fond-alerte', 7.62, 4.93, 3],
  ['accent', 'piste', 9.34, 4.63, 3],
  // C-021, toasts.
  ['alerte-texte', 'carte', 9.93, 6.62, 4.5],
  ['texte', 'survol', 12.72, 14.58, 4.5],
  ['alerte-texte', 'survol', 8.95, 6.0, 4.5],
  ['doux', 'survol', 6.49, 5.93, 4.5],
  ['accent', 'survol', 7.71, 5.02, 3],
  ['neutre', 'fond', 4.87, 4.39, 3],
  ['neutre', 'survol', 3.73, 4.31, 3],
];

const sombre = variables(':root');
const themes = {
  sombre,
  clair: { ...sombre, ...variables(':root[data-theme=jour]') },
};

for (const [i, [nom, tokens]] of Object.entries(themes).entries()) {
  const couleur = (n) => rgb(tokens[`--${n}`]);
  const verifier = (libelle, valeur, attendu, minimum) => {
    assert.ok(valeur >= minimum, `${libelle} : ${valeur} < ${minimum}`);
    assert.equal(valeur.toFixed(2), attendu.toFixed(2), libelle);
  };

  // Valeurs « au pire » : design-system.md les donne à quelques centièmes près.
  const approcher = (libelle, valeur, annonce, minimum = 4.5) => {
    assert.ok(valeur >= minimum, `${libelle} : ${valeur} < ${minimum}`);
    assert.ok(Math.abs(valeur - annonce) <= 0.06, `${libelle} : ${valeur}, annoncé ${annonce}`);
  };

  test(`thème ${nom} : contrastes des paires de tokens`, () => {
    for (const [avant, fond, ...reste] of PAIRES) {
      const valeur = contraste(couleur(avant), couleur(fond));
      verifier(`${avant} sur ${fond}`, valeur, reste[i], reste[2]);
    }
  });

  test(`REQ023_AC4 thème ${nom} : le logo se distingue des fonds à 3:1 au moins`, () => {
    for (const fond of ['fond', 'carte']) {
      const valeur = contraste(couleur('accent'), couleur(fond));
      assert.ok(valeur >= 3, `logo sur ${fond} : ${valeur} < 3`);
    }
    // Au pire : la couleur d'un halo, pleine.
    const halos = ['halo-g', 'halo-d'].map((halo) => contraste(couleur('accent'), couleur(halo)));
    approcher('logo sur les halos', Math.min(...halos), [4.67, 3.53][i], 3);
  });

  test(`thème ${nom} : texte secondaire sur les halos et les colonnes, au pire`, () => {
    // Halos de `body` : ellipse centrée au-dessus de la page, au plus fort en y = 0.
    const styles = readFileSync(new URL('./styles/composants.css', import.meta.url), 'utf8');
    const degrades = styles.matchAll(
      /radial-gradient\(\d+px (\d+)px at \d+% -(\d+)px,var\(--(halo-\w)\),transparent (\d+)%\)/g,
    );
    const halos = [...degrades].map(([, rayon, dessus, nom, fin]) => {
      const force = 1 - Number(dessus) / Number(rayon) / (Number(fin) / 100);
      const fond = couleur('fond');
      const melange = couleur(nom).map((x, k) => force * x + (1 - force) * fond[k]);
      return contraste(couleur('doux'), melange);
    });
    assert.equal(halos.length, 2);
    approcher('doux sur les halos', Math.min(...halos), [5.68, 4.83][i]);
    // Fond d'une colonne : color-mix(in srgb, repère 9%, --col).
    const colonnes = ['neutre', 'accent', 'alerte', 'ok', 'livre'].map((repere) => {
      const base = couleur('col');
      const fond = couleur(repere).map((x, k) => 0.09 * x + 0.91 * base[k]);
      return contraste(couleur('doux'), fond);
    });
    approcher('doux sur une colonne', Math.min(...colonnes), [6.87, 5.6][i]);
  });
}

test('le thème clair redéfinit toutes les couleurs du thème sombre', () => {
  const couleurs = (t) =>
    Object.keys(t)
      .filter((n) => t[n].startsWith('#') && n !== '--voile')
      .sort();
  assert.deepEqual(couleurs(variables(':root[data-theme=jour]')), couleurs(sombre));
});

test('REQ023_AC9 : l’icône de l’onglet a des couleurs fixes, les mêmes dans les deux thèmes', () => {
  const icone = readFileSync(new URL('./logo.svg', import.meta.url), 'utf8');
  // Le carré, puis le dessin : aucune autre couleur, rien qui dépende du thème ou du système.
  assert.match(icone, /<rect width="32" height="32" rx="7" fill="#04182a"\/><g fill="#5cc8ff"/);
  assert.deepEqual(
    [...icone.matchAll(/(?:fill|stroke)="([^"]*)"/g)].map(([, c]) => c),
    ['#04182a', '#5cc8ff'],
  );
  assert.doesNotMatch(icone, /var\(|currentColor|<style|style=|@media/);
  assert.equal(contraste(rgb('#5cc8ff'), rgb('#04182a')).toFixed(2), '9.55');
});
