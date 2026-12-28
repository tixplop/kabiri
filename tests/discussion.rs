//! La discussion : ses questions, posées par le vrai `kabiri mcp discussion` et gardées dans le fil.
#![allow(non_snake_case)]

mod commun;

use std::collections::HashMap;
use std::fs;

use kabiri::discussion;
use kabiri::memoire::Memoire;
use kabiri::questions::Reponse;
use serde_json::{Value, json};

use commun::{FICHIER_KANBAN, KABIRI, Projet, Relais, attendre_que, ecrire, texte};

const FIL: &str = ".kabiri/factory/suivis/discussion.json";

fn fil(projet: &Projet) -> Value {
    let texte = fs::read_to_string(projet.dossier.join(FIL)).expect("discussion.json");
    serde_json::from_str(&texte).expect("discussion.json lisible")
}

#[test]
fn REQ053_AC6_AC7_AC8_REQ054_AC5_REQ050_AC2_la_question_de_la_discussion_attend_dans_le_fil() {
    let projet = Projet::nouveau();
    let depart = json!({
        "session": null, "cout_anterieur": 0.0, "cout_session": 0.0,
        "messages": [{
            "id": "m1", "date": "2026-01-01T00:00:00Z", "texte": "Une idée",
            "etat": "en-cours", "cause": null, "questions": [], "reponse": null,
        }],
    });
    ecrire(&projet, FIL, &depart.to_string());
    // Ni le réglage des recommandations ni un kanban illisible ne changent rien ici.
    let active = r#"{"accepterRecommandations": true}"#;
    ecrire(&projet, ".kabiri/reglages.json", active);
    ecrire(&projet, &format!(".kabiri/{FICHIER_KANBAN}"), "{abîmé");
    let mut relais = Relais::lancer(&projet.dossier, KABIRI, &["mcp", "discussion"]);

    // Toute autre demande est refusée aussitôt, sans rien afficher.
    let refus = json!({"behavior": "deny", "message":
        "La discussion est en lecture seule : continue sans cet outil."});
    for (id, outil) in [(1, "Read"), (2, "Bash")] {
        relais.appeler(id, outil, json!({"file_path": "/etc/hostname"}));
        assert_eq!(relais.decision(id), refus, "{outil}");
    }
    assert_eq!(fil(&projet), depart);

    let entree = json!({"questions": [{
        "question": "Quelle base ?",
        "header": "Stack",
        "multiSelect": false,
        "options": [
            {"label": "Aucune", "description": "Des fichiers JSON."},
            {"label": "SQLite (Recommandé)", "description": "Un fichier."},
        ],
    }]});
    relais.appeler(3, "AskUserQuestion", entree.clone());
    attendre_que("la question dans le fil", || {
        fil(&projet)["messages"][0]["questions"][0].is_object()
    });
    let posee = fil(&projet)["messages"][0]["questions"][0].clone();
    assert_eq!(posee["questions"], entree["questions"]);
    assert_eq!(posee["reponses"], Value::Null);
    assert_eq!(posee["attend"], true);
    // Sans réponse de l'humain, le relais n'a rien décidé.
    relais.envoyer(json!({"jsonrpc": "2.0", "id": 4, "method": "ping"}));
    assert_eq!(relais.recevoir()["id"], 4);

    // La réponse libre arrive à l'agent, qui continue.
    let memoire = Memoire::ouvrir(&projet.dossier).expect("mémoire");
    let libre = Reponse {
        question: posee["id"].as_str().expect("id").to_string(),
        reponses: HashMap::from([(
            "Quelle base ?".to_string(),
            "  Plutôt des fichiers TOML ".to_string(),
        )]),
        ..Reponse::default()
    };
    discussion::repondre(&memoire, &libre).expect("réponse");
    let mut attendue = entree.clone();
    attendue["answers"] = json!({"Quelle base ?": "Plutôt des fichiers TOML"});
    assert_eq!(
        relais.decision(3),
        json!({"behavior": "allow", "updatedInput": attendue})
    );

    // La question et la réponse restent dans le fil ; le kanban n'a rien reçu.
    let gardee = fil(&projet)["messages"][0]["questions"][0].clone();
    assert_eq!(gardee["questions"], entree["questions"]);
    assert_eq!(
        gardee["reponses"],
        json!({"Quelle base ?": "Plutôt des fichiers TOML"})
    );
    assert_eq!(gardee["attend"], false);
    assert_eq!(texte(&projet), "{abîmé");
}
