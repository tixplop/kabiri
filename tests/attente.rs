//! Les tickets en attente : ce qui les retient, ce que la page en lit, et « Terminer ».
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::process::Command;

use serde_json::{Value, json};

use commun::{
    FICHIER_KANBAN, KANBAN_ILLISIBLE, PLAN_FAIT, Projet, REUSSIE, agir, attendre_que, attente,
    aucune_session, continuer, demande, donnees, ecrire, git, lancer, lire_traitement, page,
    pas_de_session, projet, refus, reussie, session, suivi, suivi_sh, texte, ticket,
};

const PLAN: &str = "Produit: demo\n\n## Tâches\n\n### T-001 — socle\nStatut: fait\n\n### T-002 — tri par durée\nStatut: à-faire\n";

/// Ce que la page lit du traitement.
fn traitement(projet: &Projet) -> Value {
    donnees(projet, "traitement")
}

fn terminer(projet: &Projet) -> (u16, Value) {
    page(projet, r#"{"action":"terminer"}"#)
}

/// Un plan avec une tâche à faire, et l'évolution « Trier par durée » dans l'historique.
fn evolution_inachevee(projet: &Projet) {
    ecrire(projet, ".kabiri/factory/plan.md", PLAN);
    ecrire(
        projet,
        ".kabiri/factory/suivis/historique.js",
        "demande({\"commande\": \"improve\", \"arguments\": \"Noter les plats\"});\n\
         demande({\"commande\": \"improve\", \"arguments\": \"Trier par durée\"});\n\
         demande({\"commande\": \"review\", \"arguments\": \"dépôt entier\"});\n",
    );
}

fn plan_fini(projet: &Projet) {
    let plan = PLAN.replace("à-faire", "fait");
    ecrire(projet, ".kabiri/factory/plan.md", &plan);
}

fn statut_du_suivi(projet: &Projet) -> Value {
    suivi(projet)["statut"].clone()
}

#[test]
fn REQ015_AC2_une_evolution_inachevee_retient_les_tickets_jusqu_a_terminer() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    assert_eq!(
        traitement(&projet),
        json!({"pause": null, "attente": null, "session": null})
    );
    let (statut, corps) = terminer(&projet);
    assert_eq!(
        (statut, &corps["erreur"]),
        (400, &json!("aucune évolution à finir"))
    );

    // Sans commande `improve` connue, la tâche à faire la nomme.
    ecrire(&projet, ".kabiri/factory/plan.md", PLAN);
    assert_eq!(
        attente(&projet),
        json!({"genre": "evolution", "demande": "tri par durée"})
    );
    evolution_inachevee(&projet);
    demande(&projet, "export");
    // La page dit ce qui bloque, et rien ne démarre sans « Terminer ».
    assert_eq!(
        attente(&projet),
        json!({"genre": "evolution", "demande": "Trier par durée"})
    );
    aucune_session(&projet, 1);
    assert_eq!(ticket(&projet, 1)["statut"], "prêt");

    let (statut, corps) = terminer(&projet);
    assert_eq!(statut, 200, "{corps}");
    assert_eq!(corps["traitement"]["attente"], Value::Null);
    let evolution = session(&projet, 1);
    assert_eq!(evolution.lire("entree"), "/factory:improve");
    assert_eq!(evolution.variable("KANBAN_TICKET"), None);
    let consigne = evolution.option("--append-system-prompt");
    assert!(consigne.contains("finit l'évolution"), "{consigne}");
    let conf: Value = serde_json::from_str(&evolution.option("--mcp-config")).expect("JSON");
    assert_eq!(
        conf["mcpServers"]["kabiri"]["args"],
        json!(["mcp", "evolution"])
    );
    // Une seule fois, et le ticket attend la fin de l'évolution.
    assert_eq!(terminer(&projet).0, 400);
    assert_eq!(attente(&projet), Value::Null);
    aucune_session(&projet, 2);

    // Coupée en route : le suivi qu'elle a ouvert est fermé, et « Terminer » revient.
    suivi_sh(&projet, &["début", "improve"], None);
    evolution.finir(r#"{"is_error": true, "result": "limite d'usage atteinte"}"#);
    attendre_que("évolution à reprendre", || {
        attente(&projet)["genre"] == "evolution"
    });
    assert_eq!(statut_du_suivi(&projet), "échec");
    pas_de_session(&projet, 2);

    assert_eq!(terminer(&projet).0, 200);
    let evolution = session(&projet, 2);
    plan_fini(&projet);
    evolution.finir(REUSSIE);
    // L'évolution finie, les tickets repartent.
    assert_eq!(
        session(&projet, 3).lire("entree"),
        "/factory:improve export"
    );
}

#[test]
fn REQ015_AC2_une_evolution_coupee_apres_sa_derniere_tache_reste_a_terminer() {
    let projet = projet();
    plan_fini(&projet);
    // Kabiri arrêté pendant « Terminer » : le suivi est resté ouvert.
    suivi_sh(&projet, &["début", "improve", "Trier par durée"], None);
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    // La commande encore ouverte est dite à la page : elle tourne peut-être dans un terminal.
    assert_eq!(
        attente(&projet),
        json!({"genre": "evolution", "demande": "Trier par durée", "ouverte": true})
    );
    pas_de_session(&projet, 1);

    assert_eq!(terminer(&projet).0, 200);
    let evolution = session(&projet, 1);
    assert_eq!(evolution.lire("entree"), "/factory:improve");
    evolution.finir(REUSSIE);
    assert_eq!(
        session(&projet, 2).lire("entree"),
        "/factory:improve export"
    );
}

#[test]
fn REQ015_AC2_terminer_leve_la_pause() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    let premiere = session(&projet, 1);
    evolution_inachevee(&projet);
    reussie(projet.kanban(&["bloqué", "1", "test rouge"], ""));
    premiere.finir(REUSSIE);
    attendre_que("pause", || traitement(&projet)["pause"].is_object());
    assert_eq!(
        traitement(&projet),
        json!({
            "pause": {"ticket": 1, "genre": "echec", "cause": "test rouge"},
            // L'évolution du ticket bloqué : le suivi vient de la fermer.
            "attente": {"genre": "evolution", "demande": "export"},
            "session": null,
        })
    );
    assert_eq!(terminer(&projet).0, 200);
    assert_eq!(traitement(&projet)["pause"], Value::Null);
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:improve");
    assert_eq!(continuer(&projet).0, 400);
}

#[test]
fn REQ015_AC3_des_fichiers_non_commites_retiennent_les_tickets_jusqu_au_commit() {
    let projet = projet();
    git(&projet, &["init", "--quiet"]);
    ecrire(&projet, "lu.txt", "avant");
    git(&projet, &["add", "lu.txt"]);
    git(&projet, &["commit", "--quiet", "-m", "socle"]);
    // Un produit : sans lui, ce code attendrait sa prise en charge.
    ecrire(&projet, ".kabiri/factory/plan.md", PLAN_FAIT);
    ecrire(&projet, "lu.txt", "après");
    ecrire(&projet, "src/été deux.txt", "neuf");
    let tete = || {
        let mut commande = Command::new("git");
        commande
            .args(["log", "--format=%H"])
            .current_dir(&projet.dossier);
        reussie(commande.output().expect("git log"))
    };
    let avant = tete();
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");

    assert_eq!(
        attente(&projet),
        json!({"genre": "fichiers", "fichiers": ["lu.txt", "src/été deux.txt"]})
    );
    aucune_session(&projet, 1);
    assert_eq!(ticket(&projet, 1)["statut"], "prêt");
    assert_eq!(tete(), avant, "Kabiri ne commite rien");

    git(&projet, &["add", "--all"]);
    git(&projet, &["commit", "--quiet", "-m", "à la main"]);
    assert_eq!(
        session(&projet, 1).lire("entree"),
        "/factory:improve export"
    );
    assert_eq!(attente(&projet), Value::Null);
}

/// Le suivi d'une commande lancée hors du kanban.
fn hors_kanban(projet: &Projet, commande: &str, statut: &str) {
    let texte = json!({"commande": commande, "statut": statut, "debut": "2026-01-02T10:00:00Z"});
    ecrire(
        projet,
        ".kabiri/factory/suivis/suivi.json",
        &texte.to_string(),
    );
}

#[test]
fn REQ015_AC1_une_commande_hors_du_kanban_retient_les_tickets() {
    let projet = projet();
    let suivi = |commande: &str, statut: &str| hors_kanban(&projet, commande, statut);
    suivi("ideate", "en-attente");
    let _kabiri = lancer(&projet, "0");

    assert_eq!(attente(&projet), json!({"genre": "atelier"}));
    suivi("build", "en-cours");
    demande(&projet, "export");
    assert_eq!(attente(&projet), json!({"genre": "construction"}));
    aucune_session(&projet, 1);
    // Une autre commande lancée à la main : « Commande en cours. », avec son nom et sa date.
    suivi("release", "en-cours");
    assert_eq!(
        attente(&projet),
        json!({"genre": "commande", "commande": "release", "debut": "2026-01-02T10:00:00Z"})
    );
    pas_de_session(&projet, 1);

    suivi("release", "terminé");
    assert_eq!(
        session(&projet, 1).lire("entree"),
        "/factory:improve export"
    );
}

#[test]
fn REQ015_AC5_AC6_un_kanban_illisible_ne_fait_rien_demarrer_et_reste_intact() {
    let projet = projet();
    hors_kanban(&projet, "release", "en-cours");
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    assert_eq!(attente(&projet)["genre"], "commande");

    let fichier = projet.memoire(FICHIER_KANBAN);
    let avant = texte(&projet);
    // Coupé, ou en JSON valide qui n'est pas un kanban.
    for abime in ["{", "{}"] {
        fs::write(&fichier, abime).expect("kanban.json");
        hors_kanban(&projet, "release", "terminé");
        refus(lire_traitement(&projet), KANBAN_ILLISIBLE);
        let reponse = projet.requete_retenue("/donnees/kanban.json", &[]);
        assert_eq!(reponse.statut, 500, "{abime} : {}", reponse.corps);
        aucune_session(&projet, 1);
        assert_eq!(texte(&projet), abime);
    }

    fs::write(&fichier, avant).expect("kanban.json");
    assert_eq!(
        session(&projet, 1).lire("entree"),
        "/factory:improve export"
    );
    assert_eq!(attente(&projet), Value::Null);
}

#[test]
fn REQ013_AC4_une_livraison_refusee_met_en_pause_avec_sa_raison() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    agir(&projet, json!({"action": "creer", "texte": "idée"}));
    demande(&projet, "tri");
    let premiere = session(&projet, 1);
    // En file avant le blocage : la livraison ne compte que les tickets bloqués depuis, à la
    // seconde près.
    commun::pret(&projet, json!({"type": "livraison"}));
    reussie(projet.kanban(&["bloqué", "2", "test rouge"], ""));
    premiere.finir(REUSSIE);
    attendre_que("pause", || continuer(&projet).0 == 200);
    attendre_que("question", || {
        commun::kanban(&projet)["questions"][0].is_object()
    });
    let question = commun::kanban(&projet)["questions"][0].clone();
    let texte = question["entree"]["questions"][0]["question"]
        .as_str()
        .expect("texte");
    agir(
        &projet,
        json!({"action": "repondre", "question": question["id"], "reponses": {texte: "Ne pas livrer"}}),
    );
    attendre_que("pause", || traitement(&projet)["pause"].is_object());
    assert_eq!(
        traitement(&projet)["pause"],
        json!({"ticket": 3, "genre": "refus", "cause": ""})
    );
}
