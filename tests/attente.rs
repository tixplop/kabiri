//! Les tickets en attente : ce qui les retient, ce que la page en lit, et « Terminer ».
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::process::Command;

use serde_json::{Value, json};

use commun::depot::projet_git_avec_analyses;
use commun::{
    FICHIER_KANBAN, KANBAN_ILLISIBLE, MCP_ILLISIBLE, PLAN_A_FAIRE, PLAN_FAIT, Projet, REUSSIE,
    agir, analyse, attendre_analyse, attendre_que, attente, aucune_session, conclure_l_analyse,
    continuer, demande, donnees, ecrire, evolution_inachevee, fichiers, git, lancer,
    lire_traitement, page, pas_de_session, poster, projet, refus, regler_les_developpements,
    reussie, session, suivi, suivi_sh, texte, ticket, un_seul_developpement, vit,
};

/// Ce que la page lit du traitement.
fn traitement(projet: &Projet) -> Value {
    donnees(projet, "traitement")
}

fn terminer(projet: &Projet) -> (u16, Value) {
    page(projet, r#"{"action":"terminer"}"#)
}

fn plan_fini(projet: &Projet) {
    let plan = PLAN_A_FAIRE.replace("à-faire", "fait");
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
        json!({"pause": null, "pauses": [], "attente": null, "session": null, "sessions": []})
    );
    let (statut, corps) = terminer(&projet);
    assert_eq!(
        (statut, &corps["erreur"]),
        (400, &json!("aucune évolution à finir"))
    );

    // Sans commande `improve` connue, la tâche à faire la nomme.
    ecrire(&projet, ".kabiri/factory/plan.md", PLAN_A_FAIRE);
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
    assert!(!consigne.contains("analys"), "{consigne}");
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
            "pauses": [{"ticket": 1, "genre": "echec", "cause": "test rouge"}],
            // L'évolution du ticket bloqué : le suivi vient de la fermer.
            "attente": {"genre": "evolution", "demande": "export"},
            "session": null,
            "sessions": [],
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

#[test]
fn REQ015_AC3_pendant_un_developpement_les_fichiers_non_commites_sont_dits() {
    let projet = projet_git_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "un");
    let une = session(&projet, 1);
    ecrire(&projet, "humain.txt", "à moi");
    assert_eq!(attente(&projet), Value::Null, "rien d'autre à faire partir");

    // « deux » attend #1 : aucune demande ne pourrait partir.
    demande(&projet, "deux");
    conclure_l_analyse(&analyse(&projet, 1), "#1");
    attendre_analyse(&projet, 2, "terminée");
    assert_eq!(attente(&projet), Value::Null);

    // « trois » n'attend rien : la page dit ce qui le retient.
    demande(&projet, "trois");
    conclure_l_analyse(&analyse(&projet, 2), "aucun");
    attendre_analyse(&projet, 3, "terminée");
    let fichiers = json!({"genre": "fichiers", "fichiers": ["humain.txt"]});
    assert_eq!(attente(&projet), fichiers);
    aucune_session(&projet, 2);
    assert_eq!(ticket(&projet, 3)["statut"], "analyse");
    assert!(
        une.processus().iter().all(|p| vit(p)),
        "le développement continue"
    );

    // Aucune place libre : rien à dire.
    un_seul_developpement(&projet);
    assert_eq!(attente(&projet), Value::Null);
    regler_les_developpements(&projet, 2);
    assert_eq!(attente(&projet), fichiers);

    git(&projet, &["add", "humain.txt"]);
    git(&projet, &["commit", "--quiet", "-m", "à la main"]);
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:improve trois");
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

#[test]
fn REQ046_AC19_AC20_AC21_des_choix_de_mcp_illisibles_ne_font_rien_demarrer() {
    const CHOIX: &str = ".kabiri/mcp.json";
    const SANS_NOTION: &str = r#"{"desactives": ["notion"], "agents": []}"#;
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    let mcp = json!({"genre": "mcp", "cause": MCP_ILLISIBLE});
    demande(&projet, "export");
    let export = session(&projet, 1);

    // Abîmé pendant une session : elle continue, et aucun avis.
    ecrire(&projet, CHOIX, "{");
    demande(&projet, "tri");
    assert_eq!(attente(&projet), Value::Null);
    assert!(export.processus().iter().all(|pid| vit(pid)));
    reussie(projet.kanban(&["fait", "1"], ""));
    export.finir(REUSSIE);
    attendre_que("tickets retenus", || attente(&projet) == mcp);
    aucune_session(&projet, 2);
    assert_eq!(ticket(&projet, 2)["statut"], "prêt");
    assert_eq!(traitement(&projet)["pause"], Value::Null);

    // Il passe avant l'évolution inachevée et les activités interrompues.
    evolution_inachevee(&projet);
    ecrire(
        &projet,
        ".kabiri/specs/produit.md",
        "# Carnet\nAtelier: terminé\n",
    );
    let notes = ["construction", "prise-en-charge"].map(|nom| {
        let note = projet.memoire("factory/suivis").join(nom);
        fs::write(&note, "\ncoupée").expect("note");
        note
    });
    assert_eq!(attente(&projet), mcp);

    // Chaque action est refusée sans rien changer, le fichier de choix compris.
    let avant = fichiers(&projet.dossier.join(".kabiri"));
    for action in [
        "terminer",
        "construire",
        "prendre-en-charge",
        "reprendre-la-prise-en-charge",
    ] {
        let corps = json!({"action": action}).to_string();
        refus(page(&projet, &corps), MCP_ILLISIBLE);
    }
    let choix = r#"{"nom": "notion", "sessions": false, "agents": false, "discussion": false}"#;
    refus(poster(&projet, "/api/mcp", choix), MCP_ILLISIBLE);
    let mut apres = fichiers(&projet.dossier.join(".kabiri"));
    // Le verrou des choix, vide, n'est pas un changement.
    apres.remove("mcp.lock");
    assert_eq!(apres, avant);
    assert!(!projet.dossier.join(".git").exists());
    pas_de_session(&projet, 2);

    // Réparé, « Prêt » repart seul.
    for note in notes {
        fs::remove_file(note).expect("note");
    }
    plan_fini(&projet);
    ecrire(&projet, CHOIX, SANS_NOTION);
    let tri = session(&projet, 2);
    assert_eq!(tri.lire("entree"), "/factory:improve tri");
    assert!(tri.option("--settings").contains("notion"));
    assert_eq!(attente(&projet), Value::Null);

    // Une reprise aussi est retenue, sans pause.
    tri.finir(r#"{"is_error": true, "result": "limite d'usage atteinte"}"#);
    attendre_que("pause", || traitement(&projet)["pause"].is_object());
    ecrire(&projet, CHOIX, "[]");
    assert_eq!(continuer(&projet).0, 200);
    assert_eq!(attente(&projet), mcp);
    aucune_session(&projet, 3);
    assert_eq!(ticket(&projet, 2)["statut"], "en-cours");
    assert_eq!(traitement(&projet)["pause"], Value::Null);
    assert_eq!(
        fs::read_to_string(projet.dossier.join(CHOIX)).expect("choix"),
        "[]"
    );

    // Supprimé, il vaut « aucun choix ».
    fs::remove_file(projet.dossier.join(CHOIX)).expect("choix");
    let reprise = session(&projet, 3);
    assert_eq!(reprise.lire("entree"), "/factory:improve tri");
    assert!(!reprise.option("--settings").contains("deniedMcpServers"));
}
