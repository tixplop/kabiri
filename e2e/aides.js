// Lance Kabiri pour Playwright : un projet neuf sous `.test-data/`, avec son mot de passe.
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { delimiter, dirname, join } from 'node:path';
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

// Sans `motDePasse`, Kabiri est lancé sans saisie. `delai` : les secondes qu'un ticket passe dans
// « Prêt » ; par défaut, il n'est pas traité pendant un test de la page.
export async function lancerKabiri({ motDePasse, delai = 3600 } = {}) {
  mkdirSync(join(RACINE, '.test-data'), { recursive: true });
  const base = mkdtempSync(join(RACINE, '.test-data', 'e2e-'));
  const dossier = join(base, 'recettes');
  mkdirSync(dossier);
  const pid = join(base, 'pid');
  const options = {
    cwd: dossier,
    env: {
      ...process.env,
      PATH: `${join(RACINE, 'tests', 'faux-claude')}${delimiter}${process.env.PATH}`,
      XDG_CACHE_HOME: join(base, 'cache'),
      KABIRI_PREMIER_PORT: String(await portLibre()),
      SHELL: '/bin/sh',
      KABIRI_DELAI: String(delai),
      KABIRI: join(RACINE, 'target', 'debug', 'kabiri'),
      PID: pid,
    },
  };
  let processus;
  let sortie;
  const arreter = () => {
    processus.kill();
    rmSync(base, { recursive: true, force: true });
  };
  async function demarrer(saisie) {
    processus = saisie
      ? spawn(
          'script',
          ['-qefc', 'echo $$ > "$PID"; exec "$KABIRI" --mot-de-passe', '/dev/null'],
          options,
        )
      : spawn(options.env.KABIRI, [], options);
    sortie = '';
    processus.stdout.on('data', (morceau) => {
      sortie += morceau;
    });
    try {
      if (saisie) {
        await expect
          .poll(() => saisieCachee(pid), { message: 'saisie du mot de passe' })
          .toBe(true);
        processus.stdin.write(`${saisie}\n`);
      }
      await expect.poll(() => sortie, { message: 'démarrage' }).toContain("Ctrl+C pour l'arrêter.");
    } catch (erreur) {
      arreter();
      throw erreur;
    }
  }
  await demarrer(motDePasse);
  const adresse = sortie.match(/Kabiri tourne : (https:\/\/localhost:\d+)/)[1];
  // Arrêt brutal : la mémoire reste telle quelle, comme la page l'a lue.
  const couper = async () => {
    const fin = once(processus, 'exit');
    processus.kill('SIGKILL');
    await fin;
  };
  // Sur le même port, retenu par le projet.
  const relancer = async () => {
    await demarrer();
    expect(sortie).toContain(`Kabiri tourne : ${adresse}`);
  };
  // Écrit un fichier de la mémoire du projet, comme les scripts de la factory.
  const ecrire = (chemin, contenu) => {
    const fichier = join(dossier, '.kabiri', chemin);
    mkdirSync(dirname(fichier), { recursive: true });
    writeFileSync(fichier, typeof contenu === 'string' ? contenu : JSON.stringify(contenu));
  };
  // `kabiri kanban …`, comme une session le lance.
  const kanban = (args, entree = '') =>
    execFileSync(options.env.KABIRI, ['kanban', ...args], { ...options, input: entree });
  return { adresse, dossier, ecrire, kanban, arreter, couper, relancer };
}
