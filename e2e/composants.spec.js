// Composants C-001 à C-009, C-012 et C-017 du design system (et leurs variantes du guide,
// REQ-034) : états, clavier, accessibilité et mise en page, sur e2e/galerie.html.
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

test('REQ034_AC9 C-006 en-tête : projet, six onglets au clavier, onglet actif, bouton d’aide', async ({ page }) => {
  await expect(page.getByRole('heading', { level: 1, name: 'recettes' })).toBeVisible();
  const liens = page.getByRole('navigation', { name: 'Vues' }).getByRole('link');
  await expect(liens).toHaveText([
    'Atelier',
    'Kanban',
    'Revues',
    'Statistiques',
    'Versions',
    'Commande en cours',
  ]);
  expect(await liens.evaluateAll((l) => l.map((a) => a.getAttribute('href')))).toEqual([
    '#/atelier',
    '#/',
    '#/revues',
    '#/statistiques',
    '#/versions',
    '#/en-cours',
  ]);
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
