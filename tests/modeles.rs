//! Les modèles de tickets : lus et enregistrés par la page, gardés d'un lancement à l'autre.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use serde_json::{Value, json};

use commun::{
    Connexion, REUSSIE, agir, attendre_que, demande, donnees, ecrire, exiger_la_connexion, origine,
    poster, projet, refus, session,
};

const FICHIER: &str = ".kabiri/modeles.json";

fn modele(nom: &str, texte: &str, parametres: Value) -> Value {
    json!({"nom": nom, "titre": "", "texte": texte, "parametres": parametres})
}

fn envoi(ancien: Option<&str>, modele: &Value) -> String {
    json!({"ancien": ancien, "modele": modele}).to_string()
}

#[test]
fn REQ048_AC1_AC2_AC7_AC9_AC10_AC19_les_modeles_du_projet() {
    let projet = projet();
    let claude = projet.cache.join("claude");
    let reglages = [
        ("KABIRI_DELAI", "0"),
        ("KABIRI_SURVEILLANCE", "50"),
        ("CLAUDE_CONFIG_DIR", claude.to_str().expect("chemin")),
        ("GIT_CEILING_DIRECTORIES", env!("CARGO_MANIFEST_DIR")),
    ];
    let kabiri = projet.lancer_avec(&reglages);
    let lus = |modeles: &[&Value]| json!({"etat": "lu", "modeles": modeles});
    assert_eq!(donnees(&projet, "modeles"), lus(&[]));

    // Créés, listés, modifiés ; chaque enregistrement rend la liste à jour.
    let site = modele(
        "Site",
        "Importer ${site}",
        json!([{"nom": "site", "type": "court"}]),
    );
    let bug = modele("Bug", "Corriger", json!([]));
    let enregistrer = |ancien: Option<&str>, voulu: &Value| {
        poster(&projet, "/api/modeles", &envoi(ancien, voulu))
    };
    // Une requête illisible, type de paramètre inconnu compris, n'enregistre rien.
    let inconnu = modele("n", "${a}", json!([{"nom": "a", "type": "liste"}]));
    let envois = [
        envoi(None, &inconnu),
        json!([null, bug]).to_string(),
        json!({"ancien": null, "modele": bug, "x": 1}).to_string(),
        json!({"ancien": 1, "modele": bug}).to_string(),
    ];
    let envois_refuses = || {
        for corps in &envois {
            refus(poster(&projet, "/api/modeles", corps), "requête illisible");
        }
    };
    envois_refuses();
    assert!(!projet.dossier.join(FICHIER).exists());

    assert_eq!(enregistrer(None, &site), (200, lus(&[&site])));
    assert_eq!(enregistrer(None, &bug), (200, lus(&[&site, &bug])));
    let ecrit = || fs::read_to_string(projet.dossier.join(FICHIER)).expect("modeles.json");
    let avant = ecrit();
    envois_refuses();
    for corps in [
        "",
        "{}",
        r#"["Bug"]"#,
        r#"{"nom": 1}"#,
        r#"{"nom": "Bug", "x": 1}"#,
    ] {
        let rendu = poster(&projet, "/api/modeles/supprimer", corps);
        refus(rendu, "requête illisible");
    }
    assert_eq!(ecrit(), avant);
    let droits = fs::metadata(projet.dossier.join(FICHIER)).expect("droits");
    assert_eq!(droits.permissions().mode() & 0o777, 0o600);

    // Modifier un modèle ne change aucun ticket déjà créé.
    agir(
        &projet,
        json!({"action": "creer", "statut": "à-trier", "texte": "Importer a.example"}),
    );
    let kanban = || fs::read(projet.memoire("factory/suivis/kanban.json")).expect("kanban");
    let tickets = kanban();
    let neuf = modele(
        "Site web",
        "Reprendre ${site}",
        json!([{"nom": "site", "type": "long"}]),
    );
    assert_eq!(enregistrer(Some("Site"), &neuf), (200, lus(&[&neuf, &bug])));
    assert_eq!(donnees(&projet, "modeles"), lus(&[&neuf, &bug]));
    assert_eq!(kanban(), tickets);

    // Supprimé : la liste rendue ne l'a plus, et aucun ticket ne change.
    let supprimer = |nom: &str| {
        let demande = json!({"nom": nom}).to_string();
        poster(&projet, "/api/modeles/supprimer", &demande)
    };
    assert_eq!(supprimer("Bug"), (200, lus(&[&neuf])));
    assert_eq!(donnees(&projet, "modeles"), lus(&[&neuf]));
    assert_eq!(kanban(), tickets);

    // Une page ouverte suit un fichier abîmé, réparé, puis supprimé.
    attendre_que("budget lu", || {
        donnees(&projet, "budget")["etat"] != "lecture"
    });
    let mut page = Connexion::suivre(&projet, &projet.cookie());
    let silence = Duration::from_millis(150);
    // Le flux ne rend la main qu'après son premier message.
    page.calme(silence);
    let mut annonce = |quoi: &str| {
        assert!(page.message(Duration::from_secs(5)), "{quoi}");
        page.calme(silence);
    };
    ecrire(&projet, FICHIER, &json!({"modeles": [bug]}).to_string());
    annonce("réparation à la main");
    ecrire(&projet, FICHIER, "{abîmé");
    annonce("fichier abîmé");
    assert_eq!(donnees(&projet, "modeles"), json!({"etat": "illisible"}));
    refus(
        enregistrer(None, &site),
        "Modèle non enregistré : le fichier .kabiri/modeles.json est illisible. Répare-le ou supprime-le, puis réessaie.",
    );

    // Les tickets se créent et se traitent comme avant, et le fichier reste tel quel.
    demande(&projet, "Ajouter une recherche");
    let travail = session(&projet, 1);
    travail.finir(REUSSIE);
    let abime = fs::read_to_string(projet.dossier.join(FICHIER)).expect("modeles.json");
    assert_eq!(abime, "{abîmé");

    fs::remove_file(projet.dossier.join(FICHIER)).expect("supprimé");
    attendre_que("aucun modèle", || donnees(&projet, "modeles") == lus(&[]));
    assert_eq!(enregistrer(None, &site), (200, lus(&[&site])));

    // Les modèles restent après un redémarrage, et un modèle supprimé n'y revient pas.
    assert_eq!(enregistrer(None, &bug), (200, lus(&[&site, &bug])));
    assert_eq!(supprimer("Bug"), (200, lus(&[&site])));
    drop(kabiri);
    let _kabiri = projet.lancer_avec(&reglages);
    assert_eq!(donnees(&projet, "modeles"), lus(&[&site]));

    // Avec un mot de passe, il faut être connecté pour lire comme pour enregistrer.
    let voulu = envoi(None, &bug);
    let lus = "/donnees/modeles.json";
    exiger_la_connexion(&projet, lus, "/api/modeles", &voulu, "Importer", || {
        let origine = origine(&projet);
        let visee = json!({"nom": "Site"}).to_string();
        let suppression = ["-H", origine.as_str(), "--data-raw", visee.as_str()];
        let refusee = projet.requete("localhost", "/api/modeles/supprimer", &suppression);
        assert_eq!(refusee.statut, 401);
    });
}
