//! Les rapports de `.kabiri/reviews/` (revue de projet, audit de sécurité), lus et rendus sous
//! une même forme pour la page et pour les tickets nés de leurs constats. Un fichier d'une autre
//! forme est gardé tel quel, en texte.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use serde::Serialize;

use crate::memoire::{self, Memoire};
use crate::tickets::{self, TITRE_MAX, composer};

pub const DOSSIER: &str = "reviews";
/// Au-delà, une partie de la demande d'un constat est coupée.
const PARTIE_MAX: usize = 1200;
const SEVERITES: [&str; 4] = ["critique", "majeure", "mineure", "info"];
pub const A_CORRIGER: &str = "à corriger avant livraison";
/// Chacun avant ceux qu'il commence.
const VERDICTS: [&str; 4] = [
    A_CORRIGER,
    "livrable avec réserves",
    "livrable",
    "non concluant",
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Forme {
    Revue,
    Audit,
    Autre,
}

#[derive(Debug, Serialize)]
pub struct Rapport {
    pub fichier: String,
    #[serde(rename = "type")]
    pub forme: Forme,
    titre: String,
    date: String,
    #[serde(flatten)]
    pub analyse: Option<Analyse>,
    /// Le texte d'un fichier d'une autre forme.
    #[serde(skip_serializing_if = "Option::is_none")]
    texte: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Analyse {
    version: String,
    commit: String,
    perimetre: String,
    pub verdict: &'static str,
    incomplet: bool,
    synthese: String,
    pub constats: Vec<Releve>,
    details: Vec<Section>,
}

/// Un constat, tel que le rapport le relève.
#[derive(Debug, Default, Serialize)]
pub struct Releve {
    pub id: String,
    pub severite: &'static str,
    sujet: String,
    constat: String,
    risque: String,
    references: String,
    preuve: String,
    solution: String,
    effort: String,
    pub demande: Demande,
}

/// La demande d'un ticket né d'un constat ; titre vide s'il reste à trouver.
#[derive(Debug, Default, Serialize)]
pub struct Demande {
    pub titre: String,
    pub texte: String,
}

#[derive(Debug, Serialize)]
struct Section {
    titre: String,
    texte: String,
}

impl Releve {
    /// Critique ou majeur.
    pub fn est_grave(&self) -> bool {
        SEVERITES[..2].contains(&self.severite)
    }
}

impl Rapport {
    pub fn constats(&self) -> &[Releve] {
        self.analyse.as_ref().map_or(&[], |a| &a.constats)
    }

    /// À corriger avant de livrer : les critiques, sinon les majeurs, d'un rapport dont c'est
    /// le verdict.
    pub fn bloquants(&self) -> Vec<&Releve> {
        if self.analyse.as_ref().map(|a| a.verdict) != Some(A_CORRIGER) {
            return Vec::new();
        }
        let de = |severite| {
            let constats = self.constats().iter();
            constats
                .filter(|c| c.severite == severite)
                .collect::<Vec<_>>()
        };
        let critiques = de(SEVERITES[0]);
        if critiques.is_empty() {
            de(SEVERITES[1])
        } else {
            critiques
        }
    }
}

fn dossier(projet: &Path) -> PathBuf {
    projet.join(memoire::DOSSIER).join(DOSSIER)
}

/// Les fichiers `.md` d'un dossier de rapports.
pub(crate) fn noms(dossier: &Path) -> Vec<String> {
    let entrees = fs::read_dir(dossier).into_iter().flatten();
    entrees
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|nom| !nom.starts_with('.') && nom.ends_with(".md"))
        .collect()
}

/// Le rapport de ce nom ; `None` s'il n'est pas dans le dossier des rapports.
pub fn rapport(projet: &Path, fichier: &str) -> Option<Rapport> {
    if !noms(&dossier(projet)).iter().any(|nom| nom == fichier) {
        return None;
    }
    let octets = fs::read(dossier(projet).join(fichier)).ok()?;
    Some(lire(fichier, &String::from_utf8_lossy(&octets)))
}

/// Du plus récent au plus ancien ; le même jour, le dernier écrit d'abord.
fn rapports(projet: &Path) -> Vec<Rapport> {
    let ecrit = |nom: &str| {
        let infos = fs::metadata(dossier(projet).join(nom)).and_then(|m| m.modified());
        infos.unwrap_or(SystemTime::UNIX_EPOCH)
    };
    let mut tous: Vec<(Rapport, SystemTime)> = noms(&dossier(projet))
        .iter()
        .filter_map(|nom| Some((rapport(projet, nom)?, ecrit(nom))))
        .collect();
    tous.sort_by(|(a, x), (b, y)| b.date.cmp(&a.date).then(y.cmp(x)));
    tous.into_iter().map(|(r, _)| r).collect()
}

/// Écrit `revues.json` et son double `revues.js`, que la page lit ; rien si rien n'a changé.
pub fn publier(memoire: &Memoire) -> io::Result<()> {
    // Deux lectures de la page en même temps écriraient le même fichier provisoire.
    static ECRITURE: Mutex<()> = Mutex::new(());
    let _seul = ECRITURE.lock().unwrap_or_else(PoisonError::into_inner);
    let texte = serde_json::to_string(&rapports(memoire.projet()))?;
    let suivis = tickets::DOSSIER;
    let json = format!("{texte}\n");
    let publie = memoire.lire(&format!("{suivis}/revues.json"))?;
    if publie.as_deref().unwrap_or("[]\n") == json {
        return Ok(());
    }
    fs::create_dir_all(memoire.chemin(suivis))?;
    memoire.ecrire(&format!("{suivis}/revues.json"), &json, 0o644)?;
    let double = format!("revuesRecues({texte});\n");
    memoire.ecrire(&format!("{suivis}/revues.js"), &double, 0o644)
}

/// Le titre d'une ligne `## …` de ce niveau.
fn titre_de_niveau(ligne: &str, niveau: usize) -> Option<&str> {
    let reste = ligne.strip_prefix(&"#".repeat(niveau))?;
    let titre = reste.strip_prefix(' ')?.trim_start_matches(' ');
    (!titre.is_empty()).then_some(titre)
}

/// Les sections d'un texte à ce niveau de titre, hors des blocs de code.
fn sections(texte: &str, niveau: usize) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    let mut code = false;
    for ligne in texte.split('\n') {
        if ligne.trim_start().starts_with("```") {
            code = !code;
        }
        if let Some(titre) = titre_de_niveau(ligne, niveau).filter(|_| !code) {
            // « 3. Problèmes identifiés » : sans son numéro.
            let sans = titre.trim_start_matches(|c: char| c.is_ascii_digit());
            let titre = match sans.strip_prefix('.') {
                Some(reste) if sans.len() < titre.len() => reste,
                _ => titre,
            };
            sections.push(Section {
                titre: titre.trim().to_string(),
                texte: String::new(),
            });
        } else if let Some(section) = sections.last_mut() {
            section.texte.push_str(ligne);
            section.texte.push('\n');
        }
    }
    for section in &mut sections {
        section.texte = section.texte.trim().to_string();
    }
    sections
}

fn est_une_ligne_de_table(ligne: &str) -> bool {
    ligne.trim_start().starts_with('|')
}

/// Les cellules d'une ligne de table ; `\|` y est un caractère, une cellule « — » est vide.
fn cellules(ligne: &str) -> Vec<String> {
    let ligne = ligne.trim();
    let ligne = ligne.strip_prefix('|').unwrap_or(ligne);
    let ligne = ligne.strip_suffix('|').unwrap_or(ligne);
    let mut cellules = vec![String::new()];
    let mut lettres = ligne.chars().peekable();
    while let Some(lettre) = lettres.next() {
        let derniere = cellules.len() - 1;
        match lettre {
            '\\' if lettres.peek() == Some(&'|') => {
                cellules[derniere].push('|');
                lettres.next();
            }
            '|' => cellules.push(String::new()),
            autre => cellules[derniere].push(autre),
        }
    }
    cellules
        .iter()
        .map(|c| match c.trim() {
            "—" | "-" => String::new(),
            plein => plein.to_string(),
        })
        .collect()
}

/// Une ligne de table : ses valeurs par titre de colonne en minuscules.
struct Ligne(Vec<(String, String)>);

impl Ligne {
    /// La valeur de la première colonne dont le titre convient ; vide sinon.
    fn de(&self, convient: impl Fn(&str) -> bool) -> String {
        let trouve = self.0.iter().find(|(titre, _)| convient(titre));
        trouve.map_or(String::new(), |(_, valeur)| valeur.clone())
    }

    fn colonne(&self, nom: &str) -> String {
        self.de(|titre| titre == nom)
    }
}

/// La première table d'un texte.
fn table(texte: &str) -> Vec<Ligne> {
    let mut lignes = texte.split('\n').filter(|l| est_une_ligne_de_table(l));
    let Some(tete) = lignes.next().map(cellules) else {
        return Vec::new();
    };
    // La deuxième ligne sépare les titres du reste.
    lignes
        .skip(1)
        .map(|ligne| {
            let mut valeurs = cellules(ligne).into_iter();
            Ligne(
                tete.iter()
                    .map(|titre| (titre.to_lowercase(), valeurs.next().unwrap_or_default()))
                    .collect(),
            )
        })
        .collect()
}

/// La valeur de « Nom : valeur » dans l'en-tête, en début de ligne ou après un « · ».
fn champ(tete: &str, nom: &str) -> String {
    tete.split('\n')
        .flat_map(|ligne| {
            let parties = ligne.split('·').enumerate();
            parties.filter_map(|(i, partie)| {
                if i == 0 {
                    Some(partie)
                } else {
                    partie.strip_prefix(' ')
                }
            })
        })
        .filter_map(|partie| {
            let apres = partie.strip_prefix(nom)?;
            let apres = apres.strip_prefix(' ').unwrap_or(apres);
            Some(apres.strip_prefix(':')?.trim())
        })
        .find(|valeur| !valeur.is_empty())
        .unwrap_or_default()
        .to_string()
}

/// La date `AAAA-MM-JJ` qui commence un texte.
fn date_au_debut(texte: &str) -> Option<String> {
    let date = texte.get(..10)?;
    let conforme = date.bytes().enumerate().all(|(i, o)| match i {
        4 | 7 => o == b'-',
        _ => o.is_ascii_digit(),
    });
    conforme.then(|| date.to_string())
}

/// « Revue [de sécurité] — titre (version) » : le titre et la version.
fn titre_et_version(h1: &str) -> (String, String) {
    let entier = (h1.to_string(), String::new());
    let Some(reste) = h1.strip_prefix("Revue") else {
        return entier;
    };
    let reste = reste.strip_prefix(" de sécurité").unwrap_or(reste);
    let reste = reste.trim_start_matches(' ');
    let Some(titre) = reste.strip_prefix(['—', ':', '–', '-']) else {
        return entier;
    };
    let titre = titre.trim_start_matches(' ');
    let version = titre
        .strip_suffix(')')
        .and_then(|t| t.rsplit_once(" ("))
        .filter(|(t, v)| !t.is_empty() && !v.is_empty() && !v.contains(['(', ')']));
    match version {
        Some((titre, version)) => (titre.to_string(), version.to_string()),
        None if titre.is_empty() => entier,
        None => (titre.to_string(), String::new()),
    }
}

fn lire(fichier: &str, md: &str) -> Rapport {
    let md = composer(&md.replace('\r', ""));
    let h1 = md.split('\n').find_map(|l| titre_de_niveau(l, 1));
    let h1 = h1.map_or_else(|| fichier.trim_end_matches(".md"), str::trim);
    let lignes = md.split('\n').take_while(|l| !l.starts_with("## "));
    let tete = lignes.collect::<Vec<_>>().join("\n");
    let date = date_au_debut(&champ(&tete, "Date"))
        .or_else(|| date_au_debut(fichier))
        .unwrap_or_default();
    let v = champ(&tete, "Verdict");
    let minuscules = v.to_lowercase();
    let verdict = VERDICTS.into_iter().find(|d| minuscules.starts_with(d));
    let parties = sections(&md, 2);
    let blocs = parties
        .iter()
        .find(|s| s.titre == "Constats" || s.titre == "Problèmes identifiés");

    let (Some(verdict), Some(blocs)) = (verdict, blocs) else {
        let mut lignes: Vec<&str> = md.split('\n').collect();
        if let Some(i) = lignes.iter().position(|l| titre_de_niveau(l, 1).is_some()) {
            lignes.remove(i);
        }
        return Rapport {
            fichier: fichier.to_string(),
            forme: Forme::Autre,
            titre: h1.to_string(),
            date,
            analyse: None,
            texte: Some(lignes.join("\n").trim().to_string()),
        };
    };

    let forme = if h1.starts_with("Revue de sécurité") {
        Forme::Audit
    } else {
        Forme::Revue
    };
    let (titre, version) = titre_et_version(h1);
    let solutions = parties.iter().find(|s| s.titre.starts_with("Solutions"));
    let solutions = solutions.map_or_else(Vec::new, |s| table(&s.texte));
    let mut constats = Vec::new();
    let mut details = Vec::new();
    for bloc in sections(&blocs.texte, 3) {
        let nom = bloc.titre.to_lowercase();
        let Some(severite) = SEVERITES.into_iter().find(|s| *s == nom) else {
            details.push(bloc);
            continue;
        };
        for ligne in table(&bloc.texte) {
            let id = ligne.colonne("id");
            if id.is_empty() {
                continue;
            }
            let solution = solutions.iter().rfind(|s| s.colonne("id") == id);
            let solution = solution.unwrap_or(&ligne);
            let ou = |a: &str, b: &str| {
                let valeur = ligne.colonne(a);
                if valeur.is_empty() {
                    ligne.colonne(b)
                } else {
                    valeur
                }
            };
            let mut releve = Releve {
                severite,
                sujet: ou("élément", "aspect"),
                constat: ou("problème", "constat"),
                risque: ligne.colonne("risque"),
                references: ligne.colonne("références"),
                preuve: ligne.colonne("preuve"),
                solution: solution.de(|t| t.starts_with("solution") || t.starts_with("évolution")),
                effort: solution.de(|t| t.starts_with("effort")),
                id,
                demande: Demande::default(),
            };
            releve.demande = demande_de(forme, fichier, &releve);
            constats.push(releve);
        }
    }
    let hors = [
        "Synthèse",
        "Constats",
        "Problèmes identifiés",
        "Solutions",
        "Propositions",
    ];
    let synthese = parties.iter().find(|s| s.titre == "Synthèse");
    let synthese = synthese.map_or(String::new(), |s| {
        let lignes = s.texte.split('\n').filter(|l| !est_une_ligne_de_table(l));
        lignes.collect::<Vec<_>>().join("\n").trim().to_string()
    });
    let commit = champ(&tete, "Commit");
    let mut perimetre = champ(&tete, "Périmètre");
    if perimetre.is_empty() {
        perimetre = champ(&tete, "Périmètre du code");
    }
    details.extend(
        parties
            .into_iter()
            .filter(|s| !hors.iter().any(|h| s.titre.starts_with(h)) && !s.texte.is_empty()),
    );
    Rapport {
        fichier: fichier.to_string(),
        forme,
        titre,
        date,
        analyse: Some(Analyse {
            version,
            commit,
            perimetre,
            verdict,
            incomplet: v.contains("incomplète"),
            synthese,
            constats,
            details,
        }),
        texte: None,
    }
}

/// La première phrase : jusqu'au premier blanc qui suit « . », « ! » ou « ? », même en gras.
fn premiere_phrase(texte: &str) -> &str {
    let finie = |debut: &str| {
        let debut = debut.strip_suffix("**").unwrap_or(debut);
        debut.ends_with(['.', '!', '?'])
    };
    let coupure = texte
        .char_indices()
        .find(|&(i, c)| c.is_whitespace() && finie(&texte[..i]));
    coupure.map_or(texte, |(i, _)| &texte[..i])
}

/// La demande d'un ticket né d'un constat ; son titre est la première phrase, si elle est assez
/// courte.
fn demande_de(forme: Forme, fichier: &str, c: &Releve) -> Demande {
    let phrase = premiere_phrase(&c.constat)
        .replace('`', "")
        .replace("**", "");
    let phrase = phrase.strip_suffix('.').unwrap_or(&phrase);
    let titre = if phrase.encode_utf16().count() <= TITRE_MAX {
        phrase.to_string()
    } else {
        String::new()
    };
    let sujet = if forme == Forme::Audit && !c.sujet.is_empty() {
        format!("{}. ", c.sujet)
    } else {
        String::new()
    };
    let mut parties = vec![format!("Corriger : {sujet}{}", c.constat)];
    for (nom, valeur) in [("Solution proposée", &c.solution), ("Preuve", &c.preuve)] {
        if !valeur.is_empty() {
            parties.push(format!("{nom} : {valeur}"));
        }
    }
    for partie in &mut parties {
        // Comptée comme la demande d'un ticket, en UTF-16.
        if partie.encode_utf16().count() > PARTIE_MAX {
            let mut reste = PARTIE_MAX - 1;
            let tient = |c: &char| {
                let place = reste.checked_sub(c.len_utf16());
                reste = place.unwrap_or(0);
                place.is_some()
            };
            *partie = partie.chars().take_while(tient).chain(['…']).collect();
        }
    }
    parties.push(format!(
        "(Constat {} de {}/{DOSSIER}/{fichier})",
        c.id,
        memoire::DOSSIER
    ));
    Demande {
        titre,
        texte: parties.join("\n\n"),
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[test]
    fn REQ012_AC5_titre_d_une_phrase_courte_et_parties_coupees() {
        let demande = |constat: &str| {
            let releve = Releve {
                constat: constat.to_string(),
                ..Releve::default()
            };
            demande_de(Forme::Revue, "r.md", &releve)
        };
        assert_eq!(demande("**Fuite !** Suite.").titre, "Fuite !");
        assert_eq!(demande("Version 1.2 fautive").titre, "Version 1.2 fautive");
        assert_eq!(demande(&"a".repeat(80)).titre, "a".repeat(80));
        assert_eq!(demande(&"a".repeat(81)).titre, "");
        let texte = demande(&"é".repeat(2000)).texte;
        let premiere = texte.split("\n\n").next().expect("constat");
        assert_eq!(premiere.chars().count(), PARTIE_MAX);
        assert!(premiere.ends_with("é…"), "{premiere}");
        let texte = demande(&format!("x{}", "🦀".repeat(2000))).texte;
        let premiere = texte.split("\n\n").next().expect("constat");
        // Un caractère de deux unités n'est pas coupé en deux.
        assert_eq!(premiere.encode_utf16().count(), PARTIE_MAX - 1);
        assert!(premiere.ends_with("🦀…"), "{premiere}");
    }
}
