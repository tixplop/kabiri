//! Prise en charge d'un projet existant : quand la page la propose, les faits de sa carte, et ses
//! contrôles de départ.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use serde::Serialize;

use crate::memoire::{Memoire, PRISE_EN_CHARGE};
use crate::tickets::{self, Erreur};
use crate::{activites, import, projet};

const NON_COMMITES: &str = "La prise en charge n'a pas démarré : des fichiers ne sont pas commités. Commite-les ou retire-les, puis réessaie.";
/// Les données des tests que la prise en charge lance.
const DONNEES_DE_TEST: &str = ".test-data/";

/// Pourquoi elle ne peut pas démarrer, ou reprendre, quand Kabiri est occupé.
pub(crate) fn occupe(reprise: bool) -> String {
    let verbe = if reprise { "reprendre" } else { "commencer" };
    format!("Une commande est en cours. La prise en charge pourra {verbe} quand elle sera finie.")
}

/// Ce que la page montre de la prise en charge.
#[derive(Serialize)]
pub(crate) struct PriseEnCharge {
    etat: &'static str,
    commits: u64,
    fichiers_suivis: usize,
    /// Le plus grand tag `vX.Y.Z` atteignable, s'il y en a un.
    version: Option<String>,
    /// Les fichiers non commités, qui l'empêchent de démarrer.
    fichiers: Vec<String>,
    cause: String,
    raison: Option<String>,
}

/// Du code avec un commit, et rien que Kabiri ou simple-factory y aurait commencé : les mêmes
/// refus que `adopt.sh etat`. `git` n'est lancé qu'en dernier.
pub(crate) fn proposee(memoire: &Memoire) -> Result<bool, Erreur> {
    if memoire.chemin(PRISE_EN_CHARGE).exists()
        || memoire.a_un_produit()
        || activites::commence(memoire)
        || memoire.chemin("factory/spec.md").is_file()
        || a_une_spec(&memoire.chemin("specs"))?
        || import::possible(memoire)
    {
        return Ok(false);
    }
    let projet = memoire.projet();
    // Un dépôt que `git` ne lit pas n'est pas proposé : le traitement et le lancement le disent.
    Ok(!projet::sans_code(projet)?
        && tickets::a_un_depot(projet)
        && tickets::a_un_commit(projet).unwrap_or(false))
}

/// Une spec non vide, à n'importe quelle profondeur, comme la cherche `adopt.sh etat`.
fn a_une_spec(dossier: &Path) -> io::Result<bool> {
    let entrees = match fs::read_dir(dossier) {
        Ok(entrees) => entrees,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    for entree in entrees {
        let entree = entree?;
        let faits = entree.metadata()?;
        let spec = if faits.is_dir() {
            a_une_spec(&entree.path())?
        } else {
            faits.len() > 0 && entree.file_name().as_encoded_bytes().ends_with(b".md")
        };
        if spec {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Les contrôles du départ, ou de la `reprise`, puis les données de test exclues de git ; rend le
/// commit dont part la session.
pub(crate) fn preparer(memoire: &Memoire, reprise: bool) -> Result<String, Erreur> {
    let projet = memoire.projet();
    let fichiers = if reprise {
        if !memoire.chemin(PRISE_EN_CHARGE).exists() {
            return Err(Erreur::refus("aucune prise en charge à reprendre"));
        }
        // Les fichiers nouveaux d'une installation ou de tests coupés : `adopt` les exclut.
        tickets::suivis_modifies(projet)?
    } else {
        if !proposee(memoire)? {
            return Err(Erreur::refus("aucune prise en charge à lancer"));
        }
        tickets::non_commites(projet)?
    };
    if !fichiers.is_empty() {
        return Err(Erreur::refus(NON_COMMITES));
    }
    exclure_les_donnees_de_test(projet)?;
    let tete = tickets::git_reussi(projet, &["rev-parse", "HEAD"])?;
    Ok(String::from_utf8_lossy(&tete).trim().to_string())
}

/// Dans l'exclusion locale de git, sur sa propre ligne et une seule fois.
fn exclure_les_donnees_de_test(projet: &Path) -> Result<(), Erreur> {
    let chemin = tickets::git_reussi(projet, &["rev-parse", "--git-path", "info/exclude"])?;
    let chemin = projet.join(String::from_utf8_lossy(&chemin).trim_end_matches('\n'));
    let exclus = match fs::read(&chemin) {
        Ok(exclus) => exclus,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.into()),
    };
    let mut lignes = exclus.split(|&octet| octet == b'\n');
    if lignes.any(|ligne| ligne == DONNEES_DE_TEST.as_bytes()) {
        return Ok(());
    }
    if let Some(dossier) = chemin.parent() {
        fs::create_dir_all(dossier)?;
    }
    let saut = if exclus.last().is_none_or(|&dernier| dernier == b'\n') {
        ""
    } else {
        "\n"
    };
    let mut fichier = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&chemin)?;
    Ok(writeln!(fichier, "{saut}{DONNEES_DE_TEST}")?)
}

/// `None` si elle n'est ni proposée ni commencée.
pub(crate) fn vue(
    memoire: &Memoire,
    occupe_ailleurs: bool,
) -> Result<Option<PriseEnCharge>, Erreur> {
    let projet = memoire.projet();
    let (etat, cause, fichiers) = match memoire.lire_note(PRISE_EN_CHARGE)? {
        Some((_, cause)) => {
            let etat = if cause.is_empty() {
                "en-cours"
            } else {
                "interrompue"
            };
            (etat, cause, tickets::suivis_modifies(projet)?)
        }
        None if proposee(memoire)? => ("proposee", String::new(), tickets::non_commites(projet)?),
        None => return Ok(None),
    };
    let commits = tickets::git_reussi(projet, &["rev-list", "--count", "HEAD"])?;
    let commits = String::from_utf8_lossy(&commits)
        .trim()
        .parse()
        .map_err(|_| Erreur::Panne("git rev-list : nombre de commits illisible".to_string()))?;
    let suivis = tickets::git_reussi(projet, &["ls-files", "-z"])?;
    Ok(Some(PriseEnCharge {
        etat,
        commits,
        fichiers_suivis: suivis.iter().filter(|&&octet| octet == 0).count(),
        version: tickets::plus_grande(tickets::versions(projet)?),
        fichiers,
        raison: (occupe_ailleurs && etat != "en-cours").then(|| occupe(etat == "interrompue")),
        cause,
    }))
}
