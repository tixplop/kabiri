// Les commandes passées, lues de `historique.js` : une ligne `demande({…});` chacune.

export const somme = (liste, de) => liste.reduce((total, x) => total + de(x), 0);

// Les éléments de même clé ensemble, dans l'ordre de leur première apparition.
export function grouper(liste, cle) {
  const groupes = new Map();
  for (const x of liste) {
    const k = cle(x);
    if (!groupes.has(k)) groupes.set(k, []);
    groupes.get(k).push(x);
  }
  return groupes;
}

export function mediane(valeurs) {
  const triees = [...valeurs].sort((a, b) => a - b);
  const n = triees.length;
  if (!n) return 0;
  return n % 2 ? triees[n >> 1] : (triees[n / 2 - 1] + triees[n / 2]) / 2;
}

// Les quatre sortes de tokens d'un appel ou d'une somme d'appels ; `NaN` s'il en manque une.
const totalTokens = (c) => c.entree + c.cache_ecriture + c.cache_lecture + c.sortie;
// Le total de nombres de tokens : `null` dès que l'un d'eux est inconnu.
const totalConnu = (liste, de) => {
  const total = somme(liste, (x) => de(x) ?? Number.NaN);
  return Number.isNaN(total) ? null : total;
};

// Le coût des appels d'une commande, d'une tâche ou d'un suivi : ses dollars, ses appels sans
// tarif et ses tokens.
export const coutDe = (agents = []) => ({
  usd: somme(agents, (a) => a.usd),
  sans: somme(agents, (a) => a.sans_tarif ?? 0),
  tokens: totalConnu(agents, totalTokens),
});
// La somme de coûts `{ usd, sans, tokens }`.
export const sommeDesCouts = (liste) => ({
  usd: somme(liste, (c) => c.usd),
  sans: somme(liste, (c) => c.sans),
  tokens: totalConnu(liste, (c) => c.tokens),
});
// La part d'un coût qui revient à chacune de `n` tâches.
export const parTache = ({ usd, sans, tokens }, n) => ({
  usd: usd / n,
  sans,
  tokens: tokens == null ? null : tokens / n,
});

// Dans l'ordre de leur début. `produit` : la version qui a livré la commande, sinon `null`.
// `rienALivrer` : finie sans aucun commit ; un nombre de commits inconnu ne le dit pas.
export function lireCommandes(texte) {
  const lues = new Map();
  for (const ligne of texte.split('\n')) {
    const corps = ligne.match(/^demande\((.*)\);\s*$/)?.[1];
    if (!corps) continue;
    try {
      const commande = JSON.parse(corps);
      // Une commande récrite remplace sa ligne précédente.
      lues.set(commande.debut, commande);
    } catch {
      // Ligne coupée : les autres se lisent quand même.
    }
  }
  const commandes = [...lues.values()]
    .map((c) => ({
      ...c,
      id: c.debut,
      ...coutDe(c.agents),
      agents: c.agents ?? [],
      taches: (c.taches ?? []).map((t) => ({ ...t, ...coutDe(t.agents) })),
    }))
    .sort((a, b) => a.debut.localeCompare(b.debut));
  for (const c of commandes) {
    // Une évolution part avec la première version livrée après elle.
    const livraison =
      c.commande === 'improve' ? commandes.find((x) => x.version && x.fin >= c.fin) : null;
    c.produit = c.version || livraison?.version || null;
    c.rienALivrer = !c.produit && c.commits === 0;
  }
  return commandes;
}

export const estDemande = (c) => ['build', 'improve'].includes(c.commande);
export const demandesFaites = (commandes) =>
  commandes.filter((c) => estDemande(c) && c.statut === 'terminé');
export const derniereVersion = (commandes) => commandes.findLast((c) => c.version)?.version ?? '';

export const ROLES = {
  orchestrateur: 'Orchestrateur',
  architect: 'Architecte',
  'ux-designer': 'Designer UX/UI',
  developer: 'Développeur',
  direct: 'Voie directe',
  reviewer: 'Relecteur',
  'release-reviewer': 'Revue de projet',
  'security-reviewer': 'Sécurité du code',
  'vulnerability-analyst': 'Vulnérabilités',
  'sous-agent': 'Autre agent',
  inconnu: 'Non précisé',
};
