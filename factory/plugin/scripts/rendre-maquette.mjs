// Rend une page HTML autonome en PNG avec Playwright (Node), sans recopier le HTML dans un appel d'outil.
// Appelé par rendre-maquette.sh. Code 2 : Playwright ou son navigateur indisponible (repli : MCP Playwright).
import { createRequire } from 'node:module';
import { existsSync, readdirSync } from 'node:fs';
import { execSync } from 'node:child_process';
import { join, resolve } from 'node:path';
import { homedir } from 'node:os';
import { pathToFileURL } from 'node:url';

// Groupes « <page.html> <sortie.png> [LxH] [clair|sombre] », séparés par « + ».
const groupes = [[]];
for (const a of process.argv.slice(2)) { if (a === '+') groupes.push([]); else groupes.at(-1).push(a); }
if (groupes.some(([page, sortie]) => !page || !sortie)) {
  console.error('usage : rendre-maquette.sh <page.html> <sortie.png> [LxH] [clair|sombre] [+ <page2.html> <sortie2.png> …]'); process.exit(2);
}

function trouverPlaywright() {
  const candidats = [process.cwd()];
  try { candidats.push(execSync('npm root -g', { stdio: ['ignore', 'pipe', 'ignore'] }).toString().trim()); } catch {}
  const npx = join(homedir(), '.npm', '_npx');
  if (existsSync(npx)) for (const d of readdirSync(npx)) candidats.push(join(npx, d, 'node_modules'));
  for (const c of candidats) {
    try { return createRequire(join(c, 'x.js'))('playwright'); } catch {}
  }
  return null;
}

const pw = trouverPlaywright();
if (!pw) { console.log('PLAYWRIGHT ABSENT: module playwright introuvable (npm root -g, cache npx) : rends la page avec le MCP Playwright'); process.exit(2); }
let navigateur;
try { navigateur = await pw.chromium.launch(); }
catch (e) { console.log('PLAYWRIGHT ABSENT: navigateur non lancé : ' + String(e.message).split('\n')[0]); process.exit(2); }
try {
  for (const [page, sortie, taille = '1280x800', theme = 'clair'] of groupes) {
    const [w, h] = taille.split('x').map(Number);
    const p = await navigateur.newPage({ viewport: { width: w, height: h } });
    await p.emulateMedia({ colorScheme: theme === 'sombre' ? 'dark' : 'light', reducedMotion: 'reduce' });
    await p.goto(pathToFileURL(resolve(page)).href);
    await p.screenshot({ path: sortie, fullPage: true });
    const m = await p.evaluate(() => ({ sw: document.documentElement.scrollWidth, iw: window.innerWidth, sh: document.documentElement.scrollHeight }));
    console.log(`RENDU: ${sortie} (${w}x${h}, ${theme}, hauteur de page ${m.sh} px)`);
    if (m.sw > m.iw) console.log(`DÉBORDEMENT HORIZONTAL: ${m.sw - m.iw} px (scrollWidth ${m.sw}, largeur ${m.iw}) · ${sortie}`);
    await p.close();
  }
} finally { await navigateur.close(); }
