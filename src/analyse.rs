//! Le fichier d'une analyse, `.kabiri/analyses/<id>.md` : le commit du départ et le texte.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::memoire::Memoire;
use crate::tickets::{self, Erreur};

const DOSSIER: &str = "analyses";
const TETE: &str = "Commit: ";
const SANS_COMMIT: &str = "aucun";

pub(crate) fn fichier(id: u64) -> String {
    format!("{DOSSIER}/{id}.md")
}

/// Le chemin du fichier depuis le projet, tel qu'un message le nomme.
pub fn chemin_dans_le_projet(id: u64) -> String {
    format!(".kabiri/{}", fichier(id))
}

/// Le commit sur lequel est le projet ; aucun sans dépôt à sa racine ou sans commit.
pub fn commit_du_projet(projet: &Path) -> Result<Option<String>, Erreur> {
    if !tickets::a_un_depot(projet) {
        return Ok(None);
    }
    tickets::dernier_commit(projet)
}

/// Enregistre le texte entier d'une analyse, avec le commit lu à son départ.
pub fn ecrire(memoire: &Memoire, id: u64, commit: Option<&str>, texte: &str) -> Result<(), Erreur> {
    fs::create_dir_all(memoire.chemin(DOSSIER))?;
    let commit = commit.unwrap_or(SANS_COMMIT);
    let contenu = format!("{TETE}{commit}\n\n{texte}");
    memoire.ecrire(&fichier(id), &contenu, 0o644)?;
    Ok(())
}

/// Le commit et le texte d'une analyse, si son fichier est là.
pub fn lire(memoire: &Memoire, id: u64) -> Result<Option<(Option<String>, String)>, Erreur> {
    let Some(contenu) = memoire.lire(&fichier(id))? else {
        return Ok(None);
    };
    let (commit, texte) = contenu
        .strip_prefix(TETE)
        .and_then(|suite| suite.split_once("\n\n"))
        .ok_or_else(|| Erreur::Panne(format!("analyse #{id} illisible")))?;
    let commit = (commit != SANS_COMMIT).then(|| commit.to_string());
    Ok(Some((commit, texte.to_string())))
}

fn derniere_ligne(texte: &str) -> Option<&str> {
    texte.lines().rev().find(|ligne| !ligne.trim().is_empty())
}

/// Vrai si le texte d'une analyse finit par la ligne qui dit qu'il n'y a rien à développer.
pub(crate) fn conclut_a_rien(texte: &str) -> bool {
    derniere_ligne(texte) == Some("VERDICT: rien-a-developper")
}

/// Les numéros dont dépend la demande, lus dans la dernière ligne de son analyse, par ordre
/// croissant. Sans ligne exacte qui ne cite que la liste reçue, c'est toute cette liste.
pub(crate) fn dependances(texte: &str, recue: &[u64]) -> Vec<u64> {
    let lire = |ligne: &str| {
        let ligne = tickets::composer(ligne);
        let cites = ligne.strip_prefix("Dépend de: ")?;
        if cites == "aucun" {
            return Some(BTreeSet::new());
        }
        let numero = |cite: &str| {
            let chiffres = cite.strip_prefix('#')?;
            // `parse` accepterait aussi « +41 ».
            let id = chiffres.parse().ok()?;
            (chiffres.bytes().all(|c| c.is_ascii_digit()) && recue.contains(&id)).then_some(id)
        };
        cites.split(", ").map(numero).collect()
    };
    let lus = derniere_ligne(texte).and_then(lire);
    lus.map_or_else(|| recue.to_vec(), |lus| lus.into_iter().collect())
}

pub fn effacer(memoire: &Memoire, id: u64) -> Result<(), Erreur> {
    memoire.supprimer(&fichier(id))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)]

    use std::fs;

    use super::*;
    use crate::{dossier_de_test, tickets};

    #[test]
    fn REQ083_AC2_la_derniere_ligne_donne_les_dependances() {
        for (texte, attendu) in [
            ("Voie\n\nDépend de: #41, #42\n\n  \n", vec![41, 42]),
            ("Dépend de: #42", vec![42]),
            ("Voie\r\nDépend de: #42, #41, #41\r\n", vec![41, 42]),
            ("Voie\nDépend de: aucun\n", vec![]),
            // Accents décomposés.
            ("Voie\nDe\u{301}pend de: #41", vec![41]),
        ] {
            assert_eq!(dependances(texte, &[41, 42]), attendu, "{texte:?}");
        }
        assert_eq!(dependances("Dépend de: aucun", &[]), Vec::<u64>::new());
    }

    #[test]
    fn REQ083_AC4_une_ligne_absente_ou_fausse_fait_dependre_de_toute_la_liste() {
        for texte in [
            "",
            "Voie directe",
            "Dépend de: aucun\nVoie directe",
            "Dépend de : #41",
            "Dépend de: 41",
            "Dépend de: #41 et #42",
            "Dépend de: #41,#42",
            "Dépend de: #+41",
            "Dépend de:",
            "Dépend de: aucun.",
            "`Dépend de: aucun`",
            "- Dépend de: aucun",
            "Dépend de: #43",
            "Dépend de: #41, #43",
            "Dépend de: aucun\nVERDICT: rien-a-developper",
        ] {
            assert_eq!(dependances(texte, &[41, 42]), [41, 42], "{texte:?}");
        }
    }

    #[test]
    fn REQ078_AC6_le_fichier_garde_le_commit_du_depart_et_le_texte_entier() {
        let projet = dossier_de_test("analyse");
        let memoire = Memoire::ouvrir(&projet).expect("mémoire");
        let fichier = memoire.chemin("analyses/39.md");
        let texte = "Commit: faux\n\n  ## Voie  \n\nDirecte.\n\n";

        // Sans dépôt, puis avec un dépôt sans commit : « aucun ».
        for depot in [false, true] {
            if depot {
                tickets::git_reussi(&projet, &["init", "--quiet"]).expect("dépôt");
            }
            let commit = commit_du_projet(&projet).expect("commit");
            assert_eq!(commit, None, "{depot}");
            ecrire(&memoire, 39, commit.as_deref(), texte).expect("écrit");
            let ecrit = fs::read_to_string(&fichier).expect("fichier");
            assert_eq!(ecrit, format!("Commit: aucun\n\n{texte}"));
            let lu = lire(&memoire, 39).expect("lu");
            assert_eq!(lu, Some((None, texte.to_string())));
        }

        let commiter = [
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "socle",
        ];
        tickets::git_reussi(&projet, &commiter).expect("commit");
        let tete = tickets::git_reussi(&projet, &["rev-parse", "HEAD"]).expect("tête");
        let tete = String::from_utf8(tete).expect("texte").trim().to_string();
        let commit = commit_du_projet(&projet).expect("commit");
        assert_eq!(commit, Some(tete.clone()));
        ecrire(&memoire, 39, commit.as_deref(), texte).expect("écrit");
        let ecrit = fs::read_to_string(&fichier).expect("fichier");
        assert_eq!(ecrit, format!("Commit: {tete}\n\n{texte}"));
        let lu = lire(&memoire, 39).expect("lu");
        assert_eq!(lu, Some((Some(tete), texte.to_string())));

        effacer(&memoire, 39).expect("effacé");
        assert!(!fichier.exists());
        assert_eq!(lire(&memoire, 39).expect("lu"), None);
        effacer(&memoire, 39).expect("déjà effacé");
    }
}
