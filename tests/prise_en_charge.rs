// Les noms des tests citent l'exigence et le critère d'acceptation qu'ils prouvent.
#![allow(non_snake_case)]

mod commun;

use std::fs;

use commun::{
    Projet, atelier, attendre_que, attente, aucune_session, avec_du_code, demande, ecrire, git,
    lancer, projet, ticket, version,
};
use serde_json::{Value, json};

/// Ce que la page lit de la prise en charge.
fn prise_en_charge(projet: &Projet) -> Value {
    atelier(projet)["prise_en_charge"].clone()
}

#[test]
fn REQ039_AC1_AC2_AC7_un_projet_existant_est_propose_avec_ses_faits_sans_rien_lancer() {
    let projet = projet();
    avec_du_code(&projet);
    let _kabiri = lancer(&projet, "0");

    assert_eq!(
        prise_en_charge(&projet),
        json!({
            "etat": "proposee",
            "commits": 1,
            "fichiers_suivis": 1,
            "version": null,
            "fichiers": [],
            "cause": "",
            "raison": null,
        })
    );
    aucune_session(&projet, 1);
    assert!(!projet.memoire("factory/suivis/suivi.json").exists());

    // La dernière version, par ses nombres ; la vue suit le dépôt sans relancer Kabiri.
    ecrire(&projet, "lib.rs", "");
    git(&projet, &["add", "lib.rs"]);
    git(&projet, &["commit", "--quiet", "-m", "suite"]);
    for tag in ["v0.10.0", "v0.9.0", "v2-essai"] {
        version(&projet, tag);
    }
    let vue = prise_en_charge(&projet);
    assert_eq!(
        (&vue["commits"], &vue["fichiers_suivis"], &vue["version"]),
        (&json!(5), &json!(2), &json!("v0.10.0"))
    );
}

#[test]
fn REQ039_AC5_les_fichiers_non_commites_sont_listes_jusqu_au_commit() {
    let projet = projet();
    avec_du_code(&projet);
    ecrire(&projet, "main.rs", "fn main() { }\n");
    ecrire(&projet, "src/neuf.rs", "");
    let _kabiri = lancer(&projet, "0");

    assert_eq!(
        prise_en_charge(&projet)["fichiers"],
        json!(["main.rs", "src/neuf.rs"])
    );

    git(&projet, &["add", "main.rs", "src"]);
    git(&projet, &["commit", "--quiet", "-m", "à la main"]);
    assert_eq!(prise_en_charge(&projet)["fichiers"], json!([]));
}

#[test]
fn REQ039_AC6_rien_n_est_propose_a_un_projet_deja_commence() {
    let projet = projet();
    avec_du_code(&projet);
    let _kabiri = lancer(&projet, "0");

    // Une spécification vide ne compte pas.
    ecrire(&projet, ".kabiri/specs/vide.md", "");
    assert_eq!(prise_en_charge(&projet)["etat"], "proposee");

    for (cas, fichier) in [
        ("produit", "factory/plan.md"),
        ("construction commencée", "factory/suivis/construction"),
        ("atelier commencé", "factory/suivis/atelier.json"),
        ("spécification de la factory", "factory/spec.md"),
        ("spécification à construire", "specs/recettes.md"),
    ] {
        let contenu = if fichier.ends_with(".json") {
            r#"{"idee":"","debut":null,"cout":0,"cause":"","validees":[],"validee":null}"#
        } else {
            "Produit: demo\n"
        };
        ecrire(&projet, &format!(".kabiri/{fichier}"), contenu);
        assert_eq!(prise_en_charge(&projet), Value::Null, "{cas}");
        fs::remove_file(projet.memoire(fichier)).expect(cas);
        assert_eq!(prise_en_charge(&projet)["etat"], "proposee", "après {cas}");
    }
}

#[test]
fn REQ039_AC6_ni_a_un_import_possible_ni_sans_code_ni_sans_commit() {
    // Un import possible : la mémoire simple-factory de ce produit, à côté du code.
    let importable = Projet::nouveau_dans("demo");
    avec_du_code(&importable);
    ecrire(&importable, "../project/factory/plan.md", "Produit: demo\n");

    let sans_code = projet();
    git(&sans_code, &["init", "--quiet"]);
    version(&sans_code, "v0.1.0");

    let sans_commit = projet();
    ecrire(&sans_commit, "main.rs", "");
    git(&sans_commit, &["init", "--quiet"]);
    fs::create_dir_all(sans_commit.memoire("")).expect(".kabiri");

    // Le dépôt d'un dossier parent ne compte pas.
    let sans_depot = projet();
    ecrire(&sans_depot, "main.rs", "");

    for (cas, projet) in [
        ("import", &importable),
        ("sans code", &sans_code),
        ("sans commit", &sans_commit),
        ("sans dépôt", &sans_depot),
    ] {
        let _kabiri = lancer(projet, "0");
        assert_eq!(prise_en_charge(projet), Value::Null, "{cas}");
    }
}

#[test]
fn REQ040_AC1_une_commande_en_cours_dit_pourquoi_la_prise_en_charge_attend() {
    let projet = projet();
    avec_du_code(&projet);
    let _kabiri = lancer(&projet, "0");
    ecrire(
        &projet,
        ".kabiri/factory/suivis/suivi.json",
        r#"{"commande":"review","statut":"en-cours","debut":"2026-01-02T10:00:00Z"}"#,
    );

    assert_eq!(
        prise_en_charge(&projet)["raison"],
        "Une commande est en cours. La prise en charge pourra commencer quand elle sera finie."
    );
}

#[test]
fn REQ040_AC8_un_ticket_pret_attend_tant_que_la_prise_en_charge_est_proposee() {
    let projet = projet();
    avec_du_code(&projet);
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");

    attendre_que("attente", || {
        attente(&projet) == json!({"genre": "a-prendre-en-charge"})
    });
    aucune_session(&projet, 1);
    assert_eq!(ticket(&projet, 1)["statut"], "prêt");

    // Un atelier ou une construction ouverts dans un terminal passent avant.
    for (commande, genre) in [("ideate", "atelier"), ("build", "construction")] {
        let suivi = format!(
            r#"{{"commande":"{commande}","statut":"en-cours","debut":"2026-01-02T10:00:00Z"}}"#
        );
        ecrire(&projet, ".kabiri/factory/suivis/suivi.json", &suivi);
        assert_eq!(attente(&projet), json!({"genre": genre}));
    }
}
