// Lance Kabiri pour Playwright : un projet neuf sous `.test-data/`, avec son mot de passe.
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import {
  appendFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  utimesSync,
  writeFileSync,
} from 'node:fs';
import { createServer } from 'node:net';
import { delimiter, dirname, join } from 'node:path';
import { setTimeout } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { expect } from '@playwright/test';

const RACINE = fileURLToPath(new URL('..', import.meta.url));

const portLibre = () =>
  new Promise((resoudre) => {
    const serveur = createServer().listen(0, () => {
      const { port } = serveur.address();
      serveur.close(() => resoudre(port));
    });
  });

// Vrai quand le terminal de ce processus n'affiche plus la saisie.
function saisieCachee(fichierPid) {
  try {
    const entree = `/proc/${readFileSync(fichierPid, 'utf8').trim()}/fd/0`;
    return execFileSync('stty', ['-a', '-F', entree], { encoding: 'utf8' })
      .split(/\s+/)
      .includes('-echo');
  } catch {
    // Le processus n'est pas encore là.
    return false;
  }
}

// Un `kanban.json` entier : sans son en-tête, Kabiri le juge illisible.
export const contenuKanban = (tickets = [], questions = []) => ({
  $schema:
    'https://raw.githubusercontent.com/tixplop/simple-factory/master/schemas/kanban.schema.json',
  format: 1,
  suivant: Math.max(0, ...tickets.map((t) => t.id)) + 1,
  questions,
  tickets,
});

// Ce qui dépasse de la largeur de la page, en pixels : 0 sans défilement horizontal.
export const debordement = (page) =>
  page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

export const COUT = { appels: 1, entree: 1, cache_ecriture: 1, cache_lecture: 1, sortie: 1, usd: 1 };

// Le suivi d'un ticket en développement : une étape, une tâche faite, un message et son coût.
export const suiviDe = (t, progression, etape, usd) => ({
  commande: 'improve',
  statut: 'en-cours',
  arguments: t.titre,
  debut: t.commande,
  mise_a_jour: '2026-12-10T10:00:00Z',
  fin: null,
  progression,
  etape_courante: 'e',
  activite: null,
  compteurs: { info: 1, alerte: 0, erreur: 0 },
  cout: { ...COUT, usd },
  etapes: [{ id: 'e', titre: etape, statut: 'en-cours' }],
  taches: [{ id: `T-${t.id}`, titre: `Tâche de ${t.titre}`, statut: 'fait' }],
  modeles: [],
  messages: [
    { date: '2026-12-10T10:00:00Z', niveau: 'info', texte: `Message de ${t.titre}` },
  ],
});

// Un ticket de demande de `kanban.json`.
export const ticket = (id, titre, statut = 'à-trier', autres) => ({
  id,
  type: 'demande',
  titre,
  texte: titre,
  statut,
  version: null,
  local: false,
  cree: '2026-12-02T10:00:00Z',
  // Mis à l'instant : le traitement de « Prêt » attend encore.
  pret: statut === 'prêt' ? new Date().toISOString().replace(/\.\d+Z$/, 'Z') : null,
  ...autres,
});

// Une colonne du kanban, et l'avis qui contient `debut`.
export const colonne = (page, nom) => page.getByRole('region', { name: nom, exact: true });
export const avis = (page, debut) => page.getByRole('status').filter({ hasText: debut });

// `git` dans ce dossier, avec une identité de test ; rend sa sortie.
export const git = (dossier, ...args) =>
  execFileSync(
    'git',
    ['-C', dossier, '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', ...args],
    { encoding: 'utf8' },
  ).trim();

// L'avis quand `kanban.json` est illisible.
export const AVIS_ILLISIBLE =
  'Aucun ticket ne démarre. Le fichier .kabiri/factory/suivis/kanban.json est illisible. Corrige-le ou restaure-le\u00a0: la page se mettra à jour seule.';

// L'avis quand les choix de MCP sont illisibles.
export const AVIS_MCP_ILLISIBLE =
  "Aucun ticket ne démarre. Le fichier .kabiri/mcp.json est illisible. Corrige-le ou supprime-le : sans lui, tous les MCP sont actifs dans les sessions et aucun n'est donné aux agents.";

// Le bouton de ce nom exact.
export const bouton = (page, nom) => page.getByRole('button', { name: nom, exact: true });

// Les boutons d'un panneau, sans les toasts (C-021) qu'il porte tant qu'il est ouvert.
export const boutonsDe = (panneau) =>
  panneau.getByRole('button').and(panneau.page().locator(':not(.toast)'));

// Le texte du pied de page, d'après `kabiri --version`.
export const textePied = () => {
  const annoncee = execFileSync(join(RACINE, 'target', 'debug', 'kabiri'), ['--version']);
  return `Kabiri ${annoncee.toString().trim().replace(/^kabiri /, '')}`;
};

// Le pied de page (C-019) : après le contenu sans le recouvrir, son texte à 16 px du bord droit.
export async function verifierPied(page) {
  const pied = page.locator('body > main + footer');
  await expect(pied).toHaveText(textePied(), { useInnerText: true });
  await expect(pied).toBeVisible();
  const place = await pied.evaluate((footer) => {
    const texte = document.createRange();
    texte.selectNodeContents(footer);
    return {
      marge: document.documentElement.clientWidth - texte.getBoundingClientRect().right,
      ecart: footer.getBoundingClientRect().top - footer.previousElementSibling.getBoundingClientRect().bottom,
      position: getComputedStyle(footer).position,
    };
  });
  expect(Math.abs(place.marge - 16)).toBeLessThanOrEqual(0.5);
  expect(place.ecart).toBeGreaterThanOrEqual(-0.5);
  expect(place.position).toBe('static');
  return pied;
}

// Le logo (C-018) à gauche de « Kabiri » et du titre `nom` en sous-titre, ni lien ni bouton.
export async function verifierLogo(page, nom) {
  const logo = page.locator('.marque > svg.logo');
  const produit = page.locator('.marque p');
  const titre = page.getByRole('heading', { level: 1 });
  await expect(titre).toHaveText(nom);
  await expect(produit).toHaveText('Kabiri');
  await expect(logo).toBeVisible();
  await expect(logo).toHaveAttribute('aria-hidden', 'true');
  await expect(page.getByRole('img', { name: 'Kabiri' })).toHaveCount(0);
  await expect(titre.locator('svg')).toHaveCount(0);
  expect(await titre.evaluate((h1) => h1.previousElementSibling?.matches('p'))).toBe(true);
  for (const element of [logo, produit, titre]) {
    expect(await element.evaluate((e) => e.closest('a, button, [tabindex]'))).toBeNull();
  }
  const dessin = await logo.boundingBox();
  const haut = await produit.boundingBox();
  const bas = await titre.boundingBox();
  expect([dessin.width, dessin.height]).toEqual([32, 32]);
  expect(dessin.x + dessin.width).toBeLessThanOrEqual(haut.x);
  expect(bas.x).toBe(haut.x);
  // Centré en hauteur sur les deux lignes (nom de projet court).
  expect(Math.abs(dessin.y + 16 - (haut.y + bas.y + bas.height) / 2)).toBeLessThanOrEqual(1.1);
  await expect(logo).toHaveCSS('fill', 'rgb(92, 200, 255)');
  await expect(produit).toHaveCSS('font-size', '22px');
  await expect(produit).toHaveCSS('color', 'rgb(234, 240, 255)');
  await expect(titre).toHaveCSS('font-size', '14px');
  await expect(titre).toHaveCSS('color', 'rgb(160, 173, 208)');
  return { logo, produit, titre };
}

// Dans la page : note les notifications, leurs fermetures, les retours à la page et les demandes
// d'accord, et laisse le test la mettre en arrière-plan, ce qu'un navigateur sans fenêtre ne fait
// pas. `reglage` : `refusees`, `absentes`, `interdites` (Chrome Android, qui refuse d'en créer).
export function espionner(reglage) {
  window.annonces = [];
  window.fermees = [];
  window.retours = 0;
  window.focus = () => {
    window.retours += 1;
  };
  window.cachee = false;
  Object.defineProperty(document, 'hidden', { get: () => window.cachee });
  if (reglage === 'absentes') {
    delete window.Notification;
    return;
  }
  window.Notification = class extends window.Notification {
    constructor(titre, options) {
      if (reglage === 'interdites') throw new TypeError('Illegal constructor');
      super(titre, options);
      window.annonces.push(this);
    }
    close() {
      window.fermees.push(this.title);
      super.close();
    }
    // Sans réponse de l'humain : l'accord reste à demander.
    static requestPermission() {
      sessionStorage.setItem('demandes', Number(sessionStorage.getItem('demandes')) + 1);
      return Promise.resolve('default');
    }
  };
  if (reglage === 'refusees') {
    Object.defineProperty(window.Notification, 'permission', { get: () => 'denied' });
  }
}
// Dans la page : remplace Web Audio et note chaque son, `[forme, fréquence, début, fin]` par note.
// `bloque` : le contexte ne démarre que sur `debloquer()` ; `absent` : pas de Web Audio.
export function ecouterSons(reglage) {
  window.sons = [];
  window.fermes = 0;
  if (reglage === 'absent') {
    delete window.AudioContext;
    return;
  }
  window.AudioContext = class {
    currentTime = 0;
    destination = {};
    state = reglage === 'bloque' ? 'suspended' : 'running';
    constructor() {
      this.notes = [];
      window.sons.push(this.notes);
    }
    resume() {
      if (this.state === 'running') return Promise.resolve();
      return new Promise((resoudre) => {
        window.debloquer = () => {
          if (this.state === 'suspended') this.state = 'running';
          resoudre();
        };
      });
    }
    createOscillator() {
      const notes = this.notes;
      const note = { type: '', frequency: { value: 0 }, connect: (suite) => suite };
      let ligne;
      note.start = (debut) => {
        ligne = [note.type, note.frequency.value, debut];
        notes.push(ligne);
      };
      note.stop = (fin) => ligne.push(fin);
      return note;
    }
    createGain() {
      const gain = {
        setValueAtTime() {},
        linearRampToValueAtTime() {},
        exponentialRampToValueAtTime() {},
      };
      return { gain, connect: (suite) => suite };
    }
    close() {
      this.state = 'closed';
      window.fermes += 1;
      return Promise.resolve();
    }
  };
}

// Le titre et le texte de chaque notification que la page a créée.
export const annonces = (page) => page.evaluate(() => window.annonces.map((n) => [n.title, n.body]));

// Une commande passée, et `historique.js` qui les garde.
export const commande = (jour, nom, autres) => ({
  debut: `2026-12-${jour}T10:00:00Z`,
  fin: `2026-12-${jour}T11:00:00Z`,
  commande: nom,
  arguments: '',
  statut: 'terminé',
  factory: ['0.38.0'],
  version: null,
  actif: 2280,
  etapes: [],
  agents: [],
  taches: [],
  ...autres,
});
export const historique = (commandes) =>
  [
    'projet({"format":1,"produit":"recettes"});\n',
    ...commandes.map((c) => `demande(${JSON.stringify(c)});\n`),
  ].join('');

// Le dossier des sessions d'analyse du faux claude, et la confirmation de leur arrêt.
export const ANALYSES = 'faux-analyses';
export const confirmationDArret = (id) =>
  `Arrêter le ticket #${id} ? Il ira dans «\u00a0À trier\u00a0» et ne repartira pas seul. Kabiri continue avec les autres tickets.`;

// Les lignes d'une transcription, et la sortie d'une session.
export const ligne = (type, bloc) => ({
  type,
  timestamp: '2026-12-25T14:20:51Z',
  message: { content: [bloc] },
});
export const message = (text) => ligne('assistant', { type: 'text', text });
export const resultat = (content, is_error = false) =>
  ligne('user', { type: 'tool_result', content, is_error });
export const rendu = (result, plus) => JSON.stringify({ is_error: false, result, ...plus });

// Un Kabiri qui traite « Prêt » : le premier de ces titres est pris, les suivants attendent.
export async function lancerTraitement(context, ...titres) {
  const kabiri = await lancerKabiri({ delai: 0 });
  await kabiri.connecter(context);
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  for (const titre of titres) kabiri.kanban(['soumettre', 'prêt'], titre);
  await kabiri.attendreSession(1);
  return kabiri;
}

// Fait durer l'analyse que `mettre` déclenche : elle occupe la seule place.
export async function occuperLAnalyse(kabiri, mettre) {
  const analyses = join(kabiri.dossier, '.kabiri/faux-analyses');
  mkdirSync(analyses);
  mettre();
  await expect.poll(() => existsSync(join(analyses, '1/pid'))).toBe(true);
}

// Les tickets mis ensuite dans « Prêt », `titre` compris, y restent.
export async function garderDansPret(kabiri, titre) {
  await occuperLAnalyse(kabiri, () => kabiri.kanban(['soumettre', 'prêt'], 'Préparer le menu'));
  if (titre) kabiri.kanban(['soumettre', 'prêt'], titre);
}

// Sans `motDePasse`, Kabiri est lancé sans saisie. `delai` : les secondes qu'un ticket passe dans
// « Prêt » ; par défaut, il n'est pas traité pendant un test de la page. Avec `titre`, les demandes
// de titre vont au faux claude, dans le dossier `titre` rendu (voir `tests/faux-claude/claude`).
export async function lancerKabiri({ motDePasse, delai = 3600, titre = false } = {}) {
  mkdirSync(join(RACINE, '.test-data'), { recursive: true });
  const base = mkdtempSync(join(RACINE, '.test-data', 'e2e-'));
  const dossier = join(base, 'recettes');
  mkdirSync(dossier);
  const pid = join(base, 'pid');
  const dossierTitre = titre ? join(base, 'titre') : undefined;
  if (dossierTitre) mkdirSync(dossierTitre);
  const options = {
    cwd: dossier,
    env: {
      ...process.env,
      // La suite peut être lancée depuis un ticket : le Kabiri testé et ses commandes n'en sont pas.
      KANBAN_TICKET: undefined,
      // Ni le projet d'une session : ses commandes écriraient dans le vrai.
      KABIRI_PROJET: undefined,
      PATH: `${join(RACINE, 'tests', 'faux-claude')}${delimiter}${process.env.PATH}`,
      XDG_CACHE_HOME: join(base, 'cache'),
      XDG_STATE_HOME: join(base, 'etat'),
      // Jamais le vrai `~/.claude` : les transcriptions des sessions sont ici.
      CLAUDE_CONFIG_DIR: join(base, 'claude'),
      KABIRI_PREMIER_PORT: String(await portLibre()),
      SHELL: '/bin/sh',
      KABIRI_DELAI: String(delai),
      // Un changement est annoncé sans attendre une seconde.
      KABIRI_SURVEILLANCE: '100',
      KABIRI: join(RACINE, 'target', 'debug', 'kabiri'),
      PID: pid,
      FAUX_CLAUDE_TITRE: dossierTitre,
    },
  };
  let processus;
  let sortie;
  const relais = [];
  // Vrai tant que le Kabiri lancé par `script`, dont le numéro est dans `pid`, existe.
  const kabiriSousScript = () =>
    existsSync(pid) && existsSync(`/proc/${readFileSync(pid, 'utf8').trim()}`);
  // N'efface le projet qu'une fois tout fini : un Kabiri qui s'arrête y écrit encore.
  const arreter = async () => {
    const limite = AbortSignal.timeout(10_000);
    const fins = [...relais, processus].map(async (lance) => {
      if (lance.exitCode !== null || lance.signalCode !== null) return;
      const fin = once(lance, 'exit', { signal: limite });
      lance.kill();
      await fin;
    });
    await Promise.all(fins);
    // Avec un mot de passe, `processus` est `script` : Kabiri peut lui survivre.
    while (kabiriSousScript()) {
      limite.throwIfAborted();
      await setTimeout(10);
    }
    rmSync(base, { recursive: true, force: true });
  };
  // Saisit le mot de passe que demande le Kabiri lancé par `script`.
  const saisir = async (lance, motDePasse) => {
    await expect.poll(() => saisieCachee(pid), { message: 'saisie du mot de passe' }).toBe(true);
    lance.stdin.write(`${motDePasse}\n`);
  };
  const sousScript = () =>
    spawn('script', ['-qefc', 'echo $$ > "$PID"; exec "$KABIRI" --mot-de-passe', '/dev/null'], options);
  async function demarrer(saisie) {
    processus = saisie ? sousScript() : spawn(options.env.KABIRI, [], options);
    sortie = '';
    processus.stdout.on('data', (morceau) => {
      sortie += morceau;
    });
    try {
      if (saisie) await saisir(processus, saisie);
      await expect.poll(() => sortie, { message: 'démarrage' }).toContain("Ctrl+C pour l'arrêter.");
    } catch (erreur) {
      await arreter();
      throw erreur;
    }
  }
  await demarrer(motDePasse);
  // L'adresse du terminal, avec son jeton sans mot de passe ; `adresse` reste sans, pour y ajouter
  // `/#/…`.
  const adresseComplete = sortie.match(/Kabiri tourne : (\S+)/)[1];
  const adresse = new URL(adresseComplete).origin;
  // Ouvre l'adresse du terminal : les pages de ce contexte sont ensuite retenues.
  const connecter = async (context) => {
    // La page d'aide répond aussi 200 : c'est le projet qui doit revenir.
    const reponse = await context.request.get(adresseComplete);
    expect(await reponse.text()).toContain('<title>Kabiri</title>');
  };
  // Arrêt brutal : la mémoire reste telle quelle, comme la page l'a lue.
  const couper = async () => {
    const fin = once(processus, 'exit');
    processus.kill('SIGKILL');
    await fin;
  };
  // Sur le même port, retenu par le projet.
  const relancer = async () => {
    await demarrer();
    expect(sortie).toContain(`Kabiri tourne : ${adresseComplete}\n`);
  };
  // Écrit un fichier de la mémoire du projet, d'un seul coup comme Kabiri : il lit pendant ce temps,
  // et un fichier à moitié écrit serait « illisible ».
  const provisoire = join(base, 'provisoire');
  const ecrire = (chemin, contenu) => {
    const fichier = join(dossier, '.kabiri', chemin);
    mkdirSync(dirname(fichier), { recursive: true });
    writeFileSync(provisoire, typeof contenu === 'string' ? contenu : JSON.stringify(contenu));
    renameSync(provisoire, fichier);
  };
  // Fait relire les pages ouvertes : un suivi change de date, son contenu reste.
  let touches = 0;
  const relire = () => {
    const fichier = join(dossier, '.kabiri/factory/suivis/tests.js');
    // `null`, comme sans fichier.
    if (!existsSync(fichier)) ecrire('factory/suivis/tests.js', 'testsRecus(null);\n');
    touches += 1;
    const date = new Date(Date.now() + touches);
    utimesSync(fichier, date, date);
  };
  // `kabiri --mot-de-passe` pendant que Kabiri tourne : il fixe le mot de passe puis finit.
  const changerMotDePasse = async (motDePasse) => {
    // Le numéro du Kabiri qui tourne reste dans `pid` pour l'arrêt.
    const tournant = readFileSync(pid, 'utf8');
    rmSync(pid);
    const lance = sousScript();
    relais.push(lance);
    const fin = once(lance, 'exit');
    // La sortie est lue : un terminal plein bloquerait la commande.
    lance.stdout.resume();
    await saisir(lance, motDePasse);
    expect((await fin)[0]).toBe(0);
    writeFileSync(pid, tournant);
  };
  // `kabiri kanban …`, comme une session le lance ; `copie` : la copie de travail où elle tourne.
  const kanban = (args, entree = '', copie) =>
    execFileSync(options.env.KABIRI, ['kanban', ...args], {
      ...options,
      ...(copie && { cwd: copie, env: { ...options.env, KABIRI_PROJET: dossier } }),
      input: entree,
    });
  // La discussion dont le dernier message attend sa réponse ; sans elle, la première.
  const discussionEnCours = () => {
    const suivis = join(dossier, '.kabiri/factory/suivis');
    const autres = join(suivis, 'discussions');
    const fils = new Map([['premiere', join(suivis, 'discussion.json')]]);
    for (const nom of existsSync(autres) ? readdirSync(autres) : []) {
      if (nom.endsWith('.json')) fils.set(nom.slice(0, -'.json'.length), join(autres, nom));
    }
    const enCours = (fichier) => {
      try {
        return JSON.parse(readFileSync(fichier, 'utf8')).messages.at(-1)?.etat === 'en-cours';
      } catch {
        // Absent ou illisible : il n'attend rien.
        return false;
      }
    };
    return [...fils].find(([, fichier]) => enCours(fichier))?.[0] ?? 'premiere';
  };
  // `kabiri mcp <sujet>`, qui appelle cet outil comme Claude Code le fait : rend son résultat.
  const appeler = (sujet, name, args) => {
    const vise = sujet === 'discussion' ? [sujet, discussionEnCours()] : [sujet];
    const serveur = spawn(options.env.KABIRI, ['mcp', ...vise], options);
    relais.push(serveur);
    const appel = { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } };
    serveur.stdin.write(`${JSON.stringify(appel)}\n`);
    return new Promise((resoudre) => {
      let recu = '';
      serveur.stdout.on('data', (morceau) => {
        recu += morceau;
        if (!recu.includes('\n')) return;
        resoudre(JSON.parse(recu).result);
      });
    });
  };
  // La décision de l'humain à une question ou à une autorisation.
  const demander = async (sujet, outil, entree) => {
    const resultat = await appeler(sujet, 'demander', { tool_name: outil, input: entree });
    return JSON.parse(resultat.content[0].text);
  };
  // L'agent de la discussion propose ces tickets ; le résultat de l'outil.
  const proposer = (args) => appeler('discussion', 'proposer', args);
  // Ce que le faux claude a reçu de la session de ce rang ; il la note sous `.kabiri/sessions/`,
  // que le test crée. `sous` : `faux-analyses` pour une analyse (voir `occuperLAnalyse`).
  const session = (rang, nom, sous = 'sessions') => join(dossier, '.kabiri', sous, String(rang), nom);
  const attendreSession = (rang, sous) =>
    expect
      .poll(() => existsSync(session(rang, 'pid', sous)), { message: `session ${rang}` })
      .toBe(true);
  const finir = (rang, sortie, sous = 'sessions') => {
    ecrire(`${sous}/${rang}/fin.tmp`, sortie);
    renameSync(session(rang, 'fin.tmp', sous), session(rang, 'fin', sous));
  };
  // Ajoute au fichier `flux` de la session de ce rang les lignes d'un morceau de texte de l'agent,
  // lu avant sa fin ; `bloc` : il commence un nouveau bloc, comme après une recherche.
  const ecrireTexte = (rang, texte, { bloc = false } = {}) => {
    const ligne = (event) =>
      `${JSON.stringify({ type: 'stream_event', event, parent_tool_use_id: null })}\n`;
    const debut = bloc ? ligne({ type: 'content_block_start', content_block: { type: 'text' } }) : '';
    const delta = { type: 'text_delta', text: texte };
    appendFileSync(session(rang, 'flux'), debut + ligne({ type: 'content_block_delta', delta }));
  };
  // Ajoute des lignes à la transcription de la session de ce rang, ou à celle de son sous-agent
  // `agent`, que `meta` décrit.
  const transcrire = (rang, lignes, { agent, meta, sous } = {}) => {
    const appel = readFileSync(session(rang, 'arguments', sous), 'utf8').split('\0');
    const id = appel[appel.indexOf('--session-id') + 1];
    const suffixe = agent ? `/subagents/agent-${agent}` : '';
    const base = join(options.env.CLAUDE_CONFIG_DIR, 'projects/p', `${id}${suffixe}`);
    mkdirSync(dirname(base), { recursive: true });
    if (meta) writeFileSync(`${base}.meta.json`, JSON.stringify(meta));
    appendFileSync(`${base}.jsonl`, lignes.map((l) => `${JSON.stringify(l)}\n`).join(''));
  };
  return {
    adresse,
    adresseComplete,
    transcrire,
    connecter,
    dossier,
    titre: dossierTitre,
    ecrire,
    // Le ticket `id`, tel que kanban.json le garde.
    ticket: (id) => {
      const fichier = join(dossier, '.kabiri/factory/suivis/kanban.json');
      return JSON.parse(readFileSync(fichier, 'utf8')).tickets.find((t) => t.id === id);
    },
    relire,
    changerMotDePasse,
    kanban,
    demander,
    proposer,
    session,
    // Le processus noté par la session de ce rang tourne encore.
    vivant: (rang, nom, sous) =>
      existsSync(`/proc/${readFileSync(session(rang, nom, sous), 'utf8').trim()}`),
    attendreSession,
    ecrireTexte,
    finir,
    arreter,
    couper,
    relancer,
  };
}

// Un taux de l'euro choisi dans les réglages du projet : les montants lus par les tests ne
// dépendent pas de celui de Kabiri.
export const choisirTaux = (kabiri, valeur = 0.9, accepterRecommandations = false) =>
  kabiri.ecrire('reglages.json', {
    accepterRecommandations,
    taux: { valeur, date: '2026-12-31' },
  });
