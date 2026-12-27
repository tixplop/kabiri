//! Les réglages du projet, gardés dans `.kabiri/reglages.json`.

use std::io;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::mcp::objet;
use crate::memoire::Memoire;
use crate::tickets::Erreur;

const FICHIER: &str = "reglages.json";
/// Tenu à l'écriture : deux écritures en même temps partageraient le même fichier provisoire.
const VERROU: &str = "reglages.lock";

/// Ce que contient le fichier, et ce que la page envoie.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Reglages {
    accepter_recommandations: bool,
}

/// Ce que la page lit.
#[derive(Debug, Serialize)]
#[serde(tag = "etat", rename_all = "lowercase")]
pub(crate) enum Vue {
    Lu(Reglages),
    Illisible,
}

pub(crate) fn vue(memoire: &Memoire) -> Vue {
    lire(memoire).map_or(Vue::Illisible, Vue::Lu)
}

/// Vrai si le projet accepte les recommandations sans les montrer ; faux s'il est illisible.
pub(crate) fn accepter(memoire: &Memoire) -> bool {
    lire(memoire).is_some_and(|reglages| reglages.accepter_recommandations)
}

/// Les réglages du projet ; `None` si le fichier est là sans pouvoir être compris.
fn lire(memoire: &Memoire) -> Option<Reglages> {
    match memoire.lire(FICHIER) {
        Ok(None) => Some(Reglages::default()),
        Ok(Some(texte)) => objet(&texte),
        Err(_) => None,
    }
}

/// Enregistre les réglages envoyés par la page, même si le fichier était illisible, et rend ce
/// qu'elle lirait ensuite.
pub(crate) fn enregistrer(memoire: &Memoire, demande: &str) -> Result<Vue, Erreur> {
    let reglages: Reglages = objet(demande).ok_or_else(|| Erreur::refus("requête illisible"))?;
    // La cause seule : la page dit que le choix n'est pas enregistré.
    let panne = |e: io::Error| Erreur::Panne(e.to_string());
    let _verrou = memoire.attendre_verrou(VERROU).map_err(panne)?;
    memoire
        .ecrire(FICHIER, &format!("{}\n", json!(reglages)), 0o600)
        .map_err(panne)?;
    Ok(Vue::Lu(reglages))
}

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)]

    use std::fs;

    use super::*;
    use crate::memoire_de_test;

    #[test]
    fn REQ050_AC8_un_fichier_illisible_vaut_desactive() {
        let memoire = memoire_de_test("reglages-illisibles");
        assert_eq!(json!(vue(&memoire)), lu(false));
        assert!(!accepter(&memoire));
        for contenu in [
            "",
            "{abîmé",
            "true",
            "[true]",
            "{}",
            r#"{"accepterRecommandations": "true"}"#,
            r#"{"accepterRecommandations": 1}"#,
            r#"{"accepterRecommandations": null}"#,
            r#"{"accepterRecommandations": true, "autre": 1}"#,
        ] {
            memoire.ecrire(FICHIER, contenu, 0o600).expect("fichier");
            assert_eq!(
                json!(vue(&memoire)),
                json!({"etat": "illisible"}),
                "{contenu}"
            );
            assert!(!accepter(&memoire), "{contenu}");
        }
        // Là, mais impossible à lire.
        fs::remove_file(memoire.chemin(FICHIER)).expect("retiré");
        fs::create_dir(memoire.chemin(FICHIER)).expect("dossier");
        assert_eq!(json!(vue(&memoire)), json!({"etat": "illisible"}));
        assert!(!accepter(&memoire));
    }

    #[test]
    fn REQ050_AC9_une_valeur_invalide_est_refusee_sans_rien_enregistrer() {
        let memoire = memoire_de_test("reglages-invalides");
        let invalides = [
            "",
            "true",
            "[true]",
            "{}",
            r#"{"accepterRecommandations": "oui"}"#,
            r#"{"accepterRecommandations": true, "autre": 1}"#,
        ];
        let refuses = || {
            for demande in invalides {
                let refus = enregistrer(&memoire, demande).expect_err(demande);
                assert!(matches!(refus, Erreur::Refus(_)), "{demande} : {refus:?}");
                assert_eq!(refus.to_string(), "requête illisible", "{demande}");
            }
        };
        refuses();
        assert_eq!(memoire.lire(FICHIER).expect("lecture"), None);

        let rendue = enregistrer(&memoire, r#"{"accepterRecommandations": true}"#);
        assert_eq!(json!(rendue.expect("enregistré")), lu(true));
        let ecrit = memoire.lire(FICHIER).expect("lecture");
        refuses();
        assert_eq!(memoire.lire(FICHIER).expect("lecture"), ecrit);
    }

    fn lu(accepter: bool) -> serde_json::Value {
        json!({"etat": "lu", "accepterRecommandations": accepter})
    }
}
