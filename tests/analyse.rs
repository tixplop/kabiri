//! Les analyses des demandes, menées à côté du développement.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

use serde_json::{Value, json};

use commun::{
    Appel, CALME, CHOIX_MCP, PLAN_A_FAIRE, PLAN_FAIT, Projet, REUSSIE, Relais, agir, analyse,
    attendre_que, attente, continuer, demande, donnees, dossier_d_analyse, ecrire,
    evolution_inachevee, git, kanban, lancer, pret, projet_avec_analyses, reussie, session, suivi,
    texte, ticket, verdict, vit,
};

/// Une analyse réussie, avec son coût.
fn finir(appel: &Appel, rendu: &str) {
    let fin = json!({"is_error": false, "result": rendu, "total_cost_usd": 0.25});
    appel.finir(&fin.to_string());
}

/// Une session qui s'arrête sur cette erreur.
const ERREUR: &str = r#"{"is_error": true, "result": "limite d'usage atteinte"}"#;

fn statut(projet: &Projet, id: u64) -> String {
    ticket(projet, id)["statut"]
        .as_str()
        .expect("statut")
        .to_string()
}

fn etat(projet: &Projet, id: u64) -> Value {
    ticket(projet, id)["analyse"]["etat"].clone()
}

fn attendre_statut(projet: &Projet, id: u64, attendu: &str) {
    attendre_que(&format!("#{id} {attendu}"), || {
        statut(projet, id) == attendu
    });
}

fn attendre_etat(projet: &Projet, id: u64, attendu: &str) {
    attendre_que(&format!("#{id} analyse {attendu}"), || {
        etat(projet, id) == attendu
    });
}

fn colonne(projet: &Projet, statut: &str) -> Vec<u64> {
    let kanban = kanban(projet);
    let tickets = kanban["tickets"].as_array().expect("tickets");
    let colonne = tickets.iter().filter(|t| t["statut"] == statut);
    colonne.filter_map(|t| t["id"].as_u64()).collect()
}

fn fichier(projet: &Projet, id: u64) -> std::path::PathBuf {
    projet.memoire(&format!("analyses/{id}.md"))
}

/// Ni session de développement ni analyse de plus, après plusieurs relectures du kanban.
fn rien_de_plus(projet: &Projet, sessions: usize, analyses: usize) {
    sleep(CALME);
    commun::pas_de_session(projet, sessions + 1);
    let suivante = dossier_d_analyse(projet, analyses + 1);
    assert!(!suivante.exists(), "analyse {}", analyses + 1);
}

fn pause(projet: &Projet) -> Value {
    donnees(projet, "traitement")["pause"].clone()
}

#[test]
fn REQ013_AC1_REQ077_AC1_AC3_AC4_AC5_AC6_les_demandes_s_analysent_pendant_un_developpement() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "2");
    for texte in ["export", "tri", "filtre", "couleurs"] {
        demande(&projet, texte);
    }
    // Le délai : rien ne part tout de suite.
    sleep(Duration::from_millis(300));
    assert!(!dossier_d_analyse(&projet, 1).exists(), "sans délai");

    // La tête de « Prêt » seule entre dans « Analyse », sans rien en développement.
    let premiere = analyse(&projet, 1);
    assert!(premiere.lire("entree").ends_with("\nexport"));
    assert_eq!(statut(&projet, 1), "analyse");
    assert_eq!(etat(&projet, 1), "en-cours");
    assert_eq!(colonne(&projet, "prêt"), [2, 3, 4]);
    rien_de_plus(&projet, 0, 1);
    // La page lit le même état.
    let lus = donnees(&projet, "kanban")["tickets"].clone();
    let lu = lus.as_array().and_then(|t| t.iter().find(|t| t["id"] == 1));
    assert_eq!(lu.expect("ticket")["analyse"]["etat"], "en-cours");

    // Finie, elle est développée, et la suivante s'analyse en même temps.
    finir(&premiere, "Texte un");
    let developpement = session(&projet, 1);
    assert_eq!(developpement.lire("entree"), "/factory:improve export");
    let deuxieme = analyse(&projet, 2);
    assert!(deuxieme.lire("entree").ends_with("\ntri"));
    assert_ne!(
        deuxieme.option("--session-id"),
        premiere.option("--session-id")
    );
    assert_eq!(statut(&projet, 1), "en-cours");
    assert_eq!(
        ticket(&projet, 1)["analyse"],
        json!({"etat": "terminée", "cause": null, "cout": 0.25})
    );
    let ecrit = fs::read_to_string(fichier(&projet, 1)).expect("analyse");
    assert_eq!(ecrit, "Commit: aucun\n\nTexte un");
    assert_eq!(
        (statut(&projet, 2), etat(&projet, 2)),
        ("analyse".into(), json!("en-cours"))
    );
    rien_de_plus(&projet, 1, 2);

    // Développement libre : l'analyse pas finie n'est pas prise, ni « Prêt » sauté.
    verdict(&projet, &developpement, &["fait", "1"]);
    attendre_statut(&projet, 1, "fait");
    rien_de_plus(&projet, 1, 2);

    // Échouée, elle se développe aussitôt, et l'analyse suivante démarre.
    deuxieme.finir(ERREUR);
    let developpement = session(&projet, 2);
    assert_eq!(developpement.lire("entree"), "/factory:improve tri");
    assert_eq!(etat(&projet, 2), "échouée");
    finir(&analyse(&projet, 3), "Texte trois");
    // Sans attendre le développement : les analyses finies s'accumulent.
    finir(&analyse(&projet, 4), "Texte quatre");
    attendre_etat(&projet, 4, "terminée");
    assert_eq!(statut(&projet, 2), "en-cours");
    assert_eq!(colonne(&projet, "analyse"), [3, 4]);
    assert_eq!(etat(&projet, 3), "terminée");
    rien_de_plus(&projet, 2, 4);

    // De haut en bas.
    verdict(&projet, &developpement, &["fait", "2"]);
    assert_eq!(
        session(&projet, 3).lire("entree"),
        "/factory:improve filtre"
    );
}

#[test]
fn REQ077_AC2_une_livraison_attend_qu_analyse_et_developpement_soient_vides() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "tri");
    pret(&projet, json!({"type": "livraison"}));
    demande(&projet, "filtre");

    let premiere = analyse(&projet, 1);
    // Ni analysée, ni développée ; rien sous elle n'avance.
    rien_de_plus(&projet, 0, 1);
    assert_eq!(colonne(&projet, "prêt"), [2, 3]);

    finir(&premiere, "Texte");
    let developpement = session(&projet, 1);
    assert_eq!(developpement.lire("entree"), "/factory:improve tri");
    rien_de_plus(&projet, 1, 1);
    assert_eq!(colonne(&projet, "prêt"), [2, 3]);

    verdict(&projet, &developpement, &["fait", "1"]);
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:release");
    assert_eq!(statut(&projet, 2), "en-cours");
    assert_eq!(ticket(&projet, 2)["analyse"], Value::Null);
    // La demande placée dessous avance à son tour.
    assert!(analyse(&projet, 2).lire("entree").ends_with("\nfiltre"));
}

#[test]
fn REQ077_AC7_REQ078_AC6_une_analyse_qui_echoue_dit_pourquoi_sans_pause() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    for texte in ["export", "tri", "filtre", "couleurs", "police"] {
        demande(&projet, texte);
    }
    // Coupée : la session meurt sans rien rendre.
    let premiere = analyse(&projet, 1);
    for processus in premiere.processus() {
        let tue = Command::new("kill").args(["-9", &processus]).status();
        assert!(tue.expect("kill").success());
    }
    // Le ticket se développe comme les autres.
    assert_eq!(
        session(&projet, 1).lire("entree"),
        "/factory:improve export"
    );
    assert_eq!(
        ticket(&projet, 1)["analyse"],
        json!({"etat": "échouée", "cause": "La session s'est coupée", "cout": null})
    );
    assert!(!fichier(&projet, 1).exists());

    analyse(&projet, 2).finir(r#"{"is_error": false, "result": " \n", "total_cost_usd": 0.5}"#);
    analyse(&projet, 3).finir(ERREUR);
    let quatrieme = analyse(&projet, 4);
    fs::create_dir_all(fichier(&projet, 4)).expect("dossier à la place du fichier");
    finir(&quatrieme, "Texte");
    analyse(&projet, 5);

    let echec = |cause: &str, cout: Value| json!({"etat": "échouée", "cause": cause, "cout": cout});
    let attendus = [
        (2, echec("La session s'est terminée sans texte", json!(0.5))),
        (3, echec("limite d'usage atteinte", Value::Null)),
    ];
    for (id, attendu) in attendus {
        assert_eq!(ticket(&projet, id)["analyse"], attendu, "#{id}");
        assert!(!fichier(&projet, id).exists(), "#{id}");
    }
    let quatrieme = ticket(&projet, 4)["analyse"].clone();
    assert_eq!(quatrieme["etat"], "échouée");
    assert_eq!(quatrieme["cout"], 0.25);
    let cause = quatrieme["cause"].as_str().expect("cause");
    let debut = "Le texte n'a pas pu être enregistré : ";
    assert!(
        cause.starts_with(debut) && cause.len() > debut.len(),
        "{cause}"
    );
    assert!(!fichier(&projet, 4).is_file());
    // Chacun reste à sa place, sans pause.
    assert_eq!(colonne(&projet, "analyse"), [2, 3, 4, 5]);
    assert_eq!(pause(&projet), Value::Null);
}

/// La question posée par la session de ce relais, telle que le kanban la garde.
fn question(projet: &Projet, champ: &str, id: u64) -> Value {
    let mut trouvee = Value::Null;
    attendre_que(&format!("question {champ} {id}"), || {
        let questions = kanban(projet)["questions"].clone();
        let toutes = questions.as_array().cloned().unwrap_or_default();
        trouvee = toutes
            .into_iter()
            .find(|q| q[champ] == id)
            .unwrap_or_default();
        !trouvee.is_null()
    });
    trouvee
}

fn repondre(projet: &Projet, question: &Value, texte: &str, reponse: &str) {
    agir(
        projet,
        json!({"action": "repondre", "question": question["id"], "reponses": {texte: reponse}}),
    );
}

fn poser(relais: &mut Relais, texte: &str) {
    let entree = json!({"questions": [{"question": texte}]});
    relais.appeler(1, "AskUserQuestion", entree);
}

fn tete(projet: &Projet) -> String {
    let mut commande = Command::new("git");
    commande
        .args(["rev-parse", "HEAD"])
        .current_dir(&projet.dossier);
    reussie(commande.output().expect("git")).trim().to_string()
}

#[test]
fn REQ077_AC8_REQ078_AC4_AC5_AC6_l_analyse_tourne_a_cote_du_ticket_en_developpement() {
    let projet = projet_avec_analyses();
    git(&projet, &["init", "--quiet"]);
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", "socle"],
    );
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    finir(&analyse(&projet, 1), "Texte un");
    let developpement = session(&projet, 1);

    // Son plan inachevé et ses fichiers non commités n'empêchent rien.
    ecrire(&projet, ".kabiri/factory/plan.md", PLAN_A_FAIRE);
    ecrire(&projet, ".kabiri/factory/spec.md", "spec");
    ecrire(&projet, ".kabiri/factory/design.md", "design");
    ecrire(&projet, "main.rs", "fn main() {}\n");
    let depart = tete(&projet);
    let intacts = || {
        let lus = [
            "main.rs",
            ".kabiri/factory/plan.md",
            ".kabiri/factory/spec.md",
            ".kabiri/factory/design.md",
            ".kabiri/factory/suivis/suivi.json",
        ]
        .map(|nom| fs::read_to_string(projet.dossier.join(nom)).expect("fichier"));
        (lus, ticket(&projet, 1), suivi(&projet))
    };
    let avant = intacts();
    demande(&projet, "tri");
    let analyse_tri = analyse(&projet, 2);
    // Le commit du départ, pas celui de la fin.
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", "entre-temps"],
    );

    let mut du_ticket = Relais::de_la_session(&projet, &developpement);
    let mut de_l_analyse = Relais::de_la_session(&projet, &analyse_tri);
    poser(&mut du_ticket, "Quel format ?");
    let question_du_ticket = question(&projet, "ticket", 1);
    poser(&mut de_l_analyse, "Quel ordre ?");
    let question_d_analyse = question(&projet, "analyse", 2);
    repondre(&projet, &question_d_analyse, "Quel ordre ?", "Croissant");
    assert_eq!(
        de_l_analyse.decision(1)["updatedInput"]["answers"],
        json!({"Quel ordre ?": "Croissant"})
    );
    // Celle du ticket attend toujours sa propre réponse.
    assert_eq!(
        kanban(&projet)["questions"][0]["id"],
        question_du_ticket["id"]
    );
    repondre(&projet, &question_du_ticket, "Quel format ?", "CSV");
    assert_eq!(
        du_ticket.decision(1)["updatedInput"]["answers"],
        json!({"Quel format ?": "CSV"})
    );

    let rendu = "## Voie\n\nDirecte.\n";
    finir(&analyse_tri, rendu);
    attendre_etat(&projet, 2, "terminée");
    let ecrit = fs::read_to_string(fichier(&projet, 2)).expect("analyse");
    assert_eq!(ecrit, format!("Commit: {depart}\n\n{rendu}"));
    assert_eq!(intacts(), avant);
}

#[test]
fn REQ015_AC1_REQ077_AC9_sans_ticket_en_developpement_ce_qui_retient_les_tickets_retient_l_analyse()
{
    let projet = projet_avec_analyses();
    git(&projet, &["init", "--quiet"]);
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", "socle"],
    );
    ecrire(&projet, ".kabiri/factory/plan.md", PLAN_FAIT);
    let hors_kanban = |commande: &str, statut: &str| {
        let texte =
            json!({"commande": commande, "statut": statut, "debut": "2026-01-02T10:00:00Z"});
        ecrire(
            &projet,
            ".kabiri/factory/suivis/suivi.json",
            &texte.to_string(),
        );
    };
    hors_kanban("ideate", "en-attente");
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");

    let retenue = |genre: &str| {
        attendre_que(genre, || attente(&projet)["genre"] == genre);
        assert!(!dossier_d_analyse(&projet, 1).exists(), "{genre}");
        assert_eq!(statut(&projet, 1), "prêt");
        assert_eq!(pause(&projet), Value::Null);
    };
    retenue("atelier");
    // Plusieurs relectures du kanban : la retenue dure.
    rien_de_plus(&projet, 0, 0);
    hors_kanban("build", "en-cours");
    retenue("construction");
    hors_kanban("release", "en-cours");
    retenue("commande");
    ecrire(&projet, CHOIX_MCP, "{");
    retenue("mcp");
    let note = projet.memoire("factory/suivis/construction");
    fs::write(&note, "\ncoupée").expect("note");
    hors_kanban("release", "terminé");
    fs::remove_file(projet.dossier.join(CHOIX_MCP)).expect("choix");
    retenue("interrompue");
    // Le plan a une tâche à faire avant que la note disparaisse.
    evolution_inachevee(&projet);
    fs::remove_file(note).expect("note");
    retenue("evolution");
    ecrire(&projet, "neuf.txt", "neuf");
    ecrire(&projet, ".kabiri/factory/plan.md", PLAN_FAIT);
    retenue("fichiers");

    fs::remove_file(projet.dossier.join("neuf.txt")).expect("fichier");
    assert!(analyse(&projet, 1).lire("entree").ends_with("\nexport"));
}

#[test]
fn REQ015_AC1_REQ077_AC9_AC10_un_atelier_commence_pendant_une_analyse_et_retient_la_suivante() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    demande(&projet, "tri");
    let en_cours = analyse(&projet, 1);

    agir(
        &projet,
        json!({"action": "commencer-atelier", "idee": "carnet"}),
    );
    let atelier = session(&projet, 1);
    assert!(atelier.lire("entree").starts_with("/factory:ideate"));
    // L'analyse continue pendant l'atelier, et garde son résultat.
    assert!(en_cours.processus().iter().all(|p| vit(p)));
    finir(&en_cours, "Texte");
    attendre_etat(&projet, 1, "terminée");
    // Ni analyse ni développement de plus ; la page dit pourquoi.
    assert_eq!(attente(&projet), json!({"genre": "atelier"}));
    rien_de_plus(&projet, 1, 1);
    assert_eq!(colonne(&projet, "analyse"), [1]);
    assert_eq!(colonne(&projet, "prêt"), [2]);
}

#[test]
fn REQ077_AC11_en_pause_aucune_analyse_ne_demarre() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    for texte in ["export", "tri", "filtre"] {
        demande(&projet, texte);
    }
    finir(&analyse(&projet, 1), "Texte");
    let developpement = session(&projet, 1);
    let en_cours = analyse(&projet, 2);
    reussie(projet.kanban(&["bloqué", "1", "test rouge"], ""));
    developpement.finir(REUSSIE);
    attendre_que("pause", || pause(&projet).is_object());

    // Celle en cours finit, et son résultat est gardé.
    finir(&en_cours, "Texte deux");
    attendre_etat(&projet, 2, "terminée");
    assert!(fichier(&projet, 2).is_file());
    rien_de_plus(&projet, 1, 2);
    assert_eq!(colonne(&projet, "prêt"), [3]);

    assert_eq!(continuer(&projet).0, 200);
    assert!(analyse(&projet, 3).lire("entree").ends_with("\nfiltre"));
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:improve tri");
}

#[test]
fn REQ077_AC12_REQ078_AC6_une_analyse_coupee_recommence_avant_toute_autre() {
    let projet = projet_avec_analyses();
    let mut kabiri = lancer(&projet, "0");
    for texte in ["export", "tri", "filtre", "couleurs", "police"] {
        demande(&projet, texte);
    }
    finir(&analyse(&projet, 1), "Texte un");
    session(&projet, 1);
    analyse(&projet, 2).finir(ERREUR);
    finir(&analyse(&projet, 3), "Texte trois");
    let coupee = analyse(&projet, 4);
    let ancienne = coupee.option("--session-id");
    assert_eq!(etat(&projet, 4), "en-cours");

    // Arrêt normal. Des choix de MCP illisibles retiennent ensuite toute session.
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    assert!(!fichier(&projet, 4).exists(), "une analyse arrêtée");
    ecrire(&projet, CHOIX_MCP, "{");
    let mut kabiri = lancer(&projet, "0");
    // Dès l'adresse annoncée, il ne se dit plus en cours.
    assert_eq!(etat(&projet, 4), "interrompue");
    rien_de_plus(&projet, 1, 4);
    let gardees = [(2, "échouée"), (3, "terminée")];
    for (id, attendu) in gardees {
        assert_eq!(etat(&projet, id), attendu, "#{id}");
    }

    fs::remove_file(projet.dossier.join(CHOIX_MCP)).expect("choix");
    // Avant « police », et dans une session neuve.
    let reprise = analyse(&projet, 5);
    assert!(reprise.lire("entree").ends_with("\ncouleurs"));
    assert_ne!(reprise.option("--session-id"), ancienne);
    assert_eq!(etat(&projet, 4), "en-cours");
    assert_eq!(colonne(&projet, "prêt"), [5]);
    let processus = reprise.processus();
    session(&projet, 2);

    // Arrêt brutal : la session restée est arrêtée avant la nouvelle.
    kabiri.arreter_par("KILL");
    assert!(processus.iter().all(|p| vit(p)), "{processus:?}");
    let _kabiri = lancer(&projet, "0");
    let reprise = analyse(&projet, 6);
    assert!(!processus.iter().any(|p| vit(p)), "{processus:?}");
    assert!(reprise.lire("entree").ends_with("\ncouleurs"));
    assert_eq!(etat(&projet, 2), "échouée");
    assert_eq!(etat(&projet, 3), "terminée");
}

#[test]
fn REQ077_AC13_un_ticket_remis_dans_pret_est_analyse_de_nouveau() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    finir(&analyse(&projet, 1), "Ancien texte");
    let developpement = session(&projet, 1);
    reussie(projet.kanban(&["bloqué", "1", "test rouge"], ""));
    developpement.finir(REUSSIE);
    // La pause posée, un ticket mis ensuite dans « Prêt » la lève.
    attendre_que("pause", || pause(&projet).is_object());
    assert!(fichier(&projet, 1).is_file(), "{}", texte(&projet));

    agir(
        &projet,
        json!({"action": "deplacer", "id": 1, "statut": "prêt"}),
    );
    let nouvelle = analyse(&projet, 2);
    assert_eq!(etat(&projet, 1), "en-cours");
    assert!(
        !fichier(&projet, 1).exists(),
        "l'ancienne est effacée au départ"
    );
    finir(&nouvelle, "Nouveau texte");
    session(&projet, 2);
    let ecrit = fs::read_to_string(fichier(&projet, 1)).expect("analyse");
    assert_eq!(ecrit, "Commit: aucun\n\nNouveau texte");
}

#[test]
fn REQ014_AC1_un_ticket_analyse_qui_echoue_avant_sa_session_revient_dans_a_trier() {
    let projet = projet_avec_analyses();
    git(&projet, &["init", "--quiet"]);
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", "socle"],
    );
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    let premiere = analyse(&projet, 1);
    // Git ne peut plus dire ce qui retient les tickets.
    ecrire(&projet, ".git/index", "abîmé");
    finir(&premiere, "Texte");

    attendre_statut(&projet, 1, "à-trier");
    let renvoye = ticket(&projet, 1);
    assert!(renvoye["cause"].is_string(), "{renvoye}");
    assert_eq!(renvoye["analyse"]["etat"], "terminée");
    // Git réparé, la page relit le traitement.
    fs::remove_file(projet.dossier.join(".git/index")).expect("index");
    assert_eq!(pause(&projet)["genre"], "echec");
    commun::pas_de_session(&projet, 1);
}
