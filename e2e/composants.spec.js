// Composants C-001 à C-009 (C-003 : variante `réglage` comprise), C-012, C-014 (`choix`), C-017, C-021, C-022, C-023, C-025 et C-026 du design system (et leurs variantes du guide,
// REQ-034), C-024, C-012 (`collée`) et C-016 (`liens`) : états, clavier, accessibilité et mise en page, sur e2e/galerie.html.
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';

const RACINE = fileURLToPath(new URL('..', import.meta.url));
const ORIGINE = 'http://galerie.test';
const SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"/>';

// Les modules JavaScript ne se chargent pas en file:// : les fichiers du dépôt sont servis
// par interception, sans serveur ni port.
test.beforeEach(async ({ page }) => {
  await page.route(`${ORIGINE}/**`, (route) => {
    const chemin = new URL(route.request().url()).pathname;
    if (chemin.endsWith('.svg')) return route.fulfill({ contentType: 'image/svg+xml', body: SVG });
    if (chemin.endsWith('.png')) return route.fulfill({ status: 404 });
    return route.fulfill({ path: RACINE + chemin.slice(1) });
  });
  await page.goto(`${ORIGINE}/e2e/galerie.html`);
  await page.waitForFunction(() => window.galerie);
});

const zone = (page, nom) => page.getByRole('region', { name: nom });
const journal = (page) => page.evaluate(() => window.galerie.journal);
const style = (lieu, propriete) =>
  lieu.evaluate((e, p) => getComputedStyle(e).getPropertyValue(p), propriete);

test('C-001 bouton : clavier, désactivé avec sa raison, chargement', async ({ page }) => {
  const continuer = page.getByRole('button', { name: 'Continuer' });
  await expect(continuer).toHaveAttribute('type', 'button');
  await expect(continuer).toHaveClass('bouton fort');
  await continuer.focus();
  await page.keyboard.press('Enter');
  await page.keyboard.press('Space');
  expect(await journal(page)).toEqual(['continuer', 'continuer']);
  expect(await style(continuer, 'outline-style')).toBe('solid');
  expect(await style(continuer, 'outline-width')).toBe('2px');
  expect(await style(continuer, 'outline-offset')).toBe('2px');
  expect((await continuer.boundingBox()).height).toBeGreaterThanOrEqual(44);

  const construire = page.getByRole('button', { name: 'Construire' });
  await expect(construire).toBeDisabled();
  await expect(construire).toHaveAccessibleDescription('Un atelier est en cours.');
  await expect(zone(page, 'boutons').locator('.aide')).toBeVisible();
  expect(await style(construire, 'opacity')).toBe('0.5');

  // Survol : le bouton principal s'éclaircit, le secondaire prend le bord neutre.
  await continuer.hover();
  expect(await style(continuer, 'background-color')).not.toBe('rgb(92, 200, 255)');
  const secondaire = page.getByRole('button', { name: 'Lire la spec' });
  await secondaire.hover();
  await expect(secondaire).toHaveCSS('border-top-color', 'rgb(114, 128, 171)');

  await page.evaluate(() => {
    window.galerie.fin = window.galerie.chargement(window.galerie.envoyer);
  });
  const envoi = page.getByRole('button', { name: 'Envoi…' });
  await expect(envoi).toBeDisabled();
  await expect(envoi).toHaveAttribute('aria-busy', 'true');
  await page.evaluate(() => window.galerie.fin());
  const envoyer = page.getByRole('button', { name: 'Envoyer' });
  await expect(envoyer).toBeEnabled();
  await expect(envoyer).not.toHaveAttribute('aria-busy');
  await page.evaluate(() => window.galerie.chargement(window.galerie.envoyer, 'Import en cours…'));
  await expect(page.getByRole('button', { name: 'Import en cours…' })).toBeDisabled();
});

test('C-001 thème : sombre par défaut, nom du bouton et couleurs suivent le choix', async ({
  page,
}) => {
  const fond = () => style(page.locator('body'), 'background-color');
  expect(await fond()).toBe('rgb(10, 16, 32)');
  await page.getByRole('button', { name: 'Passer au thème clair' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'jour');
  expect(await fond()).toBe('rgb(241, 246, 255)');
  await page.getByRole('button', { name: 'Passer au thème sombre' }).press('Enter');
  await expect(page.locator('html')).not.toHaveAttribute('data-theme');
  await expect(page.getByRole('button', { name: 'Passer au thème clair' })).toBeVisible();
  expect(await journal(page)).toEqual(['jour', 'nuit']);
});

test('C-002 champ : libellés, variantes, erreur avec focus rendu au champ', async ({ page }) => {
  const champs = zone(page, 'champs');
  const titre = champs.getByLabel('Titre');
  await expect(titre).toHaveValue('Exporter en PDF');
  await expect(titre).toHaveAccessibleDescription('Quelques mots.');
  await expect(champs.getByLabel('Mot de passe')).toHaveAttribute('type', 'password');
  const idee = champs.getByLabel('Ton idée');
  await expect(idee).toHaveAttribute('placeholder', 'Une phrase suffit.');
  expect(await style(idee, 'min-height')).toBe('64px');
  expect(await style(champs.getByLabel('Demande'), 'min-height')).toBe('96px');
  await expect(champs.getByRole('combobox', { name: 'Période' })).toHaveValue('Ce mois');
  await expect(champs.getByRole('searchbox', { name: 'Chercher' })).toBeVisible();
  await expect(champs.getByText('Chercher', { exact: true })).toHaveCount(0);
  await expect(champs.getByLabel('Numéro')).toBeDisabled();

  await page.evaluate(() => window.galerie.titre.signaler('Écris un titre.'));
  await expect(champs.getByRole('alert')).toHaveText('Écris un titre.');
  await expect(titre).toHaveAttribute('aria-invalid', 'true');
  await expect(titre).toHaveAccessibleDescription('Quelques mots. Écris un titre.');
  await expect(titre).toBeFocused();
  expect(await style(titre, 'border-top-color')).toBe('rgb(255, 133, 147)');
  await page.evaluate(() => window.galerie.titre.signaler(''));
  await expect(titre).not.toHaveAttribute('aria-invalid');
  await expect(titre).toHaveAccessibleDescription('Quelques mots.');
  await expect(champs.getByRole('alert')).toHaveCount(0);

  // Une erreur donnée à la création s'affiche sans prendre le focus.
  const initial = await page.evaluate(async () => {
    const { champ } = await import('/page/composants.js');
    const c = champ({ libelle: 'Titre', erreur: 'Écris un titre.' });
    document.body.append(c.element);
    const { saisie } = c;
    return [saisie.getAttribute('aria-invalid'), document.activeElement === saisie];
  });
  expect(initial).toEqual(['true', false]);
});

test('C-003 question : rien de coché, ligne cliquable, clavier, erreur si incomplète', async ({
  page,
}) => {
  const partage = page.getByRole('group', { name: 'Partage' });
  const usages = page.getByRole('group', { name: 'Usages' });
  await expect(partage.getByText('Qui peut voir tes recettes ?')).toBeVisible();
  await expect(partage.getByRole('radio')).toHaveCount(2);
  await expect(partage.locator('input:checked')).toHaveCount(0);
  await expect(partage.locator('pre')).toHaveText('recettes/\n  soupe.md');
  await expect(usages.getByRole('checkbox', { name: 'Cuisine' })).toBeChecked();
  await expect(usages.getByRole('textbox')).toHaveCount(0);
  await expect(usages.getByRole('img', { name: 'Maquette cuisine' })).toBeVisible();

  const verifier = () => page.evaluate(() => window.galerie.partage.verifier());
  expect(await verifier()).toBe(false);
  await expect(partage.getByRole('alert')).toHaveText(
    'Choisis une réponse, ou écris la tienne : « Partage ».',
  );
  await expect(partage.getByRole('radio').first()).toBeFocused();

  const libre = partage.getByRole('textbox', { name: 'Autre réponse ou précisions' });
  await expect(libre).toHaveAttribute('placeholder', 'Autre réponse, ou précisions sur ton choix');
  await libre.fill('  Mes voisins  ');
  expect(await verifier()).toBe(true);
  await expect(partage.getByRole('alert')).toHaveCount(0);

  // Toute la ligne est cliquable, et la description en fait partie.
  await partage.getByText('Le plus simple.').click();
  const premiere = partage.locator('.option').first();
  expect(await style(premiere, 'background-color')).toBe('rgb(18, 51, 90)');
  await partage.getByRole('radio').first().focus();
  await page.keyboard.press('ArrowDown');
  await expect(partage.getByRole('radio', { name: 'Ma famille' })).toBeChecked();
  expect(await style(partage.locator('.option').nth(1), 'outline-style')).toBe('solid');

  await usages.getByRole('checkbox', { name: 'Courses' }).press('Space');
  expect(
    await page.evaluate(() => [
      window.galerie.partage.reponse(),
      window.galerie.usages.reponse(),
    ]),
  ).toEqual([
    { choix: ['Ma famille'], libre: 'Mes voisins' },
    { choix: ['Cuisine', 'Courses'], libre: '' },
  ]);

  // Sans champ libre, l'erreur ne propose pas d'écrire.
  await usages.getByRole('checkbox', { name: 'Cuisine' }).uncheck();
  await usages.getByRole('checkbox', { name: 'Courses' }).uncheck();
  expect(await page.evaluate(() => window.galerie.usages.verifier())).toBe(false);
  await expect(usages.getByRole('alert')).toHaveText('Choisis une réponse : « Usages ».');

  // En 390px, un aperçu large et des textes sans espace n'élargissent pas la page.
  await page.setViewportSize({ width: 390, height: 800 });
  const texte = await page.evaluate(async () => {
    const { question } = await import('/page/composants.js');
    const long = 'x'.repeat(150);
    const q = question({
      sujet: long,
      question: `Première ligne\n${long}`,
      options: [{ libelle: long, description: long, apercu: long }],
    });
    document.querySelector('main').append(q.element);
    return q.element.querySelector('p').innerText;
  });
  expect(texte).toContain('Première ligne\n');
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
});

test('REQ085_AC7_AC11 C-003 liste : 30 options qui défilent seules sur 240px, au clavier, 390px', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const groupe = zone(page, 'dépendances').getByRole('group', { name: 'Dépend de', exact: true });
  await expect(groupe).toHaveAccessibleDescription('Coche les demandes à attendre.');
  const liste = groupe.locator('.liste-choix');
  const cases = liste.getByRole('checkbox');
  await expect(cases).toHaveCount(30);
  await expect(cases.first()).toBeChecked();
  const boite = await liste.evaluate((e) => ({
    hauteur: e.getBoundingClientRect().height,
    contenu: e.scrollHeight,
    cote: e.scrollWidth - e.clientWidth,
    page: document.documentElement.scrollWidth,
  }));
  expect(boite.hauteur).toBe(240);
  expect(boite.contenu).toBeGreaterThan(240);
  expect(boite.cote).toBe(0);
  expect(boite.page).toBeLessThanOrEqual(390);

  // Tab et Espace suffisent : chaque case vient dans la partie visible, son contour en dedans.
  await cases.first().focus();
  for (let i = 1; i < 30; i++) {
    await page.keyboard.press('Tab');
    await page.keyboard.press('Space');
  }
  await expect(cases.last()).toBeFocused();
  await expect(cases.last()).toBeInViewport({ ratio: 1 });
  expect(await style(liste.locator('.option').last(), 'outline-offset')).toBe('-2px');
  expect(await page.evaluate(() => window.galerie.dependances.valeurs())).toEqual(
    Array.from({ length: 30 }, (_, i) => String(i + 1)),
  );
});

test('REQ085_AC7 panneau : sans autre demande à attendre, ni aide ni case', async ({ page }) => {
  await page.evaluate(async () => {
    const { ouvrirTicket } = await import('/page/vues/ticket.js');
    const seule = { id: 1, type: 'demande', statut: 'à-trier', texte: 'Seule', cree: '2026-01-01' };
    ouvrirTicket({ kanban: { tickets: [seule] } }, 1);
  });
  const groupe = page.getByRole('dialog').getByRole('group', { name: 'Dépend de', exact: true });
  await expect(groupe).toHaveAccessibleDescription('Aucune autre demande à attendre.');
  await expect(groupe.locator(':scope > *')).toHaveText([
    'Dépend de',
    'Aucune autre demande à attendre.',
  ]);
});

test('REQ050_AC10_AC12_AC13_AC15_AC16 C-003 réglage : nom, description, messages, clavier, désactivé, 390px', async ({
  page,
}) => {
  const libelle = 'Accepter automatiquement les recommandations';
  const description =
    'Kabiri choisit pour toi la réponse marquée « (Recommandé) », sans te montrer la question. Cela vaut aussi pour les choix techniques et les maquettes.';
  const carte = (nom) => zone(page, 'réglages').getByRole('group', { name: nom });
  const repos = carte('repos');
  const caseRepos = repos.getByRole('checkbox', { name: libelle, exact: true });
  await expect(caseRepos).toHaveAccessibleName(libelle);
  await expect(caseRepos).toHaveAccessibleDescription(description);
  await expect(caseRepos).not.toBeChecked();
  await expect(caseRepos).toBeEnabled();
  await expect(repos.locator('fieldset, textarea, button')).toHaveCount(0);
  // L'aide de la vue se place entre la case et le message.
  expect(
    await repos.evaluate((e) => [...e.children].map((x) => x.getAttribute('role') ?? x.className)),
  ).toEqual(['option', 'aide', 'status', 'alert']);
  await expect(repos.getByRole('status')).toHaveText('');

  // Tab atteint la case, Espace la change ; la confirmation arrive sans la remplacer.
  const noeud = await caseRepos.elementHandle();
  await page.getByRole('button', { name: 'Avant les réglages' }).focus();
  await page.keyboard.press('Tab');
  await expect(caseRepos).toBeFocused();
  await expect(caseRepos).toHaveCSS('outline-style', 'solid');
  await expect(caseRepos).toHaveCSS('outline-width', '2px');
  await expect(caseRepos).toHaveCSS('outline-offset', '2px');
  await expect(repos.locator('.option')).toHaveCSS('outline-style', 'none');
  await page.keyboard.press('Space');
  await expect(caseRepos).toBeChecked();
  await expect(repos.getByRole('status')).toHaveText(
    'Réglage activé. Kabiri suit les recommandations dès la prochaine question.',
  );
  await expect(repos.getByRole('alert')).toHaveCount(0);
  await expect(caseRepos).toBeFocused();
  // Un clic sur le texte suffit, sans autre bouton.
  await repos.getByText(libelle).click();
  await expect(caseRepos).not.toBeChecked();
  await expect(repos.getByRole('status')).toHaveText(
    'Réglage désactivé. Kabiri te pose toutes les prochaines questions.',
  );
  expect(await journal(page)).toEqual([true, false]);
  expect(await noeud.evaluate((e) => e.isConnected)).toBe(true);

  // Une erreur remplace la confirmation, et la case revient à son état d'avant.
  const erreur = 'Choix non enregistré : le fichier ne peut pas être écrit. Réessaie.';
  await caseRepos.focus();
  await page.evaluate(
    (texte) => window.galerie.reglage.maj({ coche: true, message: { texte, echec: true } }),
    erreur,
  );
  await expect(repos.getByRole('alert')).toHaveText(erreur);
  await expect(repos.getByRole('status')).toHaveText('');
  await expect(caseRepos).toBeChecked();
  await expect(caseRepos).toBeFocused();
  // Ce qui n'est pas donné ne change pas ; `null` retire le message.
  await page.evaluate(() => window.galerie.reglage.maj({ coche: false }));
  await expect(caseRepos).not.toBeChecked();
  await expect(repos.getByRole('alert')).toHaveText(erreur);
  await page.evaluate(() => window.galerie.reglage.maj({ message: null }));
  await expect(repos.getByRole('alert')).toHaveCount(0);
  await expect(repos.getByRole('status')).toHaveText('');

  // Désactivée : attribut `disabled`, état gardé, curseur normal.
  await page.evaluate(() => window.galerie.reglage.maj({ coche: true }));
  await page.evaluate(() => window.galerie.reglage.maj({ desactive: true }));
  await expect(caseRepos).toHaveAttribute('disabled', '');
  await expect(caseRepos).toBeChecked();
  await expect(repos.locator('.option')).toHaveCSS('cursor', 'default');
  await page.evaluate(() => window.galerie.reglage.maj({ desactive: false }));
  await expect(caseRepos).toBeEnabled();
  await expect(repos.locator('.option')).toHaveCSS('cursor', 'pointer');

  // Les autres états de la galerie.
  const cochee = carte('cochée').getByRole('checkbox', { name: libelle });
  await expect(cochee).toBeChecked();
  await expect(carte('désactivée').getByRole('checkbox', { name: libelle })).toBeDisabled();
  const echouee = carte('enregistrement échoué');
  await expect(echouee.getByRole('checkbox', { name: libelle })).not.toBeChecked();
  await expect(echouee.getByRole('alert')).toHaveText(erreur);
  await expect(carte('cochée').locator('.option')).toHaveCSS('margin-top', '16px');

  // Les deux thèmes, puis 390px : la carte s'affiche en entier, la page ne défile pas de côté.
  for (const [theme, fond, bord, alerte] of [
    ['nuit', 'rgb(18, 51, 90)', 'rgb(92, 200, 255)', 'rgb(255, 133, 147)'],
    ['jour', 'rgb(220, 237, 255)', 'rgb(10, 102, 204)', 'rgb(194, 42, 69)'],
  ]) {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.evaluate((t) => (document.documentElement.dataset.theme = t), theme);
    await expect(carte('cochée').locator('.option')).toHaveCSS('background-color', fond);
    await expect(carte('cochée').locator('.option')).toHaveCSS('border-top-color', bord);
    await expect(echouee.getByRole('alert')).toHaveCSS('color', alerte);
    await page.setViewportSize({ width: 390, height: 800 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
    await echouee.scrollIntoViewIfNeeded();
    await expect(echouee).toBeInViewport({ ratio: 1 });
  }
});

test('C-004 avis : rôle, texte jamais interprété comme du HTML, fichiers, action', async ({
  page,
}) => {
  const avis = zone(page, 'avis');
  await expect(avis.getByRole('status')).toHaveCount(2);
  await expect(avis.getByRole('alert')).toHaveText('Échec. Le ticket reste.');
  const question = avis.getByRole('status').first();
  await expect(question).toHaveClass('avis appel');
  await expect(question.locator('b')).toHaveText('#7 te pose une question.');
  await expect(question).toContainText('<img src=x onerror="window.injecte=1">');
  await expect(avis.locator('img')).toHaveCount(0);
  expect(await page.evaluate(() => window.injecte)).toBeUndefined();
  await expect(avis.getByRole('listitem')).toHaveText([
    'src/main.rs',
    '<img src=x onerror="window.injecte=1">',
  ]);
  await question.getByRole('button', { name: 'Répondre' }).click();
  expect(await journal(page)).toEqual(['repondre']);
});

test('C-012 carte : normale, dense, seule et centrée', async ({ page }) => {
  const carte = (nom) => zone(page, 'cartes').getByText(`Carte ${nom}`);
  await expect(carte('normale')).toHaveCSS('padding', '16px');
  await expect(carte('dense')).toHaveCSS('padding', '24px');
  for (const [nom, largeur] of Object.entries({ etroit: 640, connexion: 400 })) {
    const { x, width } = await carte(nom).boundingBox();
    expect(width).toBe(largeur);
    expect(x + width / 2).toBe(page.viewportSize().width / 2);
  }
});

test('C-005 pastille : variantes claires, pleines et jeton', async ({ page }) => {
  const pastilles = zone(page, 'pastilles');
  const classes = {
    'claire neutre': 'pastille-s',
    'claire information': 'pastille-s mineure',
    'claire fait': 'pastille-s oui',
    'claire alerte': 'pastille-s majeure',
    'claire erreur': 'pastille-s critique',
    'pleine information': 'pastille en-cours',
    'pleine fait': 'pastille terminé',
    'pleine alerte': 'pastille en-attente',
    'pleine erreur': 'pastille échec',
    'Attend ta réponse': 'jeton',
  };
  for (const [texte, classe] of Object.entries(classes)) {
    await expect(pastilles.getByText(texte)).toHaveClass(classe);
  }
  expect(await style(pastilles.getByText('pleine fait'), 'background-color')).toBe(
    'rgb(74, 222, 159)',
  );
});

test('REQ009_AC1_AC20_AC21 REQ034_AC9 C-006 en-tête : projet, dix onglets au clavier, onglet actif, bouton d’aide', async ({ page }) => {
  await expect(page.getByRole('heading', { level: 1, name: 'recettes' })).toBeVisible();
  const liens = page.getByRole('navigation', { name: 'Vues' }).getByRole('link');
  await expect(liens).toHaveText([
    'Atelier',
    'Discussion',
    'Kanban',
    'Revues',
    'Statistiques',
    'Versions',
    'Analyse',
    'Développement',
    'Durée des tests',
    'Configuration',
  ]);
  expect(await liens.evaluateAll((l) => l.map((a) => a.getAttribute('href')))).toEqual([
    '#/atelier',
    '#/discussion',
    '#/',
    '#/revues',
    '#/statistiques',
    '#/versions',
    '#/analyse',
    '#/en-cours',
    '#/tests',
    '#/configuration',
  ]);
  const developpement = page.getByRole('link', { name: 'Développement', exact: true });
  await expect(developpement).toHaveAttribute('href', '#/en-cours');
  const actif = page.getByRole('link', { name: 'Kanban' });
  await expect(actif).toHaveAttribute('aria-current', 'page');
  await expect(page.locator('[aria-current=page]')).toHaveCount(1);
  expect(await style(actif, 'background-color')).toBe('rgb(92, 200, 255)');
  await page.keyboard.press('Tab');
  await expect(liens.first()).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#\/atelier$/);

  // Sans onglets à l'import (V-002) : le nom du projet et le thème restent.
  const sansOnglets = await page.evaluate(async () => {
    const { entete } = await import('/page/composants.js');
    const e = entete('recettes', null, { onglets: false });
    const present = (selecteur) => !!e.querySelector(selecteur);
    return [e.querySelector('h1').textContent, present('nav'), present('.theme'), present('.ouvrir-aide')];
  });
  // Sans `surAide`, pas de bouton d'aide.
  expect(sansOnglets).toEqual(['recettes', false, true, false]);

  // Le bouton d'aide : juste avant le thème, avec ou sans onglets.
  const aide = page.getByRole('button', { name: "Ouvrir l'aide" });
  await expect(aide).toHaveText('?');
  await expect(aide).toHaveAttribute('type', 'button');
  await expect(aide).toHaveAttribute('title', "Ouvrir l'aide");
  await expect(aide).toHaveAttribute('aria-haspopup', 'dialog');
  await expect(aide).toHaveAttribute('data-cle', 'aide');
  const finReglages = (reglages) => [...reglages.children].slice(-2).map((e) => e.className);
  expect(await page.locator('.reglages').evaluate(finReglages)).toEqual(['ouvrir-aide', 'theme']);
  expect(
    await page.evaluate(async () => {
      const { entete } = await import('/page/composants.js');
      const e = entete('recettes', null, { onglets: false, surAide: () => {} });
      return [...e.querySelector('.reglages').children].map((x) => x.className);
    }),
  ).toEqual(['ouvrir-aide', 'theme']);
  await expect(aide).toHaveCSS('width', '38px');
  await expect(aide).toHaveCSS('height', '38px');
  await expect(aide).toHaveCSS('font-size', '15px');
  await expect(aide).toHaveCSS('font-weight', '600');

  // En 390px, les deux boutons restent en haut à droite, à côté du nom.
  await page.setViewportSize({ width: 390, height: 800 });
  const theme = await page.getByRole('button', { name: 'Passer au thème clair' }).boundingBox();
  const { x, y, width } = await aide.boundingBox();
  expect(theme.x - (x + width)).toBe(8);
  expect(y).toBe(theme.y);
  await expect(page.locator('.haut h1')).toHaveCSS('padding-right', '96px');

  await aide.press('Enter');
  await expect(page.getByRole('dialog', { name: 'Guide de Kabiri' })).toBeVisible();
});

test('C-007 étapes : listes ordonnées, étape en cours, signes lus, attente', async ({ page }) => {
  const [courte, detaillee] = await zone(page, 'étapes').getByRole('list').all();
  await expect(courte.getByRole('listitem')).toHaveText([
    '✓Problème',
    '2Périmètre',
    '3Comportements',
  ]);
  await expect(courte.locator('[aria-current=step]')).toHaveText('2Périmètre');
  await expect(courte.getByRole('img', { name: 'fait' })).toHaveText('✓');

  const etapes = detaillee.getByRole('listitem');
  await expect(etapes.locator('.icone')).toHaveText(['✓', '2', '!', '✕', '5', '6']);
  await expect(etapes.first()).toContainText('11 exigences');
  await expect(etapes.first()).toContainText('9 min');
  await expect(detaillee.locator('[aria-current=step]')).toContainText('Stack');
  await expect(detaillee.getByRole('img', { name: 'fait' })).toHaveText('✓');
  await expect(detaillee.getByRole('img', { name: 'échec' })).toHaveText('✕');
  await expect(etapes.nth(2)).toHaveClass('etape bloquée');
  expect(await style(etapes.nth(4).locator('.titre'), 'text-decoration-line')).toBe('line-through');
  await expect(zone(page, 'étapes').getByRole('status')).toHaveText('Kabiri prépare la suite…');

  await page.emulateMedia({ reducedMotion: 'reduce' });
  expect(await style(etapes.nth(1).locator('.icone'), 'animation-name')).toBe('none');
});

test('C-008 barre : valeur, nom, pourcentage écrit, variantes', async ({ page }) => {
  const barres = zone(page, 'barres');
  const barre = (nom) => barres.getByRole('progressbar', { name: nom });
  await expect(barre('Commande')).toHaveAttribute('aria-valuenow', '45');
  await expect(barre('Commande')).toHaveClass('barre grande');
  await expect(barres.getByText('45 %')).toBeVisible();
  await expect(barre('Tiers')).toHaveAttribute('aria-valuenow', '33');
  await expect(barres.getByText('33 %', { exact: true })).toBeVisible();
  await expect(barre('Fini')).toHaveClass('barre ok');
  await expect(barre('Bloqué')).toHaveClass('barre bloque');
  await expect(barre('Échec')).toHaveClass('barre ko');
  await expect(barre('Échec')).toHaveAttribute('aria-valuenow', '100');
  await expect(barre('Inconnu')).toHaveAttribute('aria-valuenow', '0');
  await expect(barres.getByText('à venir')).toBeVisible();
  await expect(barre('Ticket')).toHaveClass('jauge');
  await expect(barres.getByText('20 %')).toHaveCount(0);
});

test('REQ034_AC11_AC13 C-009 panneau : modal, fermeture, focus rendu, erreur, variante guide', async ({
  page,
}) => {
  const origine = page.getByRole('button', { name: 'Ouvrir le ticket' });
  const dialogue = page.getByRole('dialog', { name: 'Ticket' });
  const ouvrir = async () => {
    await origine.focus();
    await page.keyboard.press('Enter');
    await expect(dialogue).toBeVisible();
  };
  const ferme = async () => {
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await expect(origine).toBeFocused();
  };

  await ouvrir();
  await expect(dialogue).toContainText('Ticket #7');
  expect(await dialogue.evaluate((d) => d.matches(':modal'))).toBe(true);
  expect((await dialogue.boundingBox()).width).toBe(560);
  await page.evaluate(() => window.galerie.panneau.signaler('Envoi refusé.'));
  const erreur = dialogue.getByRole('alert');
  await expect(erreur).toHaveText('Envoi refusé.');
  const autoriser = dialogue.getByRole('button', { name: 'Autoriser' });
  expect((await erreur.boundingBox()).y).toBeLessThan((await autoriser.boundingBox()).y);
  await dialogue.getByRole('button', { name: 'Fermer' }).click();
  await ferme();

  await ouvrir();
  await expect(dialogue.getByRole('alert')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await ferme();

  await ouvrir();
  await page.evaluate(() => window.galerie.panneau.fermer());
  await ferme();

  // Rouvert avant que l'événement « close » n'arrive : il ne retire pas le panneau rouvert.
  await ouvrir();
  await page.evaluate(async () => {
    window.galerie.panneau.fermer();
    window.galerie.panneau.ouvrir();
    await new Promise((r) => requestAnimationFrame(() => setTimeout(r)));
  });
  await expect(dialogue).toBeVisible();
  await page.keyboard.press('Escape');
  await ferme();

  // Un focus donné entre la fermeture et l'événement « close » reste où il est.
  const spec = page.getByRole('button', { name: 'Lire la spec' });
  await ouvrir();
  await spec.evaluate(async (ailleurs) => {
    window.galerie.panneau.fermer();
    await null;
    ailleurs.focus();
  });
  await expect(page.locator('dialog')).toHaveCount(0);
  await expect(spec).toBeFocused();

  await ouvrir();
  await dialogue.click({ position: { x: 5, y: 5 } });
  await expect(dialogue).toBeVisible();
  await page.mouse.click(20, 200);
  await ferme();

  await page.getByRole('button', { name: 'Lire la spec' }).click();
  expect((await page.getByRole('dialog', { name: 'Spec' }).boundingBox()).width).toBe(900);
  await page.setViewportSize({ width: 390, height: 800 });
  expect((await page.getByRole('dialog', { name: 'Spec' }).boundingBox()).width).toBe(390);
  await page.keyboard.press('Escape');

  // Variante guide : chaque fermeture rend le focus à « ? » sans déplacer la page, même
  // quand l'en-tête a été refait pendant la lecture.
  await page.setViewportSize({ width: 1280, height: 720 });
  const aide = page.getByRole('button', { name: "Ouvrir l'aide" });
  const guide = page.getByRole('dialog', { name: 'Guide de Kabiri' });
  const fermer = guide.getByRole('button', { name: 'Fermer' });
  const fermetures = [
    () => fermer.click(),
    () => page.keyboard.press('Escape'),
    () => page.mouse.click(20, 200),
  ];
  for (const fermeture of fermetures) {
    await page.evaluate(() => window.scrollTo(0, 0));
    await aide.press('Enter');
    await expect(fermer).toBeFocused();
    await page.evaluate(() => {
      window.galerie.refaireEntete();
      window.scrollTo(0, 400);
    });
    await fermeture();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await expect(aide).toBeFocused();
    expect(await page.evaluate(() => window.scrollY)).toBe(400);
  }

  // Le titre et « Fermer » restent en haut quand le guide est défilé jusqu'en bas.
  await page.evaluate(() => window.scrollTo(0, 0));
  await aide.press('Enter');
  const titre = guide.getByRole('heading', { name: 'Guide de Kabiri' });
  const tete = guide.locator('.tete');
  for (const [width, height] of [
    [1280, 720],
    [390, 800],
  ]) {
    await page.setViewportSize({ width, height });
    const defile = await guide.evaluate((d) => {
      d.scrollTop = d.scrollHeight;
      return d.scrollTop;
    });
    expect(defile).toBeGreaterThan(height);
    await expect(titre).toBeInViewport({ ratio: 1 });
    await expect(fermer).toBeInViewport({ ratio: 1 });
    expect((await tete.boundingBox()).y).toBe(0);
    // Le texte passe dessous : au centre de « Fermer », c'est bien lui qu'on touche.
    await fermer.click({ trial: true });
  }

  // Maj+Tab vers un lien caché sous la tête le ramène en dessous d'elle.
  const milieu = guide.getByRole('link', { name: 'Lien du milieu' });
  await guide.getByRole('link', { name: 'Lien de la fin' }).focus();
  await milieu.evaluate((lien) => {
    const d = lien.closest('dialog');
    d.scrollTop += lien.getBoundingClientRect().top - 20;
  });
  await page.keyboard.press('Shift+Tab');
  await expect(milieu).toBeFocused();
  const basDeTete = await tete.boundingBox();
  expect((await milieu.boundingBox()).y).toBeGreaterThanOrEqual(basDeTete.y + basDeTete.height);
});

test('REQ034_AC14 C-017 maquettes et captures : lien dans un nouvel onglet, image absente', async ({ page }) => {
  const maquettes = zone(page, 'maquettes');
  const image = maquettes.getByRole('img', { name: 'Maquette recherche' });
  await expect(image).toBeVisible();
  const liens = maquettes.getByRole('link');
  await expect(liens).toHaveCount(2);
  await expect(liens.filter({ has: page.getByRole('img') })).toHaveAccessibleName('Maquette recherche');
  await expect(liens.filter({ hasText: 'Ouvrir en grand' })).toHaveCount(1);
  for (const lien of await liens.all()) {
    await expect(lien).toHaveAttribute('href', 'maquette.svg');
    await expect(lien).toHaveAttribute('target', '_blank');
    await expect(lien).toHaveAttribute('rel', 'noopener');
  }
  await expect(maquettes.getByText('Image introuvable : absente')).toBeVisible();
  await expect(maquettes.getByRole('img')).toHaveCount(1);

  // Variante capture : son texte de remplacement, et un lien qui nomme l'image.
  const captures = zone(page, 'captures');
  const capture = captures.getByRole('img', { name: 'Le tableau de recettes' });
  await expect(capture).toBeVisible();
  const enGrand = captures.getByRole('link', { name: 'Ouvrir en grand : les colonnes du tableau' });
  await expect(enGrand).toHaveText('Ouvrir en grand');
  for (const lien of [enGrand, captures.getByRole('link', { name: 'Le tableau de recettes' })]) {
    await expect(lien).toHaveAttribute('href', 'capture.svg');
    await expect(lien).toHaveAttribute('target', '_blank');
    await expect(lien).toHaveAttribute('rel', 'noopener');
  }
  // Sur toute la largeur du contenu.
  const bloc = captures.locator('.images.capture').first();
  expect((await capture.boundingBox()).width).toBe((await bloc.boundingBox()).width);
  await expect(captures.getByText('Image introuvable : les statistiques')).toBeVisible();
  await expect(captures.getByText('La suite du guide.')).toBeVisible();
  await expect(captures.getByRole('link')).toHaveCount(2);
});

test('REQ046_AC11_AC16_AC18_REQ047_AC7_AC8 C-014 tableau à cocher : noms, états, clavier, raison, erreur, 390px', async ({
  page,
}) => {
  const tableau = zone(page, 'choix').getByRole('table');
  const rangee = (i) => tableau.locator('tbody tr').nth(i);
  const sessions = (nom) => tableau.getByRole('checkbox', { name: `Activer ${nom} dans les sessions` });
  const agents = (nom) => tableau.getByRole('checkbox', { name: `Rendre ${nom} utilisable par les agents` });
  await expect(tableau).toHaveClass('choix');
  const discussion = (nom) => tableau.getByRole('checkbox', { name: `Rendre ${nom} utilisable en discussion` });
  await expect(tableau.getByRole('columnheader')).toHaveText(
    ['MCP', 'Actif dans les sessions', 'Utilisable par les agents', 'Utilisable en discussion'],
  );

  // L'état en mots, à côté du nom, avec sa variante ; un nom reste du texte.
  const html = '<img src=x onerror="window.injecte=1">';
  const noms = ['context7', 'claude.ai Notion', 'postgres-recettes', 'figma', 'n'.repeat(60), html];
  await expect(tableau.getByRole('rowheader').locator('.nom')).toHaveText(
    ['Connecté', 'À connecter', 'En échec', 'Désactivé dans Claude Code', 'Connexion en cours', 'État inconnu']
      .map((etat, i) => `${noms[i]} ${etat}`),
  );
  const classes = await tableau.locator('.pastille-s').evaluateAll((p) => p.map((e) => e.className));
  expect(classes).toEqual(['oui', 'majeure', 'critique', '', 'mineure', ''].map((c) => `pastille-s ${c}`.trim()));
  await expect(tableau.locator('img')).toHaveCount(0);

  // Chaque case porte son nom ; sans choix, celle des agents n'est pas cochée.
  for (const nom of noms) {
    await expect(sessions(nom)).toHaveCount(1);
    await expect(agents(nom)).toBeChecked({ checked: nom === 'n'.repeat(60) });
    await expect(sessions(nom)).toBeChecked({ checked: nom !== 'figma' });
    await expect(discussion(nom)).toBeChecked({ checked: nom === 'figma' });
  }
  await expect(discussion('figma')).toBeEnabled();
  await expect(agents('figma')).toBeDisabled();
  await expect(agents('figma')).toHaveAccessibleDescription('Désactivé dans les sessions');
  await expect(rangee(3).locator('td').nth(1).locator('.aide')).toHaveText('Désactivé dans les sessions');
  await expect(tableau.locator('.aide')).toHaveCount(1);
  await expect(tableau.locator('input:disabled')).toHaveCount(1);

  // L'erreur d'une ligne, sous son nom.
  const erreur = rangee(2).getByRole('rowheader').getByRole('alert');
  await expect(erreur).toHaveText('Choix non enregistré : le fichier .kabiri/mcp.json ne peut pas être écrit. Réessaie.');
  await expect(tableau.getByRole('alert')).toHaveCount(1);
  expect((await erreur.boundingBox()).y).toBeGreaterThan((await rangee(2).locator('.nom').boundingBox()).y);

  // Au clavier : Tab atteint chaque case active, Espace la change, le focus reste.
  await sessions('context7').focus();
  for (const nom of noms) {
    await expect(sessions(nom)).toBeFocused();
    await page.keyboard.press('Tab');
    if (nom !== 'figma') {
      await expect(agents(nom)).toBeFocused();
      await page.keyboard.press('Tab');
    }
    await expect(discussion(nom)).toBeFocused();
    await page.keyboard.press('Tab');
  }
  await sessions('context7').focus();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Space');
  await expect(agents('context7')).toBeChecked();
  await expect(agents('context7')).toBeFocused();
  expect(await style(agents('context7'), 'outline-style')).not.toBe('none');

  // Décocher « sessions » décoche et désactive la case des agents ; recocher la rend utilisable.
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Space');
  await expect(sessions('context7')).not.toBeChecked();
  await expect(sessions('context7')).toBeFocused();
  await expect(agents('context7')).not.toBeChecked();
  await expect(agents('context7')).toBeDisabled();
  await expect(agents('context7')).toHaveAccessibleDescription('Désactivé dans les sessions');
  await page.keyboard.press('Space');
  await expect(sessions('context7')).toBeChecked();
  await expect(agents('context7')).toBeEnabled();
  await expect(agents('context7')).not.toBeChecked();
  await expect(agents('context7')).not.toHaveAttribute('aria-describedby');
  await expect(rangee(0).locator('.aide')).toHaveCount(0);
  expect(await journal(page)).toEqual([[0, 1, true], [0, 0, false], [0, 0, true]]);

  // Une mise à jour refait cases et erreur sans refaire la ligne : le focus reste.
  await sessions('context7').focus();
  await page.evaluate((texte) => {
    const { tableau, lignes } = window.galerie;
    tableau.maj(0, { ...lignes[0], erreur: texte });
    tableau.maj(2, { ...lignes[2], erreur: null });
  }, html);
  await expect(sessions('context7')).toBeFocused();
  await expect(tableau.getByRole('alert')).toHaveText(html);
  await expect(tableau.locator('img')).toHaveCount(0);

  // Cases de 18px dans une cellule cliquable, dans les deux thèmes.
  const cellule = rangee(1).locator('label').first();
  await expect(sessions('claude.ai Notion')).toHaveCSS('width', '18px');
  await expect(sessions('claude.ai Notion')).toHaveCSS('height', '18px');
  await expect(cellule).toHaveCSS('min-height', '44px');
  await cellule.click({ position: { x: 4, y: 4 } });
  await expect(sessions('claude.ai Notion')).not.toBeChecked();
  await cellule.click({ position: { x: 4, y: 4 } });
  for (const [accent, survol] of [
    ['rgb(92, 200, 255)', 'rgb(29, 40, 71)'],
    ['rgb(10, 102, 204)', 'rgb(238, 244, 255)'],
  ]) {
    await cellule.hover();
    await expect(cellule).toHaveCSS('background-color', survol);
    await expect(sessions('claude.ai Notion')).toHaveCSS('accent-color', accent);
    const desactivee = rangee(3).locator('label').nth(1);
    await desactivee.hover();
    await expect(desactivee).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');

    // À 1280px, colonnes de 120px ; à 390px, 74px, les trois cases de chaque ligne visibles et
    // aucun défilement de côté.
    for (const [width, colonne] of [[1280, 120], [390, 74]]) {
      await page.setViewportSize({ width, height: 800 });
      for (const entete of (await tableau.getByRole('columnheader').all()).slice(1)) {
        // Comme dans la maquette, « discussion » élargit sa colonne de moins d'un pixel à 390px.
        expect(Math.floor((await entete.boundingBox()).width)).toBe(colonne);
      }
    }
    await expect(tableau.getByRole('checkbox')).toHaveCount(18);
    for (const saisie of await tableau.getByRole('checkbox').all()) {
      // Au milieu de la fenêtre : au bord, un quart de pixel d'arrondi la ferait dire coupée.
      await saisie.evaluate((e) => e.scrollIntoView({ block: 'center' }));
      await expect(saisie).toBeInViewport({ ratio: 1 });
    }
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
    // La pastille passe alors sous le nom, à gauche ; en large, elle est à côté.
    const places = () =>
      Promise.all(['.nom', '.pastille-s'].map((s) => rangee(1).locator(s).boundingBox()));
    const [nom, dessous] = await places();
    expect(dessous.x).toBe(nom.x);
    expect(dessous.y).toBeGreaterThan(nom.y + 10);
    await page.setViewportSize({ width: 1280, height: 720 });
    const [large, aCote] = await places();
    expect(aCote.x).toBeGreaterThan(large.x + 10);
    await page.evaluate(() => (document.documentElement.dataset.theme = 'jour'));
  }
});

// C-021. `toast()` ajoute un toast ; son action est notée au journal.
const toast = (page, titre, texte = 'Copier la liste', attend = false) =>
  page.evaluate(
    ([titre, texte, attend]) => {
      const g = window.galerie;
      g.retirer ??= {};
      g.retirer[titre] = g.toast({ titre, texte, attend, action: () => g.journal.push(titre) });
    },
    [titre, texte, attend],
  );
// L'horloge arrêtée : aucun toast ne part pendant que le test regarde.
const figer = async (page) => {
  await page.clock.install();
  await page.clock.pauseAt(Date.now() + 1000);
};
const pile = (page) => page.locator('.toasts');
const toasts = (page) => pile(page).getByRole('button');
const leToast = (page, titre) => toasts(page).filter({ hasText: titre });
const titres = (page) => pile(page).locator('b').allTextContents();

test('REQ010_AC21 : un toast est un bouton à logo, titre et texte, `attend` à part, qui suit le thème affiché', async ({ page }) => {
  await figer(page);
  await toast(page, '#8 est prêt');
  await toast(page, 'En pause', 'les tests échouent', true);
  const information = leToast(page, '#8 est prêt');
  const attend = leToast(page, 'En pause');
  const logo = information.locator('svg.logo');
  await expect(logo).toHaveAttribute('aria-hidden', 'true');
  await expect(logo.locator('path')).toHaveCount(2);
  expect(await logo.boundingBox()).toMatchObject({ width: 24, height: 24 });
  await expect(information.locator('.texte')).toHaveText('Copier la liste');
  await expect(information.locator('b')).toHaveText('#8 est prêt');
  await expect(information).toHaveAttribute('type', 'button');
  await expect(information).toHaveClass('toast');
  await expect(attend).toHaveClass('toast attend');
  // Titre et texte sont du texte, jamais du HTML.
  await toast(page, '<b>7</b>', '<img src=x>');
  await expect(leToast(page, '<b>7</b>').locator('.texte')).toHaveText('<img src=x>');
  await expect(pile(page).getByRole('img')).toHaveCount(0);

  const couleurs = async (fond, survol, titre, alerte, accent) => {
    await page.mouse.move(600, 10);
    await expect(information).toHaveCSS('background-color', fond);
    await information.hover();
    await expect(information).toHaveCSS('background-color', survol);
    // Au clavier : le contour de focus.
    await attend.focus();
    await page.keyboard.press('Shift+Tab');
    await expect(information).toBeFocused();
    await expect(information).toHaveCSS('outline', `2px solid ${accent}`);
    await expect(information).toHaveCSS('outline-offset', '2px');
    await expect(information.locator('b')).toHaveCSS('color', titre);
    await expect(attend.locator('b')).toHaveCSS('color', alerte);
    await expect(logo).toHaveCSS('fill', accent);
  };
  const sombre = ['rgb(23, 32, 58)', 'rgb(29, 40, 71)', 'rgb(234, 240, 255)'];
  await couleurs(...sombre, 'rgb(255, 192, 92)', 'rgb(92, 200, 255)');
  await page.getByRole('button', { name: 'Passer au thème clair' }).click();
  const clair = ['rgb(255, 255, 255)', 'rgb(238, 244, 255)', 'rgb(18, 32, 63)'];
  await couleurs(...clair, 'rgb(138, 78, 0)', 'rgb(10, 102, 204)');
});

test('REQ010_AC16 : un toast arrive sans toucher au focus, à la saisie, au panneau, à l’onglet ni au défilement', async ({
  page,
}) => {
  await figer(page);
  await page.setViewportSize({ width: 1280, height: 400 });
  const saisie = zone(page, 'champs').getByLabel('Titre');
  const ongletActif = () =>
    page.evaluate(() => [location.href, document.querySelector('[aria-current=page]').textContent]);
  const arrive = async (titre, champ) => {
    await champ.fill('brouillon');
    await champ.evaluate((e) => e.setSelectionRange(2, 5));
    const avant = await page.evaluate(() => scrollY);
    const onglet = await ongletActif();
    await toast(page, titre);
    await expect(leToast(page, titre)).toBeVisible();
    await expect(champ).toBeFocused();
    await expect(champ).toHaveValue('brouillon');
    expect(await champ.evaluate((e) => [e.selectionStart, e.selectionEnd])).toEqual([2, 5]);
    expect(await page.evaluate(() => scrollY)).toBe(avant);
    expect(await ongletActif()).toEqual(onglet);
  };
  await arrive('#8 est prêt', saisie);

  await page.getByRole('button', { name: 'Ouvrir le ticket' }).click();
  const dialogue = page.getByRole('dialog', { name: 'Ticket' });
  await arrive('#8 est en cours', dialogue.getByLabel('Raison'));
  await expect(dialogue).toBeVisible();
});

test('REQ010_AC22 : part après 8 s ; le décompte s’arrête au survol, au focus et page masquée', async ({
  page,
}) => {
  await figer(page);
  const avance = (ms) => page.clock.runFor(ms);

  await toast(page, '#8 est prêt');
  await avance(7900);
  await expect(toasts(page)).toHaveCount(1);
  await avance(200);
  await expect(toasts(page)).toHaveCount(0);

  const masquer = (masquee) =>
    page.evaluate((masquee) => {
      Object.defineProperty(document, 'hidden', { configurable: true, get: () => masquee });
      document.dispatchEvent(new Event('visibilitychange'));
    }, masquee);
  const element = leToast(page, '#8 est en cours');
  const arrets = [
    [() => element.hover(), () => page.mouse.move(600, 10)],
    [() => element.focus(), () => element.blur()],
    [() => masquer(true), () => masquer(false)],
  ];
  for (const [arreter, reprendre] of arrets) {
    await toast(page, '#8 est en cours');
    await avance(3000);
    await arreter();
    await avance(20_000);
    await expect(element).toBeVisible();
    await reprendre();
    // Il reste 5 s, pas 8.
    await avance(4900);
    await expect(element).toBeVisible();
    await avance(200);
    await expect(element).toHaveCount(0);
  }

  // Arrivé page masquée, il attend qu'on la regarde.
  await masquer(true);
  await toast(page, '#9 est à trier');
  await avance(20_000);
  await expect(toasts(page)).toHaveCount(1);
  await masquer(false);
  await avance(8100);
  await expect(toasts(page)).toHaveCount(0);

  // La question n'attend plus : son toast part aussitôt, les autres restent.
  await toast(page, '#7 te pose une question', 'Stack : Laquelle ?', true);
  await toast(page, '#7 est fait');
  await page.evaluate(() => window.galerie.retirer['#7 te pose une question']());
  expect(await titres(page)).toEqual(['#7 est fait']);
});

test('REQ010_AC22 : trois toasts au plus, le plus récent en bas, le plus ancien part', async ({
  page,
}) => {
  await figer(page);
  for (const titre of ['#7 est fait', '#8 est en cours', 'En pause']) await toast(page, titre);
  expect(await titres(page)).toEqual(['#7 est fait', '#8 est en cours', 'En pause']);
  const hauts = [];
  for (const element of await toasts(page).all()) hauts.push((await element.boundingBox()).y);
  expect(hauts).toEqual([...hauts].sort((a, b) => a - b));

  await toast(page, '#8 te pose une question', 'Format : Lequel ?', true);
  expect(await titres(page)).toEqual(['#8 est en cours', 'En pause', '#8 te pose une question']);
});

test('REQ010_AC24_AC25 : panneau ouvert, les toasts restent devant le voile, cliquables et au clavier', async ({
  page,
}) => {
  await figer(page);
  const dansLePanneau = () => pile(page).evaluate((e) => e.parentElement.tagName);
  const enFin = () => page.evaluate(() => document.body.lastElementChild.className);
  const devant = (element) =>
    element.evaluate((e) => {
      const { x, y, width, height } = e.getBoundingClientRect();
      return e.contains(document.elementFromPoint(x + width / 2, y + height / 2));
    });
  // Un panneau de ticket, avec un envoi qui ne finit que sur commande.
  const ouvrir = (titre) =>
    page.evaluate((titre) => {
      const g = window.galerie;
      const envoyer = g.bouton('Envoyer la réponse', {
        action: g.envoyerDuPanneau(
          () =>
            new Promise((_, refuser) => {
              g.refuser = () => refuser(new Error('Refusé.'));
            }),
        ),
      });
      g.ouvert = g.montrer({
        titre,
        contenu: [g.champ({ libelle: 'Raison' }).element],
        actions: [envoyer],
      });
    }, titre);

  await toast(page, '#7 est fait');
  await ouvrir('Ticket 7');
  await toast(page, '#8 est prêt');
  const dialogue = page.getByRole('dialog');
  expect(await dansLePanneau()).toBe('DIALOG');
  for (const element of await toasts(page).all()) expect(await devant(element)).toBe(true);
  // La marge des blocs du panneau ne déplace pas la pile.
  await expect(pile(page)).toHaveCSS('margin-top', '0px');

  // Un clic entre deux toasts ne ferme pas le panneau.
  const [haut, bas] = [await toasts(page).nth(0).boundingBox(), await toasts(page).nth(1).boundingBox()];
  await page.mouse.click(haut.x + 40, (haut.y + haut.height + bas.y) / 2);
  await expect(dialogue).toBeVisible();

  // Tab les atteint après le panneau, puis revient au début.
  await dialogue.getByRole('button', { name: 'Envoyer la réponse' }).focus();
  await page.keyboard.press('Tab');
  await expect(leToast(page, '#7 est fait')).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(leToast(page, '#8 est prêt')).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(dialogue.getByRole('button', { name: 'Fermer' })).toBeFocused();

  // Un envoi désactive les boutons du panneau, pas les toasts.
  await dialogue.getByRole('button', { name: 'Envoyer la réponse' }).click();
  await expect(dialogue.getByRole('button', { name: 'Fermer' })).toBeDisabled();
  for (const element of await toasts(page).all()) await expect(element).toBeEnabled();
  await leToast(page, '#7 est fait').click();
  expect(await journal(page)).toEqual(['#7 est fait']);
  await expect(dialogue).toBeVisible();
  await page.evaluate(() => window.galerie.refuser());
  await expect(dialogue.getByRole('alert')).toHaveText('Refusé.');

  // Un panneau en remplace un autre : la pile suit, le toast garde le focus.
  await leToast(page, '#8 est prêt').focus();
  await ouvrir('Ticket 8');
  await expect(page.getByRole('dialog', { name: 'Ticket 8' })).toBeVisible();
  expect(await dansLePanneau()).toBe('DIALOG');
  await expect(leToast(page, '#8 est prêt')).toBeFocused();
  expect(await devant(leToast(page, '#8 est prêt'))).toBe(true);

  // La question n'attend plus : le panneau se vide, pas la pile.
  await page.evaluate(() => {
    window.galerie.ouvert.element.dataset.question = 'q1';
    window.galerie.suivreQuestion({ arrete: false, kanban: { questions: [] } });
  });
  await expect(dialogue.getByText("Cette question n'attend plus de réponse.")).toBeVisible();
  await expect(toasts(page)).toHaveCount(1);

  // Fermé, le panneau rend la pile à la page ; le toast garde le focus.
  await leToast(page, '#8 est prêt').focus();
  await page.keyboard.press('Escape');
  await expect(page.locator('dialog')).toHaveCount(0);
  expect(await enFin()).toBe('toasts');
  await expect(leToast(page, '#8 est prêt')).toBeFocused();

  // Ouvert depuis un bouton, Échap rend aussi le focus au toast, pas au bouton.
  const spec = page.getByRole('button', { name: 'Lire la spec' });
  await spec.focus();
  await ouvrir('Ticket 8');
  await leToast(page, '#8 est prêt').focus();
  await page.keyboard.press('Escape');
  await expect(page.locator('dialog')).toHaveCount(0);
  await expect(leToast(page, '#8 est prêt')).toBeFocused();

  // Sauf si le focus a été donné ailleurs avant l'événement « close ».
  await ouvrir('Ticket 8');
  await leToast(page, '#8 est prêt').focus();
  await spec.evaluate(async (ailleurs) => {
    window.galerie.ouvert.fermer();
    await null;
    ailleurs.focus();
  });
  await expect(page.locator('dialog')).toHaveCount(0);
  await expect(spec).toBeFocused();

  // Le décompte a continué pendant ces déplacements.
  await leToast(page, '#8 est prêt').blur();
  await ouvrir('Ticket 9');
  await page.clock.runFor(8100);
  await expect(toasts(page)).toHaveCount(0);

  // Hors de la pile, le voile ferme toujours.
  await toast(page, '#9 est à trier');
  await page.mouse.click(20, 100);
  await expect(page.locator('dialog')).toHaveCount(0);
  await expect(leToast(page, '#9 est à trier')).toBeVisible();
});

test('REQ010_AC25 : bouton dans une zone d’état présente au chargement, clavier, focus rendu', async ({
  page,
}) => {
  await figer(page);
  const html = readFileSync(`${RACINE}page/index.html`, 'utf8');
  const zoneVide = await page.evaluate((html) => {
    const lu = new DOMParser().parseFromString(html, 'text/html');
    return lu.querySelector('body > .toasts[role=status]')?.childElementCount;
  }, html);
  expect(zoneVide).toBe(0);
  await expect(pile(page)).toHaveAttribute('role', 'status');
  await expect(pile(page).locator('*')).toHaveCount(0);

  const saisie = zone(page, 'champs').getByLabel('Titre');
  await toast(page, '#7 est fait');
  await page.locator('main a[href]').last().focus();
  await page.keyboard.press('Tab');
  await expect(leToast(page, '#7 est fait')).toBeFocused();
  await expect(leToast(page, '#7 est fait')).toHaveAttribute('type', 'button');
  for (const touche of ['Enter', 'Space']) {
    await toast(page, `#8 ${touche}`);
    await saisie.focus();
    await leToast(page, `#8 ${touche}`).focus();
    await page.keyboard.press(touche);
    await expect(leToast(page, `#8 ${touche}`)).toHaveCount(0);
    await expect(saisie).toBeFocused();
  }
  expect(await journal(page)).toEqual(['#8 Enter', '#8 Space']);

  // Retiré par la page, ou poussé par un quatrième : le focus revient aussi.
  await leToast(page, '#7 est fait').focus();
  await page.evaluate(() => window.galerie.retirer['#7 est fait']());
  await expect(saisie).toBeFocused();
  for (const titre of ['Un', 'Deux', 'Trois']) await toast(page, titre);
  await leToast(page, 'Un').focus();
  await toast(page, 'Quatre');
  await expect(saisie).toBeFocused();

  // Le focus revient à un élément hors de la fenêtre sans que la page défile.
  await saisie.focus();
  await page.evaluate(() => scrollTo(0, document.body.scrollHeight));
  const enBas = await page.evaluate(() => scrollY);
  await leToast(page, 'Trois').focus();
  await page.keyboard.press('Enter');
  await expect(saisie).toBeFocused();
  expect(await page.evaluate(() => scrollY)).toBe(enBas);

  // L'élément a été redessiné entre-temps : retrouvé par son `data-cle`.
  await saisie.evaluate((e) => e.setAttribute('data-cle', 'titre'));
  await leToast(page, 'Deux').focus();
  await saisie.evaluate((e) => e.replaceWith(e.cloneNode()));
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-cle="titre"]')).toBeFocused();

  // Une action qui ouvre quelque chose garde le focus ; le panneau le rend à l'élément d'avant.
  await page.evaluate(() => {
    const g = window.galerie;
    g.toast({ titre: 'Ouvre', texte: 'x', action: () => g.montrer({ titre: 'Ouvert' }) });
  });
  await leToast(page, 'Ouvre').focus();
  await page.keyboard.press('Enter');
  const fermer = page.getByRole('dialog').getByRole('button', { name: 'Fermer' });
  await expect(fermer).toBeFocused();
  await fermer.click();
  const titre = page.locator('[data-cle="titre"]');
  await expect(titre).toBeFocused();

  // Panneau ouvert par la page pendant qu'un toast a le focus : le toast parti, le fermer rend le
  // focus à ce qui l'avait avant la pile.
  await toast(page, 'Parti');
  await leToast(page, 'Parti').focus();
  await page.evaluate(() => {
    window.galerie.montrer({ titre: 'Ouvert seul' });
    window.galerie.retirer.Parti();
  });
  await fermer.click();
  await expect(titre).toBeFocused();

  // Le focus a quitté la pile : un toast cliqué plus tard ne le ramène pas, la page ne défile pas.
  await page.setViewportSize({ width: 1280, height: 400 });
  await toast(page, 'Ancien');
  await leToast(page, 'Ancien').focus();
  await page.mouse.click(1270, 200);
  await expect(page.locator('body')).toBeFocused();
  await page.evaluate(() => scrollTo(0, document.body.scrollHeight));
  const bas = await page.evaluate(() => scrollY);
  expect(bas).toBeGreaterThan(0);
  await toast(page, 'Nouveau');
  await leToast(page, 'Nouveau').click();
  await expect(titre).not.toBeFocused();
  expect(await page.evaluate(() => scrollY)).toBe(bas);
});

test('REQ010_AC23_AC21 : en bas à gauche, en haut dans 390px, titre entier et texte sur deux lignes', async ({
  page,
}) => {
  await figer(page);
  await page.setViewportSize({ width: 390, height: 800 });
  const long = `Bash : https://exemple.test/${'recettes/'.repeat(30)}`;
  await toast(page, '#7 demande une autorisation', long, true);
  const element = toasts(page);
  expect(await element.boundingBox()).toMatchObject({ x: 16, y: 16, width: 358 });
  const deborde = () =>
    page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(await deborde()).toBe(0);
  const texte = element.locator('.texte');
  const lignes = await texte.evaluate(
    (e) => e.clientHeight / Number.parseFloat(getComputedStyle(e).lineHeight),
  );
  expect(Math.round(lignes)).toBe(2);
  expect(await texte.evaluate((e) => e.scrollHeight > e.clientHeight)).toBe(true);
  expect(await element.locator('b').evaluate((e) => e.scrollWidth <= e.clientWidth)).toBe(true);

  // Jusqu'à 640px : toute la largeur ; au-delà, 360px en bas à gauche.
  await page.setViewportSize({ width: 640, height: 800 });
  expect(await element.boundingBox()).toMatchObject({ x: 16, y: 16, width: 608 });
  await page.setViewportSize({ width: 1280, height: 800 });
  const boite = await element.boundingBox();
  expect(boite).toMatchObject({ x: 16, width: 360 });
  expect(boite.y + boite.height).toBe(784);

  // À 1280px, trois toasts ne couvrent ni les onglets, ni les avis, ni un panneau, même large.
  for (const titre of ['#8 est prêt', 'En pause']) await toast(page, titre, long);
  // Les avis en haut de la fenêtre, comme sous l'en-tête de la page.
  const libres = async (lieux) => {
    const haut = (await pile(page).boundingBox()).y;
    for (const lieu of await lieux.all()) {
      const { x, y, width, height } = await lieu.boundingBox();
      expect(y + height <= haut || x >= 376 || x + width <= 16).toBe(true);
    }
  };
  const onglets = page.getByRole('navigation', { name: 'Vues' }).getByRole('link');
  await expect(onglets).toHaveCount(10);
  await libres(onglets);
  await zone(page, 'avis').evaluate((e) => e.scrollIntoView());
  const avis = zone(page, 'avis').locator('.avis');
  await expect(avis).toHaveCount(3);
  await libres(avis);
  await page.getByRole('button', { name: 'Lire la spec' }).click();
  const panneau = await page.getByRole('dialog').boundingBox();
  expect(panneau.width).toBe(900);
  const { x, width } = await pile(page).boundingBox();
  expect(x + width).toBeLessThanOrEqual(panneau.x);
});

test('REQ045_AC8_AC12_AC13_AC15 C-022 journal : genres, textes exacts, HTML montré comme du texte, clavier, mise à jour en place', async ({
  page,
}) => {
  await page.evaluate(() => window.galerie.lire());
  const dialogue = page.getByRole('dialog', { name: 'Journal du ticket #38' });
  const liste = dialogue.getByRole('navigation', { name: 'Journaux de la session' });
  const agents = liste.getByRole('button');
  const zoneEntrees = (nom) => dialogue.getByRole('region', { name: `Journal : ${nom}` });
  const principale = zoneEntrees('Session principale');
  const entrees = principale.getByRole('listitem');
  const html = '<img src=x onerror="window.injecte=1">';
  const fermer = dialogue.getByRole('button', { name: 'Fermer' });
  await expect(fermer).toBeFocused();

  // La liste : la session principale, puis les sous-agents, chacun avec son état et sa tâche.
  await expect(agents).toHaveText([
    'Session principaleEn coursImporter une recette',
    `ExploreFiniChercher ${html}`,
    'factory:architecteEn cours',
  ]);
  await expect(agents.nth(0)).toHaveAttribute('aria-current', 'true');
  await expect(liste.locator('[aria-current]')).toHaveCount(1);
  await expect(dialogue.getByRole('heading', { level: 2 })).toHaveText('Session principale');

  // Chaque entrée : son heure avec les secondes, son genre en mots, son contenu.
  await expect(entrees.locator('.genre')).toHaveText([
    'Consigne',
    'Message',
    'Outil · Bash',
    'Résultat',
    'Résultat en erreur',
    'Outil · TodoWrite',
    'Résultat',
    'Résultat',
  ]);
  const heure = await page.evaluate(() => new Date('2026-12-25T14:20:51Z').toTimeString().slice(0, 8));
  await expect(entrees.locator('time')).toHaveText(Array(8).fill(heure));
  await expect(entrees.nth(0).locator('time')).toHaveAttribute('datetime', '2026-12-25T14:20:51Z');
  await expect(entrees.nth(0).locator('p')).toHaveText(`Lire la page ${html}`);
  await expect(entrees.nth(1).locator('p')).toContainText('<script>window.injecte=1</script>');
  await expect(entrees.nth(2).locator('pre')).toHaveText('node lire.js');
  await expect(entrees.nth(5).locator('pre')).toHaveCount(0);

  // Résultat replié sur sa première ligne ; en erreur, déplié ; vide, rien à déplier.
  const resultat = entrees.nth(3).locator('details');
  const erreur = entrees.nth(4).locator('details');
  await expect(resultat).not.toHaveAttribute('open');
  await expect(resultat.locator('summary')).toHaveText('Résultat · Sept ingrédients');
  await expect(resultat.locator('pre')).toBeHidden();
  await expect(erreur).toHaveAttribute('open');
  await expect(erreur.locator('summary')).toHaveText('Résultat en erreur · TypeError: null');
  await expect(erreur.locator('pre')).toHaveText('TypeError: null\n    at lire.js:18', {
    useInnerText: true,
  });
  await expect(entrees.nth(6)).toContainText('Résultat vide');
  await expect(entrees.nth(6).locator('details')).toHaveCount(0);

  // Textes exacts.
  await expect(principale.locator('.note').first()).toHaveText(
    '112 entrées plus anciennes ne sont pas montrées.',
  );
  await entrees.nth(7).locator('summary').click();
  await expect(entrees.nth(7).locator('.note')).toHaveText(
    'Texte coupé : 2 000 caractères montrés sur 48 213.',
  );
  await expect(entrees.nth(7).locator('.note')).toBeVisible();
  await entrees.nth(7).locator('summary').click();

  // Rien de ce texte n'est devenu un élément ni un script.
  await expect(dialogue.locator('img, script, b:has-text("Cinq étapes")')).toHaveCount(0);
  expect(await page.evaluate(() => window.injecte)).toBeUndefined();

  // Tab : « Fermer », la liste, les entrées et leurs résultats, puis retour à « Fermer ».
  const tab = async (lieux, touche = 'Tab') => {
    for (const lieu of lieux) {
      await page.keyboard.press(touche);
      await expect(lieu).toBeFocused();
    }
  };
  const resumes = principale.locator('summary');
  await fermer.focus();
  await tab([agents.nth(0), agents.nth(1), agents.nth(2), principale]);
  await tab([resumes.nth(0), resumes.nth(1), resumes.nth(2), fermer]);
  await tab([resumes.nth(2)], 'Shift+Tab');

  // Entrée et Espace déplient et replient un résultat.
  await resumes.nth(0).press('Enter');
  await expect(resultat).toHaveAttribute('open');
  await expect(resultat.locator('pre')).toContainText('<b>Cinq étapes</b>');
  await page.keyboard.press('Space');
  await expect(resultat).not.toHaveAttribute('open');
  await page.keyboard.press('Space');

  // Ajouter à la fin : ce qui est affiché reste tel quel, et « Voir la suite (3) » vient avant
  // les entrées dans l'ordre de Tab.
  await resumes.nth(0).focus();
  const premiere = await page.evaluate(() => {
    const { lecture, entrees } = window.galerie;
    const nouvelle = lecture.ajouter(entrees.slice(0, 3));
    lecture.suite(3);
    return nouvelle === lecture.zone.querySelectorAll('li')[8];
  });
  expect(premiere).toBe(true);
  await expect(entrees).toHaveCount(11);
  await expect(resultat).toHaveAttribute('open');
  await expect(resumes.nth(0)).toBeFocused();
  const suite = dialogue.getByRole('button', { name: 'Voir la suite (3)' });
  await agents.nth(2).focus();
  await tab([suite, principale]);
  await suite.press('Enter');
  await suite.press('Space');
  expect(await journal(page)).toEqual(['suite', 'suite']);
  // Le compte change sur le même bouton, qui garde le focus.
  await suite.focus();
  await page.evaluate(() => window.galerie.lecture.suite(4));
  await expect(dialogue.getByRole('button', { name: 'Voir la suite (4)' })).toBeFocused();
  await page.evaluate(() => window.galerie.lecture.suite(0));
  await expect(dialogue.getByRole('button', { name: /Voir la suite/ })).toHaveCount(0);

  // La liste se met à jour en place : mêmes boutons, focus gardé, un nouveau à la fin.
  await agents.nth(2).focus();
  await page.evaluate(() => {
    const { lecture, journaux } = window.galerie;
    journaux[2].fini = true;
    journaux.push({ id: 'a3', nom: 'Sous-agent', fini: false });
    lecture.lister(journaux, null);
  });
  await expect(agents.nth(2)).toBeFocused();
  await expect(agents.nth(2)).toHaveText('factory:architecteFini');
  await expect(agents.nth(3)).toHaveText('Sous-agentEn cours');

  // Entrée choisit un journal qui n'existe pas encore ; Espace, un journal en cours de lecture.
  await agents.nth(1).press('Enter');
  await expect(agents.nth(1)).toHaveAttribute('aria-current', 'true');
  await expect(liste.locator('[aria-current]')).toHaveCount(1);
  const absent = 'Pas encore de journal. Il s\'affichera ici dès que la session commencera à écrire.';
  await expect(zoneEntrees('Explore')).toHaveText(absent);
  await expect(dialogue.getByRole('heading', { level: 2 })).toHaveText('Explore');
  // Les premières entrées remplacent le texte.
  await page.evaluate(() => window.galerie.lecture.ajouter(window.galerie.entrees.slice(0, 1)));
  await expect(zoneEntrees('Explore')).not.toContainText(absent);
  await expect(zoneEntrees('Explore').getByRole('listitem')).toHaveCount(1);
  await agents.nth(2).press('Space');
  await expect(agents.nth(2)).toHaveAttribute('aria-current', 'true');
  await expect(zoneEntrees('factory:architecte').getByRole('status')).toHaveText(
    'Lecture du journal…',
  );

  // Une seule entrée non montrée, au singulier.
  await page.evaluate(() =>
    window.galerie.lecture.ouvrir('Explore', { existe: true, avant: 1, entrees: [] }),
  );
  await expect(zoneEntrees('Explore').locator('.note')).toHaveText(
    "1 entrée plus ancienne n'est pas montrée.",
  );

  // Session terminée : les autres journaux ne se choisissent plus.
  await page.evaluate(() => {
    const { lecture, journaux } = window.galerie;
    lecture.lister(journaux, 'a2', { termine: true });
  });
  await expect(agents.nth(2)).toBeEnabled();
  for (const autre of [0, 1, 3]) await expect(agents.nth(autre)).toBeDisabled();
  await expect(liste.locator('.pastille-s')).toHaveText(Array(4).fill('Fini'));
});

test('REQ045_AC18 C-022 journal en 390px : liste au-dessus, deux zones qui défilent, aucun défilement horizontal', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 740 });
  await page.evaluate(() => {
    const { lecture, lire } = window.galerie;
    const long = `https://exemple.test/${'recettes'.repeat(60)}`;
    lire();
    const journaux = Array.from({ length: 12 }, (_, i) => ({
      id: i || null,
      nom: long,
      tache: long,
      fini: i > 0,
    }));
    lecture.lister(journaux, null);
    const entree = (genre, outil) => ({ heure: '2026-12-25T14:20:51Z', genre, outil, texte: long });
    const entrees = [entree('message'), entree('outil', long), entree('resultat'), entree('erreur')];
    lecture.ouvrir(long, { existe: true, avant: 0, entrees: [...entrees, ...entrees, ...entrees] });
    lecture.suite(3);
  });
  const dialogue = page.getByRole('dialog');
  const liste = dialogue.locator('.agents');
  const entrees = dialogue.locator('.entrees');

  const hautes = await liste.boundingBox();
  const basses = await entrees.boundingBox();
  expect(hautes.y + hautes.height).toBeLessThanOrEqual(basses.y);
  expect(hautes.height).toBeLessThanOrEqual(0.3 * 740 + 1);
  for (const lieu of [liste, entrees]) {
    expect(await lieu.evaluate((e) => e.scrollHeight > e.clientHeight)).toBe(true);
    await lieu.evaluate((e) => e.scrollTo(0, 100));
    expect(await lieu.evaluate((e) => e.scrollTop)).toBe(100);
  }
  const zones = { page: page.locator('html'), dialogue, liste, entrees };
  for (const [nom, lieu] of Object.entries(zones)) {
    expect(await lieu.evaluate((e) => e.scrollWidth - e.clientWidth), nom).toBeLessThanOrEqual(0);
  }
  // Le panneau ne défile pas : seules ses deux zones le font.
  expect(await dialogue.evaluate((e) => e.scrollHeight - e.clientHeight)).toBeLessThanOrEqual(0);
  const bouton = await dialogue.getByRole('button', { name: 'Voir la suite (3)' }).boundingBox();
  expect(bouton.x + bouton.width).toBeLessThanOrEqual(390);
});

// Les styles calculés d'une entrée et de la liste, pour comparer le panneau et la page.
const stylesDuJournal = (lieu) =>
  lieu.evaluate((racine) => {
    const lus = {
      '.agents ul': ['display', 'listStyleType', 'margin', 'padding', 'rowGap'],
      '.agents li': ['display', 'padding', 'borderTopWidth'],
      '.agent': ['color', 'fontSize', 'whiteSpace', 'textAlign'],
      '.entree:nth-child(3)': ['display', 'justifyContent', 'columnGap', 'padding', 'borderTop'],
      '.entree:nth-child(3) > time': ['color', 'fontSize', 'fontVariantNumeric'],
      '.entree:nth-child(3) > div': ['color', 'fontSize', 'whiteSpace', 'minWidth'],
      '.entree:nth-child(3) pre': [
        ...['margin', 'padding', 'backgroundColor', 'borderRadius', 'overflowX'],
        ...['fontFamily', 'fontSize', 'lineHeight', 'whiteSpace', 'overflowWrap'],
      ],
    };
    return Object.fromEntries(
      Object.entries(lus).map(([selecteur, proprietes]) => {
        const style = getComputedStyle(racine.querySelector(selecteur));
        return [selecteur, Object.fromEntries(proprietes.map((p) => [p, style[p]]))];
      }),
    );
  });

test('REQ081_AC20 C-022 journal dans la page : hauteur gardée à l’arrivée d’une entrée, de « Voir la suite » et d’un avis, liste au-dessus à 390px', async ({
  page,
}) => {
  await page.clock.install();
  await page.evaluate(() => window.galerie.lire());
  const duPanneau = await stylesDuJournal(page.getByRole('dialog'));
  await page.getByRole('dialog').getByRole('button', { name: 'Fermer' }).click();

  const debut = await page.evaluate(() => window.galerie.entrees.slice(0, 3));
  const message = { ...debut[1], texte: 'Je lis les pages.' };
  const journaux = [{ id: null, nom: 'Session principale', tache: 'Importer', fini: false }];
  let panne;
  let suite;
  let repondre;
  let attendue;
  await page.route(`${ORIGINE}/donnees/journal.json*`, async (route) => {
    await attendue;
    if (panne) return route.abort();
    const depuis = Number(new URL(route.request().url()).searchParams.get('depuis'));
    let entrees = [];
    if (!depuis) entrees = [...debut, ...Array(20).fill(message)];
    else if (depuis === 23) entrees = suite;
    const position = depuis ? depuis + entrees.length : 23;
    return route.fulfill({ json: { journaux, existe: true, avant: 0, entrees, position } });
  });

  for (const [largeur, hauteur, voulue] of [
    [1280, 720, 0.52 * 720],
    [390, 740, 0.64 * 740],
  ]) {
    await page.setViewportSize({ width: largeur, height: hauteur });
    panne = false;
    suite = [];
    attendue = new Promise((ok) => {
      repondre = ok;
    });
    await page.evaluate(() => window.galerie.suivreDansLaPage());
    const cadre = page.locator('.journal.page');
    const corps = cadre.locator('.corps');
    const liste = cadre.locator('.agents');
    const zoneEntrees = cadre.locator('.entrees');
    const entrees = zoneEntrees.getByRole('listitem');
    const hauteurDe = async (lieu) => (await lieu.boundingBox()).height;
    const gardee = async () => expect(await hauteurDe(cadre)).toBeCloseTo(voulue, 0);

    await expect(zoneEntrees).toHaveText('Lecture du journal…');
    await gardee();
    repondre();
    await expect(entrees).toHaveCount(23);
    await gardee();
    const zoneAvant = await hauteurDe(zoneEntrees);

    // Une entrée, puis « Voir la suite » : la zone des entrées ne bouge pas.
    suite = [message];
    await page.clock.runFor(1000);
    await expect(entrees).toHaveCount(24);
    await expect(cadre.getByRole('button', { name: 'Voir la suite (1)' })).toBeVisible();
    await gardee();
    expect(await hauteurDe(zoneEntrees)).toBe(zoneAvant);

    // L'avis de lecture prend sa place sur le corps, sans agrandir le journal.
    panne = true;
    await page.clock.runFor(1000);
    const avis = cadre.locator('.avis');
    await expect(avis).toHaveText('Le journal ne se met plus à jour. Kabiri réessaie tout seul.');
    await gardee();
    const [haut, bas, dedans] = [
      await avis.boundingBox(),
      await corps.boundingBox(),
      await cadre.boundingBox(),
    ];
    expect(haut.y + haut.height).toBeLessThanOrEqual(bas.y);
    expect(bas.y + bas.height).toBeLessThanOrEqual(dedans.y + dedans.height + 0.5);
    expect(await zoneEntrees.evaluate((e) => e.scrollHeight > e.clientHeight)).toBe(true);
    // La lecture reprend : l'avis part.
    panne = false;
    await page.clock.runFor(1000);
    await expect(avis).toHaveCount(0);
    await gardee();

    const listeLa = await liste.boundingBox();
    const entreesLa = await zoneEntrees.boundingBox();
    if (largeur === 390) {
      expect(listeLa.y + listeLa.height).toBeLessThanOrEqual(entreesLa.y);
    } else {
      expect(listeLa.x + listeLa.width).toBeLessThanOrEqual(entreesLa.x);
      expect(await stylesDuJournal(cadre)).toEqual(duPanneau);
    }
  }
});

test('REQ048_AC11_AC13_AC18_REQ049_AC2_AC14 C-023 liste d’éléments, listes en pleine largeur, date, texte à lire, 390px', async ({
  page,
}) => {
  const nomLong = 'm'.repeat(80);
  const parametreLong = 'p'.repeat(60);
  const html = '<img src=x onerror="window.injecte=1">';

  // C-023 avec un bouton : nom et détail en texte, bouton nommé d'après l'élément, désactivable.
  const liste = zone(page, 'modèles').getByRole('list');
  await expect(liste).toHaveClass('elements');
  const lignes = liste.getByRole('listitem');
  await expect(lignes.locator(':scope > span')).toHaveText(
    [
      'Corriger un bug3 paramètres',
      'ArrêtéAucun paramètre',
      `${nomLong}1 paramètre`,
      `${html}2 paramètres`,
    ],
  );
  await expect(lignes.locator('small')).toHaveText([
    '3 paramètres',
    'Aucun paramètre',
    '1 paramètre',
    '2 paramètres',
  ]);
  await expect(liste.locator('img')).toHaveCount(0);
  const modifier = liste.getByRole('button', { name: 'Modifier le modèle Corriger un bug' });
  await expect(modifier).toHaveText('Modifier');
  expect((await modifier.boundingBox()).height).toBeGreaterThanOrEqual(44);
  await expect(lignes.nth(0)).toHaveCSS('font-size', '14px');
  await expect(lignes.locator('small').first()).toHaveCSS('font-size', '13px');
  await expect(lignes.locator(':scope > span').first()).toHaveCSS('font-weight', '600');
  await expect(liste.getByRole('button', { name: 'Modifier le modèle Arrêté' })).toBeDisabled();
  await modifier.focus();
  await page.keyboard.press('Enter');
  expect(await journal(page)).toEqual(['modifier Corriger un bug']);
  await expect(liste.getByRole('button', { name: `Modifier le modèle ${nomLong}` })).toHaveCount(1);

  // Une liste existante garde son libellé sur la même ligne.
  const periode = zone(page, 'champs').getByRole('combobox', { name: 'Période' });
  await expect(periode).not.toHaveClass('saisie');
  await expect(periode.locator('xpath=..')).toHaveJSProperty('tagName', 'LABEL');

  await page.getByRole('button', { name: 'Remplir un modèle' }).click();
  const dialogue = page.getByRole('dialog', { name: 'Nouveau ticket' });

  // Liste de choix en pleine largeur sous son libellé ; valeur et libellé séparés.
  const modele = dialogue.getByRole('combobox', { name: 'Modèle', exact: true });
  await expect(modele).toHaveClass('saisie');
  await expect(modele.locator('option')).toHaveText(['Sans modèle', 'Sans modèle', nomLong]);
  await expect(modele).toHaveValue('');
  await modele.selectOption('m1');
  await expect(modele).toHaveValue('m1');
  const libelle = await dialogue.locator('label.lib', { hasText: 'Modèle' }).boundingBox();
  const cadre = await modele.boundingBox();
  expect(cadre.y).toBeGreaterThanOrEqual(libelle.y + libelle.height);
  expect(cadre.width).toBe((await modele.locator('xpath=..').boundingBox()).width);

  // AC-048-13 : une liste nommée par paramètre, ses quatre types, le nom en `code`.
  const types = dialogue.getByRole('list');
  await expect(types.locator('code')).toHaveText(['site', 'date_limite', parametreLong]);
  for (const [nom, type] of [['site', 'court'], ['date_limite', 'date'], [parametreLong, 'court']]) {
    const choix = types.getByRole('combobox', { name: `Type de ${nom}` });
    await expect(choix).toHaveValue(type);
    await expect(choix.locator('option')).toHaveText(['Texte court', 'Texte long', 'Nombre', 'Date']);
    expect((await choix.boundingBox()).height).toBeGreaterThanOrEqual(44);
  }

  // AC-049-2 : un champ par type ; un nombre négatif ou à virgule est gardé tel quel.
  const court = dialogue.getByRole('textbox', { name: 'site', exact: true });
  await expect(court).toHaveJSProperty('tagName', 'INPUT');
  const long = dialogue.getByRole('textbox', { name: 'ingredients' });
  await expect(long).toHaveJSProperty('tagName', 'TEXTAREA');
  await long.fill('farine\nœufs');
  await expect(long).toHaveValue('farine\nœufs');
  const nombre = dialogue.getByRole('textbox', { name: parametreLong });
  for (const valeur of ['-2,5', '3.14']) {
    await nombre.fill(valeur);
    await expect(nombre).toHaveValue(valeur);
  }
  const date = dialogue.getByLabel('date_limite', { exact: true });
  await expect(date).toHaveAttribute('type', 'date');
  await expect(date).toHaveClass('saisie');
  await date.fill('2027-01-15');
  await expect(date).toHaveValue('2027-01-15');

  // Plusieurs champs en faute : les erreurs se montrent sans déplacer le focus.
  await modele.focus();
  await page.evaluate(() => {
    const { court, date } = window.galerie.saisies;
    court.montrer('Remplis « site ».');
    date.montrer('Remplis « date_limite ».');
  });
  await expect(dialogue.getByRole('alert')).toHaveText([
    'Remplis « site ».',
    'Remplis « date_limite ».',
  ]);
  for (const [champ, message] of [[court, 'Remplis « site ».'], [date, 'Remplis « date_limite ».']]) {
    await expect(champ).toHaveAttribute('aria-invalid', 'true');
    await expect(champ).toHaveAccessibleDescription(message);
    await expect(champ).toHaveCSS('border-top-color', 'rgb(255, 133, 147)');
  }
  await expect(modele).toBeFocused();
  await page.evaluate(() => window.galerie.saisies.date.montrer());
  await expect(date).not.toHaveAttribute('aria-invalid');
  await expect(dialogue.getByRole('alert')).toHaveCount(1);

  // Le texte du modèle : dans la police du texte, avec ses `${…}`, jamais interprété.
  const texte = dialogue.locator('pre.modele-texte');
  await expect(texte).toContainText('Importer ${site} avant le ${date_limite}.');
  await expect(texte).toContainText(html);
  await expect(dialogue.locator('img')).toHaveCount(0);
  await expect(texte).toHaveCSS('font-size', '14px');
  expect(await style(texte, 'font-family')).toBe(await style(page.locator('body'), 'font-family'));

  // À 390px, dans les deux thèmes : ni la page ni le panneau ne défilent de côté, et chaque
  // contrôle est visible en entier.
  await page.setViewportSize({ width: 390, height: 740 });
  const sansDefilement = async (lieux) => {
    for (const lieu of lieux) {
      expect(await lieu.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0);
    }
  };
  const entiers = async (controles) => {
    for (const controle of controles) {
      await controle.scrollIntoViewIfNeeded();
      await expect(controle).toBeInViewport({ ratio: 1 });
    }
  };
  // L'erreur d'un nom de 60 caractères passe aussi à la ligne.
  await page.evaluate((nom) => window.galerie.saisies.nombre.montrer(`Remplis « ${nom} ».`), parametreLong);
  for (const theme of ['nuit', 'jour']) {
    await page.evaluate((t) => (document.documentElement.dataset.theme = t), theme);
    await sansDefilement([page.locator('html'), dialogue]);
    await entiers([modele, court, long, nombre, date, ...(await types.getByRole('combobox').all())]);
  }
  await dialogue.getByRole('button', { name: 'Fermer' }).click();
  for (const theme of ['nuit', 'jour']) {
    await page.evaluate((t) => (document.documentElement.dataset.theme = t), theme);
    await sansDefilement([page.locator('html')]);
    const boutons = await liste.getByRole('button').all();
    expect(boutons).toHaveLength(4);
    await entiers(boutons);
    // Le bouton garde sa largeur à côté du nom long, qui passe à la ligne.
    const [large, etroit] = await Promise.all([0, 2].map((i) => boutons[i].boundingBox()));
    expect(etroit.width).toBe(large.width);
    expect((await lignes.nth(2).boundingBox()).height).toBeGreaterThan(
      (await lignes.nth(0).boundingBox()).height,
    );
  }
});

test('REQ053_AC9_AC19 C-016 variante liens : adresses, ponctuation, noms, balises, image, attributs', async ({
  page,
}) => {
  const demandes = [];
  page.on('request', (requete) => demandes.push(requete.url()));
  const rendre = (texte, options = { liens: true }) =>
    page.evaluate(
      ([t, o]) =>
        document
          .querySelector('main')
          .replaceChildren(window.galerie.C.texteMisEnForme(t, o ?? undefined)),
      [texte, options],
    );
  const liens = page.locator('main a');
  const adresses = () => liens.evaluateAll((l) => l.map((a) => [a.getAttribute('href'), a.textContent]));
  const nue = (adresse) => [adresse, adresse];

  // Une adresse nue : le texte est l'adresse entière, sans la ponctuation qui la suit.
  for (const [texte, adresse] of [
    ['Voir https://a.test/x.', 'https://a.test/x'],
    ['Voir https://a.test/x, puis.', 'https://a.test/x'],
    ['https://a.test/x; https', 'https://a.test/x'],
    ['https://a.test/x: ici', 'https://a.test/x'],
    ['Est-ce https://a.test/x?!', 'https://a.test/x'],
    ['« http://a.test/x»…', 'http://a.test/x'],
    ['(voir https://a.test/x).', 'https://a.test/x'],
    ['[voir https://a.test/x]', 'https://a.test/x'],
    ['https://a.test/Rust_(langage)', 'https://a.test/Rust_(langage)'],
    ['(https://a.test/a[0])', 'https://a.test/a[0]'],
    ['https://a.test/a_b*c**d|e?q=1&r=(2)#f', 'https://a.test/a_b*c**d|e?q=1&r=(2)#f'],
    ['Voir <https://a.test/x>.', 'https://a.test/x'],
    ['https://a.test/web/*', 'https://a.test/web/*'],
  ]) {
    await rendre(texte);
    expect(await adresses(), texte).toEqual([nue(adresse)]);
    const attendu = texte.replace(/<|>/g, '');
    await expect(page.locator('main p'), texte).toHaveText(attendu);
  }

  // Partout où le texte est mis en forme ; dans le gras aussi, dont les « ** » ne sont pas pris.
  await rendre(
    [
      '# Titre https://titre.test',
      '**Gras https://gras.test** et **https://seul.test/a*b**',
      '',
      '- puce https://puce.test',
      '',
      '| Tête https://tete.test | B |',
      '|---|---|',
      '| https://case.test/a_b | 2 |',
    ].join('\n'),
  );
  expect(await adresses()).toEqual(
    [
      'https://titre.test',
      'https://gras.test',
      'https://seul.test/a*b',
      'https://puce.test',
      'https://tete.test',
      'https://case.test/a_b',
    ].map(nue),
  );
  await expect(page.locator('main p b')).toHaveText(['Gras https://gras.test', 'https://seul.test/a*b']);
  await expect(page.locator('main p')).not.toContainText('**');

  // Un nom : suivi du domaine entre parenthèses, hors du lien et en texte discret.
  await rendre(
    'Lire [les liens **secrets**](https://www.w3.org/TR/x_(y)/), [`code`](https://c.test:8/a) et ![un plan](https://img.test/plan.png).',
  );
  expect(await adresses()).toEqual([
    ['https://www.w3.org/TR/x_(y)/', 'les liens secrets'],
    ['https://c.test:8/a', 'code'],
    ['https://img.test/plan.png', 'un plan'],
  ]);
  await expect(page.locator('main p')).toHaveText(
    'Lire les liens secrets (www.w3.org), code (c.test) et un plan (img.test).',
  );
  await expect(page.locator('main p .doux')).toHaveText(['(www.w3.org)', '(c.test)', '(img.test)']);
  await expect(liens.locator('.doux')).toHaveCount(0);
  await expect(liens.first().locator('b')).toHaveText('secrets');
  await expect(page.locator('main img')).toHaveCount(0);
  // Un nom vide ne donne pas un lien sans texte.
  await rendre('[](https://vide.test/a)');
  expect(await adresses()).toEqual([nue('https://vide.test/a')]);

  // Chaque lien s'ouvre dans un nouvel onglet, se voit sans la couleur et le dit au survol.
  await rendre('https://a.test et [b](https://b.test)');
  await expect(liens).toHaveCount(2);
  for (const lien of await liens.all()) {
    await expect(lien).toHaveAttribute('target', '_blank');
    await expect(lien).toHaveAttribute('rel', 'noopener noreferrer');
    await expect(lien).toHaveAttribute('title', "S'ouvre dans un nouvel onglet");
  }

  // Tout le reste reste du texte : ni lien, ni élément, ni chargement.
  for (const texte of [
    'javascript:alert(1) [a](javascript:alert(1))',
    'data:text/html,x [b](data:text/html,x) file:///etc/passwd [c](/chemin) www.a.test',
    '<img src=x onerror="window.injecte=1"> <script>window.injecte=1</script> <a href=x>y</a>',
    'https:// et http://[',
    '`https://a.test` et `[n](https://a.test)`',
    '```\nhttps://a.test\n```',
  ]) {
    await rendre(texte);
    await expect(liens, texte).toHaveCount(0);
    await expect(page.locator('main :is(img, script)'), texte).toHaveCount(0);
    const visible = texte.replace(/`+/g, '').trim();
    await expect(page.locator('main .texte-md'), texte).toHaveText(visible);
  }
  expect(await page.evaluate(() => window.injecte)).toBeUndefined();
  expect(demandes.filter((url) => !url.startsWith('http://galerie.test/'))).toEqual([]);

  // Un gras jamais fermé, plein d'adresses, est mis en forme sans figer la page.
  await rendre(`**${'https://a.test/abcdefghij '.repeat(12)}`);
  await expect(liens).toHaveCount(12);

  // Ni avec une trentaine de codes.
  await rendre(`**Fichiers ${'`a.rs`, '.repeat(30)}`);
  await expect(page.locator('main code')).toHaveCount(30);

  // En italique, l'étoile qui ferme n'est pas dans l'adresse.
  await rendre('*https://a.test* puis *voir https://b.test*.');
  expect(await adresses()).toEqual(['https://a.test', 'https://b.test'].map(nue));
  await expect(page.locator('main p')).toHaveText('*https://a.test* puis *voir https://b.test*.');

  // Un nom coupé par un retour à la ligne de Windows.
  await rendre('[un\r\nnom](https://a.test/x)');
  expect(await adresses()).toEqual([['https://a.test/x', expect.stringMatching(/^un\s+nom$/)]]);

  // Sans l'option, les rapports, les specs et le guide ne changent pas.
  await rendre('Voir https://a.test et [n](https://b.test) **gras**', null);
  await expect(liens).toHaveCount(0);
  await expect(page.locator('main p')).toHaveText('Voir https://a.test et [n](https://b.test) gras');
});

test('REQ053_AC16_AC17_AC22_AC23_REQ055_AC10 C-024 fil et saisie collée : états, question finie, Tab, textes larges', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.clock.setFixedTime(new Date(2026, 11, 28, 15, 0));
  await page.evaluate(() => {
    const { C, discussion, noter } = window.galerie;
    const toi = (contenu, etat, date = new Date(2026, 11, 28, 14, 20)) =>
      C.echange({ auteur: 'toi', date: date.toISOString(), contenu, etat });
    const agent = (contenu, etat) =>
      C.echange({ auteur: 'agent', date: new Date(2026, 11, 28, 14, 4).toISOString(), contenu, etat });
    const sansReponse = (pastille, variante, phrase) => ({
      pastille,
      variante,
      phrase,
      action: C.bouton('Renvoyer', { action: noter(`renvoyer ${pastille}`) }),
    });
    const question = { pastille: 'Question', variante: 'neutre' };
    const finie = (reponse) =>
      C.questionFinie({ sujet: 'Durée du lien', question: 'À qui envoyer ?', reponse });
    const liste = Array.from({ length: 40 }, (_, i) => `- Source ${i} : https://s.test/${i}`);
    discussion([
      toi('Un <b>message</b>\n**brut** https://brut.test', undefined, new Date(2026, 11, 26, 14, 2)),
      agent(C.texteMisEnForme(liste.join('\n'), { liens: true })),
      agent(finie('À des proches'), question),
      agent(finie(undefined), question),
      agent(C.attente("L'agent prépare sa réponse…")),
      toi('Ancien', { pastille: 'Arrêté', variante: 'neutre', phrase: 'Tu as arrêté la réponse.', action: null }),
      toi('Arrêt', sansReponse('Arrêté', 'neutre', 'Tu as arrêté la réponse.')),
      toi('Coupure', sansReponse('Interrompu', 'alerte', "Kabiri s'est arrêté pendant la réponse.")),
      toi('Panne', sansReponse('Sans réponse', 'erreur', "Claude Code a rendu une erreur : limite d'utilisation atteinte.")),
      agent(
        C.texteMisEnForme(
          [
            `| ${Array.from({ length: 14 }, (_, i) => `Colonne ${i}`).join(' | ')} |`,
            '',
            '```',
            'x'.repeat(300),
            '```',
            '',
            `Longue : https://long.test/${'a'.repeat(300)}`,
          ].join('\n'),
          { liens: true },
        ),
      ),
    ]);
  });

  const fil = page.getByRole('list', { name: 'Fil de la discussion' });
  await expect(fil).toHaveJSProperty('tagName', 'OL');
  const echanges = fil.locator(':scope > li');
  await expect(echanges).toHaveCount(10);

  // Un message de l'humain : auteur, heure, texte brut avec ses retours à la ligne, à droite.
  const premier = echanges.first();
  await expect(premier).toHaveClass('echange toi');
  await expect(premier.locator('.qui b')).toHaveText('Toi');
  await expect(premier.locator('time')).toHaveText('26 déc., 14:02');
  const attendue = await page.evaluate(() => new Date(2026, 11, 26, 14, 2).toISOString());
  await expect(premier.locator('time')).toHaveAttribute('datetime', attendue);
  await expect(premier.locator('.carte .texte')).toHaveText(
    'Un <b>message</b>\n**brut** https://brut.test',
    { useInnerText: true },
  );
  await expect(premier.locator('.texte :is(a, b)')).toHaveCount(0);
  await expect(premier.locator('.suite, .pastille-s')).toHaveCount(0);
  const bordDroit = async (lieu) => {
    const b = await lieu.boundingBox();
    return b.x + b.width;
  };
  expect(await bordDroit(premier.locator('.carte'))).toBeCloseTo(await bordDroit(premier), 0);
  expect((await premier.locator('.carte').boundingBox()).width).toBeLessThanOrEqual(
    (await premier.boundingBox()).width * 0.85,
  );
  await expect(echanges.nth(1).locator('.qui b')).toHaveText('Agent');
  await expect(echanges.nth(1).locator('time')).toHaveText('14:04');
  await expect(echanges.nth(1).locator('.carte')).toHaveCount(0);
  // Sans carte et sur toute la largeur, dans la taille du texte : la classe « agent » du journal
  // (C-022) ne s'y applique pas.
  await expect(echanges.nth(1)).toHaveCSS('border-top-width', '0px');
  await expect(echanges.nth(1)).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
  await expect(echanges.nth(1)).toHaveCSS('padding-top', '0px');
  await expect(echanges.nth(1)).toHaveCSS('font-size', '15px');
  await expect(echanges.nth(1).locator('.qui b')).toHaveCSS('font-size', '13px');
  expect((await echanges.nth(1).boundingBox()).width).toBe((await fil.boundingBox()).width);
  await expect(echanges.nth(4).locator('.attente')).toHaveText("L'agent prépare sa réponse…");

  // Une question finie : sa pastille neutre, le sujet, la question, la réponse ou son absence.
  for (const [rang, reponse] of [
    [2, 'Ta réponse : À des proches'],
    [3, 'Sans réponse'],
  ]) {
    const question = echanges.nth(rang);
    await expect(question.locator('.pastille-s')).toHaveClass('pastille-s');
    await expect(question.locator('.pastille-s')).toHaveText('Question');
    await expect(question.locator('.repondu')).toHaveText(['Durée du lien', 'À qui envoyer ?', reponse]);
    await expect(question.locator(':is(input, textarea, button)')).toHaveCount(0);
  }

  // Sans action : la pastille et la phrase restent, sans bouton.
  await expect(echanges.nth(5).locator('.pastille-s')).toHaveText('Arrêté');
  await expect(echanges.nth(5).locator('.suite p')).toHaveText('Tu as arrêté la réponse.');
  await expect(echanges.nth(5).getByRole('button')).toHaveCount(0);

  // Arrêté, interrompu, en erreur : pastille, phrase et « Renvoyer », lié à sa phrase.
  const champ = page.getByRole('textbox', { name: 'Ton message' });
  await champ.fill('La suite');
  for (const [rang, pastille, classe, phrase] of [
    [6, 'Arrêté', 'pastille-s', 'Tu as arrêté la réponse.'],
    [7, 'Interrompu', 'pastille-s majeure', "Kabiri s'est arrêté pendant la réponse."],
    [8, 'Sans réponse', 'pastille-s critique', "Claude Code a rendu une erreur : limite d'utilisation atteinte."],
  ]) {
    const message = echanges.nth(rang);
    await expect(message.locator('.pastille-s')).toHaveText(pastille);
    await expect(message.locator('.pastille-s')).toHaveClass(classe);
    await expect(message.locator('.suite p')).toHaveText(phrase);
    const renvoyer = message.getByRole('button', { name: 'Renvoyer' });
    await expect(renvoyer).toHaveAccessibleDescription(phrase);
    await renvoyer.click();
  }
  expect(await journal(page)).toEqual(['renvoyer Arrêté', 'renvoyer Interrompu', 'renvoyer Sans réponse']);
  await expect(champ).toHaveValue('La suite');

  // La ligne d'état : toujours là, vide au repos, écrite par `dire`, raison du bouton.
  const etat = page.locator('.collee').getByRole('status');
  await expect(etat).toHaveText('');
  await expect(etat).toHaveClass('aide');
  await page.evaluate(() => window.galerie.collee.dire("L'agent a répondu."));
  await expect(etat).toHaveText("L'agent a répondu.");
  const envoyer = page.getByRole('button', { name: 'Envoyer', exact: true });
  await expect(envoyer).toHaveAccessibleDescription("L'agent a répondu.");

  // La saisie est dans le flux, sous le fil : elle ne couvre rien. `--h-saisie` suit sa hauteur.
  const saisie = page.locator('.carte.collee');
  await expect(saisie).toHaveCSS('position', 'static');
  const hauteurSuit = () =>
    expect
      .poll(async () => {
        const ecrite = await page.evaluate(() =>
          Number.parseFloat(document.documentElement.style.getPropertyValue('--h-saisie')),
        );
        return Math.abs(ecrite - (await saisie.boundingBox()).height);
      })
      .toBeLessThanOrEqual(1);
  await hauteurSuit();
  await champ.evaluate((c) => (c.style.height = '240px'));
  await hauteurSuit();
  await champ.evaluate((c) => (c.style.height = ''));
  await expect(page.locator('html')).toHaveCSS('scroll-padding-bottom', 'auto');

  // Longue adresse, tableau et code : la page ne défile pas de côté, les blocs larges défilent.
  const large = echanges.last();
  for (const width of [390, 768, 1280]) {
    await page.setViewportSize({ width, height: 844 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth), `${width}`).toBe(width);
    expect(await bordDroit(large.getByRole('link'))).toBeLessThanOrEqual(width);
    for (const bloc of [large.locator('.defile'), large.locator('pre')]) {
      expect(await bordDroit(bloc)).toBeLessThanOrEqual(width);
      await expect(bloc).toHaveCSS('overflow-x', 'auto');
      expect(await bloc.evaluate((e) => e.scrollWidth - e.clientWidth), `${width}`).toBeGreaterThan(0);
    }
  }
  // Le dernier élément ne réserve pas de vide.
  await expect(large).toHaveCSS('min-height', 'auto');
});

// C-024, la zone qui défile : 40 messages, une proposition à la demande, comme la vue les posera.
const remplirLaZone = (page, hauteur) =>
  page.evaluate((h) => {
    const { C, zonerLeFil } = window.galerie;
    zonerLeFil(h);
    const message = (n) =>
      C.echange({
        auteur: n % 2 ? 'toi' : 'agent',
        contenu: n % 2 ? `Message ${n}` : C.texteMisEnForme(`Message ${n}, [source](https://s.test/${n})`, { liens: true }),
      });
    const fil = C.fil(Array.from({ length: 40 }, (_, i) => message(i + 1)));
    const { zone } = window.galerie;
    zone.changer(() => zone.contenu.append(fil));
    zone.placerEnBas();
  }, hauteur);
// Deux images : le dessin est fait, les observateurs sont passés.
const dessin = (page) =>
  page.evaluate(() => new Promise((fini) => requestAnimationFrame(() => requestAnimationFrame(fini))));
// Le fil est en bas, sans « Aller en bas ».
const filEnBas = (conversation, aller) => async (quand) => {
  const reste = () => conversation.evaluate((e) => e.scrollHeight - e.clientHeight - e.scrollTop);
  await expect.poll(reste, quand).toBeLessThanOrEqual(1);
  await expect(aller, quand).toHaveCount(0);
};
// Fait arriver un contenu par `changer`.
const arriver = async (page, genre) => {
  await page.evaluate((g) => {
    const { C, zone } = window.galerie;
    const fil = zone.contenu.querySelector('.echanges');
    const haut = (contenu) => C.echange({ auteur: 'agent', contenu });
    zone.changer(() => {
      if (g === 'message') fil.append(C.echange({ auteur: 'toi', contenu: 'Une idée\n'.repeat(8) }));
      if (g === 'attente') fil.append(haut(C.attente('L’agent prépare sa réponse…')));
      if (g === 'question') {
        const { element } = C.question({ sujet: 'Lien', question: 'Qui ?', options: [{ libelle: 'Moi' }, { libelle: 'Eux' }] });
        fil.append(haut(element));
      }
      if (g === 'réponse') fil.append(haut(C.texteMisEnForme('- point\n'.repeat(20))));
      if (g === 'proposition') {
        const demandes = Array.from({ length: 10 }, (_, i) => ({ titre: `Ticket ${i + 1}`, texte: 'But : lire' }));
        zone.contenu.append(C.proposition({ demandes, texteMax: 4000, creer() {} }).element);
      }
      // Ce qui précède la lecture change de hauteur, et le premier message est refait.
      if (g === 'au-dessus') {
        fil.firstElementChild.replaceWith(haut(C.texteMisEnForme('- avant\n'.repeat(10))));
      }
    });
  }, genre);
  await dessin(page);
};

test('REQ070_AC3_AC4_AC5_AC7_AC9_AC11_AC15_REQ055_AC11_REQ056_AC13 C-024 zone de fil : suivre, rester, « Aller en bas », clavier', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await remplirLaZone(page, 500);
  const conversation = zone(page, 'Conversation');
  const aller = page.getByRole('button', { name: 'Aller en bas' });
  const champ = page.getByRole('textbox', { name: 'Ton message' });
  const enBas = filEnBas(conversation, aller);
  // Remonté par l'humain, à la molette : le 10e message au milieu de la zone.
  const dixieme = page.getByRole('listitem').filter({ hasText: 'Message 10,' });
  const hautDuDixieme = async () => (await dixieme.boundingBox()).y;
  const remonter = async () => {
    const [cadre, message] = [await conversation.boundingBox(), await dixieme.boundingBox()];
    await conversation.hover();
    await page.mouse.wheel(0, message.y - cadre.y - 40);
    await expect(aller).toBeVisible();
    await expect.poll(async () => Math.abs((await hautDuDixieme()) - cadre.y - 40)).toBeLessThanOrEqual(2);
  };

  // La situation de départ : le fil dépasse la zone, placé en bas, sans bouton.
  expect(await conversation.evaluate((e) => e.scrollHeight > 3 * e.clientHeight)).toBe(true);
  await expect(conversation).toHaveJSProperty('tagName', 'SECTION');
  await expect(conversation).toHaveAttribute('tabindex', '0');
  await expect(conversation).toHaveCSS('cursor', 'auto');
  await enBas('au départ');

  // En bas, ce qui arrive est suivi, sans toucher à la saisie ni à la page, qui pourrait défiler.
  await page.evaluate(() => (document.body.style.minHeight = '2000px'));
  await champ.fill('Ma suite');
  await champ.evaluate((c) => c.setSelectionRange(1, 4));
  const saisieIntacte = async () => {
    await expect(champ).toBeFocused();
    await expect(champ).toHaveValue('Ma suite');
    expect(await champ.evaluate((c) => [c.selectionStart, c.selectionEnd])).toEqual([1, 4]);
    expect(await page.evaluate(() => scrollY)).toBe(0);
  };
  const genres = ['message', 'attente', 'question', 'réponse', 'proposition'];
  for (const genre of genres) {
    const avant = await conversation.evaluate((e) => e.scrollHeight);
    await arriver(page, genre);
    expect(await conversation.evaluate((e) => e.scrollHeight), genre).toBeGreaterThan(avant);
    await enBas(genre);
    await saisieIntacte();
  }

  // Remonté, mais l'événement `scroll` pas encore passé : un dessin ne ramène pas en bas.
  const remonte = await page.evaluate(() => {
    const { zone } = window.galerie;
    const defile = zone.element.querySelector('.defile');
    defile.scrollTop = 0;
    zone.changer(() => {});
    return defile.scrollTop;
  });
  expect(remonte).toBe(0);
  await expect(aller).toBeVisible();

  // Remonté, ce qui arrive, même au-dessus, ne déplace pas ce qu'on lit ; la sélection de texte et
  // le choix d'une question restent.
  await remplirLaZone(page, 500);
  await arriver(page, 'question');
  await page.getByRole('radio', { name: 'Eux' }).check();
  await remonter();
  await champ.fill('Ma suite');
  await champ.evaluate((c) => c.setSelectionRange(1, 4));
  const place = await hautDuDixieme();
  for (const genre of [...genres, 'au-dessus']) {
    await arriver(page, genre);
    expect(Math.abs((await hautDuDixieme()) - place), genre).toBeLessThanOrEqual(1);
    await expect(aller, genre).toBeVisible();
    await saisieIntacte();
    await expect(page.getByRole('radio', { name: 'Eux' }).first(), genre).toBeChecked();
  }
  await dixieme.evaluate((e) => getSelection().selectAllChildren(e.querySelector('.texte-md')));
  await arriver(page, 'réponse');
  expect(await page.evaluate(() => getSelection().toString())).toContain('Message 10,');

  // « Aller en bas », à la souris puis au clavier : en bas, bouton retiré, focus sur la zone, et le
  // suivi reprend. Revenir en bas à la molette aussi.
  for (const [quand, agir] of [
    ['à la souris', () => aller.click()],
    [
      'au clavier',
      async () => {
        await aller.focus();
        await page.keyboard.press('Enter');
      },
    ],
  ]) {
    await remonter();
    await agir();
    await enBas(quand);
    await expect(conversation, quand).toBeFocused();
    await arriver(page, 'message');
    await enBas(`suivi repris ${quand}`);
  }
  await remonter();
  await champ.focus();
  await conversation.hover();
  await page.mouse.wheel(0, 100_000);
  await enBas('à la molette');
  await expect(champ).toBeFocused();
  await arriver(page, 'message');
  await enBas('suivi repris à la molette');

  // Le bouton a le focus et le fil arrive en bas autrement : le focus va à la zone.
  for (const [quand, agir] of [
    ['molette, focus sur le bouton', () => conversation.hover().then(() => page.mouse.wheel(0, 100_000))],
    ['placerEnBas', () => page.evaluate(() => window.galerie.zone.placerEnBas())],
  ]) {
    await remonter();
    await aller.focus();
    await agir();
    await enBas(quand);
    await expect(conversation, quand).toBeFocused();
  }
  // `placerEnBas` relance le suivi sans toucher au focus.
  await remonter();
  await champ.focus();
  await page.evaluate(() => window.galerie.zone.placerEnBas());
  await enBas('placerEnBas');
  await expect(champ).toBeFocused();

  // La place du fil change : saisie plus haute, titre, avis, fenêtre. En bas, il y reste.
  await remplirLaZone(page, 700);
  const hauteurDeZone = () => conversation.evaluate((e) => e.clientHeight);
  for (const [quand, agir] of [
    ['saisie plus haute', () => champ.evaluate((c) => (c.style.height = '160px'))],
    ['titre reçu', () => page.evaluate(() => (window.galerie.titreDeZone.textContent = 'Titre long '.repeat(30)))],
    [
      'avis',
      () =>
        page.evaluate(() =>
          window.galerie.vue.prepend(window.galerie.C.avis({ debut: 'Avis.', texte: 'Lis-moi.' })),
        ),
    ],
    ['fenêtre', () => page.evaluate(() => (window.galerie.vue.style.height = '900px'))],
    ['largeur', () => page.setViewportSize({ width: 390, height: 720 })],
  ]) {
    const avant = await conversation.evaluate((e) => [e.clientWidth, e.clientHeight].join());
    await agir();
    await expect.poll(() => conversation.evaluate((e) => [e.clientWidth, e.clientHeight].join()), quand).not.toBe(avant);
    await dessin(page);
    await enBas(quand);
  }

  // Ouvrir un ticket n'est pas un contenu qui arrive : rien ne défile, le bouton apparaît.
  await page.setViewportSize({ width: 1280, height: 720 });
  await remplirLaZone(page, 500);
  await arriver(page, 'proposition');
  const region = zone(page, 'Proposition de tickets');
  const position = () => conversation.evaluate((e) => e.scrollTop);
  const avantOuverture = await position();
  await region.locator('summary').last().evaluate((s) => (s.parentElement.open = true));
  await expect(aller).toBeVisible();
  expect(await position()).toBe(avantOuverture);
  // Le suivi s'est arrêté : le message qui arrive ne déplace pas le ticket ouvert.
  const hautDuTicket = async () => (await region.locator('summary').last().boundingBox()).y;
  const placeDuTicket = await hautDuTicket();
  await arriver(page, 'message');
  expect(Math.abs((await hautDuTicket()) - placeDuTicket)).toBeLessThanOrEqual(1);
  await expect(aller).toBeVisible();

  // Au clavier : Tab prend la zone, les touches la font défiler, sans la page.
  await remplirLaZone(page, 500);
  await page.getByRole('heading', { name: 'Titre' }).click();
  await page.keyboard.press('Tab');
  await expect(conversation).toBeFocused();
  for (const [touche, sens] of [
    ['PageUp', -1],
    ['ArrowUp', -1],
    ['PageDown', 1],
    ['Home', -1],
    ['End', 1],
  ]) {
    const avant = await position();
    await page.keyboard.press(touche);
    await expect.poll(async () => Math.sign((await position()) - avant), touche).toBe(sens);
    // Le défilement du clavier est animé : attendre qu'il se pose.
    let dernier;
    const posee = async () => {
      const precedente = dernier;
      dernier = await position();
      return dernier === precedente;
    };
    await expect.poll(posee, touche).toBe(true);
  }
  expect(await page.evaluate(() => scrollY)).toBe(0);
  await enBas('après End');

  // Tout ce que Tab atteint est visible en entier, au-dessus d'« Aller en bas » et de la saisie.
  await conversation.evaluate((e) => (e.scrollTop = 0));
  await expect(aller).toBeVisible();
  const visible = async (lieu, quand) => {
    const [cadre, boite] = [await conversation.boundingBox(), await lieu.boundingBox()];
    const bouton = (await aller.count()) ? await aller.boundingBox() : null;
    expect(boite.y, quand).toBeGreaterThanOrEqual(cadre.y);
    expect(boite.y + boite.height, quand).toBeLessThanOrEqual(bouton?.y ?? cadre.y + cadre.height);
  };
  await conversation.focus();
  const liens = conversation.getByRole('link');
  for (let i = 0; i < 20; i++) {
    await page.keyboard.press('Tab');
    await expect(liens.nth(i)).toBeFocused();
    await visible(liens.nth(i), `lien ${i}`);
  }
  for (let i = 18; i >= 12; i--) {
    await page.keyboard.press('Shift+Tab');
    await expect(liens.nth(i)).toBeFocused();
    await visible(liens.nth(i), `lien ${i} en remontant`);
  }

  // Un élément plus haut que la zone se montre par son début ; un clic ne déplace rien.
  await page.evaluate(() => {
    const { C, zone } = window.galerie;
    const code = C.texteMisEnForme(`\`\`\`\n${`${'x'.repeat(300)}\n`.repeat(60)}\`\`\``);
    zone.changer(() => zone.contenu.replaceChildren(C.h('p', null, C.h('a', { href: '#avant' }, 'Avant')), ...Array.from({ length: 12 }, () => C.h('p', null, 'Texte.')), code, C.h('p', null, 'Après.')));
    zone.contenu.querySelector('a').focus();
    zone.element.querySelector('.defile').scrollTop = 0;
  });
  const bloc = conversation.locator('pre');
  expect((await bloc.boundingBox()).height).toBeGreaterThan(await hauteurDeZone());
  await page.keyboard.press('Tab');
  await expect(bloc).toBeFocused();
  const ecartAuDebut = async () => (await bloc.boundingBox()).y - (await conversation.boundingBox()).y;
  expect(await ecartAuDebut()).toBeGreaterThanOrEqual(0);
  expect(await ecartAuDebut()).toBeLessThanOrEqual(16);
  await champ.focus();
  await conversation.evaluate((e) => (e.scrollTop += 300));
  const avantClic = await position();
  expect(await ecartAuDebut()).toBeLessThan(0);
  const cadre = await conversation.boundingBox();
  await page.mouse.click(cadre.x + 40, cadre.y + 40);
  await dessin(page);
  expect(await position()).toBe(avantClic);

  // Le champ « Texte » d'un ticket, atteint avec Tab : en entier au-dessus d'« Aller en bas ».
  // La hauteur donnée est celle qui laisse au fil sa place réelle sur cet écran.
  for (const [width, height, hauteur] of [
    [390, 844, 300],
    [1280, 720, 500],
  ]) {
    await page.setViewportSize({ width, height });
    await remplirLaZone(page, hauteur);
    await arriver(page, 'proposition');
    await region.locator('summary').first().evaluate((s) => {
      s.parentElement.open = true;
      s.focus();
    });
    const texte = region.getByRole('textbox', { name: 'Texte' });
    await page.keyboard.press('Tab');
    await page.keyboard.press('Tab');
    await expect(texte).toBeFocused();
    await expect(aller).toBeVisible();
    await visible(texte, `Texte ${width}`);
    // `100cqh` : la hauteur de la zone sans ses marges intérieures.
    const cqh = await conversation.evaluate(
      (e) => e.clientHeight - Number.parseFloat(getComputedStyle(e).paddingTop) - Number.parseFloat(getComputedStyle(e).paddingBottom),
    );
    const permise = Math.max(80, cqh - 36);
    expect((await texte.boundingBox()).height).toBeCloseTo(Math.min(240, permise), 0);
    expect(await texte.evaluate((e) => Number.parseFloat(getComputedStyle(e).maxHeight))).toBeCloseTo(permise, 0);
  }
});

test('REQ053_AC28_AC30_AC32_REQ070_AC7_AC9_AC12_AC14_AC15 C-024 question ouverte : zone, saisie serrée, clavier, toasts', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.evaluate(() => {
    window.galerie.monterLaDiscussion();
    const { C, zone } = window.galerie;
    const messages = Array.from({ length: 40 }, (_, i) =>
      C.echange({
        auteur: 'agent',
        contenu: C.texteMisEnForme(`Message ${i + 1}, [source](https://s.test/${i})`, { liens: true }),
      }),
    );
    zone.changer(() => zone.contenu.append(C.fil(messages)));
    zone.placerEnBas();
  });
  const conversation = zone(page, 'Conversation');
  const filet = conversation.locator('..');
  const questions = zone(page, "Question de l'agent");
  const aller = page.getByRole('button', { name: 'Aller en bas' });
  const champ = page.getByRole('textbox', { name: 'Ton message' });
  const collee = page.locator('.carte.collee');
  const enBas = filEnBas(conversation, aller);
  const boite = (lieu) => lieu.boundingBox();
  const hauteur = async (lieu) => (await boite(lieu)).height;
  const bas = async (lieu) => {
    const { y, height } = await boite(lieu);
    return y + height;
  };
  // Une demande, puis une seconde ; `inactive` : Kabiri arrêté.
  const poser = (nombre, inactive = false) =>
    page.evaluate(
      ([n, inactif]) => {
        const g = window.galerie;
        g.formes ??= [g.formulaire('Durée du lien', 'Portée'), g.formulaire('Format')];
        g.questions.montrer(g.formes.slice(0, n), inactif);
        if (!g.questions.element.isConnected) g.collee.element.before(g.questions.element);
      },
      [nombre, inactive],
    );
  const retirer = () => page.evaluate(() => window.galerie.questions.element.remove());

  // Sans question : pas de zone, et la saisie a sa forme ordinaire.
  await expect(questions).toHaveCount(0);
  await enBas('au départ');
  // Une hauteur choisie avec la poignée.
  await champ.evaluate((c) => (c.style.height = '160px'));
  const texte = Array.from({ length: 20 }, (_, i) => `Ligne ${i + 1}`).join('\n');
  await champ.fill(texte);
  const curseur = texte.indexOf('Ligne 11') - 1; // à la fin de la 10e ligne
  await champ.evaluate((c, i) => {
    c.setSelectionRange(i, i);
    c.scrollTop = 0;
    c.blur();
  }, curseur);
  await page.getByRole('button', { name: 'Nouvelle discussion' }).focus();
  expect(await hauteur(champ)).toBe(160);
  await enBas('saisie haute');

  // La question s'ouvre : entre le fil et la saisie, et le fil reste en bas.
  await poser(1);
  await expect(questions).toHaveJSProperty('tagName', 'SECTION');
  await expect(questions.locator('form')).toHaveCount(1);
  expect(
    await questions.evaluate((q) => [
      q.previousElementSibling.classList.contains('zone'),
      q.nextElementSibling.classList.contains('collee'),
    ]),
  ).toEqual([true, true]);
  await enBas('question ouverte');

  // Le champ : une ligne, la ligne du curseur visible, ni le texte, ni le curseur, ni le focus
  // changés.
  expect(await hauteur(champ)).toBe(44);
  // La place de la 10e ligne dans le champ, d'après son défilement.
  const ligneDuCurseur = () =>
    champ.evaluate((c) => {
      const s = getComputedStyle(c);
      const [haut, ligne] = [Number.parseFloat(s.paddingTop), Number.parseFloat(s.lineHeight)];
      const debut = haut + 9 * ligne - c.scrollTop;
      return { debut, fin: debut + ligne, cadre: c.clientHeight };
    });
  await expect.poll(async () => (await ligneDuCurseur()).debut).toBeGreaterThanOrEqual(0);
  const ligne = await ligneDuCurseur();
  expect(ligne.fin).toBeLessThanOrEqual(ligne.cadre);
  await expect(champ).toHaveValue(texte);
  expect(await champ.evaluate((c) => [c.selectionStart, c.selectionEnd])).toEqual([curseur, curseur]);
  await expect(page.getByRole('button', { name: 'Nouvelle discussion' })).toBeFocused();
  // Une autre discussion ou un autre onglet, puis retour : la vue gardée quitte la page, où le
  // champ perd son défilement, et le curseur est de nouveau montré.
  await page.evaluate(() => (window.galerie.gardee = document.querySelector('.discussion')));
  await page.evaluate(() => window.galerie.gardee.remove());
  await dessin(page);
  await page.evaluate(() => document.querySelector('.avec-historique').append(window.galerie.gardee));
  await expect.poll(async () => (await ligneDuCurseur()).debut).toBeGreaterThanOrEqual(0);
  await expect.poll(() => champ.evaluate((c) => c.scrollTop)).toBeGreaterThan(0);
  const revenue = await ligneDuCurseur();
  expect(revenue.fin).toBeLessThanOrEqual(revenue.cadre);
  // Il défile dans sa hauteur.
  await expect(champ).toHaveCSS('overflow-y', 'auto');
  await champ.hover();
  const avantMolette = await champ.evaluate((c) => c.scrollTop);
  await page.mouse.wheel(0, 100);
  await expect.poll(() => champ.evaluate((c) => c.scrollTop)).toBeGreaterThan(avantMolette);
  expect(await hauteur(champ)).toBe(44);

  // La question finie, il reprend sa hauteur ; rouverte avec une longue ligne repliée, le curseur
  // au milieu se voit encore.
  await retirer();
  await expect(questions).toHaveCount(0);
  expect(await hauteur(champ)).toBe(160);
  await expect(champ).toHaveValue(texte);
  await enBas('question finie');
  const repliee = `${'mot '.repeat(200)}ICI ${'mot '.repeat(200)}`;
  await champ.fill(repliee);
  await champ.evaluate((c, i) => {
    c.setSelectionRange(i, i);
    c.scrollTop = 0;
  }, repliee.indexOf('ICI'));
  await champ.blur();
  await poser(1);
  await expect.poll(() => champ.evaluate((c) => c.scrollTop)).toBeGreaterThan(0);
  expect(
    await champ.evaluate((c) => c.scrollTop + c.clientHeight < c.scrollHeight - 100),
    'au milieu, pas à la fin',
  ).toBe(true);
  // Le curseur est à l'écran : écrire là où il est ne fait pas défiler le champ.
  const defilement = await champ.evaluate((c) => c.scrollTop);
  await champ.evaluate((c) => c.focus({ preventScroll: true }));
  await page.keyboard.type('x');
  expect(await champ.evaluate((c) => c.scrollTop)).toBe(defilement);
  await champ.fill('Et si je change d’avis ?');

  // `montrer` garde les formulaires déjà là, avec leurs choix, et retire les autres.
  const proches = questions.getByRole('radio', { name: /proches/ }).first();
  await proches.check();
  await proches.focus();
  await page.evaluate(() => (window.galerie.premier = document.querySelector('.a-repondre form')));
  await poser(2);
  await expect(questions.locator('form')).toHaveCount(2);
  await expect(questions.locator('legend')).toHaveText(['Durée du lien', 'Portée', 'Format']);
  await expect(proches).toBeFocused();
  await expect(proches).toBeChecked();
  expect(
    await page.evaluate(() => window.galerie.premier === document.querySelector('.a-repondre form')),
  ).toBe(true);
  await poser(1);
  await expect(questions.locator('form')).toHaveCount(1);

  // Kabiri arrêté : tout reste visible, avec les choix, mais inactif ; la zone prend le focus avec
  // Tab et défile au clavier. Un bouton en cours d'envoi garde son état.
  await expect(questions).not.toHaveAttribute('tabindex');
  await poser(1, true);
  await expect(questions.locator('form')).toBeVisible();
  await expect(proches).toBeVisible();
  await expect(proches).toBeChecked();
  for (const controle of await questions.locator('input, textarea, button').all()) {
    await expect(controle).toBeDisabled();
  }
  await expect(questions).toHaveAttribute('tabindex', '0');
  await conversation.evaluate((e) => e.querySelector('li:last-child a').focus());
  await page.keyboard.press('Tab');
  await expect(questions).toBeFocused();
  const defilee = () => questions.evaluate((e) => e.scrollTop);
  await questions.evaluate((e) => (e.scrollTop = 0));
  await page.keyboard.press('PageDown');
  await expect.poll(defilee).toBeGreaterThan(0);
  await poser(1, false);
  await expect(questions).not.toHaveAttribute('tabindex');
  const envoi = questions.getByRole('button', { name: 'Envoyer la réponse' });
  await expect(envoi).toBeEnabled();
  await expect(proches).toBeEnabled();
  await envoi.evaluate((b) => {
    b.disabled = true;
    b.setAttribute('aria-busy', 'true');
  });
  await poser(1, false);
  await expect(envoi).toBeDisabled();
  await envoi.evaluate((b) => {
    b.disabled = false;
    b.removeAttribute('aria-busy');
  });

  // Le focus donné à « Conversation » ne fait rien défiler.
  await conversation.evaluate((e) => (e.scrollTop = 100));
  await champ.focus();
  await page.evaluate(() => window.galerie.zone.prendreLeFocus());
  await expect(conversation).toBeFocused();
  expect(await conversation.evaluate((e) => e.scrollTop)).toBe(100);

  // Tout ce que Tab atteint se voit, sans que la saisie, « Aller en bas » ni le bouton collé le
  // cachent : en entier, ou par son début s'il est plus grand que la place.
  const visible = async (lieu, cadre, limite, quand) => {
    const [c, b] = [await boite(cadre), await boite(lieu)];
    const fond = Math.min(c.y + c.height, limite ? (await boite(limite)).y : Infinity);
    expect(b.y, quand).toBeGreaterThanOrEqual(c.y);
    if (b.height <= fond - c.y) expect(b.y + b.height, quand).toBeLessThanOrEqual(fond);
    else expect(b.y - c.y, quand).toBeLessThanOrEqual(16);
  };
  for (const [width, height] of [
    [390, 844],
    [768, 1024],
    [1280, 720],
  ]) {
    const quand = `${width}`;
    await page.setViewportSize({ width, height });
    await page.evaluate(() => window.galerie.zone.placerEnBas());
    await enBas(quand);
    // Les hauteurs : fil, questions, saisie ; rien ne se couvre et la page ne défile pas.
    expect(await hauteur(filet), quand).toBeGreaterThanOrEqual(96);
    expect(await hauteur(questions), quand).toBeGreaterThanOrEqual(width <= 640 ? 128 : 240);
    expect(await bas(filet), quand).toBeLessThanOrEqual((await boite(questions)).y);
    expect(await bas(questions), quand).toBeLessThanOrEqual((await boite(collee)).y);
    expect(
      await page.evaluate(() => document.documentElement.scrollHeight - innerHeight),
      quand,
    ).toBe(0);
    // La saisie serrée : une ligne avec « Envoyer » ; jusqu'à 640px, sans carte.
    const envoyer = page.getByRole('button', { name: 'Envoyer', exact: true });
    const arreter = page.getByRole('button', { name: 'Arrêter la réponse' });
    expect(await hauteur(champ), quand).toBe(44);
    await expect(champ).toHaveCSS('resize', 'none');
    expect((await boite(envoyer)).y, quand).toBe((await boite(champ)).y);
    expect((await boite(arreter)).y === (await boite(champ)).y, quand).toBe(width > 640);
    await expect(collee).toHaveCSS('border-top-width', width > 640 ? '1px' : '0px');
    expect((await boite(collee.getByRole('status'))).y, quand).toBeGreaterThan((await boite(envoyer)).y);
    // L'erreur du champ : sur toute la largeur, en dernière ligne ; le champ garde sa ligne.
    await page.evaluate(() => window.galerie.saisie.montrer('Écris ton message avant de l’envoyer.'));
    const erreur = collee.getByRole('alert');
    await expect(erreur).toBeInViewport({ ratio: 1 });
    const [e, c, etat] = [await boite(erreur), await boite(collee), await boite(collee.getByRole('status'))];
    expect(e.y, quand).toBeGreaterThanOrEqual(etat.y + etat.height);
    expect(e.width, quand).toBeGreaterThanOrEqual(c.width - 34);
    expect(await hauteur(champ), quand).toBe(44);
    await page.evaluate(() => window.galerie.saisie.montrer(''));
    await expect(erreur).toBeHidden();

    // Au clavier, dans le fil puis dans la question.
    await conversation.evaluate((x) => (x.scrollTop = 0));
    await expect(aller).toBeVisible();
    expect(await hauteur(aller), quand).toBe(32);
    await conversation.focus();
    for (let i = 0; i < 6; i++) {
      await page.keyboard.press('Tab');
      await expect(conversation.getByRole('link').nth(i)).toBeFocused();
      await visible(conversation.getByRole('link').nth(i), conversation, aller, `lien ${i} à ${width}`);
    }
    await questions.evaluate((x) => (x.scrollTop = 0));
    await conversation.evaluate((x) => {
      x.querySelector('li:last-child a').focus();
      x.scrollTop = 0;
    });
    await expect(aller).toBeVisible();
    await page.keyboard.press('Tab'); // « Aller en bas »
    await expect(aller).toBeFocused();
    const libres = questions.getByRole('textbox');
    for (let i = 0; i < 2; i++) {
      await page.keyboard.press('Tab'); // la première option, puis la réponse libre
      await page.keyboard.press('Tab');
      await expect(libres.nth(i)).toBeFocused();
      // Au-dessus de 640px, le bouton reste collé en bas de la zone.
      await visible(libres.nth(i), questions, width > 640 ? envoi : null, `réponse libre ${i} à ${width}`);
    }
    await page.keyboard.press('Tab');
    await expect(envoi).toBeFocused();
    await visible(envoi, questions, null, `bouton à ${width}`);
  }

  // L'option atteinte au clavier se voit sur toute sa ligne, au-dessus du bouton collé de sa
  // demande.
  await page.setViewportSize({ width: 768, height: 1024 });
  await poser(2);
  await questions.getByRole('textbox').nth(1).focus();
  await page.keyboard.press('Tab'); // le bouton de la première demande
  const format = questions.locator('form').nth(1);
  // Le bouton radio suivant juste au-dessus de la place du bouton collé : le navigateur ne fait
  // rien défiler, et le bas de sa ligne est dessous.
  await format.getByRole('radio').first().evaluate((radio) => {
    const zone = radio.closest('.a-repondre');
    const marge = Number.parseFloat(getComputedStyle(zone).scrollPaddingBottom);
    zone.scrollTop +=
      radio.getBoundingClientRect().bottom - zone.getBoundingClientRect().bottom + marge + 1;
  });
  await page.keyboard.press('Tab');
  await expect(format.getByRole('radio').first()).toBeFocused();
  await visible(format.locator('.option').first(), questions, format.locator('.actions'), 'option');
  await poser(1);

  // Fenêtre trop basse : la page défile, la saisie reste sous le fil, sans le couvrir.
  await page.setViewportSize({ width: 1280, height: 500 });
  expect(
    await page.evaluate(() => document.documentElement.scrollHeight - innerHeight),
  ).toBeGreaterThan(0);
  expect(await hauteur(filet)).toBeGreaterThanOrEqual(96);
  expect(await bas(filet)).toBeLessThanOrEqual((await boite(questions)).y);
  expect(await bas(questions)).toBeLessThanOrEqual((await boite(collee)).y);

  // Un ticket ouvert, avec une question : son champ « Texte » se voit par son début, ses boutons
  // en entier.
  for (const [width, height] of [
    [390, 844],
    [1280, 720],
  ]) {
    await page.setViewportSize({ width, height });
    await page.evaluate(() => {
      const { C, zone } = window.galerie;
      zone.contenu.querySelector('.proposition')?.remove();
      const vue = C.proposition({ demandes: [{ titre: 'Lien', texte: 'But : lire' }], texteMax: 4000, creer() {} });
      zone.changer(() => zone.contenu.append(vue.element));
      zone.placerEnBas();
      const resume = vue.element.querySelector('summary');
      resume.parentElement.open = true;
      resume.focus();
    });
    const region = zone(page, 'Proposition de tickets');
    await page.keyboard.press('Tab');
    await page.keyboard.press('Tab');
    const champTexte = region.getByRole('textbox', { name: 'Texte' });
    await expect(champTexte).toBeFocused();
    const [c, t] = [await boite(conversation), await boite(champTexte)];
    expect(t.y, `${width}`).toBeGreaterThanOrEqual(c.y);
    expect(t.y, `${width}`).toBeLessThan(c.y + c.height - 32);
    await page.keyboard.press('Tab');
    const suivant = page.locator(':focus');
    await expect(suivant).toHaveRole('button');
    await visible(suivant, conversation, (await aller.count()) ? aller : null, `bouton du ticket ${width}`);
  }

  // Trois toasts : ni « Aller en bas », ni la question, ni la saisie ne sont couverts. En haut sous
  // 1280px, à gauche de la discussion au-delà.
  await figer(page);
  for (const titre of ['#7 te pose une question.', '#8 est prêt', 'En pause']) await toast(page, titre);
  await expect(toasts(page)).toHaveCount(3);
  for (const [width, height] of [
    [390, 844],
    [768, 1024],
    [1280, 720],
  ]) {
    await page.setViewportSize({ width, height });
    await conversation.evaluate((x) => (x.scrollTop = 0));
    await expect(aller).toBeVisible();
    if (width < 1280) {
      await expect.poll(async () => (await boite(pile(page))).y, `${width}`).toBe(16);
      expect((await boite(pile(page))).width, `${width}`).toBeLessThanOrEqual(width <= 640 ? 358 : 360);
    } else {
      await expect.poll(async () => (await boite(pile(page))).y, `${width}`).toBeGreaterThan(height / 3);
    }
    const p = await boite(pile(page));
    for (const lieu of [aller, questions, collee]) {
      const b = await boite(lieu);
      const libre =
        p.y + p.height <= b.y || b.y + b.height <= p.y || p.x + p.width <= b.x || b.x + b.width <= p.x;
      expect(libre, `${width}`).toBe(true);
    }
  }
});

const demande = (titre, texte = `But : ${titre}`) => ({ titre, texte });
const proposer = (page, demandes, texteMax) =>
  page.evaluate(([d, max]) => window.galerie.proposer(d, max), [demandes, texteMax]);

test('REQ057_AC1_AC4_AC5_AC6_AC7_AC8 C-025 retoucher, ordonner et retirer au clavier', async ({
  page,
}) => {
  await proposer(page, [demande('Créer un lien'), demande('Ouvrir le lien'), demande('Retirer')]);
  const region = zone(page, 'Proposition de tickets');
  const titre = region.getByRole('heading', { level: 2 });
  const resumes = region.locator('summary');
  const etat = region.getByRole('status');
  const creation = region.getByRole('button', { name: /^Créer/ });
  const action = (nom) => region.getByRole('button', { name: nom, exact: true });
  const proposee = (methode) => page.evaluate((m) => window.galerie.proposee[m](), methode);
  expect(await proposee('retouchee')).toBe(false);
  await expect(etat).toHaveText('');

  // Ouvert au clavier : « Titre » et « Texte » ; la ligne suit la saisie, les boutons aussi.
  await resumes.first().focus();
  await page.keyboard.press('Enter');
  const champTitre = region.getByRole('textbox', { name: 'Titre' });
  const champTexte = region.getByRole('textbox', { name: 'Texte' });
  await page.keyboard.press('Tab');
  await expect(champTitre).toBeFocused();
  await page.keyboard.press('Control+a');
  await page.keyboard.press('Delete');
  await expect(resumes.first()).toHaveText('1. Sans titre');
  await expect(action('Retirer : Sans titre')).toHaveCount(1);
  await page.keyboard.type('Créer un lien secret');
  await expect(resumes.first()).toHaveText('1. Créer un lien secret');
  await page.keyboard.press('Tab');
  await expect(champTexte).toBeFocused();
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' secret');
  expect((await proposee('demandes'))[0]).toEqual({
    titre: 'Créer un lien secret',
    texte: 'But : Créer un lien secret',
  });
  expect(await proposee('retouchee')).toBe(true);

  // Monter et Descendre : numéros, message, focus gardé ou passé à l'autre, champ intact.
  await expect(action('Monter : Créer un lien secret')).toBeDisabled();
  await expect(action('Descendre : Retirer')).toHaveAttribute('disabled', '');
  await champTitre.evaluate((e) => {
    e.dataset.temoin = 'gardé';
  });
  const descendre = action('Descendre : Créer un lien secret');
  await descendre.focus();
  await page.keyboard.press('Enter');
  await expect(resumes).toHaveText(['1. Ouvrir le lien', '2. Créer un lien secret', '3. Retirer']);
  await expect(etat).toHaveText('« Créer un lien secret » est en place 2 sur 3.');
  await expect(descendre).toBeFocused();
  await expect(champTitre).toHaveAttribute('data-temoin', 'gardé');
  await expect(champTitre).toBeVisible();
  await page.keyboard.press('Space');
  await expect(etat).toHaveText('« Créer un lien secret » est en place 3 sur 3.');
  await expect(descendre).toBeDisabled();
  const monter = action('Monter : Créer un lien secret');
  await expect(monter).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(monter).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(monter).toBeDisabled();
  await expect(descendre).toBeFocused();
  await expect(resumes).toHaveText(['1. Créer un lien secret', '2. Ouvrir le lien', '3. Retirer']);

  // Retirer : la question, refusée puis acceptée ; le focus va au suivant, sinon au précédent.
  const questions = [];
  let accepter = false;
  page.on('dialog', (dialogue) => {
    questions.push(dialogue.message());
    return accepter ? dialogue.accept() : dialogue.dismiss();
  });
  await action('Retirer : Ouvrir le lien').focus();
  await page.keyboard.press('Enter');
  expect(questions).toEqual(['Retirer « Ouvrir le lien » de la proposition ?']);
  await expect(resumes).toHaveCount(3);
  await expect(titre).toHaveText('3 tickets proposés');
  await expect(creation).toHaveText('Créer les 3 tickets');
  await expect(action('Retirer : Ouvrir le lien')).toBeFocused();
  accepter = true;
  await page.keyboard.press('Enter');
  await expect(resumes).toHaveText(['1. Créer un lien secret', '2. Retirer']);
  await expect(titre).toHaveText('2 tickets proposés');
  await expect(creation).toHaveText('Créer les 2 tickets');
  await expect(etat).toHaveText('« Ouvrir le lien » est retiré.');
  await expect(resumes.nth(1)).toBeFocused();
  await action('Retirer : Retirer').focus();
  await page.keyboard.press('Enter');
  await expect(resumes.first()).toBeFocused();
  await expect(titre).toHaveText('1 ticket proposé');
  await expect(creation).toHaveText('Créer le ticket');
  await expect(region.locator('.aide').first()).toHaveText(
    'Ouvre le ticket pour lire ou changer son texte. Une fois créé, il va à la fin de « Prêt », et Kabiri le traite à son tour.',
  );

  // Tout retiré : rien à créer, ni aide ni liste, la raison dite et liée au bouton.
  await action('Retirer : Créer un lien secret').focus();
  await page.keyboard.press('Enter');
  const raison =
    "Tu as retiré tous les tickets. Demande une autre liste à l'agent, ou recharge la page pour retrouver celle-ci.";
  await expect(titre).toHaveText('Aucun ticket à créer');
  await expect(titre).toBeFocused();
  await expect(region.locator('ol')).toHaveCount(0);
  await expect(region.locator('.aide')).toHaveText([raison]);
  await expect(creation).toHaveText('Créer les tickets');
  await expect(creation).toHaveAttribute('disabled', '');
  await expect(creation).toHaveAccessibleDescription(raison);
  expect(await proposee('demandes')).toEqual([]);
  await page.evaluate(() => window.galerie.proposee.arreter(false));
  await expect(creation).toBeDisabled();
  expect(await journal(page)).toEqual([]);
});

test('REQ056_AC11_AC14_REQ058_AC11_AC12_AC14 C-025 proposition lue, refusée, en création, puis créée', async ({
  page,
}) => {
  const region = zone(page, 'Proposition de tickets');
  const titre = region.getByRole('heading', { level: 2 });
  const resumes = region.locator('summary');
  const creation = region.getByRole('button', { name: /^Créer|^Création/ });
  const texte = 'But : partager.\n\n<img src=x onerror="window.injecte=1">';
  const balise = '<b>gras</b>';

  // AC-056-11 : les titres numérotés, fermés ; ouvert, le texte entier, balises en texte.
  await proposer(page, [demande('Créer un lien', texte), demande(balise), demande('Retirer')]);
  await expect(titre).toHaveText('3 tickets proposés');
  await expect(region.locator('.aide').first()).toHaveText(
    'Ouvre un ticket pour lire ou changer son texte. Une fois créés, ils vont à la fin de « Prêt », et Kabiri les traite dans cet ordre.',
  );
  await expect(resumes).toHaveText(['1. Créer un lien', `2. ${balise}`, '3. Retirer']);
  await expect(region.locator('details[open]')).toHaveCount(0);
  await expect(region.getByRole('textbox')).toHaveCount(0);
  await resumes.first().click();
  const champTexte = region.getByRole('textbox', { name: 'Texte' });
  await expect(champTexte).toHaveValue(texte);
  await expect(champTexte).toHaveCSS('min-height', '240px');
  await expect(region.locator(':is(img, b)')).toHaveCount(0);
  expect(await page.evaluate(() => window.injecte)).toBeUndefined();
  await proposer(page, [demande('Seul')]);
  await expect(titre).toHaveText('1 ticket proposé');
  await expect(creation).toHaveText('Créer le ticket');

  // AC-058-12 : chaque ticket refusé s'ouvre, l'erreur sous le champ, le focus sur le premier.
  await proposer(page, [demande('Bon'), demande('A'), demande('B'), demande('C')], 4000);
  await resumes.nth(1).click();
  await region.getByRole('textbox', { name: 'Titre' }).fill('   ');
  await resumes.nth(2).click();
  const titreLong = region.locator('li').nth(2).getByRole('textbox', { name: 'Titre' });
  await expect(titreLong).not.toHaveAttribute('maxlength');
  await titreLong.fill('t'.repeat(81));
  await region.locator('li').nth(2).getByRole('textbox', { name: 'Texte' }).fill(' \n ');
  await resumes.nth(3).click();
  // Compté comme Kabiri : un émoji vaut deux.
  const texteDernier = region.locator('li').nth(3).getByRole('textbox', { name: 'Texte' });
  await texteDernier.fill(`${'é'.repeat(3999)}😀`);
  await region.locator('details').evaluateAll((d) => {
    for (const details of d) details.open = false;
  });
  await expect(creation).toHaveText('Créer les 4 tickets');
  await creation.click();
  expect(await region.locator('details').evaluateAll((d) => d.map((x) => x.open))).toEqual([
    false,
    true,
    true,
    true,
  ]);
  await expect(region.getByRole('alert').filter({ hasText: /./ })).toHaveText([
    'Donne un titre à ce ticket.',
    'Titre trop long : 80 caractères au plus.',
    'Écris le texte de ce ticket.',
    'Texte trop long : 4\u202f000 caractères au plus.',
  ]);
  const fautifs = region.locator('[aria-invalid="true"]');
  await expect(fautifs).toHaveCount(4);
  await expect(fautifs.first()).toBeFocused();
  await expect(fautifs.first()).toHaveAccessibleDescription('Donne un titre à ce ticket.');
  await expect(fautifs.last()).toHaveAccessibleDescription(
    'Texte trop long : 4\u202f000 caractères au plus.',
  );
  expect(await journal(page)).toEqual([]);

  // Corrigé : erreurs parties, `creer` reçoit les demandes comme Kabiri les comptera.
  const titres = region.getByRole('textbox', { name: 'Titre' });
  await titres.nth(0).fill('  A   revu ');
  await titres.nth(1).fill(`  ${'t'.repeat(80)}  `);
  await region.locator('li').nth(2).getByRole('textbox', { name: 'Texte' }).fill('\n Corps \n');
  await texteDernier.fill(` ${'é'.repeat(4000)}\n`);
  await creation.click();
  await expect(region.locator('[aria-invalid]')).toHaveCount(0);
  expect(await journal(page)).toEqual([
    [
      demande('Bon'),
      demande('A revu', 'But : A'),
      demande('t'.repeat(80), 'Corps'),
      demande('C', 'é'.repeat(4000)),
    ],
  ]);

  // AC-058-11 : pendant la création, tout est désactivé ; ensuite chacun reprend son état.
  await page.evaluate(() => window.galerie.proposee.occuper(true));
  await expect(creation).toHaveText('Création…');
  await expect(creation).toHaveAttribute('aria-busy', 'true');
  const controles = region.locator('button, input, textarea');
  expect(await controles.count()).toBeGreaterThan(12);
  for (const controle of await controles.all()) await expect(controle).toBeDisabled();
  // Kabiri arrêté pendant la création : seul « Créer » reste inactif après elle.
  await page.evaluate(() => {
    window.galerie.proposee.arreter(true);
    window.galerie.proposee.occuper(false);
  });
  await expect(creation).toHaveText('Créer les 4 tickets');
  await expect(creation).not.toHaveAttribute('aria-busy');
  await expect(creation).toBeDisabled();
  await expect(titres.first()).toBeEnabled();
  await expect(region.getByRole('button', { name: 'Monter : Bon' })).toBeDisabled();
  await expect(region.getByRole('button', { name: 'Descendre : Bon' })).toBeEnabled();
  await page.evaluate(() => window.galerie.proposee.arreter(false));
  await expect(creation).toBeEnabled();

  // L'erreur d'une création au-dessus du bouton, et les avis au-dessus de la carte.
  await page.evaluate(() => {
    const { proposee, C } = window.galerie;
    proposee.signaler('Aucun ticket créé : disque plein. Réessaie.');
    proposee.avertir(C.avis({ texte: 'Ancien avis.' }));
    proposee.avertir(C.avis({ texte: 'Un avis.' }), C.avis({ texte: 'Un autre.' }));
  });
  const alerte = region.getByRole('alert').filter({ hasText: 'disque plein' });
  await expect(alerte).toHaveText('Aucun ticket créé : disque plein. Réessaie.');
  expect((await alerte.boundingBox()).y).toBeLessThan((await creation.boundingBox()).y);
  await expect(region.locator(':scope > .avis')).toHaveText(['Un avis.', 'Un autre.']);
  await expect(region.locator(':scope > :last-child')).toHaveClass('carte');

  // AC-056-14 : dix tickets, un titre de 80 caractères sans espace, un ticket ouvert.
  const long = 't'.repeat(80);
  const dix = Array.from({ length: 10 }, (_, i) => demande(i % 2 ? `Ticket ${i}` : long));
  await proposer(page, dix);
  await resumes.first().click();
  for (const width of [390, 768, 1280]) {
    await page.setViewportSize({ width, height: 844 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth), `${width}`).toBe(width);
  }

  // AC-058-14 : la liste des tickets créés ; un ticket supprimé n'a pas de bouton.
  await page.evaluate((nom) => {
    const { C, noter } = window.galerie;
    const crees = C.ticketsCrees({
      tickets: [
        { id: 15, titre: nom, ouvrir: noter('ouvrir 15') },
        { id: 16, titre: nom },
      ],
      precision: 'Créés depuis une autre page, sans les retouches faites ici.',
    });
    document.querySelector('main').replaceChildren(crees);
    window.galerie.journal.length = 0;
  }, long);
  await expect(titre).toHaveText('2 tickets créés');
  await expect(titre).toHaveAttribute('tabindex', '-1');
  await expect(region.locator('.aide')).toHaveText(
    'Créés depuis une autre page, sans les retouches faites ici.',
  );
  const lignes = region.getByRole('listitem');
  await expect(lignes.locator(':scope > span')).toHaveText([
    `#15 ${long}`,
    `#16 ${long}Ce ticket a été supprimé.`,
  ]);
  await expect(lignes.nth(1).getByRole('button')).toHaveCount(0);
  const ouvrir = region.getByRole('button', { name: `Ouvrir le ticket #15 : ${long}` });
  await expect(ouvrir).toHaveText('Ouvrir');
  await ouvrir.click();
  expect(await journal(page)).toEqual(['ouvrir 15']);
  await page.setViewportSize({ width: 390, height: 844 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
  await page.evaluate(() => {
    const { C } = window.galerie;
    const crees = C.ticketsCrees({ tickets: [{ id: 15, titre: 'Seul' }] });
    document.querySelector('main').replaceChildren(crees);
  });
  await expect(titre).toHaveText('1 ticket créé');
  await expect(region.locator('.aide')).toHaveCount(0);
});

// C-026. Une ligne de la liste des discussions, telle que Kabiri la donne.
const rangee = (id, titre, autres = {}) => ({
  id,
  titre,
  activite: '2026-12-29T14:02:00',
  illisible: false,
  dernier: { id: 'm1', etat: 'repondu', texte: 'Bonjour' },
  question: null,
  proposition: null,
  ...autres,
});
const rangees = (nombre) =>
  Array.from({ length: nombre }, (_, i) => rangee(`d${i + 1}`, `Discussion numéro ${i + 1}`));
const montrer = (page, discussions, ouverte = null) =>
  page.evaluate(
    (etat) => window.galerie.historique.montrer(etat),
    { discussions, ouverte },
  );
// Compte les changements du DOM sous `lieu` pendant `agir`.
const changements = async (lieu, agir) => {
  const compte = await lieu.evaluateHandle((e) => {
    const vus = [];
    const suivi = new MutationObserver((m) => vus.push(...m));
    suivi.observe(e, { subtree: true, childList: true, attributes: true, characterData: true });
    return { vus, suivi };
  });
  await agir();
  return compte.evaluate(({ vus, suivi }) => vus.length + suivi.takeRecords().length);
};

test('REQ065_AC1_AC9_AC15_AC19_AC20_AC21_AC27 C-026 historique : lignes, signalements, dates, mise à jour en place, lien de la ligne d’état', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.clock.setFixedTime(new Date('2026-12-29T15:00:00'));
  await page.evaluate(() => window.galerie.montrerHistorique());
  const historique = page.getByRole('navigation', { name: 'Historique' });
  const liens = historique.getByRole('link');
  const lien = (nom) => historique.getByRole('link', { name: nom });

  await montrer(page, []);
  await expect(historique.getByText("Tes discussions s'afficheront ici.")).toBeVisible();
  await expect(historique.getByRole('list')).toHaveCount(0);

  const balise = '<img src=x onerror="window.injecte=1">';
  const liste = [
    rangee('a', 'Aujourd’hui'),
    rangee('b', 'En décembre', {
      activite: '2026-12-26T14:02:00',
      dernier: { id: 'm2', etat: 'en-cours', texte: '' },
    }),
    rangee('c', balise, {
      activite: '2025-12-26T14:02:00',
      dernier: { id: 'm3', etat: 'en-cours', texte: '' },
      question: { id: 'q1', questions: [{ header: 'Partage', question: 'Qui ?' }] },
    }),
    rangee('d', null, { activite: null, illisible: true, dernier: null }),
  ];
  await montrer(page, liste, 'b');
  await expect(historique.getByText("Tes discussions s'afficheront ici.")).toHaveCount(0);
  await expect(historique.getByRole('heading', { level: 2 })).toHaveText('Historique');
  await expect(historique.getByRole('listitem')).toHaveCount(4);
  for (const [rang, id] of ['a', 'b', 'c', 'd'].entries()) {
    await expect(liens.nth(rang)).toHaveAttribute('href', `#/discussion/${id}`);
  }
  const courantes = () =>
    historique.locator('[aria-current]').evaluateAll((l) => l.map((e) => [e.getAttribute('href'), e.ariaCurrent]));
  expect(await courantes()).toEqual([['#/discussion/b', 'page']]);
  await montrer(page, liste, 'c');
  expect(await courantes()).toEqual([['#/discussion/c', 'page']]);
  await montrer(page, liste, null);
  expect(await courantes()).toEqual([]);

  // Les dates, et les signalements : un seul par ligne, la question l'emporte.
  await expect(liens.locator('time')).toHaveText(['14:02', '26 déc., 14:02', '26 déc. 2025, 14:02']);
  await expect(liens.nth(1).locator('time')).toHaveAttribute('datetime', '2026-12-26T14:02:00');
  await expect(liens.nth(0).locator('.pastille-s')).toHaveCount(0);
  await expect(liens.nth(1).locator('.pastille-s')).toHaveText(["L'agent répond"]);
  await expect(liens.nth(1).locator('.pastille-s')).toHaveClass('pastille-s mineure');
  await expect(liens.nth(2).locator('.pastille-s')).toHaveText(['Question pour toi']);
  await expect(liens.nth(2).locator('.pastille-s')).toHaveClass('pastille-s majeure');
  await expect(liens.nth(2)).toContainText(balise);
  await expect(liens.locator('img')).toHaveCount(0);
  await expect(liens.nth(3)).toHaveText('DiscussionIllisible');
  await expect(liens.nth(3).locator('.pastille-s')).toHaveText(['Illisible']);
  await expect(liens.nth(3).locator('time')).toHaveCount(0);

  // Une longue liste défile seule, sans agrandir la vue : elle a la hauteur de la discussion.
  const longue = rangees(30);
  await montrer(page, longue, 'd1');
  const ul = historique.getByRole('list');
  const defilement = () => ul.evaluate((e) => [e.scrollTop, scrollY]);
  expect(await ul.evaluate((e) => e.scrollHeight > e.clientHeight)).toBe(true);
  const discussion = await page.locator('.avec-historique > .discussion').boundingBox();
  expect((await historique.boundingBox()).height).toBeLessThanOrEqual(discussion.height);
  await expect(ul).toHaveCSS('overscroll-behavior-y', 'contain');
  await ul.hover();
  await page.mouse.wheel(0, 300);
  await expect.poll(async () => (await defilement())[0]).toBe(300);
  expect((await defilement())[1]).toBe(0);
  // Au clavier : Tab suit les lignes, la liste suit le focus, Entrée choisit.
  await lien('Discussion numéro 1 14:02').focus();
  for (let i = 0; i < 19; i++) await page.keyboard.press('Tab');
  const vingtieme = lien('Discussion numéro 20 14:02');
  await expect(vingtieme).toBeFocused();
  await expect(vingtieme).toBeInViewport({ ratio: 1 });
  expect((await defilement())[1]).toBe(0);
  await page.keyboard.press('Enter');
  expect(await journal(page)).toEqual(['choisir d20 false']);
  await expect(page).toHaveURL(/#\/discussion\/d20$/);

  // La page et la liste défilées, puis la liste change : ordre, ajout, retrait, titre, signalement.
  await page.evaluate(() => scrollTo(0, 100));
  const avant = await defilement();
  expect(avant[0]).toBeGreaterThan(0);
  expect(avant[1]).toBe(100);
  // Rien ne change : rien n'est récrit.
  expect(await changements(historique, () => montrer(page, longue, 'd1'))).toBe(0);
  const noeud = await vingtieme.elementHandle();
  const change = [
    rangee('neuve', 'Nouvelle venue'),
    { ...longue[19], titre: 'Renommée', dernier: { id: 'm9', etat: 'en-cours', texte: '' } },
    ...longue.slice(0, 19),
    ...longue.slice(21).reverse(),
  ];
  await montrer(page, change, 'd1');
  const hrefs = await liens.evaluateAll((l) => l.map((e) => e.hash.split('/').at(-1)));
  expect(hrefs).toEqual(change.map((l) => l.id));
  await expect(liens.nth(1)).toHaveText("Renommée14:02L'agent répond");
  expect(await noeud.evaluate((e) => e === document.activeElement)).toBe(true);
  expect(await defilement()).toEqual(avant);
  // Le focus reste aussi à une ligne que d'autres dépassent.
  await montrer(page, [...change.slice(2), change[0], change[1]], 'd1');
  expect(await noeud.evaluate((e) => e === document.activeElement)).toBe(true);
  expect(await defilement()).toEqual(avant);

  // `rendreVisible` fait défiler la liste, jamais la page.
  await montrer(page, longue, 'd30');
  for (const id of ['d30', 'd1']) {
    await page.evaluate((i) => window.galerie.historique.rendreVisible(i), id);
    const cible = historique.locator(`a[href="#/discussion/${id}"]`);
    const [boite, cadre] = [await cible.boundingBox(), await ul.boundingBox()];
    expect(boite.y).toBeGreaterThanOrEqual(cadre.y - 1);
    expect(boite.y + boite.height).toBeLessThanOrEqual(cadre.y + cadre.height + 1);
    expect((await defilement())[1]).toBe(100);
  }

  // La ligne d'état accepte un lien : souligné, gardé avec le focus tant que le texte ne change pas.
  await page.evaluate(() => window.galerie.discussion([]));
  const etat = page.locator('.collee').getByRole('status');
  const dire = (titre) =>
    page.evaluate((t) => {
      const { C, collee } = window.galerie;
      collee.dire(['L’agent répond dans « ', C.h('a', { href: `#/discussion/${t}` }, t), ' ».']);
    }, titre);
  await dire('Recettes');
  await expect(etat).toHaveText('L’agent répond dans « Recettes ».');
  const vers = etat.getByRole('link', { name: 'Recettes' });
  await expect(vers).toHaveAttribute('href', '#/discussion/Recettes');
  await expect(vers).toHaveCSS('text-decoration-line', 'underline');
  await vers.focus();
  expect(await changements(etat, () => dire('Recettes'))).toBe(0);
  await expect(vers).toBeFocused();
  await dire('Menus');
  await expect(etat).toHaveText('L’agent répond dans « Menus ».');
  await page.evaluate(() => window.galerie.collee.dire('Fini.'));
  await expect(etat).toHaveText('Fini.');
  expect(await changements(etat, () => page.evaluate(() => window.galerie.collee.dire('Fini.')))).toBe(0);
  await page.evaluate(() => window.galerie.collee.dire(''));
  await expect(etat).toHaveText('');
});

test('REQ065_AC19_AC26_REQ070_AC13 C-026 historique en 390px : bouton, clavier, repli par choix, bouton, Échap, clic ou focus ailleurs', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.clock.setFixedTime(new Date('2026-12-29T15:00:00'));
  await page.evaluate(() => window.galerie.montrerHistorique());
  const titre = `Unités_de_mesure_${'x'.repeat(63)}`;
  await montrer(page, [rangee('long', titre), ...rangees(20)], 'long');
  const historique = page.getByRole('navigation', { name: 'Historique' });
  const bouton = historique.getByRole('button', { name: 'Historique', exact: true });
  const ul = historique.getByRole('list');
  const etatDuBouton = async (ouvert) => {
    await expect(bouton).toHaveAttribute('aria-expanded', String(ouvert));
    await expect(ul).toBeVisible({ visible: ouvert });
  };

  await expect(bouton).toBeVisible();
  await expect(bouton).toHaveAttribute('aria-controls', 'anciennes');
  await expect(historique.locator('#anciennes')).toHaveCount(1);
  await expect(bouton.locator('[aria-hidden="true"]')).toHaveText('▾');
  await expect(historique.getByRole('heading')).toBeHidden();
  await etatDuBouton(false);

  // Au clavier : Entrée déplie sous le bouton, Tab entre dans la liste, Échap replie.
  await bouton.focus();
  await page.keyboard.press('Enter');
  await etatDuBouton(true);
  await expect(bouton.locator('[aria-hidden="true"]')).toHaveText('▴');
  const [haut, dessous] = [await bouton.boundingBox(), await ul.boundingBox()];
  expect(dessous.y).toBeGreaterThanOrEqual(haut.y + haut.height);
  const cadre = await page.locator('.avec-historique').boundingBox();
  expect(dessous.y + dessous.height).toBeLessThanOrEqual(cadre.y + cadre.height);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await page.keyboard.press('Tab');
  await expect(historique.getByRole('link').first()).toBeFocused();
  await page.keyboard.press('Escape');
  await etatDuBouton(false);
  await expect(bouton).toBeFocused();

  await bouton.click();
  await etatDuBouton(true);
  await bouton.click();
  await etatDuBouton(false);

  // Choisir une discussion replie la liste, avant d'appeler `choisir`.
  await bouton.click();
  await historique.getByRole('link', { name: 'Discussion numéro 2 14:02' }).click();
  await etatDuBouton(false);
  expect(await journal(page)).toEqual(['choisir d2 false']);

  // Un clic ailleurs replie, sur un texte comme sur un bouton.
  const ailleurs = page.getByRole('button', { name: 'Ailleurs' });
  for (const cible of [page.getByText('Texte ailleurs.'), ailleurs]) {
    await bouton.click();
    await etatDuBouton(true);
    await cible.click();
    await etatDuBouton(false);
  }

  // Le focus qui reste dans la liste ou sur son bouton la garde ouverte ; sorti, il la replie.
  await bouton.click();
  await historique.getByRole('link').first().focus();
  await page.keyboard.press('Shift+Tab');
  await expect(bouton).toBeFocused();
  await etatDuBouton(true);
  // Une ligne déplacée par une mise à jour perd le focus un instant, sans nouvelle cible.
  const deuxieme = historique.getByRole('link', { name: 'Discussion numéro 2 14:02' });
  await deuxieme.focus();
  await montrer(page, [...rangees(20).reverse(), rangee('long', titre)], 'long');
  await expect(deuxieme).toBeFocused();
  await etatDuBouton(true);
  await ailleurs.evaluate((b) => b.focus());
  await etatDuBouton(false);

  // Au-dessus de 800px : toujours visible, sans bouton.
  await page.setViewportSize({ width: 801, height: 844 });
  await expect(bouton).toBeHidden();
  await expect(ul).toBeVisible();
  await expect(historique.getByRole('heading', { name: 'Historique' })).toBeVisible();
  await page.setViewportSize({ width: 800, height: 844 });
  await expect(bouton).toBeVisible();
  await expect(ul).toBeHidden();
});

test('REQ071_AC10_AC12_AC14_AC15_AC16 C-024 réponse qui s’écrit : par étapes, puis finie', async ({ page }) => {
  const erreurs = [];
  page.on('pageerror', (e) => erreurs.push(e.message));
  const images = [];
  page.on('request', (r) => r.resourceType() === 'image' && !r.url().startsWith(`${ORIGINE}/`) && images.push(r.url()));
  await page.setViewportSize({ width: 1280, height: 720 });
  // Le jour de la réponse : son heure s'affiche seule.
  await page.clock.setFixedTime(new Date('2026-12-29T15:00:00'));

  // Dix messages, une question répondue, puis la réponse qui commence à s'écrire.
  const lien = 'Voir [le guide](https://guide.test/a) avant de choisir';
  await page.evaluate((texte) => {
    const { C, zonerLeFil } = window.galerie;
    zonerLeFil(500);
    const { zone } = window.galerie;
    const agent = (contenu) => C.echange({ auteur: 'agent', contenu });
    const autres = Array.from({ length: 10 }, (_, i) => agent(C.texteMisEnForme(`Message ${i + 1} ancien`, { liens: true })));
    const question = agent(C.questionFinie({ sujet: 'Durée', question: 'Combien de temps ?', reponse: '30 jours' }));
    const li = agent(C.texteMisEnForme(texte, { liens: true }));
    zone.changer(() => zone.contenu.append(C.fil([...autres, question, li])));
    zone.placerEnBas();
    Object.assign(window.galerie, {
      li,
      // Comme la vue le fera ; rend ce que rend `majReponse`.
      ecrire(suite, date) {
        let rendu;
        zone.changer(() => (rendu = C.majReponse(li, { date, texte: suite })), li);
        return rendu;
      },
    });
  }, lien);
  const ecrire = async (texte, date) => {
    const rendu = await page.evaluate(([t, d]) => window.galerie.ecrire(t, d), [texte, date]);
    await dessin(page);
    return rendu;
  };
  const reponse = page.getByRole('list', { name: 'Fil de la discussion' }).locator(':scope > li').last();
  const blocs = reponse.locator('.texte-md > *');
  const qui = reponse.locator('.qui');
  const conversation = zone(page, 'Conversation');
  // Ni ligne d'état ni annonce autour du texte, ni dedans.
  const muet = async () =>
    expect(
      await page.evaluate(() => {
        const { li } = window.galerie;
        const annonce = '[role="status"], [role="alert"], [aria-live]';
        return [li.closest(annonce), li.querySelector(annonce)];
      }),
    ).toEqual([null, null]);

  // La saisie en cours, puis une sélection dans un autre message, ne changeront pas. Les deux ne
  // tiennent pas ensemble dans la page : elles se vérifient sur des mises à jour différentes.
  const champ = page.getByRole('textbox', { name: 'Ton message' });
  const saisir = async () => {
    await champ.fill('Ma suite');
    await champ.evaluate((c) => c.setSelectionRange(1, 4));
  };
  const saisieIntacte = async (quand) => {
    await expect(champ, quand).toBeFocused();
    await expect(champ, quand).toHaveValue('Ma suite');
    expect(await champ.evaluate((c) => [c.selectionStart, c.selectionEnd]), quand).toEqual([1, 4]);
  };
  const selectionner = () =>
    page.getByText('Message 9 ancien').evaluate((e) => getSelection().selectAllChildren(e));
  const selectionIntacte = async (quand) =>
    expect(await page.evaluate(() => getSelection().toString()), quand).toBe('Message 9 ancien');
  await saisir();

  await expect(qui).toHaveText('Agent');
  await expect(reponse.locator('time')).toHaveCount(0);
  await muet();

  // Le texte provisoire suit les règles d'une réponse finie.
  const hostile = `${lien} <img src="https://img.test/a.png"> ![photo](https://img.test/p.png) [x](javascript:alert(1)) https://nu.test/b.`;
  expect(await ecrire(hostile)).toBe(true);
  await expect(blocs).toHaveCount(1);
  await expect(blocs).toContainText('<img src="https://img.test/a.png">');
  await expect(blocs).toContainText('[x](javascript:alert(1))');
  await expect(reponse.locator('img')).toHaveCount(0);
  await expect(reponse.getByRole('link')).toHaveText(['le guide', 'https://img.test/a.png', 'photo', 'https://nu.test/b']);
  for (const [nom, href] of [
    ['le guide', 'https://guide.test/a'],
    ['photo', 'https://img.test/p.png'],
    ['https://nu.test/b', 'https://nu.test/b'],
  ]) {
    const a = reponse.getByRole('link', { name: nom });
    await expect(a).toHaveAttribute('href', href);
    await expect(a).toHaveAttribute('target', '_blank');
    await expect(a).toHaveAttribute('rel', 'noopener noreferrer');
  }
  await expect(blocs).toContainText('le guide (guide.test)');
  await saisieIntacte('liens');

  // Bloc de code, puis tableau, pas encore fermés, à 390 px : la page ne défile pas de côté.
  await page.setViewportSize({ width: 390, height: 844 });
  const large = 'x'.repeat(300);
  const sansDefilerDeCote = async (quand) =>
    expect(await page.evaluate(() => document.documentElement.scrollWidth), quand).toBe(390);
  const debut = `Je cherche d'abord.\n\n${hostile}\n\n\`\`\`\n${large}`;
  await ecrire(debut);
  await expect(reponse.locator('pre')).toHaveText(large);
  await sansDefilerDeCote('code ouvert');
  await saisieIntacte('code ouvert');
  await selectionner();
  await ecrire(`${debut}\n\`\`\`\n\n| Une | Deux |\n| --- | --- |\n| ${large} | **30 jo`);
  await expect(reponse.getByRole('cell')).toHaveText([large, '**30 jo']);
  await sansDefilerDeCote('tableau ouvert');
  await selectionIntacte('tableau ouvert');
  await page.setViewportSize({ width: 1280, height: 720 });

  // La suite arrive : le lien garde le focus, le code fini son défilement, les blocs leur nœud.
  const tableau = `\`\`\`\n${large}\n\`\`\`\n\n| Une | Deux |\n| --- | --- |\n| ${large} | **30 jours** |`;
  const paragraphes = (nom, n) => Array.from({ length: n }, (_, i) => `${nom} ${i + 1}.`).join('\n\n');
  const corps = `${tableau}\n\n${paragraphes('Point', 30)}`;
  const provisoire = `Je cherche d'abord.\n\n${corps}\n\n${lien} le`;
  await ecrire(provisoire);
  await reponse.locator('pre').evaluate((e) => (e.scrollLeft = 120));
  await reponse.getByRole('link', { name: 'le guide' }).focus();
  // Les blocs finis sont retenus, et tout retrait du texte est noté.
  await page.evaluate(() => {
    const texte = window.galerie.li.querySelector('.texte-md');
    const retenus = [...texte.children].slice(1);
    const lien = [...texte.querySelectorAll('a')].at(-1);
    const retires = [];
    new MutationObserver((m) => retires.push(...m.flatMap((x) => [...x.removedNodes]))).observe(texte, { childList: true, subtree: true });
    Object.assign(window.galerie, { retenus: [...retenus, lien], retires });
  });
  const gardes = () =>
    page.evaluate(() => {
      const { retenus, retires } = window.galerie;
      return retenus.every((n) => n.isConnected && !retires.includes(n));
    });
  const suite = `${provisoire} bon format et [le guide](https://guide.test/a), **en gras`;
  expect(await ecrire(suite)).toBe(true);
  await expect(blocs.last()).toContainText('bon format');
  const premierGuide = blocs.last().getByRole('link', { name: 'le guide' }).first();
  await expect(premierGuide).toBeFocused();
  expect(await gardes()).toBe(true);
  expect(await reponse.locator('pre').evaluate((e) => e.scrollLeft)).toBe(120);
  await expect(reponse.locator('time')).toHaveCount(0);
  await muet();
  await selectionner();

  // Remonté dans le texte provisoire : la question répondue, la phrase qui va disparaître et le
  // tableau sont visibles. À la fin, le tableau et le code gardent leur place.
  const placer = async (cible, marge) => {
    const [cadre, boite] = [await conversation.boundingBox(), await cible.boundingBox()];
    await conversation.evaluate((e, d) => (e.scrollTop += d), boite.y - cadre.y - marge);
    await dessin(page);
    await expect(page.getByRole('button', { name: 'Aller en bas' })).toBeVisible();
  };
  const hautDe = async (cible) => (await cible.boundingBox()).y;
  const phrase = reponse.getByText("Je cherche d'abord.");
  await placer(phrase, 100);
  await expect(page.getByText('Ta réponse : 30 jours')).toBeInViewport();
  await expect(reponse.locator('pre')).toBeInViewport();
  const place = await hautDe(reponse.locator('pre'));
  const finale = `${corps}\n\n${lien} le bon format et [le guide](https://guide.test/a), **en gras** pour finir.`;
  expect(await ecrire(finale, new Date(2026, 11, 29, 14, 5).toISOString())).toBe(true);
  await expect(phrase).toHaveCount(0);
  expect(Math.abs((await hautDe(reponse.locator('pre'))) - place)).toBeLessThanOrEqual(1);
  await expect(reponse.locator('time')).toHaveText('14:05');
  await expect(qui).toHaveText(/^Agent\s*14:05$/);
  await expect(blocs.last().locator('b')).toHaveText('en gras');
  await expect(premierGuide).toBeFocused();
  expect(await gardes()).toBe(true);
  expect(await reponse.locator('pre').evaluate((e) => e.scrollLeft)).toBe(120);
  await muet();
  await selectionIntacte('à la fin');

  // Aucun bloc visible n'est dans le nouveau texte : le fil ne défile pas.
  await ecrire(`${paragraphes('Vieux', 30)}\n\n${paragraphes('Reste', 40)}`, new Date().toISOString());
  await placer(reponse.getByText('Vieux 8.'), 0);
  const position = await conversation.evaluate((e) => e.scrollTop);
  await saisir();
  await ecrire(paragraphes('Reste', 40), new Date().toISOString());
  await saisieIntacte('à la fin');
  await expect(reponse.getByText('Vieux 8.')).toHaveCount(0);
  expect(await conversation.evaluate((e) => e.scrollTop)).toBe(position);

  // Aucun bloc de la réponse visible : le message lu reste en place.
  const ancien = page.getByText('Message 5 ancien');
  await placer(ancien, 40);
  const lu = await hautDe(ancien);
  await ecrire(paragraphes('Autre', 40), new Date().toISOString());
  expect(Math.abs((await hautDe(ancien)) - lu)).toBeLessThanOrEqual(1);

  // Un lien refait à la même adresse reprend le focus, sans défiler ; parti, `false`.
  await ecrire(`**Voir https://nu.test/c`);
  await placer(ancien, 40);
  const nu = page.getByRole('link', { name: 'https://nu.test/c' });
  await nu.evaluate((a) => {
    a.focus({ preventScroll: true });
    window.galerie.avant = a;
  });
  const fixe = await hautDe(ancien);
  expect(await ecrire('**Voir https://nu.test/c**')).toBe(true);
  expect(await page.evaluate(() => window.galerie.avant.isConnected)).toBe(false);
  await expect(nu).toBeFocused();
  expect(Math.abs((await hautDe(ancien)) - fixe)).toBeLessThanOrEqual(1);
  expect(await ecrire('Plus de lien.')).toBe(false);
  // Le focus ailleurs : `true`, et il ne bouge pas.
  await champ.focus();
  expect(await ecrire('Toujours aucun.')).toBe(true);
  await expect(champ).toBeFocused();

  expect(images).toEqual([]);
  expect(erreurs).toEqual([]);
});

test('REQ073_AC12_AC13_AC14_AC15 C-024 MCP de la discussion : liste, états en mots, 390px, clavier, question ouverte', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.evaluate(() => window.galerie.monterLaDiscussion());
  const mcp = page.locator('.mesures .mcp');
  const lien = page.getByRole('link', { name: 'Choisir les MCP' });
  const nouvelle = page.getByRole('button', { name: 'Nouvelle discussion' });
  const etats = mcp.locator('.etat-mcp');
  const maj = (noms, etat = {}) =>
    page.evaluate(([n, e]) => window.galerie.mcp.maj(n, e), [noms, etat]);

  // Triés comme en français ; chaque état en mots, rien pour un MCP connecté, « (en échec) » pour
  // tout autre état ; l'état d'un MCP non coché est ignoré.
  const noms = ['playwright', 'figma', 'Étude', 'context7', 'claude.ai Notion', 'postgres-recettes', 'constructor'];
  const rates = {
    'claude.ai Notion': 'a-connecter',
    figma: 'introuvable',
    'postgres-recettes': 'echec',
    context7: 'etat-nouveau',
    absent: 'echec',
  };
  await maj(noms, rates);
  const liste =
    ' · MCP : claude.ai Notion (à connecter), constructor, context7 (en échec), Étude, figma (introuvable), playwright, postgres-recettes (en échec) · Choisir les MCP';
  await expect(mcp).toHaveText(liste);
  await expect(etats).toHaveText(['(à connecter)', '(en échec)', '(introuvable)', '(en échec)']);
  await expect(etats.first()).toHaveCSS('color', 'rgb(255, 192, 92)');
  await expect(lien).toHaveAttribute('href', '#/configuration');
  await expect(lien).toHaveCSS('text-decoration-line', 'underline');
  await expect(lien).toHaveCSS('white-space', 'nowrap');

  // Du texte simple, hors de toute zone annoncée ; le lien est juste avant « Nouvelle discussion ».
  expect(
    await mcp.evaluate((m) => {
      const annonce = '[role="status"], [role="alert"], [aria-live]';
      return [m.closest(annonce), m.querySelector(annonce)];
    }),
  ).toEqual([null, null]);
  await lien.focus();
  await page.keyboard.press('Tab');
  await expect(nouvelle).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(lien).toBeFocused();

  // Le même contenu, dans un autre ordre, ne change rien au DOM.
  const changements = await page.evaluate(
    ([n, e]) => {
      const { mcp } = window.galerie;
      const vu = new MutationObserver(() => {});
      vu.observe(mcp.element, { subtree: true, childList: true, characterData: true, attributes: true });
      mcp.maj([...n].reverse(), { ...e, autre: 'introuvable' });
      return vu.takeRecords().length;
    },
    [noms, rates],
  );
  expect(changements).toBe(0);

  // Aucun MCP, fichier illisible puis réparé : le lien reste le même nœud et garde le focus, et la
  // sélection voisine reste.
  await lien.evaluate((a) => {
    window.galerie.lien = a;
    const cout = a.closest('.mesures').firstElementChild;
    getSelection().selectAllChildren(cout);
  });
  const reste = async () => {
    await expect(lien).toBeFocused();
    expect(await lien.evaluate((a) => a === window.galerie.lien)).toBe(true);
    expect(await page.evaluate(() => getSelection().toString())).toBe('Coût estimé de la discussion : 0,42 €');
  };
  await maj([]);
  await expect(mcp).toHaveText(' · MCP : aucun · Choisir les MCP');
  await expect(etats).toHaveCount(0);
  await reste();
  await maj(null);
  await expect(mcp).toHaveText(' · MCP : aucun, le fichier .kabiri/mcp.json est illisible · Choisir les MCP');
  await expect(etats).toHaveText(['le fichier .kabiri/mcp.json est illisible']);
  await reste();
  // Un nom reste du texte.
  const html = '<img src=x onerror="window.injecte=1">';
  await maj([html]);
  await expect(mcp).toHaveText(` · MCP : ${html} · Choisir les MCP`);
  await expect(mcp.locator('img')).toHaveCount(0);
  await reste();

  // À 390px, un nom de 60 caractères sans espace ne fait pas défiler de côté.
  await page.setViewportSize({ width: 390, height: 800 });
  await maj(['n'.repeat(60)], { ['n'.repeat(60)]: 'echec' });
  await expect(mcp).toContainText(`${'n'.repeat(60)} (en échec)`);
  await expect(mcp).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);

  // Une question ouverte : jusqu'à 640px, la liste et son lien sont cachés ; au-delà, ils restent.
  await page.evaluate(() => {
    const { questions, formulaire, collee } = window.galerie;
    questions.montrer([formulaire('Portée')], false);
    collee.element.before(questions.element);
  });
  await expect(page.getByRole('region', { name: "Question de l'agent" })).toBeVisible();
  for (const [width, visible] of [[390, false], [640, false], [641, true], [1280, true]]) {
    await page.setViewportSize({ width, height: 800 });
    await expect(mcp).toBeVisible({ visible });
    await expect(lien).toBeVisible({ visible });
  }
  await page.setViewportSize({ width: 390, height: 800 });
  await expect(mcp).toBeHidden();
  await page.evaluate(() => window.galerie.questions.element.remove());
  await expect(mcp).toBeVisible();
  await expect(lien).toBeVisible();
});

test("REQ079_AC2_AC9_AC10 C-016 variante analyse : clavier, lecture à chaque ouverture, échec, HTML non exécuté, 390 px", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 800 });
  // Un panneau avec une saisie, puis le bloc ; chaque lecture attend que le test la finisse.
  await page.evaluate(() => {
    const { C } = window.galerie;
    window.lectures = [];
    const lire = () => new Promise((rendre, rejeter) => window.lectures.push({ rendre, rejeter }));
    const saisie = C.champ({ libelle: 'Raison' });
    C.panneau({ titre: 'Ticket', contenu: saisie.element, pied: C.analyseAPlier(lire) }).ouvrir();
  });
  const panneau = page.getByRole('dialog');
  const bloc = panneau.locator('details.analyse');
  const resume = bloc.locator('summary');
  const corps = bloc.locator('.texte-md');
  const rendre = (rang, analyse) =>
    page.evaluate(([r, a]) => window.lectures[r].rendre(a), [rang, analyse]);
  const lectures = (n) => expect.poll(() => page.evaluate(() => window.lectures.length)).toBe(n);
  const basculer = async (touche, ouvert) => {
    await page.keyboard.press(touche);
    await expect(bloc).toHaveJSProperty('open', ouvert);
  };

  await expect(resume).toHaveText("Lire l'analyse");
  await expect(bloc).toHaveJSProperty('open', false);
  await lectures(0);
  await panneau.getByLabel('Raison').fill('gardée');
  await page.keyboard.press('Tab');
  await expect(resume).toBeFocused();
  await basculer('Enter', true);
  await expect(panneau).toBeVisible();
  await expect(panneau.getByLabel('Raison')).toHaveValue('gardée');
  await expect(bloc.getByRole('status')).toHaveText("Lecture de l'analyse…");
  await lectures(1);
  const long = 'x'.repeat(200);
  const texte = [
    '## Voie',
    '<img src=x onerror="window.injecte=1">',
    `\`\`\`\n${long}\n\`\`\``,
    `Et \`${long}\`.`,
    `| a | b |\n|---|---|\n| ${long} | 1 |`,
  ].join('\n\n');
  await rendre(0, { commit: '3f9c2ab0123456789', texte });
  await expect(bloc.locator('.aide')).toHaveText(
    'Faite sur le commit 3f9c2ab. Le code a pu changer depuis.',
  );
  await expect(bloc.getByRole('heading', { name: 'Voie' })).toBeVisible();
  await expect(corps).toContainText('<img src=x onerror="window.injecte=1">');
  await expect(bloc.locator('img')).toHaveCount(0);
  expect(await page.evaluate(() => window.injecte)).toBeUndefined();
  await expect(bloc.getByRole('status')).toHaveCount(0);
  // Rien ne défile de côté : ni la page, ni le panneau, ni un bloc de code ou une table.
  for (const zone of [page.locator('html'), panneau, corps.locator('pre'), corps.locator('.defile')]) {
    await expect(zone).toBeVisible();
    expect(await zone.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0);
  }

  // Fermé puis rouvert : relu. La réponse arrivée après la fermeture est jetée.
  await basculer('Space', false);
  await basculer('Enter', true);
  await lectures(2);
  await basculer('Space', false);
  await rendre(1, { commit: null, texte: 'Périmé.' });
  await expect(corps).toHaveCount(0);
  await basculer('Enter', true);
  await lectures(3);
  await expect(bloc.getByRole('status')).toHaveText("Lecture de l'analyse…");
  await rendre(2, { commit: null, texte: 'Neuf.' });
  await expect(bloc.locator('.aide')).toHaveText('Faite sans aucun commit dans le projet.');
  await expect(corps).toHaveText('Neuf.');

  // Échec : dans le bloc, en alerte ; rouvrir réessaie.
  await basculer('Space', false);
  await basculer('Enter', true);
  await lectures(4);
  await page.evaluate(() => window.lectures[3].rejeter(new Error('Kabiri ne répond pas')));
  await expect(bloc.getByRole('alert')).toHaveText(
    "Impossible de lire l'analyse : Kabiri ne répond pas. Referme « Lire l'analyse », puis rouvre-la.",
  );
  await expect(corps).toHaveCount(0);
  await basculer('Space', false);
  await basculer('Space', true);
  await lectures(5);
  await rendre(4, { commit: null, texte: 'Relu.' });
  await expect(corps).toHaveText('Relu.');
  await expect(bloc.getByRole('alert')).toHaveCount(0);
});

test('C-013 répartition, variante tokens : la valeur et ses tokens sur une ligne, en dessous sur téléphone', async ({
  page,
}) => {
  const valeurs = ['1,62\u00a0€\u00a0· 2,0\u00a0M\u00a0tokens', '0,81\u00a0€\u00a0· 980\u00a0k\u00a0tokens'];
  // Les deux formes : sans précision, et avec une précision avant la valeur.
  await page.evaluate((lus) => {
    const { C } = window.galerie;
    const paires = (...precision) => [['Développeur', 2, ...precision], ['Relecteur', 1, ...precision]];
    document.querySelector('main').replaceChildren(
      C.repartition(paires(), (_, rang) => lus[rang], { tokens: true }),
      C.repartition(paires('12 min'), (_, rang) => lus[rang], { tokens: true }),
    );
  }, valeurs);
  const reps = page.locator('main .rep');
  await expect(reps).toHaveClass(['rep trois tokens', 'rep tokens']);
  const lues = reps.locator('.n:not(.doux)');
  await expect(lues).toHaveText([...valeurs, ...valeurs]);
  const lignes = () =>
    lues.evaluateAll((es) =>
      es.map((e) => Math.round(e.offsetHeight / Number.parseFloat(getComputedStyle(e).lineHeight))),
    );
  const debordements = () => reps.evaluateAll((es) => es.map((e) => e.scrollWidth - e.clientWidth));
  await page.setViewportSize({ width: 1280, height: 720 });
  expect(await lignes()).toEqual([1, 1, 1, 1]);
  expect(await debordements()).toEqual([0, 0]);
  await page.setViewportSize({ width: 390, height: 844 });
  expect(await lues.evaluateAll((es) => es.map((e) => e.offsetWidth))).toEqual([96, 96, 96, 96]);
  expect(await lignes()).toEqual([2, 2, 2, 2]);
  expect(await debordements()).toEqual([0, 0]);
});

test('REQ108_AC3 C-015 graphique : chaque graduation dit sa vraie valeur ; une valeur inconnue n’a pas de barre', async ({
  page,
}) => {
  const tracer = (valeurs, abreger) =>
    page.evaluate(
      ([valeurs, abreger]) => {
        const { C } = window.galerie;
        const points = valeurs.map((valeur, i) => ({
          valeur,
          nom: `Barre ${i}`,
          bulle: () => [],
        }));
        document
          .querySelector('main')
          .replaceChildren(C.graphique(points, { largeur: 400, nom: 'Essai', abreger }));
      },
      [valeurs, abreger],
    );
  const axe = page.locator('main svg text');
  // Un pas de 2,5, puis de 0,25 et de 10 : autant de décimales que le pas.
  await tracer([9, 4]);
  await expect(axe).toHaveText(['0', '2,5', '5,0', '7,5']);
  await tracer([0.9]);
  await expect(axe).toHaveText(['0', '0,25', '0,50', '0,75']);
  await tracer([20]);
  await expect(axe).toHaveText(['0', '10', '20']);
  // Des milliers sans `abreger` (les euros) restent en entier.
  await tracer([9000]);
  await expect(axe).toHaveText(['0', '2\u202f500', '5\u202f000', '7\u202f500']);
  // L'unité vient du plus grand trait.
  await tracer([9e6], true);
  await expect(axe).toHaveText(['0', '2,5\u00a0M', '5,0\u00a0M', '7,5\u00a0M']);
  await tracer([900_000], true);
  await expect(axe).toHaveText(['0', '250\u00a0k', '500\u00a0k', '750\u00a0k']);
  await tracer([3], true);
  await expect(axe).toHaveText(['0', '1', '2', '3']);
  // Une valeur inconnue : sa place reste, sans barre, et le maximum l'ignore.
  await tracer([null, 9e6], true);
  await expect(axe).toHaveText(['0', '2,5\u00a0M', '5,0\u00a0M', '7,5\u00a0M']);
  const colonnes = page.getByRole('link');
  await expect(colonnes).toHaveCount(2);
  await expect(colonnes.locator('path')).toHaveCount(1);
  await expect(colonnes.first().locator('path')).toHaveCount(0);
  await colonnes.first().focus();
  await expect(colonnes.first()).toBeFocused();
  // Rien de connu : le seul zéro.
  await tracer([null, null], true);
  await expect(axe).toHaveText(['0']);
  await expect(page.locator('main svg line')).toHaveAttribute('y1', '150');
});
