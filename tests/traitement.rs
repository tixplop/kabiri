//! Le traitement automatique de « Prêt » : sessions, verdicts, pause et reprise.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::thread::sleep;
use std::time::Duration;

use serde_json::{Value, json};

use commun::{
    Projet, RETOUR_LOINTAIN, REUSSIE, Relais, agir, attendre_que, attendre_statut, aucune_session,
    avec_une_commande, continuer, demande, donnees, dossier_de_session, ecrire_limite, git, kanban,
    kanban_sh, lancer, lancer_et, lever_la_pause, page, pas_de_session, pause, pret, projet, refus,
    retour_dans, reussie, revue, script, session, suivi, texte, ticket, un_seul_developpement,
    verdict, vit,
};

const KABIRI: &str = env!("CARGO_BIN_EXE_kabiri");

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

    verdict(&premiere, &["fait", "1"]);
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
            kanban_sh(&appel, &["rapport", chemin]);
        }
        verdict(&appel, &["fait", &id.to_string()]);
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
    verdict(&session(&projet, 1), &["bloqué", "1", "test rouge"]);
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
    un_seul_developpement(&projet);
    let _kabiri = lancer(&projet, "0");
    agir(&projet, json!({"action": "creer", "texte": "idée"}));
    demande(&projet, "export");
    demande(&projet, "tri");
    let (statut, corps) = continuer(&projet);
    assert_eq!(
        (statut, &corps["erreur"]),
        (400, &json!("le kanban n'est pas en pause"))
    );

    let premiere = session(&projet, 1);
    attendre_statut(&projet, 3, "analyse");
    verdict(&premiere, &["bloqué", "2", "test rouge"]);
    attendre_statut(&projet, 2, "à-trier");
    assert_eq!(ordre(&projet, "à-trier"), [2, 1]);
    assert_eq!(ticket(&projet, 2)["cause"], "test rouge");
    pas_de_session(&projet, 2);
    assert_eq!(ordre(&projet, "analyse"), [3]);

    // « Continuer » n'est accepté qu'en pause ; alors le suivant démarre.
    lever_la_pause(&projet);
    let appel = session(&projet, 2);
    assert_eq!(appel.lire("entree"), "/factory:improve tri");
    demande(&projet, "filtre");
    verdict(&appel, &["bloqué", "3", "test rouge"]);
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

/// La marge après l'heure de retour, réduite à une milliseconde.
const SANS_MARGE: &[(&str, &str)] = &[("KABIRI_MARGE_DE_REPRISE", "1")];

/// La pause d'une limite de 5 h sur ce ticket.
fn pause_de_limite(id: u64, fin: &str) -> Value {
    json!({"ticket": id, "genre": "limite", "cause": "Limite de 5 h atteinte", "fin": fin})
}

fn attendre_la_limite(projet: &Projet) {
    attendre_que("limite", || pause(projet)["genre"] == "limite");
}

/// Attend que l'heure de retour soit passée, et le temps qu'un départ se ferait.
fn passer_le_retour(projet: &Projet, retour: i64, rang: usize) {
    attendre_que("l'heure de retour", || {
        time::OffsetDateTime::now_utc().unix_timestamp() > retour
    });
    aucune_session(projet, rang);
}

#[test]
fn REQ014_AC3_AC21_AC22_AC23_a_l_heure_de_retour_le_ticket_est_repris_seul() {
    let projet = projet();
    let _kabiri = lancer_et(&projet, "0", SANS_MARGE);
    demande(&projet, "export");
    demande(&projet, "tri");
    let premiere = session(&projet, 1);
    let mut identifiants = vec![premiere.option("--session-id")];

    // Deux fois de suite : la limite tient encore au retour.
    let mut appel = premiere;
    for rang in [2, 3] {
        let (retour, fin) = retour_dans(3);
        ecrire_limite(&projet, &appel, retour);
        attendre_la_limite(&projet);
        assert_eq!(
            donnees(&projet, "traitement")["pauses"],
            json!([pause_de_limite(1, &fin)])
        );
        assert_eq!(ticket(&projet, 1)["statut"], "en-cours");
        assert_eq!(ticket(&projet, 1)["cause"], "Limite de 5 h atteinte");
        pas_de_session(&projet, rang);

        appel = session(&projet, rang);
        let heure = time::OffsetDateTime::now_utc().unix_timestamp();
        assert!(heure >= retour, "repris avant l'heure");
        assert_eq!(appel.lire("entree"), "/factory:improve export");
        let identifiant = appel.option("--session-id");
        assert!(!identifiants.contains(&identifiant), "session neuve");
        identifiants.push(identifiant);
        assert_eq!(ticket(&projet, 1)["cause"], Value::Null);
        assert_eq!(donnees(&projet, "traitement")["pauses"], json!([]));
    }
    // Une seule fois : ni un autre départ, ni le ticket suivant.
    aucune_session(&projet, 4);
    verdict(&appel, &["fait", "1"]);
    assert_eq!(session(&projet, 4).lire("entree"), "/factory:improve tri");
}

#[test]
fn REQ014_AC24_continuer_reprend_tout_de_suite_et_l_arret_annule_la_reprise() {
    let projet = projet();
    let _kabiri = lancer_et(&projet, "0", SANS_MARGE);
    demande(&projet, "export");
    demande(&projet, "tri");
    ecrire_limite(&projet, &session(&projet, 1), RETOUR_LOINTAIN);
    attendre_la_limite(&projet);
    assert_eq!(continuer(&projet).0, 200);
    let reprise = session(&projet, 2);
    assert_eq!(reprise.lire("entree"), "/factory:improve export");

    let (retour, _) = retour_dans(3);
    ecrire_limite(&projet, &reprise, retour);
    attendre_la_limite(&projet);
    // Mis dans « Prêt » pendant l'attente.
    demande(&projet, "filtre");
    assert_eq!(arreter_le_ticket(&projet, 1).0, 200);
    let arret = json!([{"ticket": 1, "genre": "demande", "cause": "arrêté à ta demande"}]);
    assert_eq!(donnees(&projet, "traitement")["pauses"], arret);

    passer_le_retour(&projet, retour, 3);
    assert_eq!(donnees(&projet, "traitement")["pauses"], arret);
    assert_eq!(ticket(&projet, 1)["statut"], "à-trier");
    assert_eq!(ticket(&projet, 3)["statut"], "prêt");
}

#[test]
fn REQ014_AC27_une_heure_deja_passee_donne_la_pause_d_une_session_coupee() {
    let projet = projet();
    let _kabiri = lancer_et(&projet, "0", SANS_MARGE);
    demande(&projet, "export");
    demande(&projet, "tri");
    let premiere = session(&projet, 1);
    let processus = avec_une_commande(&premiere);
    ecrire_limite(&projet, &premiere, 1_000);

    attendre_que("coupure", || pause(&projet)["genre"] == "coupure");
    assert_eq!(
        donnees(&projet, "traitement")["pauses"],
        json!([{"ticket": 1, "genre": "coupure", "cause": "limite de 5 h atteinte"}])
    );
    assert!(!processus.iter().any(|p| vit(p)), "{processus:?}");
    assert_eq!(ticket(&projet, 1)["statut"], "en-cours");
    assert_eq!(ticket(&projet, 1)["cause"], "Limite de 5 h atteinte");
    // Sans reprise automatique.
    aucune_session(&projet, 2);
    assert_eq!(pause(&projet)["genre"], "coupure");
    lever_la_pause(&projet);
    assert_eq!(
        session(&projet, 2).lire("entree"),
        "/factory:improve export"
    );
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
fn REQ001_AC8_REQ100_AC1_la_session_restee_apres_un_arret_brutal_est_arretee_avant_la_suivante() {
    let projet = projet();
    // Lancé depuis la session d'un autre Kabiri : la sienne a son propre identifiant.
    let mut kabiri = lancer_et(&projet, "0", &[("KABIRI_COMMANDE", "exterieur")]);
    demande(&projet, "export");
    let premiere = session(&projet, 1);
    let identifiant = premiere.option("--session-id");
    assert_eq!(
        premiere.variable("KABIRI_COMMANDE"),
        Some(identifiant.clone())
    );
    let processus = avec_une_commande(&premiere);
    let note = projet.memoire("session-1");
    let ecrite = fs::read_to_string(&note).expect("note de la session");
    assert_eq!(ecrite, format!("{} {identifiant}\n", processus[0]));
    let droits = fs::metadata(&note).expect("note").permissions().mode();
    assert_eq!(droits & 0o777, 0o600);

    kabiri.arreter_par("KILL");
    assert!(processus.iter().all(|p| vit(p)), "{processus:?}");
    let _kabiri = lancer(&projet, "0");
    let reprise = session(&projet, 2);
    assert!(!processus.iter().any(|p| vit(p)), "{processus:?}");
    assert_eq!(reprise.lire("entree"), "/factory:improve export");
    // Une seule session, là où est son travail.
    assert_eq!(reprise.lire("courant"), premiere.lire("courant"));
    aucune_session(&projet, 3);

    verdict(&reprise, &["fait", "1"]);
    attendre_que("note effacée", || !note.exists());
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

    let ajoute = kanban_sh(&appel, &["ajouter", "filtre"]);
    assert_eq!(ajoute, "TICKET: #2 · demande · à-trier\n");
    let rendu = kanban_sh(&appel, &["rapport", &rapport_a_corriger(&projet)]);
    assert!(
        rendu.starts_with("RAPPORT: r.md · à corriger avant livraison\n"),
        "{rendu}"
    );
    verdict(&appel, &["fait", "1"]);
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
            if nom.starts_with("rendre-maquette.") {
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

/// Un plan avec une tâche faite, une à faire, et un « à-faire » hors de toute tâche.
const PLAN: &str = "Produit: demo\n\n### T-001 — socle\nStatut: fait\n\n### T-002 — reste\nStatut: à-faire\nREQ: REQ-001\n\n## Notes\nStatut: à-faire\n";

fn arreter_le_ticket(projet: &Projet, id: u64) -> (u16, Value) {
    let action = json!({"action": "arreter-le-ticket", "id": id});
    page(projet, &action.to_string())
}

/// Arrête ce ticket en cours et contrôle tout ce que l'arrêt laisse derrière lui.
fn arreter_et_verifier(projet: &Projet, id: u64, a_trier: &[u64]) {
    let (statut, corps) = arreter_le_ticket(projet, id);
    assert_eq!(statut, 200, "{corps}");
    let arret = json!({"ticket": id, "genre": "demande", "cause": "arrêté à ta demande"});
    assert_eq!(corps["ticket"], id);
    assert_eq!(corps["kanban"], kanban(projet));
    assert_eq!(
        corps["traitement"],
        json!({"pauses": [arret], "attente": null, "sessions": []})
    );
    assert_eq!(donnees(projet, "traitement"), corps["traitement"]);
    assert_eq!(kanban(projet)["questions"][0], Value::Null);
    let suivi = suivi(projet);
    assert_eq!(
        (&suivi["commande"], &suivi["statut"]),
        (&json!("improve"), &json!("arrêté"))
    );
    assert_eq!(ordre(projet, "à-trier"), a_trier);
    assert_eq!(ordre(projet, "en-cours"), [0_u64; 0]);
    assert_eq!(ticket(projet, id)["cause"], "arrêté à ta demande");
    let plan = fs::read_to_string(projet.memoire("factory/plan.md")).expect("plan");
    let abandonnee = format!("Statut: bloquée\nCause: ticket #{id} arrêté à ta demande\nREQ");
    assert_eq!(plan, PLAN.replacen("Statut: à-faire\nREQ", &abandonnee, 1));
}

#[test]
fn REQ014_AC6_AC8_AC9_un_ticket_arrete_revient_dans_a_trier_et_ne_repart_pas() {
    let projet = projet();
    let mut kabiri = lancer(&projet, "0");
    agir(&projet, json!({"action": "creer", "texte": "idée"}));
    demande(&projet, "export");
    demande(&projet, "tri");
    let appel = session(&projet, 1);
    let processus = appel.processus();
    // Écrit pendant la session, comme elle le fait.
    fs::write(projet.memoire("factory/plan.md"), PLAN).expect("plan");
    // Le suivant, une demande, est analysé pendant ce temps.
    attendre_statut(&projet, 3, "analyse");
    let mut relais = Relais::de_la_session(&appel);
    let question = json!({"questions": [{"question": "Quel format ?"}]});
    relais.appeler(1, "AskUserQuestion", question);
    attendre_question(&projet);

    arreter_et_verifier(&projet, 2, &[2, 1]);
    assert!(!processus.iter().any(|p| vit(p)), "{processus:?}");
    // Ni relance, ni ticket suivant.
    aucune_session(&projet, 2);
    assert_eq!(ordre(&projet, "analyse"), [3]);

    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    let _kabiri = lancer(&projet, "0");
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:improve tri");
    assert_eq!(ticket(&projet, 2)["statut"], "à-trier");
}

#[test]
fn REQ014_AC7_AC8_un_ticket_a_la_session_coupee_s_arrete_de_meme() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    demande(&projet, "tri");
    let premiere = session(&projet, 1);
    fs::write(projet.memoire("factory/plan.md"), PLAN).expect("plan");
    premiere.finir(r#"{"is_error": true, "result": "limite d'usage atteinte"}"#);
    attendre_que("coupure", || pause(&projet)["genre"] == "coupure");

    arreter_et_verifier(&projet, 1, &[1]);
    aucune_session(&projet, 2);

    lever_la_pause(&projet);
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:improve tri");
    // Un ticket mis dans « Prêt » lève aussi la pause d'un arrêt.
    assert_eq!(arreter_le_ticket(&projet, 2).0, 200);
    demande(&projet, "filtre");
    assert_eq!(
        session(&projet, 3).lire("entree"),
        "/factory:improve filtre"
    );
}

#[test]
fn REQ014_AC10_un_ticket_qui_n_est_plus_en_cours_refuse_l_arret() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    let refuser = |id: u64| {
        let avant = (texte(&projet), pause(&projet));
        let message = format!(
            "Le ticket #{id} n'est plus en cours : rien n'a changé. Ferme ce panneau pour voir où il en est."
        );
        refus(arreter_le_ticket(&projet, id), &message);
        assert_eq!((texte(&projet), pause(&projet)), avant);
    };
    demande(&projet, "export");
    verdict(&session(&projet, 1), &["fait", "1"]);
    attendre_statut(&projet, 1, "fait");
    refuser(1);

    demande(&projet, "tri");
    verdict(&session(&projet, 2), &["bloqué", "2", "test rouge"]);
    attendre_que("pause", || pause(&projet)["genre"] == "echec");
    refuser(2);
    // Un numéro inconnu n'est pas en cours non plus.
    refuser(9);
}
