//! Le budget de Claude Code lu par le serveur : sa vie, de la première lecture à l'arrêt.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

use serde_json::{Value, json};

use commun::{Appel, Projet, attendre_que, demande, donnees, projet, vit};

/// Millisecondes entre deux lectures, à la place des 5 minutes.
const PERIODE: u64 = 200;

fn budget(projet: &Projet) -> Value {
    donnees(projet, "budget")
}

fn attendre_budget(projet: &Projet, attendu: &Value) {
    attendre_que(&format!("budget {attendu}"), || budget(projet) == *attendu);
}

fn appels(dossier: &Path) -> usize {
    let texte = fs::read_to_string(dossier.join("appels")).expect("appels");
    texte.lines().count()
}

/// Ce que Claude Code répondra, posé d'un coup.
fn repondra(dossier: &Path, session: u64) {
    let texte = format!(
        "Current session: {session}% used · resets Dec 24\nCurrent week (all models): 20% used\n"
    );
    let reponse = json!({"is_error": false, "result": texte});
    fs::write(dossier.join("budget.tmp"), reponse.to_string()).expect("budget");
    fs::rename(dossier.join("budget.tmp"), dossier.join("budget")).expect("budget");
}

fn lu(session: u64) -> Value {
    json!({"etat": "lu", "limites": [
        {"nom": "Session", "reste": session},
        {"nom": "Semaine, tous les modèles", "reste": 80},
    ]})
}

#[test]
fn REQ026_AC3_AC4_AC5_lecture_periodique_sans_modele_sans_rien_retarder_arretee_avec_kabiri() {
    let projet = projet();
    let dossier = projet.cache.join("budget");
    fs::create_dir_all(&dossier).expect("dossier");
    fs::write(dossier.join("attendre"), "").expect("attendre");
    let claude = projet.cache.join("claude");
    let periode = PERIODE.to_string();
    let mut kabiri = projet.lancer_avec(&[
        ("FAUX_CLAUDE_BUDGET", dossier.to_str().expect("chemin")),
        ("KABIRI_PERIODE_BUDGET", &periode),
        ("KABIRI_DELAI", "0"),
        ("CLAUDE_CONFIG_DIR", claude.to_str().expect("chemin")),
        ("GIT_CEILING_DIRECTORIES", env!("CARGO_MANIFEST_DIR")),
    ]);

    // Lu dès le lancement ; la lecture en cours ne retarde ni la page ni les sessions.
    let appel = Appel::attendre(dossier.clone());
    assert_eq!(projet.requete("localhost", "/", &[]).statut, 200);
    assert_eq!(budget(&projet), json!({"etat": "lecture", "limites": []}));
    demande(&projet, "trier la liste");
    let _session = Appel::attendre(projet.memoire("sessions/1"));

    // `/usage`, sans modèle, hors du projet.
    assert_eq!(
        appel.arguments(),
        [
            "-p",
            "/usage",
            "--output-format",
            "json",
            "--no-session-persistence",
            "--strict-mcp-config",
            "--setting-sources",
            "",
        ]
    );
    assert_ne!(
        Path::new(appel.lire("courant").trim()),
        projet.dossier.as_path()
    );

    // Une seule lecture à la fois, quelles que soient les pages qui la demandent : seule une durée
    // prouve qu'aucune autre ne part.
    for _ in 0..3 {
        assert_eq!(budget(&projet)["etat"], "lecture");
    }
    sleep(Duration::from_millis(3 * PERIODE));
    assert_eq!(appels(&dossier), 1);

    repondra(&dossier, 5);
    fs::remove_file(dossier.join("attendre")).expect("attendre");
    appel.finir("");
    attendre_budget(&projet, &lu(95));

    // Relu ensuite ; un échec ne garde aucun ancien chiffre, la réussite suivante le remplace.
    fs::remove_file(dossier.join("budget")).expect("budget");
    attendre_budget(&projet, &json!({"etat": "indisponible", "limites": []}));
    repondra(&dossier, 30);
    attendre_budget(&projet, &lu(70));

    // L'arrêt pendant une lecture ne laisse aucun processus.
    for nom in ["pid", "enfant", "fin"] {
        fs::remove_file(dossier.join(nom)).expect("trace de la première lecture");
    }
    fs::write(dossier.join("attendre"), "").expect("attendre");
    let processus = Appel::attendre(dossier).processus();
    assert_eq!(kabiri.arreter_par("INT"), Some(0));
    attendre_que("lecture arrêtée", || !processus.iter().any(|p| vit(p)));
}
