// Rapports de project/reviews/ (factory:review, factory:security) : lus et rendus sous une même forme, pour la page du
// projet et pour les tickets nés de leurs constats. Un fichier d'une autre forme est gardé tel quel, en texte (texte).
import * as fs from "node:fs";

const DOSSIER = "project/reviews";
export const SEVERITES = ["critique", "majeure", "mineure", "info"];
const cellules = l => l.trim().replace(/^\||\|$/g, "").split(/(?<!\\)\|/).map(c => c.trim().replace(/\\\|/g, "|"));
const vide = c => !c || c === "—" || c === "-" ? "" : c;
// Première table d'un texte : ses lignes, en objets dont les clés sont les titres des colonnes.
function table(texte) {
  const L = texte.split("\n").filter(l => /^\s*\|/.test(l)).map(cellules), [tete, , ...reste] = L;
  return tete ? reste.map(r => Object.fromEntries(tete.map((c, i) => [c.toLowerCase(), vide(r[i])]))) : [];
}
// « ## Titre » → [{ titre, texte }] ; n : le niveau des titres.
function sections(texte, n) {
  const S = []; let code = false;
  for (const l of texte.split("\n")) {
    if (/^\s*```/.test(l)) code = !code;
    const m = !code && new RegExp(`^#{${n}} +(.+)$`).exec(l);
    if (m) S.push({ titre: m[1].replace(/^\d+\. */, "").trim(), texte: "" }); else if (S.length) S.at(-1).texte += l + "\n";
  }
  return S.map(s => ({ ...s, texte: s.texte.trim() }));
}
const champ = (tete, nom) => new RegExp(`(?:^|· )${nom} ?: *([^·\\n]+)`, "m").exec(tete)?.[1].trim() || "";

export function lireRapport(fichier, md) {
  md = md.normalize("NFC").replace(/\r/g, "");
  const h1 = /^# +(.+)$/m.exec(md)?.[1].trim() || fichier.replace(/\.md$/, ""), tete = md.split(/^## /m)[0];
  const date = champ(tete, "Date").match(/^\d{4}-\d\d-\d\d/)?.[0] || fichier.match(/^\d{4}-\d\d-\d\d/)?.[0] || "";
  const v = /^Verdict ?: *(.+)$/m.exec(tete)?.[1].trim() || "", verdict = /^(à corriger avant livraison|livrable avec réserves|livrable|non concluant)/i.exec(v)?.[1].toLowerCase();
  const S = sections(md, 2), blocs = S.find(s => /^(Constats|Problèmes identifiés)$/.test(s.titre));
  if (!verdict || !blocs) return { fichier, type: "autre", titre: h1, date, texte: md.replace(/^# .+\n/, "").trim() };
  const audit = /^Revue de sécurité/.test(h1), [, titre, version] = /^Revue(?: de sécurité)? *[—:–-] *(.+?)(?: \(([^()]+)\))?$/.exec(h1) || [, h1, ""];
  const solutions = new Map(table(S.find(s => /^Solutions/.test(s.titre))?.texte || "").map(l => [l.id, l])), constats = [], details = [];
  for (const b of sections(blocs.texte, 3)) {
    const severite = b.titre.toLowerCase();
    if (!SEVERITES.includes(severite)) { details.push(b); continue; }
    for (const l of table(b.texte)) {
      const s = solutions.get(l.id) || l, trouve = re => Object.entries(s).find(([k]) => re.test(k))?.[1] || "";
      if (l.id) constats.push({ id: l.id, severite, sujet: l["élément"] || l.aspect || "", constat: l["problème"] || l.constat || "", risque: l.risque || "", references: l["références"] || "", preuve: l.preuve || "", solution: trouve(/^(solution|évolution)/), effort: trouve(/^effort/) });
    }
  }
  const hors = /^(Synthèse|Constats|Problèmes identifiés|Solutions|Propositions)/;
  for (const s of S) if (!hors.test(s.titre) && s.texte) details.push(s);
  return { fichier, type: audit ? "audit" : "revue", titre, version: version || "", date, commit: champ(tete, "Commit"), perimetre: champ(tete, "Périmètre(?: du code)?"), verdict, incomplet: /incomplète/.test(v),
    synthese: (S.find(s => s.titre === "Synthèse")?.texte || "").split("\n").filter(l => !/^\s*\|/.test(l)).join("\n").trim(), constats, details };
}

// À corriger avant de livrer : les critiques, sinon les majeurs, d'un rapport dont c'est le verdict.
export function bloquants(r) {
  if (r.verdict !== "à corriger avant livraison") return [];
  const de = s => r.constats.filter(c => c.severite === s);
  return de("critique").length ? de("critique") : de("majeure");
}
// Demande d'un ticket né d'un constat, et son titre : la première phrase, si elle est assez courte.
export function demandeDe(r, c) {
  const phrase = c.constat.split(/(?<=[.!?](?:\*\*)?)\s/)[0].replace(/`|\*\*/g, "").replace(/\.$/, "");
  return {
    titre: phrase.length <= 80 ? phrase : "",
    texte: [`Corriger : ${c.sujet && r.type === "audit" ? c.sujet + ". " : ""}${c.constat}`, c.solution && `Solution proposée : ${c.solution}`, c.preuve && `Preuve : ${c.preuve}`].filter(Boolean).map(x => x.length > 1200 ? x.slice(0, 1199) + "…" : x).join("\n\n") + `\n\n(Constat ${c.id} de ${DOSSIER}/${r.fichier})`,
  };
}

const noms = () => fs.existsSync(DOSSIER) ? fs.readdirSync(DOSSIER).filter(f => /^[^.].*\.md$/.test(f)) : [];
export const signature = () => noms().map(f => { const s = fs.statSync(`${DOSSIER}/${f}`); return f + s.mtimeMs + s.size; }).join("\n");
export const rapport = f => noms().includes(f) ? lireRapport(f, fs.readFileSync(`${DOSSIER}/${f}`, "utf8")) : null;
// Du plus récent au plus ancien ; le même jour, le dernier écrit d'abord.
export const rapports = () => noms().map(f => [rapport(f), fs.statSync(`${DOSSIER}/${f}`).mtimeMs]).sort(([a, x], [b, y]) => b.date.localeCompare(a.date) || y - x)
  .map(([r]) => r.constats ? { ...r, constats: r.constats.map(c => ({ ...c, demande: demandeDe(r, c) })) } : r);
