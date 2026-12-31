//! Le réglage « accepter automatiquement les recommandations » : lu et enregistré par la page,
//! gardé d'un lancement à l'autre.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use serde_json::{Value, json};

use commun::{
    Connexion, attendre_que, donnees, ecrire, exiger_la_connexion, poster, projet, refus,
};

const FICHIER: &str = ".kabiri/reglages.json";

fn lu(accepter: bool, developpements: u8) -> Value {
    json!({"etat": "lu", "accepterRecommandations": accepter, "developpements": developpements})
}

#[test]
fn REQ050_AC1_AC8_AC9_le_reglage_du_projet() {
    let projet = projet();
    let claude = projet.cache.join("claude");
    let environnement = [
        ("KABIRI_SURVEILLANCE", "50"),
        ("CLAUDE_CONFIG_DIR", claude.to_str().expect("chemin")),
        ("GIT_CEILING_DIRECTORIES", env!("CARGO_MANIFEST_DIR")),
    ];
    let kabiri = projet.lancer_avec(&environnement);
    let lu = |accepter: bool| lu(accepter, 2);
    let choix = |accepter: Value| json!({"accepterRecommandations": accepter}).to_string();
    let enregistrer = |corps: &str| poster(&projet, "/api/reglages", corps);
    let fichier = projet.dossier.join(FICHIER);
    let ecrit = || fs::read_to_string(&fichier).expect("reglages.json");

    // Sans choix enregistré : désactivé, et rien n'est écrit.
    assert_eq!(donnees(&projet, "reglages"), lu(false));
    assert!(!fichier.exists());

    // Une page ouverte suit le choix fait ailleurs, un fichier abîmé, puis réparé.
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
    assert_eq!(enregistrer(&choix(json!(true))), (200, lu(true)));
    annonce("choix d'un autre appareil");
    assert_eq!(donnees(&projet, "reglages"), lu(true));
    assert_eq!(ecrit(), "{\"accepterRecommandations\":true}\n");
    let droits = fs::metadata(&fichier).expect("droits").permissions();
    assert_eq!(droits.mode() & 0o777, 0o600);
    ecrire(&projet, FICHIER, "{abîmé");
    annonce("fichier abîmé");
    assert_eq!(donnees(&projet, "reglages"), json!({"etat": "illisible"}));
    fs::remove_file(&fichier).expect("supprimé");
    annonce("fichier supprimé");
    assert_eq!(donnees(&projet, "reglages"), lu(false));

    // Une requête invalide ne s'enregistre pas ; illisible, le choix suivant remplace le fichier.
    let invalides = [
        String::new(),
        "true".to_string(),
        "[true]".to_string(),
        "{}".to_string(),
        choix(json!("non")),
        r#"{"accepterRecommandations": true, "autre": 1}"#.to_string(),
    ];
    let refuses = || {
        for corps in &invalides {
            refus(enregistrer(corps), "requête illisible");
        }
    };
    refuses();
    assert!(!fichier.exists());
    ecrire(&projet, FICHIER, "{abîmé");
    assert_eq!(enregistrer(&choix(json!(true))), (200, lu(true)));
    assert_eq!(ecrit(), "{\"accepterRecommandations\":true}\n");
    refuses();
    assert_eq!(ecrit(), "{\"accepterRecommandations\":true}\n");

    // Gardé dans la mémoire du projet, il reste après un redémarrage.
    drop(kabiri);
    let _kabiri = projet.lancer_avec(&environnement);
    assert_eq!(donnees(&projet, "reglages"), lu(true));

    // Avec un mot de passe, il faut être connecté pour lire comme pour changer.
    let voulu = choix(json!(false));
    let lus = "/donnees/reglages.json";
    let active = r#""accepterRecommandations":true"#;
    exiger_la_connexion(&projet, lus, "/api/reglages", &voulu, active, || {
        assert_eq!(ecrit(), "{\"accepterRecommandations\":true}\n");
    });
    assert_eq!(ecrit(), "{\"accepterRecommandations\":false}\n");
}

#[test]
fn REQ099_AC1_AC5_le_nombre_de_developpements() {
    let projet = projet();
    let kabiri = projet.lancer(&[]);
    let enregistrer = |corps: &str| poster(&projet, "/api/reglages", corps);
    let fichier = projet.dossier.join(FICHIER);
    let ecrit = || fs::read_to_string(&fichier).expect("reglages.json");

    assert_eq!(donnees(&projet, "reglages"), lu(false, 2));
    for valeur in ["0", "3", "\"1\"", "null"] {
        let corps = format!("{{\"developpements\": {valeur}}}");
        refus(enregistrer(&corps), "requête illisible");
    }
    assert!(!fichier.exists());
    assert_eq!(enregistrer(r#"{"developpements": 1}"#), (200, lu(false, 1)));
    let un = "{\"accepterRecommandations\":false,\"developpements\":1}\n";
    assert_eq!(ecrit(), un);
    refus(enregistrer(r#"{"developpements": 3}"#), "requête illisible");
    assert_eq!(ecrit(), un);

    drop(kabiri);
    let _kabiri = projet.lancer(&[]);
    assert_eq!(donnees(&projet, "reglages"), lu(false, 1));

    let lus = "/donnees/reglages.json";
    let voulu = r#"{"developpements": 2}"#;
    let present = r#""developpements":1"#;
    exiger_la_connexion(&projet, lus, "/api/reglages", voulu, present, || {
        assert_eq!(ecrit(), un);
    });
    assert_eq!(
        ecrit(),
        "{\"accepterRecommandations\":false,\"developpements\":2}\n"
    );
}

#[test]
fn REQ109_AC4_AC9_le_taux_par_la_route() {
    let projet = projet();
    let date = [("SUIVI_MAINTENANT", "2026-12-31T23:00:00Z")];
    let kabiri = projet.lancer_avec(&date);
    let enregistrer = |corps: &str| poster(&projet, "/api/reglages", corps);
    let fichier = projet.dossier.join(FICHIER);
    let ecrit = || fs::read_to_string(&fichier).expect("reglages.json");

    let cause = "Écris un nombre plus grand que 0, par exemple 0,92.";
    for valeur in ["\"0,92\"", "\"\"", "0", "-1", "{}"] {
        refus(enregistrer(&format!("{{\"taux\": {valeur}}}")), cause);
    }
    assert!(!fichier.exists());

    let mut choisi = lu(false, 2);
    choisi["taux"] = json!({"valeur": 0.92, "date": "2026-12-31"});
    assert_eq!(enregistrer(r#"{"taux": 0.92}"#), (200, choisi.clone()));
    let garde = ecrit();
    refus(enregistrer(r#"{"taux": -0.5}"#), cause);
    assert_eq!(ecrit(), garde);

    drop(kabiri);
    let _kabiri = projet.lancer_avec(&date);
    assert_eq!(donnees(&projet, "reglages"), choisi);

    let lus = "/donnees/reglages.json";
    let present = r#""valeur":0.92"#;
    exiger_la_connexion(
        &projet,
        lus,
        "/api/reglages",
        r#"{"taux": 0.5}"#,
        present,
        || {
            assert_eq!(ecrit(), garde);
        },
    );
    assert!(ecrit().contains(r#""valeur":0.5"#), "{}", ecrit());
}
