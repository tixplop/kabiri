//! Prise en charge d'un projet existant : quand la page la propose, les faits de sa carte, ses
//! contrôles de départ, les vérifications de la fin et son ticket « Préparer le projet ».

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use serde::Serialize;

use crate::memoire::{Memoire, PRISE_EN_CHARGE};
use crate::tickets::{self, Erreur, Saisie};
use crate::veille::Interruption;
use crate::{activites, import, projet};

const NON_COMMITES: &str = "La prise en charge n'a pas démarré : des fichiers ne sont pas commités. Commite-les ou retire-les, puis réessaie.";
/// Les données des tests que la prise en charge lance.
const DONNEES_DE_TEST: &str = ".test-data/";
/// Les faits de la commande `adopt` ; la ligne `fini` dit sa clôture faite.
const FAITS: &str = "factory/prise-en-charge.tsv";
/// Le texte du ticket créé à la fin.
const PREPARATION: &str = "factory/preparation.md";
/// Les fichiers de la mémoire que la commande doit laisser.
const ATTENDUS: [&str; 3] = ["factory/plan.md", "factory/spec.md", PREPARATION];
/// Le titre de ce ticket : il dit aussi qu'il est déjà créé.
const TITRE: &str = "Préparer le projet";
const ARRETEE_AVANT: &str =
    "La commande s'est arrêtée avant la fin. Le détail est dans « Développement ».";

/// Pourquoi elle ne peut pas démarrer, ou reprendre, quand Kabiri est occupé.
pub(crate) fn occupe(reprise: bool) -> String {
    let verbe = if reprise { "reprendre" } else { "commencer" };
    format!("Une commande est en cours. La prise en charge pourra {verbe} quand elle sera finie.")
}

/// La cause dite d'une note que plus aucune session ne mène : sans cause écrite, Kabiri s'est
/// arrêté, ou sa clôture a échoué.
pub(crate) fn interruption(cause: String) -> Interruption {
    Interruption::lue(if cause.is_empty() {
        "Kabiri s'est arrêté pendant la prise en charge.".to_string()
    } else {
        cause
    })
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
    #[serde(flatten)]
    interruption: Interruption,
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
        tickets::suivis_modifies_sans_programmes(projet)?
    } else {
        if !proposee(memoire)? {
            return Err(Erreur::refus("aucune prise en charge à lancer"));
        }
        tickets::non_commites_sans_programmes(projet)?
    };
    if !fichiers.is_empty() {
        return Err(Erreur::refus(NON_COMMITES));
    }
    exclure_les_donnees_de_test(projet)?;
    tete(projet)
}

fn tete(projet: &Path) -> Result<String, Erreur> {
    let tete = tickets::git_reussi(projet, &["rev-parse", "HEAD"])?;
    Ok(String::from_utf8_lossy(&tete).trim().to_string())
}

/// La commande a fait sa clôture.
pub(crate) fn close(memoire: &Memoire) -> io::Result<bool> {
    let faits = memoire.lire(FAITS)?;
    Ok(faits.is_some_and(|faits| faits.lines().any(|ligne| ligne == "fini")))
}

/// Ce que les vérifications de la fin trouvent.
#[derive(Default)]
struct Constat {
    suivis_modifies: bool,
    fichiers_nouveaux: bool,
    head_deplace: bool,
    close: bool,
    absents: Vec<&'static str>,
    sans_tag: bool,
}

impl Constat {
    /// Les phrases de ce qui manque ; `None` si tout est bon. Sans clôture, les fichiers et le tag
    /// ne sont pas encore attendus.
    fn cause(&self) -> Option<String> {
        let mut phrases = Vec::new();
        if self.suivis_modifies {
            phrases.push("L'installation ou les tests ont modifié des fichiers du projet.".into());
        }
        if self.fichiers_nouveaux {
            phrases.push("Des fichiers nouveaux ne sont pas commités.".into());
        }
        if self.head_deplace {
            phrases.push("Un commit a été fait pendant la prise en charge.".into());
        }
        if self.close {
            let absents = self.absents.iter();
            phrases.extend(absents.map(|nom| format!("Il manque le fichier .kabiri/{nom}.")));
            if self.sans_tag {
                phrases.push("Il manque un tag de version, comme v0.1.0.".into());
            }
        } else if phrases.is_empty() {
            phrases.push(ARRETEE_AVANT.to_string());
        }
        (!phrases.is_empty()).then(|| phrases.join(" "))
    }
}

/// `depart` : le commit dont la session est partie.
fn constater(memoire: &Memoire, depart: &str) -> Result<Constat, Erreur> {
    let projet = memoire.projet();
    let suivis = tickets::suivis_modifies(projet)?;
    let mut absents = Vec::new();
    for nom in ATTENDUS {
        if memoire.lire(nom)?.is_none_or(|t| t.trim().is_empty()) {
            absents.push(nom);
        }
    }
    Ok(Constat {
        fichiers_nouveaux: tickets::non_commites(projet)?.len() > suivis.len(),
        suivis_modifies: !suivis.is_empty(),
        head_deplace: tete(projet)? != depart,
        close: close(memoire)?,
        absents,
        sans_tag: tickets::versions(projet)?.is_empty(),
    })
}

/// Tout est bon : crée le ticket « Préparer le projet », une seule fois, puis efface la note.
/// Sinon rend la cause.
pub(crate) fn finir(memoire: &Memoire, depart: &str) -> Result<Option<String>, Erreur> {
    if let Some(cause) = constater(memoire, depart)?.cause() {
        return Ok(Some(cause));
    }
    let saisie = Saisie {
        titre: Some(TITRE.to_string()),
        texte: memoire.lire(PREPARATION)?,
        ..Saisie::default()
    };
    let cree = tickets::modifier(memoire, |kanban| {
        if kanban
            .tickets
            .iter()
            .all(|t| t.titre.as_deref() != Some(TITRE))
        {
            kanban.creer(&saisie, memoire.projet())?;
        }
        Ok(())
    });
    match cree {
        Err(Erreur::Refus(cause)) => Ok(Some(cause)),
        cree => {
            cree?;
            memoire.supprimer(PRISE_EN_CHARGE)?;
            Ok(None)
        }
    }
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

/// L'état et la cause de la prise en charge commencée, d'après sa note. `menee` : Kabiri mène sa
/// session ; demandé après la lecture de la note, que la session n'écrit qu'une fois réservée. Faux,
/// la session a pu se clore entre les deux, qui y écrit sa cause ou la supprime : elle est relue.
fn commencee(
    memoire: &Memoire,
    menee: impl FnOnce() -> bool,
) -> Result<Option<(&'static str, Interruption)>, Erreur> {
    let cause = match memoire.lire_note(PRISE_EN_CHARGE)? {
        Some((_, cause)) if cause.is_empty() && menee() => {
            return Ok(Some(("en-cours", Interruption::lue(cause))));
        }
        Some(_) => memoire.lire_note(PRISE_EN_CHARGE)?,
        None => None,
    };
    Ok(cause.map(|(_, cause)| ("interrompue", interruption(cause))))
}

/// `None` si elle n'est ni proposée ni commencée. `menee` : voir `commencee` ; `raison` :
/// pourquoi elle ne peut pas démarrer, ou reprendre (vrai).
pub(crate) fn vue(
    memoire: &Memoire,
    raison: impl FnOnce(bool) -> Result<Option<String>, Erreur>,
    menee: impl FnOnce() -> bool,
) -> Result<Option<PriseEnCharge>, Erreur> {
    let projet = memoire.projet();
    let (etat, interruption, fichiers) = match commencee(memoire, menee)? {
        Some((etat, interruption)) => (
            etat,
            interruption,
            tickets::suivis_modifies_sans_programmes(projet)?,
        ),
        None if proposee(memoire)? => {
            let fichiers = tickets::non_commites_sans_programmes(projet)?;
            ("proposee", Interruption::lue(String::new()), fichiers)
        }
        None => return Ok(None),
    };
    let commits = tickets::git_reussi(projet, &["rev-list", "--count", "HEAD"])?;
    let commits = String::from_utf8_lossy(&commits)
        .trim()
        .parse()
        .map_err(|_| Erreur::Panne("git rev-list : nombre de commits illisible".to_string()))?;
    let suivis = tickets::git_reussi(projet, &["ls-files", "-z"])?;
    let raison = if etat == "en-cours" {
        None
    } else {
        raison(etat == "interrompue")?
    };
    Ok(Some(PriseEnCharge {
        etat,
        commits,
        fichiers_suivis: suivis.iter().filter(|&&octet| octet == 0).count(),
        version: tickets::plus_grande(tickets::versions(projet)?),
        fichiers,
        raison,
        interruption,
    }))
}

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)]

    use super::*;

    /// Une clôture faite, et rien qui manque.
    fn tout_est_bon() -> Constat {
        Constat {
            close: true,
            ..Constat::default()
        }
    }

    #[test]
    fn REQ042_AC1_la_note_est_relue_quand_la_session_se_clot_pendant_la_lecture() {
        let projet = std::env::temp_dir().join(format!("kabiri-note-{}", std::process::id()));
        let memoire = Memoire::ouvrir(&projet).expect("mémoire");
        let dossier = memoire.chemin(PRISE_EN_CHARGE);
        fs::create_dir_all(dossier.parent().expect("dossier")).expect("suivis");
        let noter = |cause| {
            memoire
                .ecrire_note(PRISE_EN_CHARGE, "abc", cause)
                .expect("note");
        };
        let lue = |menee: &dyn Fn() -> bool| commencee(&memoire, menee).expect("note lue");

        noter("");
        let dite = |cause: &str| Interruption::lue(cause.to_string());
        assert_eq!(lue(&|| true), Some(("en-cours", dite(""))));
        let close = lue(&|| {
            noter("La session s'est coupée : limite.");
            false
        });
        let cause = dite("La session s'est coupée : limite.");
        assert_eq!(close, Some(("interrompue", cause)));
        noter("");
        let finie = lue(&|| {
            memoire.supprimer(PRISE_EN_CHARGE).expect("note");
            false
        });
        assert_eq!(finie, None);
        fs::remove_dir_all(&projet).expect("projet");
    }

    #[test]
    fn REQ041_AC1_AC5_la_cause_nomme_tout_ce_qui_manque_dans_l_ordre() {
        assert_eq!(tout_est_bon().cause(), None);

        let mut constat = Constat {
            suivis_modifies: true,
            fichiers_nouveaux: true,
            head_deplace: true,
            absents: vec!["factory/plan.md"],
            sans_tag: true,
            ..tout_est_bon()
        };
        let depot = "L'installation ou les tests ont modifié des fichiers du projet. \
                     Des fichiers nouveaux ne sont pas commités. \
                     Un commit a été fait pendant la prise en charge.";
        let cloture = "Il manque le fichier .kabiri/factory/plan.md. \
                       Il manque un tag de version, comme v0.1.0.";
        assert_eq!(constat.cause(), Some(format!("{depot} {cloture}")));
        // Avant la clôture, un plan ou un tag absent est normal.
        constat.close = false;
        assert_eq!(constat.cause().as_deref(), Some(depot));
        assert_eq!(Constat::default().cause().as_deref(), Some(ARRETEE_AVANT));
    }
}
