//! Le traitement automatique de « Prêt » : sessions, verdicts, pause et reprise.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

use serde_json::{Value, json};

use commun::{Appel, Kabiri, Projet, attendre_que, git, kanban, page, reussie, revue, ticket};

const KABIRI: &str = env!("CARGO_BIN_EXE_kabiri");
const REUSSIE: &str = r#"{"is_error": false, "result": "fini"}"#;
/// Plusieurs relectures du kanban : assez pour voir partir une session qui ne doit pas.
const CALME: Duration = Duration::from_millis(700);

fn projet() -> Projet {
    let projet = Projet::nouveau();
    fs::create_dir_all(projet.memoire("sessions")).expect("sessions");
    projet
}

/// Lance Kabiri ; `delai` : les secondes qu'un ticket passe dans « Prêt ».
fn lancer(projet: &Projet, delai: &str) -> Kabiri {
    let claude = projet.cache.join("claude");
    projet.lancer_avec(&[
        ("KABIRI_DELAI", delai),
        // Ni les transcriptions de ce poste, ni le dépôt de Kabiri.
        ("CLAUDE_CONFIG_DIR", claude.to_str().expect("chemin")),
        ("GIT_CEILING_DIRECTORIES", env!("CARGO_MANIFEST_DIR")),
    ])
}

/// Une action de la page, qui doit réussir.
fn agir(projet: &Projet, action: Value) {
    let (statut, corps) = page(projet, &action.to_string());
    assert_eq!(statut, 200, "{corps}");
}

/// Un nouveau ticket à la fin de « Prêt ».
fn pret(projet: &Projet, champs: Value) {
    let mut action = champs;
    action["action"] = json!("creer");
    action["statut"] = json!("prêt");
    agir(projet, action);
}

fn demande(projet: &Projet, texte: &str) {
    pret(projet, json!({"texte": texte}));
}

fn continuer(projet: &Projet) -> (u16, Value) {
    page(projet, r#"{"action":"continuer"}"#)
}

/// Lève la pause dès qu'elle est là.
fn lever_la_pause(projet: &Projet) {
    attendre_que("pause levée", || continuer(projet).0 == 200);
}

fn dossier_de_session(projet: &Projet, rang: usize) -> PathBuf {
    projet.memoire(&format!("sessions/{rang}"))
}

/// La session de ce rang, une fois en cours.
fn session(projet: &Projet, rang: usize) -> Appel {
    Appel::attendre(dossier_de_session(projet, rang))
}

fn pas_de_session(projet: &Projet, rang: usize) {
    assert!(!dossier_de_session(projet, rang).exists(), "session {rang}");
}

/// Pour les cas où rien d'observable ne prouve que la session ne partira pas.
fn aucune_session(projet: &Projet, rang: usize) {
    sleep(CALME);
    pas_de_session(projet, rang);
}

/// Le `kanban.sh` que la consigne donne à la session.
fn script(appel: &Appel) -> PathBuf {
    let consigne = appel.option("--append-system-prompt");
    let (_, suite) = consigne.split_once("bash \"").expect("kanban.sh cité");
    PathBuf::from(suite.split_once('"').expect("fin du chemin").0)
}

/// `kanban.sh …` comme la session le lance : son environnement, à la racine du projet.
fn kanban_sh(projet: &Projet, appel: &Appel, arguments: &[&str]) -> String {
    let environnement = appel.lire("environnement");
    let mut commande = Command::new("bash");
    commande
        .arg(script(appel))
        .args(arguments)
        .current_dir(&projet.dossier)
        .env_clear()
        .envs(environnement.lines().filter_map(|l| l.split_once('=')));
    reussie(commande.output().expect("kanban.sh"))
}

/// Le verdict de la session, puis sa fin.
fn verdict(projet: &Projet, appel: &Appel, arguments: &[&str]) {
    kanban_sh(projet, appel, arguments);
    appel.finir(REUSSIE);
}

fn attendre_statut(projet: &Projet, id: u64, statut: &str) {
    attendre_que(&format!("#{id} {statut}"), || {
        ticket(projet, id)["statut"] == statut
    });
}

/// Attend qu'un ticket s'arrête avec cette cause.
fn attendre_cause(projet: &Projet, id: u64, cause: &str) {
    attendre_que(&format!("#{id} : {cause}"), || {
        ticket(projet, id)["cause"] == cause
    });
}

fn ordre(projet: &Projet, statut: &str) -> Vec<u64> {
    let kanban = kanban(projet);
    let tickets = kanban["tickets"].as_array().expect("tickets");
    let colonne = tickets.iter().filter(|t| t["statut"] == statut);
    colonne.filter_map(|t| t["id"].as_u64()).collect()
}

/// La question posée sur la page, et son texte.
fn attendre_question(projet: &Projet) -> (Value, String) {
    attendre_que("question", || kanban(projet)["questions"][0].is_object());
    let question = kanban(projet)["questions"][0].clone();
    let texte = question["entree"]["questions"][0]["question"].as_str();
    let texte = texte.expect("texte").to_string();
    (question, texte)
}

fn repondre(projet: &Projet, question: &Value, texte: &str, reponse: &str) {
    agir(
        projet,
        json!({"action": "repondre", "question": question["id"], "reponses": {texte: reponse}}),
    );
}

/// Un rapport à corriger avant de livrer, avec un constat critique.
fn rapport_a_corriger(projet: &Projet) -> String {
    revue(projet, "r.md", "à corriger avant livraison", &["R-01"], &[]);
    let chemin = projet.memoire("reviews/r.md");
    chemin.to_str().expect("chemin").to_string()
}

#[test]
fn REQ013_AC1_un_ticket_mis_dans_pret_demarre_seul_un_a_la_fois_de_haut_en_bas() {
    let projet = projet();
    let _kabiri = lancer(&projet, "2");
    agir(&projet, json!({"action": "creer", "texte": "-tri"}));
    agir(&projet, json!({"action": "creer", "texte": "filtre"}));
    // Rangé en tête de « Prêt » : il passe le premier.
    agir(
        &projet,
        json!({"action": "deplacer", "id": 2, "statut": "prêt"}),
    );
    agir(
        &projet,
        json!({"action": "deplacer", "id": 1, "statut": "prêt", "avant": 2}),
    );
    sleep(Duration::from_millis(500));
    assert!(!dossier_de_session(&projet, 1).exists(), "sans délai");

    let premiere = session(&projet, 1);
    assert_eq!(premiere.lire("entree"), "/factory:improve -tri");
    assert_eq!(ordre(&projet, "en-cours"), [1]);
    aucune_session(&projet, 2);
    let identifiant = premiere.option("--session-id");
    assert_eq!(identifiant.len(), 36, "{identifiant}");
    assert_eq!(ticket(&projet, 1)["session"], identifiant.as_str());
    assert_eq!(premiere.variable("CLAUDE_CODE_SESSION_ID"), None);

    verdict(&projet, &premiere, &["fait", "1"]);
    let seconde = session(&projet, 2);
    assert_eq!(seconde.lire("entree"), "/factory:improve filtre");
    assert_ne!(seconde.option("--session-id"), identifiant);
}

#[test]
fn REQ013_AC2_les_tickets_deja_dans_pret_demarrent_au_lancement() {
    let projet = projet();
    reussie(projet.kanban(&["soumettre", "prêt"], "tri"));
    pas_de_session(&projet, 1);
    let _kabiri = lancer(&projet, "0");
    assert_eq!(session(&projet, 1).lire("entree"), "/factory:improve tri");
    let soumis = reussie(projet.kanban(&["soumettre", "à-trier"], "filtre"));
    assert!(soumis.ends_with("TRAITEMENT: en cours\n"), "{soumis}");
}

#[test]
fn REQ013_AC3_chaque_type_lance_son_travail_et_passe_dans_fait() {
    let projet = projet();
    // Un projet déjà commencé : un dépôt avec un commit, et un plan.
    git(&projet, &["init", "--quiet"]);
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", "socle"],
    );
    // Le périmètre « non-livré » se résout d'après le dépôt d'un projet planifié.
    fs::create_dir_all(projet.memoire("factory")).expect("factory");
    fs::write(projet.memoire("factory/plan.md"), "Produit: demo\n").expect("plan");
    revue(&projet, "bon.md", "livrable", &[], &[]);
    let chemin = projet.memoire("reviews/bon.md");
    let chemin = chemin.to_str().expect("chemin");
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "tri");
    pret(&projet, json!({"type": "revue"}));
    pret(&projet, json!({"type": "audit"}));
    pret(
        &projet,
        json!({"type": "livraison", "version": "minor", "local": true}),
    );

    for (rang, attendu) in [
        "/factory:improve tri",
        "/factory:review dépôt entier",
        "/factory:security dépôt entier",
        "/factory:release minor local",
    ]
    .iter()
    .enumerate()
    {
        let id = rang as u64 + 1;
        let appel = session(&projet, rang + 1);
        assert_eq!(appel.lire("entree"), *attendu);
        if attendu.contains("review") || attendu.contains("security") {
            kanban_sh(&projet, &appel, &["rapport", chemin]);
        }
        verdict(&projet, &appel, &["fait", &id.to_string()]);
        attendre_statut(&projet, id, "fait");
    }
    // Tous faits : aucune pause.
    assert_eq!(continuer(&projet).0, 400);
}

#[test]
fn REQ013_AC4_une_livraison_incomplete_demande_confirmation() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    pret(&projet, json!({"type": "livraison"}));
    verdict(
        &projet,
        &session(&projet, 1),
        &["bloqué", "1", "test rouge"],
    );
    lever_la_pause(&projet);

    let (question, texte) = attendre_question(&projet);
    assert_eq!(texte, "Livrer sans #1 (Export, bloqué : test rouge) ?");
    assert_eq!(question["ticket"], 2);
    let options = question["entree"]["questions"][0]["options"].clone();
    assert_eq!(options[0]["label"], "Ne pas livrer");
    assert_eq!(options[1]["label"], "Livrer quand même");
    pas_de_session(&projet, 2);
    assert_eq!(ordre(&projet, "prêt"), [2]);

    repondre(&projet, &question, &texte, "Ne pas livrer");
    assert_eq!(ordre(&projet, "prêt"), [2]);
    // Refuser met en pause ; levée, la question revient.
    lever_la_pause(&projet);
    attendre_question(&projet);
    // Retiré de « Prêt », le ticket n'a plus de question.
    agir(
        &projet,
        json!({"action": "deplacer", "id": 2, "statut": "à-trier"}),
    );
    attendre_que("question retirée", || {
        kanban(&projet)["questions"].is_null()
    });
    // Un constat à corriger avant de livrer manque aussi à la livraison.
    reussie(projet.kanban(&["rapport", &rapport_a_corriger(&projet)], ""));
    agir(
        &projet,
        json!({"action": "deplacer", "id": 2, "statut": "prêt"}),
    );
    let (question, texte) = attendre_question(&projet);
    assert!(
        texte.contains("#3 (Défaut R-01, constat à corriger avant livraison)"),
        "{texte}"
    );
    pas_de_session(&projet, 2);
    assert_eq!(ordre(&projet, "prêt"), [2]);
    repondre(&projet, &question, &texte, "Livrer quand même");
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:release");
}

#[test]
fn REQ013_AC5_sans_verdict_la_session_est_relancee_une_fois() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "tri");
    demande(&projet, "filtre");
    let premiere = session(&projet, 1);
    let identifiant = premiere.option("--session-id");
    premiere.finir(REUSSIE);

    let relance = session(&projet, 2);
    assert_eq!(relance.option("--resume"), identifiant);
    assert_eq!(
        relance.lire("entree"),
        "Cette session s'est terminée sans verdict sur le ticket. Reprends là où tu en étais, finis, puis donne le verdict avec kanban.sh, comme demandé."
    );
    relance.finir(REUSSIE);

    attendre_cause(&projet, 1, "session terminée sans verdict");
    assert_eq!(ticket(&projet, 1)["statut"], "en-cours");
    aucune_session(&projet, 3);
}

#[test]
fn REQ014_AC1_AC2_un_echec_met_en_pause_jusqu_a_continuer_ou_un_ticket_mis_dans_pret() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    agir(&projet, json!({"action": "creer", "texte": "idée"}));
    demande(&projet, "export");
    demande(&projet, "tri");
    let (statut, corps) = continuer(&projet);
    assert_eq!(
        (statut, &corps["erreur"]),
        (400, &json!("le kanban n'est pas en pause"))
    );

    verdict(
        &projet,
        &session(&projet, 1),
        &["bloqué", "2", "test rouge"],
    );
    attendre_statut(&projet, 2, "à-trier");
    assert_eq!(ordre(&projet, "à-trier"), [2, 1]);
    assert_eq!(ticket(&projet, 2)["cause"], "test rouge");
    pas_de_session(&projet, 2);
    assert_eq!(ordre(&projet, "prêt"), [3]);

    // « Continuer » n'est accepté qu'en pause ; alors le suivant démarre.
    lever_la_pause(&projet);
    let appel = session(&projet, 2);
    assert_eq!(appel.lire("entree"), "/factory:improve tri");
    demande(&projet, "filtre");
    verdict(&projet, &appel, &["bloqué", "3", "test rouge"]);
    attendre_statut(&projet, 3, "à-trier");
    // Un ticket mis dans « Prêt » avant l'échec ne lève pas la pause.
    aucune_session(&projet, 3);

    demande(&projet, "couleurs");
    assert_eq!(
        session(&projet, 3).lire("entree"),
        "/factory:improve filtre"
    );
}

#[test]
fn REQ014_AC1_un_ticket_qui_echoue_avant_sa_session_revient_dans_a_trier() {
    let projet = projet();
    // Sans plan, le périmètre « non-livré » d'une revue ne se résout pas.
    reussie(projet.kanban(&["soumettre", "revue"], ""));
    reussie(projet.kanban(&["soumettre", "prêt"], "tri"));
    let _kabiri = lancer(&projet, "0");

    attendre_statut(&projet, 1, "à-trier");
    let revue = ticket(&projet, 1);
    let cause = revue["cause"].as_str().expect("cause");
    assert!(cause.contains("pas de .kabiri/factory/plan.md"), "{cause}");
    assert!(revue["bloque"].is_string(), "{revue}");
    pas_de_session(&projet, 1);
    assert_eq!(ordre(&projet, "prêt"), [2]);

    lever_la_pause(&projet);
    assert_eq!(session(&projet, 1).lire("entree"), "/factory:improve tri");
}

#[test]
fn REQ014_AC3_une_session_coupee_laisse_le_ticket_en_cours_repris_en_premier() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    demande(&projet, "tri");
    let premiere = session(&projet, 1);
    let identifiant = premiere.option("--session-id");
    premiere.finir(r#"{"is_error": true, "result": "limite d'usage atteinte"}"#);

    attendre_cause(&projet, 1, "limite d'usage atteinte");
    assert_eq!(ticket(&projet, 1)["statut"], "en-cours");
    // Ni relance, ni ticket suivant.
    aucune_session(&projet, 2);

    lever_la_pause(&projet);
    let reprise = session(&projet, 2);
    assert_eq!(reprise.lire("entree"), "/factory:improve export");
    assert_ne!(reprise.option("--session-id"), identifiant);
    let consigne = reprise.option("--append-system-prompt");
    assert!(consigne.contains("s'est interrompue"), "{consigne}");
    assert_eq!(ticket(&projet, 1)["cause"], Value::Null);
}

#[test]
fn REQ014_AC4_le_ticket_interrompu_par_l_arret_est_repris_en_premier() {
    let projet = projet();
    let mut kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    demande(&projet, "tri");
    let identifiant = session(&projet, 1).option("--session-id");

    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    assert_eq!(ticket(&projet, 1)["statut"], "en-cours");
    assert_eq!(ticket(&projet, 1)["cause"], Value::Null);
    // Rangé devant : le ticket commencé passe quand même le premier.
    reussie(projet.kanban(&["soumettre", "prêt"], "filtre"));
    let _kabiri = lancer(&projet, "0");
    let reprise = session(&projet, 2);
    assert_eq!(reprise.lire("entree"), "/factory:improve export");
    assert_ne!(reprise.option("--session-id"), identifiant);
}

#[test]
fn REQ006_AC4_tickets_questions_et_rapports_passent_par_kabiri_sans_node() {
    let mut projet = projet();
    // Le dossier du cache peut contenir une espace.
    projet.cache.set_file_name(format!(
        "cache avec espace {}",
        projet
            .dossier
            .file_name()
            .and_then(|n| n.to_str())
            .expect("nom")
    ));
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "tri");
    let appel = session(&projet, 1);
    assert_eq!(appel.variable("KABIRI_PROGRAMME").as_deref(), Some(KABIRI));
    let conf: Value = serde_json::from_str(&appel.option("--mcp-config")).expect("JSON");
    assert_eq!(conf["mcpServers"]["kabiri"]["command"], KABIRI);

    // Un « node » qui note ses appels et échoue : aucun script du kanban ne doit le lancer.
    let faux = projet.cache.join("sans-node");
    fs::create_dir_all(&faux).expect("dossier");
    fs::write(
        faux.join("node"),
        "#!/bin/sh\ntouch \"$0.appele\"\nexit 1\n",
    )
    .expect("node");
    let executable = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    fs::set_permissions(faux.join("node"), executable).expect("droits");
    let environnement = appel.lire("environnement");
    let chemins = appel.variable("PATH").expect("PATH");
    let environnement = environnement.replace(
        &format!("PATH={chemins}\n"),
        &format!("PATH={}:{chemins}\n", faux.display()),
    );
    fs::write(appel.0.join("environnement"), environnement).expect("environnement");

    let ajoute = kanban_sh(&projet, &appel, &["ajouter", "filtre"]);
    assert_eq!(ajoute, "TICKET: #2 · demande · à-trier\n");
    let rendu = kanban_sh(&projet, &appel, &["rapport", &rapport_a_corriger(&projet)]);
    assert!(
        rendu.starts_with("RAPPORT: r.md · à corriger avant livraison\n"),
        "{rendu}"
    );
    verdict(&projet, &appel, &["fait", "1"]);
    attendre_statut(&projet, 1, "fait");
    assert!(!faux.join("node.appele").exists());

    // Dans la factory, seul le rendu des maquettes reste en Node.
    let factory = script(&appel);
    let factory = factory.ancestors().nth(2).expect("racine de la factory");
    let mut dossiers = vec![factory.to_path_buf()];
    let mut fautes = Vec::new();
    while let Some(dossier) = dossiers.pop() {
        for entree in fs::read_dir(dossier).expect("dossier") {
            let chemin = entree.expect("entrée").path();
            if chemin.is_dir() {
                dossiers.push(chemin);
                continue;
            }
            let nom = chemin.file_name().and_then(|n| n.to_str()).expect("nom");
            if nom.starts_with("rendre-maquette.") || nom == "projet.html" {
                continue;
            }
            let texte = fs::read_to_string(&chemin).expect("texte");
            let node = ["NODE ABSENT", "command -v node", "node \"", ".mjs"];
            if nom.ends_with(".mjs") || node.iter().any(|mot| texte.contains(mot)) {
                fautes.push(nom.to_string());
            }
        }
    }
    assert!(fautes.is_empty(), "{fautes:?}");
}
