//! Deux mémoires réunies à trois (DEC-066).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use crate::copie;
use crate::memoire::empreinte;
use crate::suivi;
use crate::tickets::{self, Erreur};

/// Les fichiers dont chaque côté garde ses lignes, réunies sans doublon et dans leur ordre.
const UNIONS: [&str; 2] = ["factory/relectures.tsv", "factory/durees/suites.tsv"];
const HISTORIQUE: &str = "factory/suivis/historique.js";
const PLAN: &str = "factory/plan.md";
/// Le changement de version propre au ticket, dans sa mémoire (`bump.sh`).
const BUMP_DU_TICKET: &str = "factory/bump-du-ticket";
const BUMP: &str = "Bump à livrer:";
/// Les changements de version, du plus faible au plus fort.
const FORCES: [&str; 3] = ["patch", "minor", "major"];
/// Les fichiers découpés en blocs qu'un numéro désigne.
const NUMEROTES: [&str; 6] = [
    "factory/spec.md",
    "factory/plan.md",
    "factory/plan-archive.md",
    "factory/design.md",
    "factory/design-system.md",
    "factory/decisions.md",
];
/// Les archives dont les titres se répètent : un bloc y est désigné par son contenu.
const PAR_CONTENU: [&str; 2] = ["factory/spec-archive.md", "factory/design-archive.md"];
const GENRES: [&str; 6] = ["REQ", "T", "DEC", "V", "C", "P"];
const ARCHIVE_LE: &str = "## Archivé le ";
/// Commence, dans un squelette, la ligne qui tient la place d'un bloc.
const PLACE: char = '\u{1}';

/// Ce que les deux côtés ont changé différemment : un bloc ou un fichier.
#[derive(Debug, PartialEq)]
pub struct Conflit {
    /// Ce que la page montre : le numéro du bloc, sinon le nom du fichier.
    pub nom: String,
    /// Le chemin du fichier dans `.kabiri/`.
    pub fichier: String,
}

impl Conflit {
    fn du_fichier(fichier: &str) -> Self {
        let nom = fichier.rsplit('/').next().unwrap_or(fichier);
        Self {
            nom: nom.to_string(),
            fichier: fichier.to_string(),
        }
    }
}

/// Réunit dans `sortie`, vide, les mémoires `projet` et `ticket`, parties du même état :
/// `empreintes` de chaque fichier, et ses textes dans `textes`. Seuls les fichiers qu'un retour
/// rend sont lus et écrits ; les trois autres dossiers ne changent pas. Rend les conflits, dans
/// l'ordre des fichiers.
pub fn reunir(
    projet: &Path,
    ticket: &Path,
    empreintes: &BTreeMap<String, String>,
    textes: &Path,
    sortie: &Path,
) -> Result<Vec<Conflit>, Erreur> {
    let mut noms: BTreeSet<String> = copie::rendus(projet)?.into_iter().collect();
    noms.extend(copie::rendus(ticket)?);
    let reunion = Reunion {
        projet,
        ticket,
        empreintes,
        textes,
        sortie,
    };
    let mut conflits = Vec::new();
    for nom in &noms {
        if let Some(contenu) = reunion.fichier(nom, &mut conflits)? {
            let cible = sortie.join(nom);
            fs::create_dir_all(cible.parent().unwrap_or(sortie))?;
            fs::write(cible, contenu)?;
        }
    }
    Ok(conflits)
}

struct Reunion<'a> {
    projet: &'a Path,
    ticket: &'a Path,
    empreintes: &'a BTreeMap<String, String>,
    textes: &'a Path,
    sortie: &'a Path,
}

impl Reunion<'_> {
    /// Le contenu réuni du fichier `nom` ; aucun s'il n'a pas à être là.
    fn fichier(&self, nom: &str, conflits: &mut Vec<Conflit>) -> Result<Option<Vec<u8>>, Erreur> {
        let du_ticket = copie::lire(self.ticket, nom)?;
        let au_ticket_seul = nom != HISTORIQUE
            && !UNIONS.contains(&nom)
            && (suivi::est_du_suivi(nom)
                || nom == "factory/suivis/tests.js"
                || nom == "factory/design-proposal.md"
                || nom.starts_with("factory/durees/")
                || copie::JOURNAUX.contains(&nom));
        if au_ticket_seul {
            return Ok(du_ticket);
        }
        let du_projet = copie::lire(self.projet, nom)?;
        if nom == HISTORIQUE {
            return Ok(historiques(du_projet, du_ticket));
        }
        if UNIONS.contains(&nom) {
            return Ok(union(du_projet, du_ticket));
        }

        let au_depart = self.empreintes.get(nom);
        let bump = match nom {
            PLAN => Some(self.bump(du_projet.as_deref(), du_ticket.as_deref())?),
            _ => None,
        };
        // Sans le texte de départ, une seule ligne de version changée se reconnaît en essayant
        // chacune.
        let inchange = |lu: &Option<Vec<u8>>| {
            let est_parti = |lu: Option<&[u8]>| lu.map(empreinte).as_ref() == au_depart;
            est_parti(lu.as_deref())
                || bump.is_some()
                    && lu.as_ref().is_some_and(|plan| {
                        let essais = FORCES.iter().copied().map(Some).chain([None]);
                        essais
                            .map(|essai| avec_bump(plan.clone(), essai))
                            .any(|essai| est_parti(Some(&essai)))
                    })
        };
        let (projet_inchange, ticket_inchange) = (inchange(&du_projet), inchange(&du_ticket));
        // La même ligne de version des trois côtés : jamais un conflit.
        let aligner = |lu: Option<Vec<u8>>| match bump {
            Some(bump) => lu.map(|texte| avec_bump(texte, bump)),
            None => lu,
        };
        let (du_projet, du_ticket) = (aligner(du_projet), aligner(du_ticket));
        if du_projet == du_ticket || ticket_inchange {
            return Ok(du_projet);
        }
        if projet_inchange {
            return Ok(du_ticket);
        }

        // Seuls les textes de la mémoire se réunissent ; leur départ a pu ne pas être gardé.
        if copie::FICHIERS.contains(&nom) {
            let depart = aligner(copie::lire(self.textes, nom)?);
            if (depart.is_some() || au_depart.is_none())
                && let (Some(depart), Some(projet), Some(ticket)) = (
                    texte(depart.as_deref()),
                    texte(du_projet.as_deref()),
                    texte(du_ticket.as_deref()),
                )
            {
                let reuni = self.texte(nom, depart, projet, ticket, conflits)?;
                return Ok(Some(reuni.into_bytes()));
            }
        }
        conflits.push(Conflit::du_fichier(nom));
        Ok(
            match (texte(du_projet.as_deref()), texte(du_ticket.as_deref())) {
                (Some(projet), Some(ticket)) => Some(marques(projet, ticket).into_bytes()),
                // Une image : celle du ticket.
                _ => du_ticket,
            },
        )
    }

    /// Le changement de version à livrer : le plus fort entre celui du projet, pas encore livré,
    /// et celui du ticket.
    fn bump(
        &self,
        du_projet: Option<&[u8]>,
        du_ticket: Option<&[u8]>,
    ) -> io::Result<Option<&'static str>> {
        let force = |texte: &str| {
            FORCES
                .iter()
                .position(|f| texte.split_whitespace().next() == Some(f))
        };
        let ligne = |plan: Option<&[u8]>| {
            let plan = String::from_utf8_lossy(plan.unwrap_or_default());
            plan.lines()
                .find_map(|l| l.strip_prefix(BUMP).and_then(force))
        };
        let propre = copie::lire(self.ticket, BUMP_DU_TICKET)?
            .and_then(|lu| force(&String::from_utf8_lossy(&lu)));
        // Un travail gardé sans textes ne notait pas son propre changement : sa ligne en tient lieu.
        let propre = propre.or_else(|| {
            let ancien = !self.textes.is_dir();
            ancien.then(|| ligne(du_ticket)).flatten()
        });
        Ok(ligne(du_projet).max(propre).map(|rang| FORCES[rang]))
    }

    /// Les blocs, un à un, et le reste ligne par ligne.
    fn texte(
        &self,
        nom: &str,
        depart: &str,
        projet: &str,
        ticket: &str,
        conflits: &mut Vec<Conflit>,
    ) -> Result<String, Erreur> {
        let depart = Decoupe::de(nom, depart);
        let mut projet = Decoupe::de(nom, projet);
        let mut ticket = Decoupe::de(nom, ticket);

        // Chaque côté retrouve la place des blocs du départ : leur sort se décide bloc par bloc.
        // Les blocs ajoutés sortent du squelette, puis reviennent après la réunion des lignes.
        let preparer = |cote: &mut Decoupe| {
            for (rang, ligne) in depart.squelette.iter().enumerate() {
                if ligne.starts_with(PLACE) && !cote.squelette.contains(ligne) {
                    let ou = place(&depart.squelette, rang, &cote.squelette);
                    cote.squelette.insert(ou, ligne.clone());
                }
            }
            let ajoute =
                |ligne: &String| ligne.starts_with(PLACE) && !depart.squelette.contains(ligne);
            cote.squelette
                .iter()
                .filter(|ligne| !ajoute(ligne))
                .cloned()
                .collect::<Vec<_>>()
        };
        let lignes_du_projet = preparer(&mut projet);
        let lignes_du_ticket = preparer(&mut ticket);
        let (mut lignes, en_conflit) =
            self.lignes([&lignes_du_projet, &depart.squelette, &lignes_du_ticket])?;

        let mut du_projet = HashSet::new();
        for (cote, est_le_projet) in [(&projet, true), (&ticket, false)] {
            for (rang, ligne) in cote.squelette.iter().enumerate() {
                if !ligne.starts_with(PLACE) || lignes.contains(ligne) {
                    continue;
                }
                let mut ou = place(&cote.squelette, rang, &lignes);
                // Au même endroit, ceux du projet restent devant.
                while lignes.get(ou).is_some_and(|l| du_projet.contains(l)) {
                    ou += 1;
                }
                lignes.insert(ou, ligne.clone());
                if est_le_projet {
                    du_projet.insert(ligne.clone());
                }
            }
        }

        let mut reunies = Vec::new();
        for ligne in lignes {
            let Some(cle) = ligne.strip_prefix(PLACE) else {
                reunies.push(ligne);
                continue;
            };
            let (b, p, t) = (depart.bloc(cle), projet.bloc(cle), ticket.bloc(cle));
            let bloc = if p == t || t == b {
                p.map(String::from)
            } else if p == b {
                t.map(String::from)
            } else {
                let numero = cle.split('#').next().unwrap_or(cle);
                conflits.push(Conflit {
                    nom: numero.to_string(),
                    fichier: nom.to_string(),
                });
                let enligne =
                    |bloc: Option<&str>| bloc.map(|b| format!("{b}\n")).unwrap_or_default();
                Some(marques(&enligne(p), &enligne(t)).trim_end().to_string())
            };
            if let Some(bloc) = bloc {
                reunies.extend(bloc.lines().map(String::from));
                let vides = projet.vides(cle).max(ticket.vides(cle));
                reunies.extend(std::iter::repeat_n(String::new(), vides));
            }
        }
        if en_conflit {
            conflits.push(Conflit::du_fichier(nom));
        }
        retirer_les_titres_vides(&mut reunies);
        while reunies.last().is_some_and(String::is_empty) {
            reunies.pop();
        }
        Ok(reunies.iter().map(|ligne| format!("{ligne}\n")).collect())
    }

    /// `git merge-file` sur les squelettes du projet, du départ et du ticket ; dit s'il reste des
    /// marques de conflit.
    fn lignes(&self, cotes: [&[String]; 3]) -> Result<(Vec<String>, bool), Erreur> {
        let noms = [".projet", ".depart", ".ticket"];
        for (nom, lignes) in noms.iter().zip(cotes) {
            let texte: String = lignes.iter().map(|l| format!("{l}\n")).collect();
            fs::write(self.sortie.join(nom), texte)?;
        }
        let args = [
            &["-c", "merge.conflictStyle=merge", "merge-file", "-p"][..],
            &["-L", "projet", "-L", "départ", "-L", "ticket"],
            &noms,
        ]
        .concat();
        let sortie = tickets::git(self.sortie, &args)?;
        for nom in noms {
            fs::remove_file(self.sortie.join(nom))?;
        }
        // De 1 à 127, le nombre des conflits ; au-delà, une erreur.
        let conflits = matches!(sortie.status.code(), Some(1..=127));
        let texte = if conflits {
            sortie.stdout
        } else {
            tickets::reussie(&args, sortie)?
        };
        let texte = String::from_utf8_lossy(&texte);
        Ok((texte.lines().map(String::from).collect(), conflits))
    }
}

/// Un texte découpé : ses blocs, et le squelette qui garde leur place parmi les autres lignes.
struct Decoupe {
    squelette: Vec<String>,
    /// Chaque bloc par son numéro (ou l'empreinte de son contenu) et son rang parmi ceux de même
    /// nom : son contenu, puis le nombre de ses lignes vides finales, qui ne se comparent pas.
    blocs: HashMap<String, (String, usize)>,
}

impl Decoupe {
    fn de(nom: &str, texte: &str) -> Self {
        let lignes: Vec<&str> = texte.lines().collect();
        let titre = |l: &str| l.starts_with("## ") || l.starts_with("### ");
        let cle = |debut: usize, bloc: &str| -> Option<String> {
            let ligne = lignes[debut];
            if nom.ends_with("plan-archive.md") && ligne.starts_with(ARCHIVE_LE) {
                return Some(ligne.to_string());
            }
            let suite = ligne.strip_prefix("### ")?;
            if PAR_CONTENU.contains(&nom) {
                return Some(empreinte(bloc.as_bytes()));
            }
            let numero = suite.split_whitespace().next()?;
            let (genre, rang) = numero.split_once('-')?;
            let numerote = NUMEROTES.contains(&nom)
                && GENRES.contains(&genre)
                && !rang.is_empty()
                && rang.bytes().all(|o| o.is_ascii_digit());
            numerote.then(|| numero.to_string())
        };
        let mut squelette = Vec::new();
        let mut blocs = HashMap::new();
        let mut rangs: HashMap<String, usize> = HashMap::new();
        let mut i = 0;
        while i < lignes.len() {
            let fin = (i + 1..lignes.len())
                .find(|&j| titre(lignes[j]))
                .unwrap_or(lignes.len());
            let pleines = lignes[i..fin]
                .iter()
                .rposition(|l| !l.trim().is_empty())
                .map_or(0, |dernier| dernier + 1);
            let bloc = &lignes[i..i + pleines].join("\n");
            // Le dernier bloc du fichier en reçoit une : d'autres peuvent le suivre.
            let vides = match fin == lignes.len() {
                true => 1,
                false => fin - i - pleines,
            };
            match titre(lignes[i]).then(|| cle(i, bloc)).flatten() {
                Some(cle) => {
                    let rang = rangs.entry(cle.clone()).or_default();
                    *rang += 1;
                    let cle = format!("{cle}#{rang}");
                    squelette.push(format!("{PLACE}{cle}"));
                    blocs.insert(cle, (bloc.clone(), vides));
                    i = fin;
                }
                None => {
                    squelette.push(lignes[i].to_string());
                    i += 1;
                }
            }
        }
        Self { squelette, blocs }
    }

    fn bloc(&self, cle: &str) -> Option<&str> {
        self.blocs.get(cle).map(|(contenu, _)| contenu.as_str())
    }

    fn vides(&self, cle: &str) -> usize {
        self.blocs.get(cle).map_or(0, |&(_, vides)| vides)
    }
}

/// Où mettre dans `cible` la ligne de rang `rang` de `source` : après la ligne qui la précède le
/// plus près et que `cible` n'a qu'une fois, puis après le texte qui les séparait.
fn place(source: &[String], rang: usize, cible: &[String]) -> usize {
    let ancre = (0..rang).rev().find_map(|avant| {
        let mut memes = cible
            .iter()
            .enumerate()
            .filter(|(_, l)| **l == source[avant]);
        match (memes.next(), memes.next()) {
            (Some((ou, _)), None) => Some((avant + 1, ou + 1)),
            _ => None,
        }
    });
    let (apres, mut ou) = ancre.unwrap_or((0, 0));
    if apres < rang {
        let borne =
            |l: &String| l.starts_with(PLACE) || l.starts_with("## ") || l.starts_with("### ");
        while cible.get(ou).is_some_and(|l| !borne(l)) {
            ou += 1;
        }
    }
    ou
}

/// Retire chaque titre « ## Archivé le » que plus rien ne suit avant le titre suivant.
fn retirer_les_titres_vides(lignes: &mut Vec<String>) {
    let mut i = 0;
    while i < lignes.len() {
        let suite = lignes[i + 1..].iter().position(|l| !l.is_empty());
        let vide = suite.is_none_or(|n| lignes[i + 1 + n].starts_with("## "));
        if lignes[i].starts_with(ARCHIVE_LE) && vide {
            lignes.drain(i..i + 1 + suite.unwrap_or(lignes.len() - i - 1));
        } else {
            i += 1;
        }
    }
}

/// Le plan avec la seule ligne de version donnée, sous `Produit:`.
fn avec_bump(plan: Vec<u8>, bump: Option<&str>) -> Vec<u8> {
    let Ok(texte) = std::str::from_utf8(&plan) else {
        return plan;
    };
    let mut lignes: Vec<String> = texte
        .split_inclusive('\n')
        .filter(|l| !l.starts_with(BUMP))
        .map(String::from)
        .collect();
    let produit = lignes.iter().position(|l| l.starts_with("Produit:"));
    if let (Some(bump), Some(produit)) = (bump, produit) {
        lignes.insert(produit + 1, format!("{BUMP} {bump}\n"));
    }
    lignes.concat().into_bytes()
}

/// Le texte d'un fichier, vide s'il n'est pas là ; aucun pour une image ou un autre binaire.
fn texte(lu: Option<&[u8]>) -> Option<&str> {
    let lu = lu.unwrap_or_default();
    std::str::from_utf8(lu).ok().filter(|t| !t.contains('\0'))
}

/// Les deux versions entre les marques de git.
fn marques(projet: &str, ticket: &str) -> String {
    let fini = |texte: &str| match texte {
        "" => String::new(),
        _ => format!("{}\n", texte.strip_suffix('\n').unwrap_or(texte)),
    };
    format!(
        "<<<<<<< projet\n{}=======\n{}>>>>>>> ticket\n",
        fini(projet),
        fini(ticket)
    )
}

/// Les commandes des deux historiques, chacune une fois, dans l'ordre de leur début, sous une
/// seule ligne `projet(…)`.
fn historiques(projet: Option<Vec<u8>>, ticket: Option<Vec<u8>>) -> Option<Vec<u8>> {
    if projet.is_none() && ticket.is_none() {
        return None;
    }
    let lu =
        |texte: Option<Vec<u8>>| String::from_utf8_lossy(&texte.unwrap_or_default()).into_owned();
    let reunis = suivi::fusionner_les_historiques(&lu(projet), &lu(ticket));
    let entete = reunis.lines().find(|l| l.starts_with("projet("));
    let mut commandes: Vec<&str> = reunis
        .lines()
        .filter(|l| l.starts_with("demande("))
        .collect();
    // Chaque ligne commence par son début.
    commandes.sort_unstable();
    let lignes = entete.into_iter().chain(commandes);
    Some(
        lignes
            .map(|l| format!("{l}\n"))
            .collect::<String>()
            .into_bytes(),
    )
}

/// Les lignes des deux fichiers, sans doublon, dans l'ordre de leur premier champ, une date.
fn union(projet: Option<Vec<u8>>, ticket: Option<Vec<u8>>) -> Option<Vec<u8>> {
    if projet.is_none() && ticket.is_none() {
        return None;
    }
    let lus = [projet, ticket].map(Option::unwrap_or_default);
    let mut vues = HashSet::new();
    let mut lignes: Vec<&[u8]> = lus
        .iter()
        .flat_map(|texte| texte.split(|&o| o == b'\n'))
        .filter(|ligne| !ligne.is_empty() && vues.insert(*ligne))
        .collect();
    // Stable : le même jour, l'ordre d'écriture reste.
    lignes.sort_by_key(|ligne| ligne.split(|&o| o == b'\t').next());
    Some(lignes.iter().flat_map(|l| [*l, b"\n"].concat()).collect())
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

    use super::*;
    use crate::memoire::empreinte;

    struct Cas {
        racine: PathBuf,
        empreintes: BTreeMap<String, String>,
    }

    impl Cas {
        fn neuf(nom: &str) -> Self {
            let racine = crate::dossier_de_test(nom);
            for dossier in ["projet", "ticket", "textes", "sortie"] {
                fs::create_dir(racine.join(dossier)).expect("dossier");
            }
            Self {
                racine,
                empreintes: BTreeMap::new(),
            }
        }

        fn ecrire(&self, cote: &str, nom: &str, contenu: impl AsRef<[u8]>) {
            let chemin = self.racine.join(cote).join(nom);
            fs::create_dir_all(chemin.parent().expect("parent")).expect("dossiers");
            fs::write(chemin, contenu).expect("écriture");
        }

        /// Un fichier parti avec ce contenu, sans son texte de départ.
        fn empreinte_seule(&mut self, nom: &str, contenu: impl AsRef<[u8]>) {
            self.empreintes
                .insert(nom.to_string(), empreinte(contenu.as_ref()));
        }

        /// Le contenu de départ, du projet et du ticket ; `None` : pas de fichier.
        fn trois(&mut self, nom: &str, depart: Option<&str>, p: Option<&str>, t: Option<&str>) {
            if let Some(depart) = depart {
                self.empreinte_seule(nom, depart);
                self.ecrire("textes", nom, depart);
            }
            for (cote, contenu) in [("projet", p), ("ticket", t)] {
                if let Some(contenu) = contenu {
                    self.ecrire(cote, nom, contenu);
                }
            }
        }

        fn reunir(&self) -> Vec<Conflit> {
            let dossier = |nom: &str| self.racine.join(nom);
            reunir(
                &dossier("projet"),
                &dossier("ticket"),
                &self.empreintes,
                &dossier("textes"),
                &dossier("sortie"),
            )
            .expect("réunion")
        }

        fn lu(&self, nom: &str) -> Option<String> {
            fs::read_to_string(self.racine.join("sortie").join(nom)).ok()
        }
    }

    fn bloc(id: &str, texte: &str) -> String {
        format!("### {id} — titre\n{texte}\n")
    }

    /// Le fichier fait de cette tête et de ces blocs, séparés par une ligne vide.
    fn page(tete: &str, blocs: &[(&str, &str)]) -> String {
        let blocs: Vec<String> = blocs.iter().map(|(id, texte)| bloc(id, texte)).collect();
        format!("{tete}{}", blocs.join("\n"))
    }

    fn conflit(nom: &str, fichier: &str) -> Conflit {
        Conflit {
            nom: nom.to_string(),
            fichier: fichier.to_string(),
        }
    }

    fn marques(projet: &str, ticket: &str) -> String {
        format!("<<<<<<< projet\n{projet}=======\n{ticket}>>>>>>> ticket\n")
    }

    #[test]
    fn REQ092_AC1_les_blocs_se_comparent_un_a_un_et_le_reste_ligne_par_ligne() {
        let fichiers = [
            ("factory/spec.md", "REQ"),
            ("factory/plan.md", "T"),
            ("factory/decisions.md", "DEC"),
            ("factory/design.md", "V"),
            ("factory/design.md", "P"),
            ("factory/design-system.md", "C"),
        ];
        for (rang, (nom, genre)) in fichiers.into_iter().enumerate() {
            let mut cas = Cas::neuf(&format!("req092-ac1-{rang}"));
            let (a, b) = (format!("{genre}-001"), format!("{genre}-002"));
            let fait = |intro: &str, x: &str, y: &str, fin: &str| {
                let tete = format!("# Titre\n{intro}\nun\ndeux\ntrois\n{fin}\n\n## Liste\n");
                page(&tete, &[(&a, x), (&b, y)])
            };
            // Des blocs voisins : ligne par ligne, ils seraient en conflit.
            cas.trois(
                nom,
                Some(&fait("intro", "x", "y", "fin")),
                Some(&fait("intro du projet", "x du projet", "y", "fin")),
                Some(&fait("intro", "x", "y du ticket", "fin du ticket")),
            );
            assert_eq!(cas.reunir(), [], "{genre}");
            let attendu = fait(
                "intro du projet",
                "x du projet",
                "y du ticket",
                "fin du ticket",
            );
            assert_eq!(cas.lu(nom), Some(attendu), "{genre}");
        }
        for (rang, nom) in ["factory/preparation.md", "factory/prise-en-charge.tsv"]
            .into_iter()
            .enumerate()
        {
            let mut cas = Cas::neuf(&format!("req092-ac1-lignes-{rang}"));
            cas.trois(
                nom,
                Some("a\nb\nc\nd\ne\n"),
                Some("A\nb\nc\nd\ne\n"),
                Some("a\nb\nc\nd\nE\n"),
            );
            assert_eq!(cas.reunir(), []);
            assert_eq!(cas.lu(nom).as_deref(), Some("A\nb\nc\nd\nE\n"));
        }
    }

    #[test]
    fn REQ092_AC2_un_changement_d_un_cote_est_pris_et_le_meme_des_deux_garde_une_fois() {
        let mut cas = Cas::neuf("req092-ac2");
        let tete = "# Spec\n\n## Liste\n";
        let depart = [
            ("REQ-001", "un"),
            ("REQ-002", "deux"),
            ("REQ-003", "trois"),
            ("REQ-004", "quatre"),
            ("REQ-005", "cinq"),
            ("REQ-006", "six"),
        ];
        let projet = [
            ("REQ-001", "un du projet"),
            ("REQ-003", "trois"),
            ("REQ-004", "quatre"),
            ("REQ-005", "cinq des deux"),
            ("REQ-007", "des deux"),
            ("REQ-008", "du projet seul"),
        ];
        let ticket = [
            ("REQ-001", "un"),
            ("REQ-002", "deux"),
            ("REQ-003", "trois du ticket"),
            ("REQ-005", "cinq des deux"),
            ("REQ-007", "des deux"),
            ("REQ-010", "du ticket seul"),
        ];
        cas.trois(
            "factory/spec.md",
            Some(&page(tete, &depart)),
            Some(&page(tete, &projet)),
            Some(&page(tete, &ticket)),
        );
        // Une image changée ou supprimée d'un seul côté.
        cas.trois("factory/maquettes/a.png", Some("a"), Some("A"), Some("a"));
        cas.trois("factory/maquettes/b.png", Some("b"), Some("b"), Some("B"));
        cas.trois("factory/maquettes/c.png", Some("c"), None, Some("c"));
        cas.trois("factory/maquettes/d.png", None, None, Some("D"));
        assert_eq!(cas.reunir(), []);
        let attendu = [
            ("REQ-001", "un du projet"),
            ("REQ-003", "trois du ticket"),
            ("REQ-005", "cinq des deux"),
            ("REQ-007", "des deux"),
            ("REQ-008", "du projet seul"),
            ("REQ-010", "du ticket seul"),
        ];
        assert_eq!(cas.lu("factory/spec.md"), Some(page(tete, &attendu)));
        let images = ["a", "b", "c", "d"].map(|n| cas.lu(&format!("factory/maquettes/{n}.png")));
        let attendues = [Some("A"), Some("B"), None, Some("D")];
        assert_eq!(images, attendues.map(|i| i.map(String::from)));
    }

    #[test]
    fn REQ092_AC3_des_blocs_ajoutes_au_meme_endroit_sont_gardes_ceux_du_projet_d_abord() {
        let mut cas = Cas::neuf("req092-ac3");
        let fait = |premiers: &[(&str, &str)]| {
            let tete = "# Décisions\n\n## Liste\n";
            format!("{}\n## Suite\n\nfin\n", page(tete, premiers))
        };
        let un = ("DEC-001", "un");
        let (deux, trois) = (("DEC-002", "deux"), ("DEC-003", "trois"));
        let (quatre, cinq) = (("DEC-004", "quatre"), ("DEC-005", "cinq"));
        cas.trois(
            "factory/decisions.md",
            Some(&fait(&[un])),
            Some(&fait(&[un, quatre, cinq])),
            Some(&fait(&[un, deux, trois])),
        );
        assert_eq!(cas.reunir(), []);
        let attendu = fait(&[un, quatre, cinq, deux, trois]);
        assert_eq!(cas.lu("factory/decisions.md"), Some(attendu));
    }

    #[test]
    fn REQ092_AC4_les_changements_incompatibles_sont_des_conflits_nommes() {
        let mut cas = Cas::neuf("req092-ac4");
        let tete = |intro: &str| format!("# Spec\n{intro}\n\n## Liste\n");
        let depart = [("REQ-001", "un"), ("REQ-002", "deux"), ("REQ-003", "trois")];
        let projet = [
            ("REQ-001", "un du projet"),
            ("REQ-003", "trois du projet"),
            ("REQ-009", "neuf du projet"),
        ];
        let ticket = [
            ("REQ-001", "un du ticket"),
            ("REQ-002", "deux du ticket"),
            ("REQ-009", "neuf du ticket"),
        ];
        cas.trois(
            "factory/spec.md",
            Some(&page(&tete("intro"), &depart)),
            Some(&page(&tete("projet"), &projet)),
            Some(&page(&tete("ticket"), &ticket)),
        );
        cas.trois(
            "factory/maquettes/V-001.png",
            Some("\0"),
            Some("\0projet"),
            Some("\0ticket"),
        );
        cas.trois(
            "reviews/revue.json",
            Some("{}\n"),
            Some("{\"p\": 1}"),
            Some("{\"t\": 1}\n"),
        );
        cas.trois("specs/produit.md", Some("s\n"), None, Some("s du ticket\n"));
        assert_eq!(
            cas.reunir(),
            [
                conflit("V-001.png", "factory/maquettes/V-001.png"),
                conflit("REQ-001", "factory/spec.md"),
                conflit("REQ-002", "factory/spec.md"),
                conflit("REQ-003", "factory/spec.md"),
                conflit("REQ-009", "factory/spec.md"),
                conflit("spec.md", "factory/spec.md"),
                conflit("revue.json", "reviews/revue.json"),
                conflit("produit.md", "specs/produit.md"),
            ]
        );
        let spec = cas.lu("factory/spec.md").expect("spec");
        for attendu in [
            marques("projet\n", "ticket\n"),
            marques(
                &bloc("REQ-001", "un du projet"),
                &bloc("REQ-001", "un du ticket"),
            ),
            marques("", &bloc("REQ-002", "deux du ticket")),
            marques(&bloc("REQ-003", "trois du projet"), ""),
            marques(
                &bloc("REQ-009", "neuf du projet"),
                &bloc("REQ-009", "neuf du ticket"),
            ),
        ] {
            assert!(spec.contains(&attendu), "{attendu}\ndans\n{spec}");
        }
        assert_eq!(
            cas.lu("factory/maquettes/V-001.png").as_deref(),
            Some("\0ticket")
        );
        assert_eq!(
            cas.lu("reviews/revue.json"),
            Some(marques("{\"p\": 1}\n", "{\"t\": 1}\n"))
        );
        assert_eq!(
            cas.lu("specs/produit.md"),
            Some(marques("", "s du ticket\n"))
        );
    }

    #[test]
    fn REQ092_AC4_sans_texte_de_depart_un_fichier_change_des_deux_cotes_est_un_conflit() {
        let mut cas = Cas::neuf("req092-ac4-sans-texte");
        let depart = page("# Spec\n", &[("REQ-001", "un"), ("REQ-002", "deux")]);
        let projet = page("# Spec\n", &[("REQ-001", "projet"), ("REQ-002", "deux")]);
        let ticket = page("# Spec\n", &[("REQ-001", "un"), ("REQ-002", "ticket")]);
        for (nom, p, t) in [
            ("factory/spec.md", &projet, &ticket),
            ("factory/design.md", &projet, &depart),
            ("factory/decisions.md", &depart, &ticket),
        ] {
            cas.empreinte_seule(nom, &depart);
            cas.trois(nom, None, Some(p), Some(t));
        }
        assert_eq!(cas.reunir(), [conflit("spec.md", "factory/spec.md")]);
        assert_eq!(cas.lu("factory/spec.md"), Some(marques(&projet, &ticket)));
        assert_eq!(cas.lu("factory/design.md"), Some(projet));
        assert_eq!(cas.lu("factory/decisions.md"), Some(ticket));
    }

    #[test]
    fn REQ092_AC5_les_archives_gardent_les_ajouts_des_deux_cotes_sans_doublon() {
        let mut cas = Cas::neuf("req092-ac5");
        let tache = |id: &str| format!("\n{}", bloc(id, "Statut: fait"));
        let titre = |date: &str| format!("\n## Archivé le {date}\n");
        let debut = format!("# Archive\n{}{}", titre("2026-01-01"), tache("T-001"));
        let commune = tache("T-003");
        cas.trois(
            "factory/plan-archive.md",
            Some(&debut),
            Some(&format!(
                "{debut}{}{}{commune}",
                titre("2026-02-01"),
                tache("T-002")
            )),
            // La seule tâche de ce titre est aussi archivée par le projet.
            Some(&format!(
                "{debut}{}{commune}{}{}",
                titre("2026-03-01"),
                titre("2026-04-01"),
                tache("T-004")
            )),
        );
        for nom in ["factory/spec-archive.md", "factory/design-archive.md"] {
            let ancien = bloc("REQ-021 — remplacé", "ancien");
            let du = |texte: &str| format!("{ancien}\n{}", bloc("REQ-021 — remplacé", texte));
            let commun = bloc("REQ-007 — remplacé", "commun");
            cas.trois(
                nom,
                Some(&ancien),
                Some(&format!("{}\n{commun}", du("du projet"))),
                Some(&format!("{}\n{commun}", du("du ticket"))),
            );
        }
        assert_eq!(cas.reunir(), []);
        assert_eq!(
            cas.lu("factory/plan-archive.md"),
            Some(format!(
                "{debut}{}{}{commune}{}{}",
                titre("2026-02-01"),
                tache("T-002"),
                titre("2026-04-01"),
                tache("T-004")
            ))
        );
        for nom in ["factory/spec-archive.md", "factory/design-archive.md"] {
            let textes = ["ancien", "du projet"].map(|t| bloc("REQ-021 — remplacé", t));
            let attendu = [
                textes[0].clone(),
                textes[1].clone(),
                bloc("REQ-007 — remplacé", "commun"),
                bloc("REQ-021 — remplacé", "du ticket"),
            ]
            .join("\n");
            assert_eq!(cas.lu(nom), Some(attendu), "{nom}");
        }
    }

    #[test]
    fn REQ092_AC6_l_historique_les_relectures_et_les_durees_de_suite_sont_reunis() {
        let cas = Cas::neuf("req092-ac6");
        let entete = "projet({\"produit\": \"essai\"});\n";
        let commande = |debut: &str, usd: &str| {
            format!("demande({{\"debut\": \"{debut}\", \"fin\": \"{debut}\", \"usd\": {usd}}});\n")
        };
        let (a, b) = (commande("2026-01-01", "1"), commande("2026-01-02", "2"));
        let (c, d) = (commande("2026-01-03", "3"), commande("2026-01-04", "4"));
        let historique = "factory/suivis/historique.js";
        cas.ecrire("projet", historique, format!("{entete}{a}{c}"));
        cas.ecrire("ticket", historique, format!("{entete}{a}{d}{b}"));
        for (nom, p, t) in [
            (
                "factory/relectures.tsv",
                "2026-01-01\tT-1\n2026-01-03\tT-3\n",
                "2026-01-01\tT-1\n2026-01-02\tT-2\n",
            ),
            (
                "factory/durees/suites.tsv",
                "2026-01-01\t10\n2026-01-03\t30\n",
                "2026-01-01\t10\n2026-01-02\t20\n",
            ),
            ("factory/durees/tests.tsv", "du projet\n", "du ticket\n"),
        ] {
            cas.ecrire("projet", nom, p);
            cas.ecrire("ticket", nom, t);
        }
        assert_eq!(cas.reunir(), []);
        assert_eq!(cas.lu(historique), Some(format!("{entete}{a}{b}{c}{d}")));
        assert_eq!(
            cas.lu("factory/relectures.tsv").as_deref(),
            Some("2026-01-01\tT-1\n2026-01-02\tT-2\n2026-01-03\tT-3\n")
        );
        assert_eq!(
            cas.lu("factory/durees/suites.tsv").as_deref(),
            Some("2026-01-01\t10\n2026-01-02\t20\n2026-01-03\t30\n")
        );
        assert_eq!(
            cas.lu("factory/durees/tests.tsv").as_deref(),
            Some("du ticket\n")
        );
    }

    #[test]
    fn REQ092_AC8_le_kanban_les_reglages_les_secrets_et_les_discussions_restent_dehors() {
        let mut cas = Cas::neuf("req092-ac8");
        cas.trois("factory/spec.md", Some("a\n"), Some("b\n"), Some("a\n"));
        let dehors = [
            "kanban.json",
            "reglages.json",
            "modeles.json",
            "acces",
            "jeton",
            "cle.pem",
            "discussions/idee.md",
        ];
        let droits = |mode: u32| {
            for nom in dehors {
                let chemin = cas.racine.join("projet").join(nom);
                fs::set_permissions(chemin, fs::Permissions::from_mode(mode)).expect("droits");
            }
        };
        for nom in dehors {
            cas.ecrire("projet", nom, "secret");
        }
        // Un lien vers un secret, dans un dossier permis, n'est pas suivi.
        fs::create_dir_all(cas.racine.join("projet/factory/maquettes")).expect("dossier");
        std::os::unix::fs::symlink(
            cas.racine.join("projet/kanban.json"),
            cas.racine.join("projet/factory/maquettes/lien"),
        )
        .expect("lien");
        // Illisibles : les lire ferait échouer la réunion.
        droits(0o000);
        let conflits = cas.reunir();
        droits(0o600);
        assert_eq!(conflits, []);
        assert_eq!(cas.lu("factory/spec.md").as_deref(), Some("b\n"));
        for nom in dehors {
            assert_eq!(cas.lu(nom), None, "{nom}");
            let la = fs::read_to_string(cas.racine.join("projet").join(nom));
            assert_eq!(la.ok().as_deref(), Some("secret"), "{nom}");
        }
        assert_eq!(cas.lu("factory/maquettes/lien"), None);
        for (cote, texte) in [("projet", "b\n"), ("ticket", "a\n"), ("textes", "a\n")] {
            let la = fs::read_to_string(cas.racine.join(cote).join("factory/spec.md"));
            assert_eq!(la.ok().as_deref(), Some(texte), "{cote}");
        }
        let racines: Vec<_> = fs::read_dir(cas.racine.join("sortie"))
            .expect("sortie")
            .map(|e| e.expect("entrée").file_name())
            .collect();
        assert_eq!(racines, ["factory"], "aucun fichier provisoire");
    }

    #[test]
    fn REQ091_AC6_la_version_suit_le_changement_le_plus_fort_pas_encore_livre() {
        let plan = |bump: Option<&str>, corps: &str| {
            let bump = bump.map(|b| format!("Bump à livrer: {b}\n"));
            format!("Produit: essai\n{}\n{corps}\n", bump.unwrap_or_default())
        };
        // Départ, projet, propre au ticket, ligne du ticket, travail d'avant T-202, attendu.
        let cas_de_bump = [
            (None, Some("minor"), Some("patch"), "minor", false, "minor"),
            (None, Some("patch"), Some("major"), "major", false, "major"),
            // Une version livrée entre-temps : seul le changement du ticket compte.
            (Some("major"), None, Some("patch"), "major", false, "patch"),
            (Some("patch"), Some("patch"), None, "major", false, "patch"),
            (Some("patch"), Some("patch"), None, "minor", true, "minor"),
            (Some("minor"), None, None, "minor", true, "minor"),
        ];
        for (rang, (depart, projet, propre, ticket, ancien, attendu)) in
            cas_de_bump.into_iter().enumerate()
        {
            let mut cas = Cas::neuf(&format!("req091-ac6-{rang}"));
            let nom = "factory/plan.md";
            cas.trois(
                nom,
                None,
                Some(&plan(projet, "du projet")),
                Some(&plan(Some(ticket), "base")),
            );
            cas.empreinte_seule(nom, plan(depart, "base"));
            if ancien {
                fs::remove_dir(cas.racine.join("textes")).expect("sans textes");
            } else {
                cas.ecrire("textes", nom, plan(depart, "base"));
            }
            if let Some(propre) = propre {
                cas.ecrire("ticket", "factory/bump-du-ticket", format!("{propre}\n"));
            }
            assert_eq!(cas.reunir(), [], "cas {rang}");
            let reuni = plan(Some(attendu), "du projet");
            assert_eq!(cas.lu(nom), Some(reuni), "cas {rang}");
        }
    }

    #[test]
    fn REQ091_AC10_une_seconde_reunion_ne_cree_ni_conflit_ni_doublon() {
        let nom = "factory/plan-archive.md";
        let fait = |blocs: &[&str]| {
            let blocs: Vec<(&str, &str)> = blocs.iter().map(|id| (*id, "fait")).collect();
            page("# Archive\n\n## Archivé le 2026-01-01\n\n", &blocs)
        };
        let mut cas = Cas::neuf("req091-ac10-1");
        let projet = fait(&["T-001", "T-002"]);
        cas.trois(
            nom,
            Some(&fait(&["T-001"])),
            Some(&projet),
            Some(&fait(&["T-001", "T-003"])),
        );
        assert_eq!(cas.reunir(), []);
        let premiere = fait(&["T-001", "T-002", "T-003"]);
        assert_eq!(cas.lu(nom).as_ref(), Some(&premiere));

        // Le départ est devenu le projet réuni ; il avance encore.
        let mut cas = Cas::neuf("req091-ac10-2");
        cas.trois(
            nom,
            Some(&projet),
            Some(&fait(&["T-001", "T-002", "T-004"])),
            Some(&premiere),
        );
        assert_eq!(cas.reunir(), []);
        let attendu = fait(&["T-001", "T-002", "T-004", "T-003"]);
        assert_eq!(cas.lu(nom), Some(attendu));
    }
}
