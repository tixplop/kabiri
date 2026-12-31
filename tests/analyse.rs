//! Les analyses des demandes, menées à côté du développement, et le départ sans analyse.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use commun::{
    Appel, CALME, CHOIX_MCP, Connexion, MINUTE_DE_VEILLE, PLAN_A_FAIRE, PLAN_FAIT, Projet, REUSSIE,
    Relais, TOUR_FINI, accepter_les_recommandations, agir, analyse, attendre_que, attente,
    avec_du_code, continuer, courant, demande, depot, donnees, dossier_d_analyse, ecrire,
    ecrire_erreur, ecrire_fin_de_tour, ecrire_limite, ecrire_message, evolution_inachevee, git,
    kanban, lancer, lancer_et, lancer_surveille, lire_exige_la_connexion, page, pause, pret,
    projet_avec_analyses, refus, reussie, revue, session, texte, ticket, un_seul_developpement,
    verdict, vit,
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

/// La liste de dépendances d'un ticket, ou rien si elle n'est pas établie.
fn liste(projet: &Projet, id: u64) -> Value {
    ticket(projet, id)["depend_de"].clone()
}

/// L'entrée d'une analyse : les demandes qui la précèdent, puis la sienne.
fn entree(precedentes: &[(u64, &str, &str)], texte: &str) -> String {
    let mut entree = String::new();
    if !precedentes.is_empty() {
        entree.push_str("Demandes pas encore faites, pour juger les dépendances :\n\n");
        for (id, titre, texte) in precedentes {
            entree.push_str(&format!("#{id} — {titre}\n{texte}\n\n"));
        }
    }
    entree + "Demande à analyser, écrite dans un ticket de Kabiri :\n" + texte
}

/// Écrit à la main ce champ d'un ticket dans `kanban.json`.
fn noter(projet: &Projet, id: u64, champ: &str, valeur: Value) {
    let mut ecrit = kanban(projet);
    let tickets = ecrit["tickets"].as_array_mut().expect("tickets");
    let ticket = tickets.iter_mut().find(|t| t["id"] == id);
    ticket.expect("ticket")[champ] = valeur;
    let chemin = ".kabiri/factory/suivis/kanban.json";
    ecrire(projet, chemin, &ecrit.to_string());
}

/// Des demandes dans ces colonnes avant le lancement, #1 en tête, avec des listes de
/// dépendances écrites à la main, sans passer par leurs analyses.
fn demandes_qui_dependent(tickets: &[(&str, &str)], listes: &[(u64, &[u64])]) -> Projet {
    let projet = projet_avec_analyses();
    for (colonne, texte) in tickets {
        reussie(projet.kanban(&["soumettre", colonne], texte));
    }
    for &(id, liste) in listes {
        noter(&projet, id, "depend_de", json!(liste));
    }
    projet
}

/// Ni session de développement ni analyse de plus, après plusieurs relectures du kanban.
fn rien_de_plus(projet: &Projet, sessions: usize, analyses: usize) {
    sleep(CALME);
    commun::pas_de_session(projet, sessions + 1);
    let suivante = dossier_d_analyse(projet, analyses + 1);
    assert!(!suivante.exists(), "analyse {}", analyses + 1);
}

/// #1 est développé sans analyse : les demandes suivantes s'analysent.
fn occuper_le_developpement(projet: &Projet) -> Appel {
    demande(projet, "accueil");
    session(projet, 1)
}

#[test]
fn REQ013_AC1_REQ077_AC1_AC3_AC4_AC5_AC6_AC19_AC20_AC21_la_premiere_part_sans_analyse_les_autres_s_analysent()
 {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "2");
    for texte in ["export", "tri", "filtre", "couleurs"] {
        demande(&projet, texte);
    }
    // Le délai : rien ne part tout de suite.
    sleep(Duration::from_millis(300));
    commun::pas_de_session(&projet, 1);
    assert!(!dossier_d_analyse(&projet, 1).exists(), "sans délai");

    // Rien en développement : la tête de « Prêt » est développée, sans analyse.
    let developpement = session(&projet, 1);
    assert_eq!(developpement.lire("entree"), "/factory:improve export");
    // La suivante, seule, s'analyse pendant ce temps.
    let premiere = analyse(&projet, 1);
    assert!(premiere.lire("entree").ends_with("\ntri"));
    assert_eq!(statut(&projet, 1), "en-cours");
    assert_eq!(ticket(&projet, 1)["analyse"], Value::Null);
    assert_eq!(statut(&projet, 2), "analyse");
    assert_eq!(etat(&projet, 2), "en-cours");
    assert_eq!(colonne(&projet, "prêt"), [3, 4]);
    // La page lit le même état.
    let lus = donnees(&projet, "kanban")["tickets"].clone();
    let lu = lus.as_array().and_then(|t| t.iter().find(|t| t["id"] == 2));
    assert_eq!(lu.expect("ticket")["analyse"]["etat"], "en-cours");

    // Développement fini : l'analyse va à son terme, et rien ne part directement de « Prêt ».
    verdict(&developpement, &["fait", "1"]);
    attendre_statut(&projet, 1, "fait");
    rien_de_plus(&projet, 1, 1);
    assert!(premiere.processus().iter().all(|p| vit(p)));
    assert_eq!(colonne(&projet, "prêt"), [3, 4]);

    // Finie, elle est développée, et la suivante s'analyse en même temps.
    finir(&premiere, "Texte deux");
    let developpement = session(&projet, 2);
    assert_eq!(developpement.lire("entree"), "/factory:improve tri");
    let deuxieme = analyse(&projet, 2);
    assert!(deuxieme.lire("entree").ends_with("\nfiltre"));
    assert_ne!(
        deuxieme.option("--session-id"),
        premiere.option("--session-id")
    );
    assert_eq!(statut(&projet, 2), "en-cours");
    assert_eq!(
        ticket(&projet, 2)["analyse"],
        json!({"etat": "terminée", "cause": null, "cout": 0.25})
    );
    let ecrit = fs::read_to_string(fichier(&projet, 2)).expect("analyse");
    assert_eq!(ecrit, "Commit: aucun\n\nTexte deux");
    rien_de_plus(&projet, 2, 2);

    // Échouée ou réussie, la suivante démarre sans attendre le développement : elles s'accumulent.
    deuxieme.finir(ERREUR);
    finir(&analyse(&projet, 3), "Texte quatre");
    attendre_etat(&projet, 4, "terminée");
    assert_eq!(statut(&projet, 2), "en-cours");
    assert_eq!(colonne(&projet, "analyse"), [3, 4]);
    assert_eq!(etat(&projet, 3), "échouée");
    rien_de_plus(&projet, 2, 3);

    // De haut en bas, l'échouée comprise.
    verdict(&developpement, &["fait", "2"]);
    assert_eq!(
        session(&projet, 3).lire("entree"),
        "/factory:improve filtre"
    );
    assert_eq!(colonne(&projet, "analyse"), [4]);
}

#[test]
fn REQ077_AC2_une_livraison_attend_qu_analyse_et_developpement_soient_vides() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    let developpement = occuper_le_developpement(&projet);
    demande(&projet, "tri");
    pret(&projet, json!({"type": "livraison"}));
    demande(&projet, "filtre");

    // Développement fini, l'analyse tourne : la livraison n'est ni analysée, ni développée, et
    // rien sous elle n'avance.
    let premiere = analyse(&projet, 1);
    verdict(&developpement, &["fait", "1"]);
    attendre_statut(&projet, 1, "fait");
    rien_de_plus(&projet, 1, 1);
    assert_eq!(colonne(&projet, "prêt"), [3, 4]);

    finir(&premiere, "Texte");
    let developpement = session(&projet, 2);
    assert_eq!(developpement.lire("entree"), "/factory:improve tri");
    assert_eq!(colonne(&projet, "prêt"), [3, 4]);

    verdict(&developpement, &["fait", "2"]);
    let livraison = session(&projet, 3);
    assert_eq!(livraison.lire("entree"), "/factory:release");
    assert_eq!(statut(&projet, 3), "en-cours");
    assert_eq!(ticket(&projet, 3)["analyse"], Value::Null);
    assert_eq!(colonne(&projet, "prêt"), [4]);
    // La demande placée dessous avance à son tour.
    verdict(&livraison, &["fait", "3"]);
    assert_eq!(
        session(&projet, 4).lire("entree"),
        "/factory:improve filtre"
    );
    // Rien n'a tourné à côté de la livraison, pas même une analyse.
    commun::pas_de_session(&projet, 5);
    assert!(!dossier_d_analyse(&projet, 2).exists());
}

#[test]
fn REQ077_AC7_REQ078_AC6_REQ083_AC5_une_analyse_qui_echoue_dit_pourquoi_sans_pause() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    let developpement = occuper_le_developpement(&projet);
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
    attendre_etat(&projet, 2, "échouée");
    verdict(&developpement, &["fait", "1"]);
    let developpement = session(&projet, 2);
    assert_eq!(developpement.lire("entree"), "/factory:improve export");
    assert_eq!(
        ticket(&projet, 2)["analyse"],
        json!({"etat": "échouée", "cause": "La session s'est coupée", "cout": null})
    );
    assert!(!fichier(&projet, 2).exists());
    // Échouée, elle dépend de toute la liste reçue.
    assert_eq!(liste(&projet, 2), json!([1]));

    analyse(&projet, 2).finir(r#"{"is_error": false, "result": " \n", "total_cost_usd": 0.5}"#);
    analyse(&projet, 3).finir(ERREUR);
    let quatrieme = analyse(&projet, 4);
    fs::create_dir_all(fichier(&projet, 5)).expect("dossier à la place du fichier");
    finir(&quatrieme, "Texte\nDépend de: aucun");
    analyse(&projet, 5);

    let echec = |cause: &str, cout: Value| json!({"etat": "échouée", "cause": cause, "cout": cout});
    let attendus = [
        (3, echec("La session s'est terminée sans texte", json!(0.5))),
        (4, echec("limite d'usage atteinte", Value::Null)),
    ];
    for (id, attendu) in attendus {
        assert_eq!(ticket(&projet, id)["analyse"], attendu, "#{id}");
        assert!(!fichier(&projet, id).exists(), "#{id}");
    }
    let quatrieme = ticket(&projet, 5)["analyse"].clone();
    assert_eq!(quatrieme["etat"], "échouée");
    assert_eq!(quatrieme["cout"], 0.25);
    let cause = quatrieme["cause"].as_str().expect("cause");
    let debut = "Le texte n'a pas pu être enregistré : ";
    assert!(
        cause.starts_with(debut) && cause.len() > debut.len(),
        "{cause}"
    );
    assert!(!fichier(&projet, 5).is_file());
    // Sans texte, en erreur ou non enregistrée : toute la liste reçue à chaque fois.
    assert_eq!(liste(&projet, 3), json!([2]));
    assert_eq!(liste(&projet, 4), json!([2, 3]));
    assert_eq!(liste(&projet, 5), json!([2, 3, 4]));
    // Chacun reste à sa place, sans pause.
    assert_eq!(colonne(&projet, "analyse"), [3, 4, 5, 6]);
    assert_eq!(pause(&projet), Value::Null);

    // #2 n'est pas faite : #3, échouée, ne passe pas devant elle.
    reussie(projet.kanban(&["bloqué", "2", "test rouge"], ""));
    developpement.finir(REUSSIE);
    attendre_que("pause", || pause(&projet).is_object());
    assert_eq!(continuer(&projet).0, 200);
    rien_de_plus(&projet, 2, 5);
    assert_eq!(colonne(&projet, "analyse"), [3, 4, 5, 6]);
}

#[test]
fn REQ107_AC5_une_analyse_reussie_ou_echouee_garde_ses_tokens() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    let _developpement = occuper_le_developpement(&projet);
    for texte in ["export", "tri"] {
        demande(&projet, texte);
    }
    let modele = |tokens: u64| {
        json!({"inputTokens": tokens, "outputTokens": 20, "cacheReadInputTokens": 300,
            "cacheCreationInputTokens": 4000})
    };
    // Le second modèle : celui d'un sous-agent.
    let usage = json!({"claude-grand": modele(1), "claude-petit": modele(2)});
    for (rang, erreur) in [(1, false), (2, true)] {
        let fin = json!({"is_error": erreur, "result": "Texte", "total_cost_usd": 0.25,
            "modelUsage": usage});
        analyse(&projet, rang).finir(&fin.to_string());
    }
    attendre_etat(&projet, 3, "échouée");
    assert_eq!(
        ticket(&projet, 2)["analyse"],
        json!({"etat": "terminée", "cause": null, "cout": 0.25, "tokens": 8643})
    );
    assert_eq!(
        ticket(&projet, 3)["analyse"],
        json!({"etat": "échouée", "cause": "Texte", "cout": 0.25, "tokens": 8643})
    );
}

#[test]
fn REQ104_AC1_AC6_AC14_REQ077_AC7_une_analyse_bloquee_echoue_avec_sa_cause_sans_relance_ni_pause() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer_surveille(&projet);
    let developpement = occuper_le_developpement(&projet);
    ecrire_message(&projet, &developpement, ".jsonl", "Au travail.");
    let suivi = || fs::read_to_string(projet.memoire("factory/suivis/suivi.json")).expect("suivi");
    let avant = suivi();
    for texte in ["export", "tri"] {
        demande(&projet, texte);
    }

    let bloquee = analyse(&projet, 1);
    let processus = bloquee.processus();
    ecrire_erreur(&projet, &bloquee, "API Error: 529 Overloaded");
    attendre_etat(&projet, 2, "échouée");
    assert_eq!(
        ticket(&projet, 2)["analyse"],
        json!({"etat": "échouée", "cause": "Erreur de Claude (API Error: 529 Overloaded)", "cout": null})
    );
    assert!(!processus.iter().any(|p| vit(p)), "{processus:?}");
    assert!(!fichier(&projet, 2).exists());
    assert_eq!(statut(&projet, 2), "analyse");
    assert_eq!(pause(&projet), Value::Null);

    // La suivante est celle de #3, neuve : aucune relance. Une limite d'usage ne l'arrête pas.
    let en_attente = analyse(&projet, 2);
    assert!(en_attente.lire("entree").ends_with("\ntri"));
    assert!(!en_attente.arguments().iter().any(|a| a == "--resume"));
    let mut relais = Relais::de_la_session(&en_attente);
    poser(&mut relais, "Quel ordre ?");
    let posee = question(&projet, "analyse", 3);
    ecrire_limite(&projet, &en_attente, commun::RETOUR_LOINTAIN);
    ecrire_fin_de_tour(&projet, &en_attente);
    // La question attend : rien n'est arrêté, bien après le délai.
    sleep(MINUTE_DE_VEILLE * 2);
    let processus = en_attente.processus();
    assert!(processus.iter().all(|p| vit(p)), "{processus:?}");
    assert_eq!(etat(&projet, 3), "en-cours");

    // Répondue, le délai repart de zéro.
    let repondu = Instant::now();
    repondre(&projet, &posee, "Quel ordre ?", "Croissant");
    attendre_etat(&projet, 3, "échouée");
    assert!(
        repondu.elapsed() >= MINUTE_DE_VEILLE,
        "{:?}",
        repondu.elapsed()
    );
    assert_eq!(ticket(&projet, 3)["analyse"]["cause"], TOUR_FINI);
    assert_eq!(pause(&projet), Value::Null);

    // Le développement a continué, seul, et rien n'est écrit dans son suivi.
    commun::pas_de_session(&projet, 2);
    assert!(developpement.processus().iter().all(|p| vit(p)));
    assert_eq!(suivi(), avant);
    verdict(&developpement, &["fait", "1"]);
    assert_eq!(
        session(&projet, 2).lire("entree"),
        "/factory:improve export"
    );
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

/// Ce qu'un ticket en développement laisse dans sa copie avant de finir.
fn travail_en_cours(code: &std::path::Path) {
    depot::poser(code.join(".kabiri/factory/plan.md"), PLAN_A_FAIRE);
    depot::poser(code.join(".kabiri/factory/spec.md"), "spec");
    depot::poser(code.join(".kabiri/factory/design.md"), "design");
    depot::poser(code.join("main.rs"), "fn main() {}\n");
}

/// Ce qu'une analyse ne change pas : ces fichiers, l'historique, le ticket #1 et le suivi.
fn intacts(projet: &Projet, code: &std::path::Path) -> ([String; 5], Option<String>, Value, Value) {
    let lus = [
        "main.rs",
        ".kabiri/factory/plan.md",
        ".kabiri/factory/spec.md",
        ".kabiri/factory/design.md",
        ".kabiri/factory/suivis/suivi.json",
    ]
    .map(|nom| fs::read_to_string(code.join(nom)).expect("fichier"));
    let historique = projet.memoire("factory/suivis/historique.js");
    let historique = historique
        .exists()
        .then(|| fs::read_to_string(historique).expect("historique"));
    let suivi = serde_json::from_str(&lus[4]).expect("suivi");
    (lus, historique, ticket(projet, 1), suivi)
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
    let developpement = session(&projet, 1);

    // Son plan inachevé et ses fichiers non commités n'empêchent rien.
    let code = courant(&developpement);
    travail_en_cours(&code);
    let depart = tete(&projet);
    let avant = intacts(&projet, &code);
    demande(&projet, "tri");
    let analyse_tri = analyse(&projet, 1);
    // Le commit du départ, pas celui de la fin.
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", "entre-temps"],
    );

    let mut du_ticket = Relais::de_la_session(&developpement);
    let mut de_l_analyse = Relais::de_la_session(&analyse_tri);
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
    assert_eq!(intacts(&projet, &code), avant);
}

/// Sans ticket en développement, retient #1 pour chaque raison, puis le laisse partir. Il est dans
/// « Prêt », ou dans « Analyse » avec une analyse `interrompue`.
fn retenir_le_premier(interrompue: bool) -> (Projet, commun::Kabiri) {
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
    reussie(projet.kanban(&["soumettre", "prêt"], "export"));
    let colonne_du_premier = if interrompue { "analyse" } else { "prêt" };
    if interrompue {
        noter(&projet, 1, "statut", json!("analyse"));
        let analyse = json!({"etat": "interrompue", "cause": null, "cout": null});
        noter(&projet, 1, "analyse", analyse);
    }
    let kabiri = lancer(&projet, "0");
    demande(&projet, "tri");

    let retenue = |genre: &str| {
        attendre_que(genre, || attente(&projet)["genre"] == genre);
        assert!(!dossier_d_analyse(&projet, 1).exists(), "{genre}");
        commun::pas_de_session(&projet, 1);
        assert_eq!(statut(&projet, 1), colonne_du_premier);
        assert_eq!(statut(&projet, 2), "prêt");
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
    (projet, kabiri)
}

#[test]
fn REQ015_AC1_REQ077_AC9_AC12_ce_qui_retient_les_tickets_retient_une_analyse_interrompue() {
    let (projet, _kabiri) = retenir_le_premier(true);
    assert!(analyse(&projet, 1).lire("entree").ends_with("\nexport"));
    // « Analyse » n'est pas vide : la demande de « Prêt » ne part pas directement.
    rien_de_plus(&projet, 0, 1);
    assert_eq!(colonne(&projet, "prêt"), [2]);
}

#[test]
fn REQ015_AC1_REQ077_AC9_ce_qui_retient_les_tickets_retient_un_depart_sans_analyse() {
    let (projet, _kabiri) = retenir_le_premier(false);
    let developpement = session(&projet, 1);
    assert_eq!(developpement.lire("entree"), "/factory:improve export");
    assert!(analyse(&projet, 1).lire("entree").ends_with("\ntri"));
}

fn commencer_l_atelier(projet: &Projet) -> (u16, Value) {
    let commencer = json!({"action": "commencer-atelier", "idee": "carnet"});
    page(projet, &commencer.to_string())
}

fn agir_sur_la_page(projet: &Projet, action: &str) -> (u16, Value) {
    page(projet, &json!({"action": action}).to_string())
}

/// Attend que l'atelier dise ceci : la session d'un ticket finit après son verdict.
fn attendre_la_raison(projet: &Projet, champ: &str, raison: &Value) {
    attendre_que(&format!("{champ} {raison}"), || {
        commun::atelier(projet)[champ] == *raison
    });
}

/// #1 en développement et #2 en cours d'analyse.
fn occuper_les_deux(projet: &Projet) -> (Appel, Appel) {
    let developpement = occuper_le_developpement(projet);
    demande(projet, "export");
    (developpement, analyse(projet, 1))
}

#[test]
fn REQ015_AC1_REQ077_AC9_AC10_un_atelier_attend_la_fin_des_analyses_et_des_developpements() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    let (developpement, en_cours) = occuper_les_deux(&projet);
    verdict(&developpement, &["fait", "1"]);

    // Il ne reste que l'analyse : l'atelier l'attend et le dit.
    let raison = "L'atelier pourra commencer quand « Analyse » et « Développement » seront vides. Il y reste #2.";
    attendre_la_raison(&projet, "raison", &json!(raison));
    refus(commencer_l_atelier(&projet), raison);

    finir(&en_cours, "Texte");
    verdict(&session(&projet, 2), &["fait", "2"]);
    attendre_que("atelier", || commencer_l_atelier(&projet).0 == 200);
    assert!(
        session(&projet, 3)
            .lire("entree")
            .starts_with("/factory:ideate")
    );
    // Ni analyse ni développement pendant l'atelier ; la page dit pourquoi.
    demande(&projet, "tri");
    assert_eq!(attente(&projet), json!({"genre": "atelier"}));
    rien_de_plus(&projet, 3, 1);
    assert_eq!(colonne(&projet, "prêt"), [3]);
}

#[test]
fn REQ077_AC23_REQ017_AC5_en_pause_un_ticket_analyse_retient_l_atelier_qui_le_nomme() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    let (developpement, en_cours) = occuper_les_deux(&projet);
    finir(&en_cours, "Texte");
    attendre_etat(&projet, 2, "terminée");
    verdict(&developpement, &["bloqué", "1", "test rouge"]);
    attendre_que("pause", || !pause(&projet).is_null());
    assert_eq!(colonne(&projet, "analyse"), [2]);

    let raison = |debut: &str| {
        format!(
            "{debut} quand « Analyse » et « Développement » seront vides. Il y reste #2. Kabiri est en pause : ouvre « Kanban » pour continuer."
        )
    };
    let commencer = raison("L'atelier pourra commencer");
    attendre_la_raison(&projet, "raison", &json!(commencer));
    let vue = commun::atelier(&projet);
    assert_eq!(vue["raison"], json!(commencer));
    assert_eq!(vue["raison_commencer"], json!(commencer));
    refus(commencer_l_atelier(&projet), &commencer);
    let construire = raison("La construction pourra commencer");
    assert_eq!(vue["raison_construire"], json!(construire));
    refus(agir_sur_la_page(&projet, "construire"), &construire);

    let spec = "# Recettes\nAtelier: en cours · Phase: 2\n";
    ecrire(&projet, ".kabiri/specs/produit.md", spec);
    let reprendre = raison("L'atelier pourra reprendre");
    assert_eq!(commun::atelier(&projet)["raison"], json!(reprendre));
    refus(agir_sur_la_page(&projet, "reprendre-atelier"), &reprendre);
}

#[test]
fn REQ077_AC24_AC25_REQ019_AC6_la_reprise_de_la_construction_n_attend_que_ce_qui_est_en_cours() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    let (developpement, en_cours) = occuper_les_deux(&projet);
    ecrire(&projet, ".kabiri/factory/suivis/construction", "\ncoupée");

    let refusee = |raison: &str| {
        assert_eq!(commun::atelier(&projet)["raison_construire"], raison);
        refus(agir_sur_la_page(&projet, "construire"), raison);
    };
    refusee("#1, #2 sont en cours. La construction pourra reprendre quand ils seront finis.");
    verdict(&developpement, &["fait", "1"]);
    let reste = "#2 est en cours. La construction pourra reprendre quand il sera fini.";
    attendre_la_raison(&projet, "raison_construire", &json!(reste));
    refusee(reste);

    // Analysé et en attente dans « Analyse », #2 ne la retient plus.
    finir(&en_cours, "Texte");
    attendre_etat(&projet, 2, "terminée");
    assert_eq!(commun::atelier(&projet)["raison_construire"], Value::Null);
    let (statut_http, corps) = agir_sur_la_page(&projet, "construire");
    assert_eq!(statut_http, 200, "{corps}");
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:build");
    assert_eq!(colonne(&projet, "analyse"), [2]);
}

#[test]
fn REQ077_AC24_un_ticket_a_la_session_coupee_ne_retient_pas_la_reprise_de_la_construction() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    occuper_le_developpement(&projet).finir(ERREUR);
    attendre_que("pause", || !pause(&projet).is_null());
    assert_eq!(statut(&projet, 1), "en-cours");
    // L'atelier, lui, l'attend : « Développement » n'est pas vide.
    let attend = "L'atelier pourra commencer quand « Analyse » et « Développement » seront vides. Il y reste #1. Kabiri est en pause : ouvre « Kanban » pour continuer.";
    assert_eq!(commun::atelier(&projet)["raison"], attend);

    ecrire(&projet, ".kabiri/factory/suivis/construction", "\ncoupée");
    attendre_la_raison(&projet, "raison_construire", &Value::Null);
    let (statut_http, corps) = agir_sur_la_page(&projet, "construire");
    assert_eq!(statut_http, 200, "{corps}");
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:build");
}

#[test]
fn REQ040_AC1_AC9_REQ077_AC24_AC25_la_prise_en_charge_attend_les_developpements_et_l_analyse() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    let (developpement, en_cours) = occuper_les_deux(&projet);
    let refusee = |action: &str, raison: &str| {
        let vue = commun::atelier(&projet);
        assert_eq!(vue["prise_en_charge"]["raison"], raison);
        refus(agir_sur_la_page(&projet, action), raison);
    };

    // Du code arrive, sans produit : elle est proposée.
    avec_du_code(&projet);
    refusee(
        "prendre-en-charge",
        "#1, #2 sont en cours. La prise en charge pourra commencer quand ils seront finis.",
    );

    // Interrompue, elle est à reprendre.
    ecrire(
        &projet,
        ".kabiri/factory/suivis/prise-en-charge",
        "abc\ncoupée",
    );
    let reprendre = "reprendre-la-prise-en-charge";
    refusee(
        reprendre,
        "#1, #2 sont en cours. La prise en charge pourra reprendre quand ils seront finis.",
    );
    verdict(&developpement, &["fait", "1"]);
    let reste = "#2 est en cours. La prise en charge pourra reprendre quand il sera fini.";
    attendre_que("ticket rendu", || {
        commun::atelier(&projet)["prise_en_charge"]["raison"] == reste
    });
    refusee(reprendre, reste);
    finir(&en_cours, "Texte");
    attendre_etat(&projet, 2, "terminée");
    assert_eq!(
        commun::atelier(&projet)["prise_en_charge"]["raison"],
        Value::Null
    );
    let (statut_http, corps) = agir_sur_la_page(&projet, reprendre);
    assert_eq!(statut_http, 200, "{corps}");
    assert!(
        session(&projet, 2)
            .lire("entree")
            .starts_with("/factory:adopt")
    );
}

#[test]
fn REQ077_AC24_AC25_terminer_est_refuse_pendant_une_analyse() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    let (developpement, en_cours) = occuper_les_deux(&projet);
    evolution_inachevee(&projet);
    verdict(&developpement, &["fait", "1"]);
    attendre_que("évolution", || attente(&projet)["genre"] == "evolution");
    // La session de #1 rendue : seule l'analyse reste.
    let reste = "L'atelier pourra commencer quand « Analyse » et « Développement » seront vides. Il y reste #2.";
    attendre_la_raison(&projet, "raison", &json!(reste));

    refus(
        agir_sur_la_page(&projet, "terminer"),
        "#2 est en cours. L'évolution pourra se terminer quand il sera fini.",
    );
    // Analysé, #2 ne retient plus « Terminer ».
    finir(&en_cours, "Texte");
    attendre_etat(&projet, 2, "terminée");
    let (statut_http, corps) = agir_sur_la_page(&projet, "terminer");
    assert_eq!(statut_http, 200, "{corps}");
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:improve");
}

#[test]
fn REQ077_AC11_en_pause_aucune_analyse_ne_demarre() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    for texte in ["export", "tri", "filtre"] {
        demande(&projet, texte);
    }
    let developpement = session(&projet, 1);
    let en_cours = analyse(&projet, 1);
    reussie(projet.kanban(&["bloqué", "1", "test rouge"], ""));
    developpement.finir(REUSSIE);
    attendre_que("pause", || pause(&projet).is_object());

    // Celle en cours finit, et son résultat est gardé.
    finir(&en_cours, "Texte deux\nDépend de: aucun");
    attendre_etat(&projet, 2, "terminée");
    assert!(fichier(&projet, 2).is_file());
    rien_de_plus(&projet, 1, 1);
    assert_eq!(colonne(&projet, "prêt"), [3]);

    assert_eq!(continuer(&projet).0, 200);
    assert!(analyse(&projet, 2).lire("entree").ends_with("\nfiltre"));
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:improve tri");
}

#[test]
fn REQ077_AC12_REQ078_AC6_une_analyse_coupee_recommence_avant_toute_autre() {
    let projet = projet_avec_analyses();
    let mut kabiri = lancer(&projet, "0");
    for texte in ["export", "tri", "filtre", "couleurs", "police"] {
        demande(&projet, texte);
    }
    session(&projet, 1);
    analyse(&projet, 1).finir(ERREUR);
    finir(&analyse(&projet, 2), "Texte trois");
    let coupee = analyse(&projet, 3);
    let ancienne = coupee.option("--session-id");
    assert_eq!(etat(&projet, 4), "en-cours");

    // Arrêt normal. Des choix de MCP illisibles retiennent ensuite toute session.
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    assert!(!fichier(&projet, 4).exists(), "une analyse arrêtée");
    ecrire(&projet, CHOIX_MCP, "{");
    let mut kabiri = lancer(&projet, "0");
    // Dès l'adresse annoncée, il ne se dit plus en cours.
    assert_eq!(etat(&projet, 4), "interrompue");
    rien_de_plus(&projet, 1, 3);
    let gardees = [(2, "échouée"), (3, "terminée")];
    for (id, attendu) in gardees {
        assert_eq!(etat(&projet, id), attendu, "#{id}");
    }

    fs::remove_file(projet.dossier.join(CHOIX_MCP)).expect("choix");
    // Avant « police », et dans une session neuve.
    let reprise = analyse(&projet, 4);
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
    let reprise = analyse(&projet, 5);
    assert!(!processus.iter().any(|p| vit(p)), "{processus:?}");
    assert!(reprise.lire("entree").ends_with("\ncouleurs"));
    assert_eq!(etat(&projet, 2), "échouée");
    assert_eq!(etat(&projet, 3), "terminée");
}

#[test]
fn REQ077_AC18_l_heure_de_depart_n_est_gardee_que_pendant_l_analyse() {
    const PREMIERE: &str = "2026-01-01T10:00:00Z";
    const SECONDE: &str = "2026-01-01T11:00:00Z";
    let projet = projet_avec_analyses();
    let mut kabiri = lancer_et(&projet, "0", &[("SUIVI_MAINTENANT", PREMIERE)]);
    occuper_le_developpement(&projet);
    demande(&projet, "export");
    demande(&projet, "tri");
    demande(&projet, "filtre");

    let premiere = analyse(&projet, 1);
    assert_eq!(ticket(&projet, 2)["analyse"]["debut"], PREMIERE);
    // La page la lit avec le kanban.
    let lus = donnees(&projet, "kanban");
    let lu = lus["tickets"]
        .as_array()
        .and_then(|t| t.iter().find(|t| t["id"] == 2));
    assert_eq!(lu.expect("ticket")["analyse"]["debut"], PREMIERE);

    // Finie, réussie ou échouée : le ticket ne l'a plus.
    finir(&premiere, "Texte");
    attendre_etat(&projet, 2, "terminée");
    assert_eq!(
        ticket(&projet, 2)["analyse"],
        json!({"etat": "terminée", "cause": null, "cout": 0.25})
    );
    analyse(&projet, 2).finir(ERREUR);
    attendre_etat(&projet, 3, "échouée");
    assert_eq!(ticket(&projet, 3)["analyse"].get("debut"), None);

    // Interrompue non plus ; des choix de MCP illisibles retiennent la reprise.
    analyse(&projet, 3);
    assert_eq!(ticket(&projet, 4)["analyse"]["debut"], PREMIERE);
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    ecrire(&projet, CHOIX_MCP, "{");
    let _kabiri = lancer_et(&projet, "0", &[("SUIVI_MAINTENANT", SECONDE)]);
    assert_eq!(etat(&projet, 4), "interrompue");
    assert_eq!(ticket(&projet, 4)["analyse"].get("debut"), None);

    // Recommencée, elle a une nouvelle heure.
    fs::remove_file(projet.dossier.join(CHOIX_MCP)).expect("choix");
    analyse(&projet, 4);
    assert_eq!(ticket(&projet, 4)["analyse"]["debut"], SECONDE);
}

#[test]
fn REQ077_AC13_un_ticket_remis_dans_pret_ne_reutilise_pas_son_ancienne_analyse() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    let accueil = occuper_le_developpement(&projet);
    demande(&projet, "export");
    finir(&analyse(&projet, 1), "Ancien texte");
    attendre_etat(&projet, 2, "terminée");
    verdict(&accueil, &["fait", "1"]);
    // Bloqué, il garde son analyse dans « À trier ».
    let bloquer = |developpement: Appel| {
        assert_eq!(developpement.lire("entree"), "/factory:improve export");
        reussie(projet.kanban(&["bloqué", "2", "test rouge"], ""));
        developpement.finir(REUSSIE);
        attendre_que("pause", || pause(&projet).is_object());
        assert_eq!(etat(&projet, 2), "terminée");
        assert!(fichier(&projet, 2).is_file(), "{}", texte(&projet));
    };
    let remettre = || {
        let action = json!({"action": "deplacer", "id": 2, "statut": "prêt"});
        agir(&projet, action);
    };
    bloquer(session(&projet, 2));

    // La pause posée, un ticket mis ensuite dans « Prêt » la lève. À côté d'un développement, le
    // ticket est analysé de nouveau.
    demande(&projet, "tri");
    let tri = session(&projet, 3);
    remettre();
    let nouvelle = analyse(&projet, 2);
    assert_eq!(etat(&projet, 2), "en-cours");
    assert!(
        !fichier(&projet, 2).exists(),
        "l'ancienne est effacée au départ"
    );
    finir(&nouvelle, "Nouveau texte");
    attendre_etat(&projet, 2, "terminée");
    verdict(&tri, &["fait", "3"]);
    let developpement = session(&projet, 4);
    let ecrit = fs::read_to_string(fichier(&projet, 2)).expect("analyse");
    assert_eq!(ecrit, "Commit: aucun\n\nNouveau texte");
    bloquer(developpement);

    // Rien en développement : il part directement, et l'ancienne analyse n'est ni lue ni proposée.
    remettre();
    let consigne = consigne_de(&session(&projet, 5), "export");
    assert!(!consigne.contains("analys"), "{consigne}");
    assert_eq!(statut(&projet, 2), "en-cours");
    assert_eq!(ticket(&projet, 2)["analyse"], Value::Null);
    assert!(!fichier(&projet, 2).exists());
    assert_eq!(lire_l_analyse(&projet, "ticket=2"), introuvable(2));
    assert!(!dossier_d_analyse(&projet, 3).exists());
}

/// La consigne d'une session de développement, qui reçoit le texte du ticket tel quel.
fn consigne_de(session: &Appel, texte: &str) -> String {
    assert_eq!(session.lire("entree"), format!("/factory:improve {texte}"));
    session.option("--append-system-prompt")
}

#[test]
fn REQ080_AC1_AC2_le_developpement_recoit_le_chemin_d_une_analyse_terminee() {
    const CHEMIN: &str = "Cette demande a déjà été analysée : .kabiri/analyses/2.md.";
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    // Partie sans analyse : rien n'en est dit.
    let directe = occuper_le_developpement(&projet);
    let consigne = consigne_de(&directe, "accueil");
    assert!(!consigne.contains("analys"), "{consigne}");
    demande(&projet, "export");
    finir(&analyse(&projet, 1), "Voie directe");
    attendre_etat(&projet, 2, "terminée");
    verdict(&directe, &["fait", "1"]);
    let premiere = session(&projet, 2);
    let consigne = consigne_de(&premiere, "export");
    assert!(consigne.contains(CHEMIN), "{consigne}");
    assert!(consigne.contains("jamais une approbation"), "{consigne}");

    // Relancée sans verdict, puis reprise dans une session neuve : le chemin y est encore.
    premiere.finir(REUSSIE);
    let relancee = session(&projet, 3);
    assert_eq!(relancee.option("--resume"), premiere.option("--session-id"));
    let consigne = relancee.option("--append-system-prompt");
    assert!(consigne.contains(CHEMIN), "{consigne}");
    relancee.finir(ERREUR);
    attendre_que("pause", || pause(&projet).is_object());
    continuer(&projet);
    let reprise = session(&projet, 4);
    let consigne = consigne_de(&reprise, "export");
    assert!(consigne.contains(CHEMIN), "{consigne}");
    assert!(consigne.contains("s'est interrompue"), "{consigne}");

    // Analyse échouée, puis analyse terminée dont le fichier a disparu : rien n'en est dit.
    demande(&projet, "tri");
    analyse(&projet, 2).finir(ERREUR);
    demande(&projet, "filtre");
    finir(&analyse(&projet, 3), "Voie directe");
    attendre_etat(&projet, 4, "terminée");
    fs::remove_file(fichier(&projet, 4)).expect("analyse");
    verdict(&reprise, &["fait", "2"]);
    let sans_analyse = session(&projet, 5);
    let consigne = consigne_de(&sans_analyse, "tri");
    assert!(!consigne.contains("analys"), "{consigne}");
    verdict(&sans_analyse, &["fait", "3"]);
    let sans_fichier = session(&projet, 6);
    let consigne = consigne_de(&sans_fichier, "filtre");
    assert!(!consigne.contains("analys"), "{consigne}");
    verdict(&sans_fichier, &["fait", "4"]);

    // Une livraison n'a pas d'analyse.
    pret(&projet, json!({"type": "livraison"}));
    let livraison = session(&projet, 7);
    assert_eq!(livraison.lire("entree"), "/factory:release");
    let consigne = livraison.option("--append-system-prompt");
    assert!(!consigne.contains("analys"), "{consigne}");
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
    let developpement = occuper_le_developpement(&projet);
    demande(&projet, "export");
    let premiere = analyse(&projet, 1);
    verdict(&developpement, &["fait", "1"]);
    attendre_statut(&projet, 1, "fait");
    // Git ne peut plus dire ce qui retient les tickets.
    ecrire(&projet, ".git/index", "abîmé");
    finir(&premiere, "Texte");

    attendre_statut(&projet, 2, "à-trier");
    let renvoye = ticket(&projet, 2);
    assert!(renvoye["cause"].is_string(), "{renvoye}");
    assert_eq!(renvoye["analyse"]["etat"], "terminée");
    // Git réparé, la page relit le traitement.
    fs::remove_file(projet.dossier.join(".git/index")).expect("index");
    // La pause suit l'écriture du kanban.
    attendre_que("pause", || pause(&projet)["genre"] == "echec");
    commun::pas_de_session(&projet, 2);
}

/// L'analyse d'un ticket, comme la page la lit.
fn lire_l_analyse(projet: &Projet, parametres: &str) -> (u16, Value) {
    let chemin = format!("/donnees/analyse.json?{parametres}");
    let reponse = projet.requete_retenue(&chemin, &[]);
    let valeur = serde_json::from_str(&reponse.corps).unwrap_or(Value::Null);
    (reponse.statut, valeur)
}

fn introuvable(id: u64) -> (u16, Value) {
    let erreur = format!("le fichier .kabiri/analyses/{id}.md est introuvable");
    (404, json!({"erreur": erreur}))
}

#[test]
fn REQ079_AC1_AC2_AC3_une_analyse_terminee_se_lit_dans_chaque_colonne() {
    let projet = projet_avec_analyses();
    git(&projet, &["init", "--quiet"]);
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", "socle"],
    );
    let commit = tete(&projet);
    let _kabiri = lancer(&projet, "0");
    let accueil = occuper_le_developpement(&projet);
    demande(&projet, "export");
    demande(&projet, "tri");
    let rendu = "## Voie\n\n<script>alert(1)</script> & <b>\n";
    finir(&analyse(&projet, 1), "Texte un");
    attendre_etat(&projet, 2, "terminée");
    verdict(&accueil, &["fait", "1"]);
    let developpement = session(&projet, 2);
    finir(&analyse(&projet, 2), rendu);
    attendre_etat(&projet, 3, "terminée");

    // Le texte entier, tel quel, et le commit entier du départ.
    let lue = (200, json!({"commit": commit, "texte": rendu}));
    let lire_3 = |colonne: &str| {
        assert_eq!(statut(&projet, 3), colonne);
        assert_eq!(lire_l_analyse(&projet, "ticket=3"), lue, "{colonne}");
    };
    lire_3("analyse");
    // Le ticket en développement garde son coût.
    assert_eq!(statut(&projet, 2), "en-cours");
    assert_eq!(ticket(&projet, 2)["analyse"]["cout"], 0.25);
    assert_eq!(lire_l_analyse(&projet, "ticket=2").1["texte"], "Texte un");

    verdict(&developpement, &["fait", "2"]);
    let developpement = session(&projet, 3);
    lire_3("en-cours");
    assert_eq!(statut(&projet, 2), "fait");
    assert_eq!(lire_l_analyse(&projet, "ticket=2").1["texte"], "Texte un");
    reussie(projet.kanban(&["bloqué", "3", "test rouge"], ""));
    developpement.finir(REUSSIE);
    attendre_que("pause", || pause(&projet).is_object());
    lire_3("à-trier");
    // Des choix de MCP illisibles retiennent toute session : il reste dans « Prêt ».
    ecrire(&projet, CHOIX_MCP, "{");
    agir(
        &projet,
        json!({"action": "deplacer", "id": 3, "statut": "prêt"}),
    );
    lire_3("prêt");

    // Seule l'analyse d'un ticket existant, jamais un autre fichier.
    ecrire(&projet, ".kabiri/analyses/9.md", "Commit: aucun\n\nsecret");
    assert_eq!(lire_l_analyse(&projet, "ticket=9"), introuvable(9));
    let illisible = (400, json!({"erreur": "requête illisible"}));
    for parametres in [
        "",
        "ticket=",
        "ticket=../2",
        "ticket=2.md",
        "ticket=-1",
        "ticket=%2Fetc%2Fpasswd",
    ] {
        assert_eq!(
            lire_l_analyse(&projet, parametres),
            illisible,
            "{parametres}"
        );
    }

    lire_exige_la_connexion(&projet, "/donnees/analyse.json?ticket=3");

    fs::remove_file(fichier(&projet, 3)).expect("analyse");
    assert_eq!(lire_l_analyse(&projet, "ticket=3"), introuvable(3));
}

/// « Arrêter et remettre à trier » d'un ticket de « Analyse ».
fn arreter_l_analyse(projet: &Projet, id: u64) -> (u16, Value) {
    let action = json!({"action": "arreter-l-analyse", "id": id});
    page(projet, &action.to_string())
}

/// Arrêté, le ticket est en tête de « À trier » ; la réponse le dit.
fn arrete(projet: &Projet, id: u64) -> Value {
    let (statut_http, corps) = arreter_l_analyse(projet, id);
    assert_eq!(statut_http, 200, "{corps}");
    assert_eq!(corps["ticket"], id);
    assert_eq!(corps["kanban"], kanban(projet));
    assert_eq!(corps["traitement"]["pauses"], json!([]));
    assert_eq!(colonne(projet, "à-trier")[0], id);
    let arrete = ticket(projet, id);
    assert_eq!(arrete["cause"], "arrêté à ta demande");
    arrete
}

#[test]
fn REQ079_AC4_AC5_AC7_arreter_une_analyse_renvoie_le_ticket_sans_pause() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer_et(&projet, "0", &[("KABIRI_SURVEILLANCE", "50")]);
    agir(&projet, json!({"action": "creer", "texte": "plus tard"}));
    for texte in ["export", "tri", "filtre", "couleurs"] {
        demande(&projet, texte);
    }
    let developpement = session(&projet, 1);
    let en_cours = analyse(&projet, 1);
    let mut relais = Relais::de_la_session(&en_cours);
    poser(&mut relais, "Quel ordre ?");
    question(&projet, "analyse", 3);
    let processus = en_cours.processus();
    let mut suivie = Connexion::suivre(&projet, &projet.cookie());
    suivie.calme(Duration::from_millis(150));

    // En cours : à la réponse, la session est finie et ses questions parties.
    let renvoye = arrete(&projet, 3);
    assert!(!processus.iter().any(|p| vit(p)), "{processus:?}");
    assert_eq!(kanban(&projet)["questions"], Value::Null);
    assert_eq!(renvoye["analyse"], Value::Null);
    assert!(!fichier(&projet, 3).exists());
    assert_eq!(colonne(&projet, "à-trier"), [3, 1]);
    assert!(suivie.message(Duration::from_secs(2)), "arrêt annoncé");
    // Le développement continue, et l'analyse suivante démarre.
    assert!(developpement.processus().iter().all(|p| vit(p)));
    assert_eq!(statut(&projet, 2), "en-cours");
    let suivante = analyse(&projet, 2);
    assert!(suivante.lire("entree").ends_with("\nfiltre"));

    // La fin d'une analyse, son état et son coût sont annoncés.
    suivie.calme(Duration::from_millis(150));
    finir(&suivante, "Texte trois");
    assert!(suivie.message(Duration::from_secs(2)), "fin annoncée");
    attendre_etat(&projet, 4, "terminée");

    // Terminée : elle reste lisible.
    let renvoye = arrete(&projet, 4);
    let terminee = json!({"etat": "terminée", "cause": null, "cout": 0.25});
    assert_eq!(renvoye["analyse"], terminee);
    assert_eq!(
        lire_l_analyse(&projet, "ticket=4").1["texte"],
        "Texte trois"
    );

    // Échouée.
    analyse(&projet, 3).finir(ERREUR);
    attendre_etat(&projet, 5, "échouée");
    assert_eq!(arrete(&projet, 5)["analyse"], Value::Null);

    // Aucun ne repart seul.
    assert_eq!(colonne(&projet, "à-trier"), [5, 4, 3, 1]);
    rien_de_plus(&projet, 1, 3);
    assert_eq!(pause(&projet), Value::Null);
}

#[test]
fn REQ079_AC6_REQ081_AC9_l_arret_d_un_ticket_sorti_d_analyse_est_refuse() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    agir(&projet, json!({"action": "creer", "texte": "plus tard"}));
    demande(&projet, "export");
    let developpement = session(&projet, 1);
    assert_eq!(statut(&projet, 2), "en-cours");

    let avant = texte(&projet);
    // Développé, à trier, inconnu.
    for id in [2, 1, 9] {
        let refus = format!("Le ticket #{id} n'est plus dans « Analyse » : rien n'a changé.");
        assert_eq!(
            arreter_l_analyse(&projet, id),
            (400, json!({"erreur": refus})),
            "#{id}"
        );
    }
    let (statut_http, _) = page(&projet, r#"{"action":"arreter-l-analyse"}"#);
    assert_eq!(statut_http, 400);
    assert_eq!(texte(&projet), avant);
    assert!(developpement.processus().iter().all(|p| vit(p)));
    assert_eq!(pause(&projet), Value::Null);
    verdict(&developpement, &["fait", "2"]);
    attendre_statut(&projet, 2, "fait");
}

/// La question que la consigne fait poser, avec ou sans une option recommandée.
const CLORE: &str = "Que faire ?";
/// La dernière ligne d'une analyse qui clôt son ticket.
const LIGNE: &str = "VERDICT: rien-a-developper";

fn question_de_cloture(developper: &str) -> Value {
    let options = json!([{"label": "Rien à développer"}, {"label": developper}]);
    json!({"question": CLORE, "options": options})
}

/// La session d'analyse du ticket `id` demande s'il faut clore, et l'humain répond.
fn choisir(projet: &Projet, appel: &Appel, id: u64, reponse: &str) {
    let mut relais = Relais::de_la_session(appel);
    let entree = json!({"questions": [question_de_cloture("Développer quand même")]});
    relais.appeler(1, "AskUserQuestion", entree);
    repondre(projet, &question(projet, "analyse", id), CLORE, reponse);
    let donnee = relais.decision(1);
    assert_eq!(donnee["updatedInput"]["answers"], json!({CLORE: reponse}));
}

/// Le ticket `id` est resté dans « Analyse », avec cette analyse, sans confirmation gardée.
fn pas_clos(projet: &Projet, id: u64, etat: &str, cout: Value) {
    attendre_etat(projet, id, etat);
    let lu = ticket(projet, id);
    assert_eq!(lu["statut"], "analyse", "#{id}");
    assert_eq!(lu["fini"], Value::Null, "#{id}");
    assert_eq!(lu["analyse"].get("rien_a_developper"), None, "#{id}");
    assert_eq!(lu["analyse"]["cout"], cout, "#{id}");
}

#[test]
fn REQ082_AC1_AC6_AC7_AC8_REQ050_AC17_REQ077_AC5_REQ078_AC5_une_analyse_confirmee_clot_son_ticket()
{
    let projet = projet_avec_analyses();
    git(&projet, &["init", "--quiet"]);
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", "socle"],
    );
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    let developpement = session(&projet, 1);
    let code = courant(&developpement);
    travail_en_cours(&code);
    accepter_les_recommandations(&projet);
    let depart = tete(&projet);
    let avant = intacts(&projet, &code);
    demande(&projet, "faille");
    demande(&projet, "tri");
    let analyse_faille = analyse(&projet, 1);

    // Une option recommandée : la question est quand même posée, avec celle du même envoi.
    let mut relais = Relais::de_la_session(&analyse_faille);
    let base = json!({"question": "Base ?", "options": [{"label": "SQLite (Recommandé)"}]});
    let close = question_de_cloture("Développer quand même (Recommandé)");
    let entree = json!({"questions": [close, base]});
    relais.appeler(1, "AskUserQuestion", entree);
    let posee = question(&projet, "analyse", 2);
    assert_eq!(
        posee["entree"]["questions"].as_array().map(Vec::len),
        Some(2)
    );
    let reponses = json!({CLORE: "Développer quand même (Recommandé)", "Base ?": "SQLite"});
    agir(
        &projet,
        json!({"action": "repondre", "question": posee["id"], "reponses": reponses}),
    );
    assert_eq!(relais.decision(1)["updatedInput"]["answers"], reponses);
    assert_eq!(ticket(&projet, 2)["analyse"].get("rien_a_developper"), None);
    // Posée de nouveau : la dernière réponse compte.
    choisir(
        &projet,
        &analyse_faille,
        2,
        "Rien à développer. Précisions\u{a0}: déjà corrigé",
    );
    assert_eq!(ticket(&projet, 2)["analyse"]["rien_a_developper"], true);
    assert_eq!(statut(&projet, 2), "analyse");

    let rendu = format!("## Pourquoi\n\nDéjà corrigé.\n\n{LIGNE}\n\n");
    finir(&analyse_faille, &rendu);
    attendre_statut(&projet, 2, "fait");
    let clos = ticket(&projet, 2);
    assert_eq!(
        clos["analyse"],
        json!({"etat": "terminée", "cause": null, "cout": 0.25, "rien_a_developper": true})
    );
    assert!(clos["fini"].is_string(), "{clos}");
    for champ in ["pris", "commande", "version"] {
        assert_eq!(clos[champ], Value::Null, "{champ}");
    }
    // Le texte est gardé entier, dernière ligne comprise.
    let ecrit = fs::read_to_string(fichier(&projet, 2)).expect("analyse");
    assert_eq!(ecrit, format!("Commit: {depart}\n\n{rendu}"));
    assert_eq!(lire_l_analyse(&projet, "ticket=2").1["texte"], rendu);
    // Ni le travail du ticket en développement, ni commit, ni pause.
    assert_eq!(intacts(&projet, &code), avant);
    assert_eq!(tete(&projet), depart);
    assert_eq!(pause(&projet), Value::Null);
    let schema: Value = serde_json::from_str(include_str!("../factory/schemas/kanban.schema.json"))
        .expect("schéma");
    let decrite = &schema["properties"]["tickets"]["items"]["properties"]["analyse"];
    assert_eq!(
        decrite["properties"]["rien_a_developper"]["type"],
        "boolean"
    );
    assert_eq!(decrite["required"], json!(["etat", "cause", "cout"]));

    // La suivante s'analyse ; le développement fini, le ticket clos n'est pas pris.
    let suivante = analyse(&projet, 2);
    assert!(suivante.lire("entree").ends_with("\ntri"));
    fs::remove_file(code.join("main.rs")).expect("fichier");
    depot::poser(code.join(".kabiri/factory/plan.md"), PLAN_FAIT);
    verdict(&developpement, &["fait", "1"]);
    attendre_statut(&projet, 1, "fait");
    rien_de_plus(&projet, 1, 2);
    finir(&suivante, "Texte");
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:improve tri");
    assert_eq!(statut(&projet, 2), "fait");
}

#[test]
fn REQ082_AC2_AC3_AC5_sans_confirmation_ni_ligne_finale_le_ticket_est_developpe() {
    let projet = projet_avec_analyses();
    let mut kabiri = lancer(&projet, "0");
    let developpement = occuper_le_developpement(&projet);
    accepter_les_recommandations(&projet);
    for texte in [
        "sans-ligne",
        "ligne-ailleurs",
        "sans-question",
        "developper",
        "automatique",
        "echouee",
        "non-ecrite",
        "arretee",
        "coupee",
    ] {
        demande(&projet, texte);
    }
    let fin = format!("Texte\n{LIGNE}");
    let cout = json!(0.25);

    let appel = analyse(&projet, 1);
    choisir(&projet, &appel, 2, "Rien à développer");
    finir(&appel, "Texte");
    pas_clos(&projet, 2, "terminée", cout.clone());
    // Développé comme avant.
    verdict(&developpement, &["fait", "1"]);
    assert_eq!(
        session(&projet, 2).lire("entree"),
        "/factory:improve sans-ligne"
    );

    let appel = analyse(&projet, 2);
    choisir(&projet, &appel, 3, "Rien à développer");
    finir(&appel, &format!("{LIGNE}\nTexte"));
    pas_clos(&projet, 3, "terminée", cout.clone());

    finir(&analyse(&projet, 3), &fin);
    pas_clos(&projet, 4, "terminée", cout.clone());

    let appel = analyse(&projet, 4);
    choisir(&projet, &appel, 5, "Développer quand même");
    finir(&appel, &fin);
    pas_clos(&projet, 5, "terminée", cout.clone());

    // La recommandation acceptée à sa place ne confirme pas.
    let appel = analyse(&projet, 5);
    let mut relais = Relais::de_la_session(&appel);
    let base = json!({"question": "Base ?", "options": [{"label": "SQLite (Recommandé)"}]});
    relais.appeler(1, "AskUserQuestion", json!({"questions": [base]}));
    assert_eq!(
        relais.decision(1)["updatedInput"]["answers"],
        json!({"Base ?": "SQLite (Recommandé)"})
    );
    finir(&appel, &fin);
    pas_clos(&projet, 6, "terminée", cout.clone());

    let appel = analyse(&projet, 6);
    choisir(&projet, &appel, 7, "Rien à développer");
    appel.finir(ERREUR);
    pas_clos(&projet, 7, "échouée", Value::Null);

    let appel = analyse(&projet, 7);
    choisir(&projet, &appel, 8, "Rien à développer");
    fs::create_dir_all(fichier(&projet, 8)).expect("dossier à la place du fichier");
    finir(&appel, &fin);
    pas_clos(&projet, 8, "échouée", cout.clone());

    let appel = analyse(&projet, 8);
    choisir(&projet, &appel, 9, "Rien à développer");
    arrete(&projet, 9);
    assert_eq!(ticket(&projet, 9)["analyse"], Value::Null);

    // Coupée avec sa confirmation, elle recommence sans elle.
    let appel = analyse(&projet, 9);
    choisir(&projet, &appel, 10, "Rien à développer");
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    assert_eq!(statut(&projet, 10), "analyse");
    let _kabiri = lancer(&projet, "0");
    let reprise = analyse(&projet, 10);
    assert_eq!(
        ticket(&projet, 10)["analyse"].get("rien_a_developper"),
        None
    );
    finir(&reprise, &fin);
    pas_clos(&projet, 10, "terminée", cout);

    assert_eq!(colonne(&projet, "analyse"), [3, 4, 5, 6, 7, 8, 10]);
}

#[test]
fn REQ082_AC1_un_constat_bloquant_clos_ne_retient_plus_une_livraison() {
    let projet = projet_avec_analyses();
    un_seul_developpement(&projet);
    let _kabiri = lancer(&projet, "0");
    let developpement = occuper_le_developpement(&projet);
    revue(
        &projet,
        "r.md",
        "à corriger avant livraison",
        &["R-01"],
        &[],
    );
    let rapport = projet.memoire("reviews/r.md");
    let rapport = rapport.to_str().expect("chemin");
    reussie(projet.kanban(&["rapport", rapport], ""));
    assert_eq!(ticket(&projet, 2)["constat"]["bloquant"], true);
    agir(
        &projet,
        json!({"action": "deplacer", "id": 2, "statut": "prêt"}),
    );
    let appel = analyse(&projet, 1);
    choisir(&projet, &appel, 2, "Rien à développer");
    finir(&appel, LIGNE);
    attendre_statut(&projet, 2, "fait");

    // Aucune question « Livrer sans #2 ? » : la livraison part.
    pret(&projet, json!({"type": "livraison"}));
    verdict(&developpement, &["fait", "1"]);
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:release");
    assert_eq!(kanban(&projet)["questions"], Value::Null);
}

#[test]
fn REQ013_AC1_REQ077_AC1_REQ084_AC1_AC2_AC4_AC9_une_demande_qui_attend_se_laisse_doubler() {
    // #2 attend #1, revenu dans « À trier » ; #3 ne dépend de rien.
    let projet = demandes_qui_dependent(
        &[
            ("à-trier", "champ"),
            ("prêt", "affichage"),
            ("prêt", "guide"),
        ],
        &[(2, &[1])],
    );
    let _kabiri = lancer(&projet, "0");

    // Rien en développement, mais la tête attend : elle est analysée, sans partir.
    let premiere = analyse(&projet, 1);
    assert!(premiere.lire("entree").ends_with("\naffichage"));
    commun::pas_de_session(&projet, 1);
    assert_eq!(statut(&projet, 2), "analyse");
    finir(&premiere, "Texte");
    finir(&analyse(&projet, 2), "Texte\nDépend de: aucun");

    // #3, derrière, est développé ; #2 reste dans « Analyse ».
    let developpement = session(&projet, 1);
    assert_eq!(developpement.lire("entree"), "/factory:improve guide");
    assert_eq!(colonne(&projet, "analyse"), [2]);

    // #1 remis dans « Prêt », derrière : un seul développement à la fois.
    agir(
        &projet,
        json!({"action": "deplacer", "id": 1, "statut": "prêt"}),
    );
    finir(&analyse(&projet, 3), "Texte");
    attendre_etat(&projet, 1, "terminée");
    commun::pas_de_session(&projet, 2);
    assert_eq!(colonne(&projet, "analyse"), [2, 1]);

    // Il passe avant #2, qui ne part qu'une fois #1 fait.
    verdict(&developpement, &["fait", "3"]);
    let developpement = session(&projet, 2);
    assert_eq!(developpement.lire("entree"), "/factory:improve champ");
    assert_eq!(colonne(&projet, "analyse"), [2]);
    verdict(&developpement, &["fait", "1"]);
    assert_eq!(
        session(&projet, 3).lire("entree"),
        "/factory:improve affichage"
    );
}

#[test]
fn REQ077_AC2_REQ084_AC6_une_livraison_attend_aussi_une_demande_qui_attend() {
    let projet =
        demandes_qui_dependent(&[("à-trier", "champ"), ("prêt", "affichage")], &[(2, &[1])]);
    let _kabiri = lancer(&projet, "0");
    attendre_statut(&projet, 2, "analyse");
    finir(&analyse(&projet, 1), "Texte");
    attendre_etat(&projet, 2, "terminée");
    pret(&projet, json!({"type": "livraison"}));
    demande(&projet, "guide");

    // « Analyse » n'a qu'une demande qui attend : la livraison attend, et retient la suite.
    rien_de_plus(&projet, 0, 1);
    assert_eq!(colonne(&projet, "analyse"), [2]);
    assert_eq!(colonne(&projet, "prêt"), [3, 4]);

    // #1 supprimé, #2 ne l'attend plus : elle est développée, puis la livraison.
    agir(&projet, json!({"action": "supprimer", "id": 1}));
    let developpement = session(&projet, 1);
    assert_eq!(developpement.lire("entree"), "/factory:improve affichage");
    assert_eq!(colonne(&projet, "prêt"), [3, 4]);
    verdict(&developpement, &["fait", "2"]);
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:release");
}

#[test]
fn REQ084_AC1_une_correction_faite_juste_avant_le_depart_compte() {
    // #2 et #3 sont analysées, #2 en tête ; #1 reste dans « À trier ».
    let projet = demandes_qui_dependent(
        &[
            ("à-trier", "champ"),
            ("prêt", "affichage"),
            ("prêt", "guide"),
        ],
        &[],
    );
    // Aucun titre à trouver : Kabiri n'écrit pas le kanban pendant la correction.
    for id in [1, 2, 3] {
        noter(&projet, id, "titre", json!("Titre"));
    }
    for id in [2, 3] {
        noter(&projet, id, "statut", json!("analyse"));
        let analyse = json!({"etat": "terminée", "cause": null, "cout": null});
        noter(&projet, id, "analyse", analyse);
    }
    git(&projet, &["init", "--quiet"]);
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", "socle"],
    );
    // Un « git » qui retient `status`, lu entre le choix du ticket et son départ.
    let faux = projet.cache.join("git-retenu");
    fs::create_dir_all(&faux).expect("dossier");
    let script = "#!/bin/sh\ncase \" $* \" in *\" status \"*)\n  \
        if [ -e \"$0.bloque\" ]; then touch \"$0.appele\"; fi\n  \
        while [ -e \"$0.bloque\" ]; do sleep 0.02; done;;\nesac\n\
        PATH=${PATH#*:}\nexec git \"$@\"\n";
    fs::write(faux.join("git"), script).expect("git");
    let executable = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    fs::set_permissions(faux.join("git"), executable).expect("droits");
    fs::write(faux.join("git.bloque"), "").expect("retenue");
    let chemin = format!(
        "{}:{}/tests/faux-claude:{}",
        faux.display(),
        env!("CARGO_MANIFEST_DIR"),
        std::env::var("PATH").expect("PATH du poste")
    );
    let _kabiri = lancer_et(&projet, "0", &[("PATH", &chemin)]);

    // #2 est choisie ; la correction arrive avant qu'elle parte.
    attendre_que("git status", || faux.join("git.appele").exists());
    noter(&projet, 2, "depend_de", json!([1]));
    fs::remove_file(faux.join("git.bloque")).expect("retenue levée");

    assert_eq!(session(&projet, 1).lire("entree"), "/factory:improve guide");
    assert_eq!(colonne(&projet, "analyse"), [2]);
}

#[test]
fn REQ085_AC4_AC5_une_liste_corrigee_fait_partir_le_ticket_et_l_analyse_la_garde() {
    // #2 attend #1, resté dans « À trier », comme #3.
    let projet = demandes_qui_dependent(
        &[
            ("à-trier", "champ"),
            ("prêt", "affichage"),
            ("à-trier", "guide"),
        ],
        &[(2, &[1]), (3, &[1])],
    );
    let _kabiri = lancer(&projet, "0");
    finir(&analyse(&projet, 1), "Texte\nDépend de: #1");
    attendre_etat(&projet, 2, "terminée");
    rien_de_plus(&projet, 0, 1);

    // La liste vidée, #2 part sans autre action.
    agir(
        &projet,
        json!({"action": "modifier", "id": 2, "depend_de": []}),
    );
    let developpement = session(&projet, 1);
    assert_eq!(developpement.lire("entree"), "/factory:improve affichage");

    // #3, corrigée à la main avec une liste vide, reste sans dépendance après son analyse.
    agir(
        &projet,
        json!({"action": "modifier", "id": 3, "titre": "Guide", "texte": "guide",
            "depend_de": []}),
    );
    agir(
        &projet,
        json!({"action": "deplacer", "id": 3, "statut": "prêt"}),
    );
    let appel = analyse(&projet, 2);
    // #2 est bien proposée à cette analyse : sa ligne aurait été suivie.
    assert!(appel.lire("entree").contains("\n#2 — "));
    finir(&appel, "Texte\nDépend de: #2");
    attendre_etat(&projet, 3, "terminée");
    assert_eq!(liste(&projet, 3), json!([]));
}

#[test]
fn REQ083_AC1_AC2_AC4_AC9_REQ077_AC20_AC21_l_analyse_dit_de_quoi_la_demande_depend() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    let developpement = occuper_le_developpement(&projet);
    for texte in ["champ", "affichage", "guide", "police"] {
        demande(&projet, texte);
    }

    // #2 reçoit la demande en développement, avant la sienne.
    let premiere = analyse(&projet, 1);
    let accueil = (1, "Accueil", "accueil");
    assert_eq!(premiere.lire("entree"), entree(&[accueil], "champ"));
    // Rien n'est écrit au départ.
    assert_eq!(liste(&projet, 2), Value::Null);
    finir(&premiere, "Texte\nDépend de: aucun");
    attendre_etat(&projet, 2, "terminée");
    assert_eq!(liste(&projet, 2), json!([]));

    // #3 affiche le champ de #2 ; la ligne est lue avec ses accents décomposés.
    let deuxieme = analyse(&projet, 2);
    let champ = (2, "Champ", "champ");
    assert_eq!(
        deuxieme.lire("entree"),
        entree(&[accueil, champ], "affichage")
    );
    finir(&deuxieme, "Texte\nDe\u{301}pend de: #2\n");
    attendre_etat(&projet, 3, "terminée");
    assert_eq!(liste(&projet, 3), json!([2]));

    // #4 ne dépend de rien.
    let troisieme = analyse(&projet, 3);
    finir(&troisieme, "Texte\nDépend de: aucun");
    attendre_etat(&projet, 4, "terminée");
    assert_eq!(liste(&projet, 4), json!([]));

    // Ligne hors de la liste reçue : toute la liste, et l'analyse est terminée.
    let quatrieme = analyse(&projet, 4);
    // Le développement finit pendant cette analyse : elle va à son terme.
    verdict(&developpement, &["fait", "1"]);
    attendre_statut(&projet, 1, "fait");
    let developpement = session(&projet, 2);
    assert_eq!(developpement.lire("entree"), "/factory:improve champ");
    assert!(quatrieme.processus().iter().all(|p| vit(p)));
    finir(&quatrieme, "Texte\nDépend de: #9");
    attendre_etat(&projet, 5, "terminée");
    assert_eq!(liste(&projet, 5), json!([1, 2, 3, 4]));

    // Développées dans l'ordre que permettent les dépendances : #5 attend les autres.
    verdict(&developpement, &["fait", "2"]);
    let developpement = session(&projet, 3);
    assert_eq!(developpement.lire("entree"), "/factory:improve affichage");
    verdict(&developpement, &["fait", "3"]);
    let developpement = session(&projet, 4);
    assert_eq!(developpement.lire("entree"), "/factory:improve guide");
    verdict(&developpement, &["fait", "4"]);
    assert_eq!(
        session(&projet, 5).lire("entree"),
        "/factory:improve police"
    );
}

#[test]
fn REQ083_AC1_AC6_REQ077_AC20_la_liste_est_revue_a_la_fin_de_l_analyse() {
    // #4 attend déjà #1, #2, #3 et #7, restés dans « À trier » ; #5 attend #4, #6 attend #5.
    let projet = demandes_qui_dependent(
        &[
            ("à-trier", "champ"),
            ("à-trier", "tri"),
            ("à-trier", "filtre"),
            ("prêt", "affichage"),
            ("à-trier", "guide"),
            ("à-trier", "police"),
            ("à-trier", "couleurs"),
        ],
        &[(4, &[1, 2, 3, 7]), (5, &[4]), (6, &[5])],
    );
    // Aucun titre à trouver : Kabiri n'écrit pas le kanban pendant les corrections.
    for id in 1..=7 {
        noter(&projet, id, "titre", json!(format!("T{id}")));
    }
    let _kabiri = lancer(&projet, "0");

    // Les demandes déjà attendues sont reçues, pas celles qui dépendent de #4.
    let appel = analyse(&projet, 1);
    let recues = [
        (1, "T1", "champ"),
        (2, "T2", "tri"),
        (3, "T3", "filtre"),
        (7, "T7", "couleurs"),
    ];
    assert_eq!(appel.lire("entree"), entree(&recues, "affichage"));
    // Pendant l'analyse, #1 est supprimée et #2 vient à dépendre de #4.
    agir(&projet, json!({"action": "supprimer", "id": 1}));
    noter(&projet, 2, "depend_de", json!([4]));
    finir(&appel, "Texte\nDépend de: #1, #2, #3");
    attendre_etat(&projet, 4, "terminée");
    // Ni #1, supprimée, ni #2, qui ferait une boucle. La ligne reste lisible : sinon #7, non
    // citée, serait gardée.
    assert_eq!(liste(&projet, 4), json!([3]));
    // #3 n'est pas faite : #4 attend, rien ne part.
    rien_de_plus(&projet, 0, 1);
}

#[test]
fn REQ083_AC7_une_analyse_arretee_ou_coupee_ne_change_pas_la_liste() {
    let projet = demandes_qui_dependent(&[("à-trier", "champ"), ("à-trier", "tri")], &[]);
    for id in [1, 2] {
        noter(&projet, id, "titre", json!(format!("T{id}")));
    }
    let mut kabiri = lancer(&projet, "0");
    let _developpement = occuper_le_developpement(&projet);
    demande(&projet, "affichage");
    demande(&projet, "guide");
    let coupee = analyse(&projet, 1);
    let accueil = (3, "Accueil", "accueil");
    assert_eq!(coupee.lire("entree"), entree(&[accueil], "affichage"));
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    assert_eq!(liste(&projet, 4), Value::Null);

    // Recommencée, la liste reçue est recalculée ; celle du ticket reste.
    noter(&projet, 4, "depend_de", json!([2]));
    let _kabiri = lancer(&projet, "0");
    let reprise = analyse(&projet, 2);
    let tri = (2, "T2", "tri");
    assert_eq!(reprise.lire("entree"), entree(&[tri, accueil], "affichage"));
    assert_eq!(liste(&projet, 4), json!([2]));

    // Arrêtée par l'humain non plus.
    arrete(&projet, 4);
    assert_eq!(liste(&projet, 4), json!([2]));
    // Une liste corrigée par l'humain est gardée.
    let suivante = analyse(&projet, 3);
    noter(&projet, 5, "depend_de", json!([1]));
    noter(&projet, 5, "depend_corrige", json!(true));
    finir(&suivante, "Texte\nDépend de: aucun");
    attendre_etat(&projet, 5, "terminée");
    assert_eq!(liste(&projet, 5), json!([1]));
}
