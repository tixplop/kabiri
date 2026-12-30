//! Les demandes développées dans la copie de travail, puis ramenées dans le projet.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use commun::depot::{
    self, committer_en_session, copie_du_serveur, lu, noter_le_travail, poser, references, sortie,
};
use commun::evolution_inachevee;
use commun::{
    Appel, FICHIER_KANBAN, Kabiri, PLAN_A_FAIRE, Projet, REUSSIE, Relais, agir, analyse,
    attendre_que, aucune_session, continuer, courant, dans_la_session, demande, donnees,
    dossier_d_analyse, ecrire, git, kanban, kanban_sh, lancer, lancer_et, lever_la_pause, page,
    pas_de_session, projet, reussie, script, session, ticket, transcrire, verdict, vit,
};
use kabiri::tickets::Statut;

/// Ce que Kabiri tient dans la mémoire du projet et qu'un ticket ne change pas avant sa fin.
const MEMOIRE: [&str; 4] = ["spec.md", "plan.md", "design.md", "decisions.md"];
const INSTANT: &str = "session coupée";

/// Un projet sous git, avec sa mémoire.
fn projet_git() -> Projet {
    let projet = depot::projet();
    fs::create_dir_all(projet.memoire("sessions")).expect("faux claude");
    ecrire(&projet, "vieux.rs", "// vieux\n");
    depot::commiter(&projet, "vieux");
    for nom in MEMOIRE {
        ecrire(
            &projet,
            &format!(".kabiri/factory/{nom}"),
            "Produit: demo\n",
        );
    }
    projet
}

fn commiter(dossier: &Path, message: &str) {
    sortie(dossier, &["add", "-A"]);
    committer_en_session(dossier, message);
}

fn tete(dossier: &Path, reference: &str) -> String {
    sortie(dossier, &["rev-parse", reference])
}

/// Le code, la branche et la mémoire de travail du projet.
fn etat_du_projet(projet: &Projet) -> Vec<String> {
    let mut etat = vec![
        sortie(&projet.dossier, &["symbolic-ref", "HEAD"]),
        tete(&projet.dossier, "HEAD"),
        sortie(&projet.dossier, &["status", "--porcelain"]),
    ];
    for nom in ["main.rs", "vieux.rs"] {
        etat.push(lu(projet.dossier.join(nom)));
    }
    for nom in MEMOIRE {
        etat.push(lu(projet.memoire(&format!("factory/{nom}"))));
    }
    etat
}

/// Là où travaille la session, qui doit être la copie que Kabiri donne à ce projet.
fn dans_la_copie(projet: &Projet, appel: &Appel) -> PathBuf {
    let code = courant(appel);
    let copie = copie_du_serveur(projet).code();
    assert_eq!(code, copie.canonicalize().unwrap_or(copie));
    code
}

fn attendre_statut(projet: &Projet, id: u64, statut: &str) {
    attendre_que(&format!("#{id} {statut}"), || {
        ticket(projet, id)["statut"] == statut
    });
}

fn pause(projet: &Projet) -> Value {
    donnees(projet, "traitement")["pause"].clone()
}

/// Attend le ticket revenu dans « À trier » et la pause qui le suit : un ticket remis dans « Prêt »
/// la lève alors.
fn attendre_echec(projet: &Projet, id: u64) {
    attendre_statut(projet, id, "à-trier");
    attendre_que("pause", || pause(projet)["genre"] == "echec");
}

/// Attend le retour bloqué de #`id` : revenu dans « À trier », pause et cause.
fn attendre_blocage(projet: &Projet, id: u64) -> String {
    attendre_statut(projet, id, "à-trier");
    attendre_que("pause", || pause(projet)["genre"] == "retour");
    let cause = ticket(projet, id)["cause"]
        .as_str()
        .expect("cause")
        .to_string();
    assert_eq!(
        pause(projet),
        json!({"ticket": id, "genre": "retour", "cause": cause})
    );
    cause
}

fn remettre_dans_pret(projet: &Projet, id: u64) {
    agir(
        projet,
        json!({"action": "deplacer", "id": id, "statut": "prêt"}),
    );
}

/// La session écrit ce fichier dans sa copie et le commite.
fn coder(appel: &Appel, nom: &str, contenu: &str) {
    let code = courant(appel);
    poser(code.join(nom), contenu);
    commiter(&code, nom);
}

fn attendre_la_fin(kabiri: &mut Kabiri) {
    attendre_que("Kabiri tué", || !kabiri.tourne());
}

#[test]
fn REQ086_AC1_AC2_REQ087_AC1_AC7_REQ007_AC11_une_demande_se_developpe_dans_la_copie_puis_revient() {
    let projet = projet_git();
    let _kabiri = lancer(&projet, "0");
    let avant = etat_du_projet(&projet);
    let depart = tete(&projet.dossier, "master");
    demande(&projet, "tri");

    let premiere = session(&projet, 1);
    let code = dans_la_copie(&projet, &premiere);
    let copies = sortie(&projet.dossier, &["worktree", "list", "--porcelain"]);
    assert!(
        copies.contains(&format!("worktree {}\n", code.display())),
        "{copies}"
    );
    assert_eq!(
        sortie(&code, &["symbolic-ref", "HEAD"]),
        "refs/heads/kabiri/ticket-1"
    );
    assert_eq!(tete(&code, "HEAD"), depart);
    let dossier = projet.dossier.canonicalize().expect("chemin réel");
    let dossier = dossier.display().to_string();
    assert_eq!(premiere.variable("KABIRI_PROJET"), Some(dossier.clone()));

    // Ses refus couvrent le projet, et ses questions y restent.
    let refus = premiere.reglages()["permissions"]["deny"].to_string();
    for regle in [
        "\"Edit(.kabiri/acces)\"".to_string(),
        format!("\"Edit(/{dossier}/.kabiri/acces)\""),
        format!("\"Read(/{dossier}/.kabiri/cle.pem)\""),
        format!("\"Edit(/{dossier}/**)\""),
    ] {
        assert!(refus.contains(&regle), "{regle} : {refus}");
    }
    let mut relais = Relais::de_la_session(&premiere);
    relais.appeler(1, "Bash", json!({"command": "ls"}));
    attendre_que("question", || kanban(&projet)["questions"][0].is_object());
    assert!(!code.join(".kabiri/factory/suivis/kanban.json").exists());
    let question = kanban(&projet)["questions"][0]["id"].clone();
    agir(
        &projet,
        json!({"action": "repondre", "question": question, "accord": true}),
    );
    assert_eq!(relais.decision(1)["behavior"], "allow");

    coder(&premiere, "tri.rs", "// tri\n");
    ecrire_dans(&code, "factory/spec.md", "Produit: demo\nAC-500-1\n");
    assert_eq!(etat_du_projet(&projet), avant);
    // Sans verdict, la relance travaille au même endroit.
    let identifiant = premiere.option("--session-id");
    premiere.finir(REUSSIE);
    let relance = session(&projet, 2);
    assert_eq!(relance.option("--resume"), identifiant);
    assert_eq!(courant(&relance), code);

    kanban_sh(&relance, &["fait", "1"]);
    // Sa session pas terminée : rien n'est arrivé et le ticket n'est pas dans « Fait ».
    let fini = ticket(&projet, 1);
    assert_eq!(
        (&fini["statut"], &fini["travail"]),
        (&json!("en-cours"), &json!("fini"))
    );
    assert_eq!(etat_du_projet(&projet), avant);
    let arrivee = tete(&code, "HEAD");
    relance.finir(REUSSIE);

    attendre_statut(&projet, 1, "fait");
    assert_eq!(tete(&projet.dossier, "master"), arrivee);
    assert_eq!(
        sortie(&projet.dossier, &["rev-list", "--merges", "HEAD"]),
        ""
    );
    assert_eq!(lu(projet.dossier.join("tri.rs")), "// tri\n");
    assert_eq!(
        lu(projet.memoire("factory/spec.md")),
        "Produit: demo\nAC-500-1\n"
    );
    // Les numéros écrits par le ticket sont relevés.
    assert!(lu(projet.memoire("factory/numeros.json")).contains("500"));
    attendre_que("branche effacée", || {
        !references(&projet).contains("kabiri/")
    });
    assert_eq!(ticket(&projet, 1)["travail"], Value::Null);
    assert_eq!(continuer(&projet).0, 400);
}

fn ecrire_dans(code: &Path, nom: &str, contenu: &str) {
    poser(code.join(".kabiri").join(nom), contenu);
}

/// Un coût dans le suivi de la copie, comme la session l'écrit : la transcription, puis une étape.
/// La commande est datée dans le passé : les dates sont à la seconde, et un appel daté du début
/// d'un suivi clos dans la même seconde ne compterait pas.
fn depenser_dans_la_copie(projet: &Projet, appel: &Appel) {
    let code = courant(appel);
    let suivi: Value =
        serde_json::from_str(&lu(code.join(".kabiri/factory/suivis/suivi.json"))).expect("suivi");
    let debut = suivi["debut"].as_str().expect("début");
    let avant = "2026-01-02T10:00:00Z";
    // Le kanban aussi : sinon le verdict ne fermerait pas ce suivi.
    for fichier in [
        code.join(".kabiri/factory/suivis/suivi.json"),
        projet.memoire(FICHIER_KANBAN),
    ] {
        poser(fichier.clone(), &lu(fichier).replace(debut, avant));
    }
    let id = appel.option("--session-id");
    transcrire(projet, &id, avant);
    let mut commande = Command::new("bash");
    commande
        .arg(script(appel).with_file_name("suivi.sh"))
        .args(["étape", "specifier", "en-cours"]);
    // Claude Code pose la sienne dans ce qu'il lance.
    let statut = dans_la_session(&mut commande, appel)
        .env("CLAUDE_CODE_SESSION_ID", &id)
        .status();
    assert!(statut.expect("suivi.sh").success());
}

#[test]
fn REQ088_AC1_AC2_AC3_AC6_REQ087_AC2_un_ticket_bloque_garde_son_travail_et_le_reprend() {
    let projet = projet_git();
    let mut kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    demande(&projet, "tri");

    let premiere = session(&projet, 1);
    let code = dans_la_copie(&projet, &premiere);
    let avant = etat_du_projet(&projet);
    coder(&premiere, "export.rs", "// export\n");
    poser(code.join("neuf.rs"), "// neuf\n");
    fs::remove_file(code.join("vieux.rs")).expect("effacé");
    ecrire_dans(&code, "factory/plan.md", PLAN_A_FAIRE);
    depenser_dans_la_copie(&projet, &premiere);
    verdict(&premiere, &["bloqué", "1", "test rouge"]);
    attendre_echec(&projet, 1);

    // Rien dans le projet ; la commande et son coût restent visibles.
    assert_eq!(etat_du_projet(&projet), avant);
    assert!(!projet.dossier.join("neuf.rs").exists());
    assert_eq!(ticket(&projet, 1)["travail"], "gardé");
    attendre_que("suivi reporté", || {
        projet.memoire("factory/suivis/historique.js").exists()
    });
    let vu = donnees(&projet, "suivi");
    assert_eq!(
        (&vu["arguments"], &vu["statut"]),
        (&json!("export"), &json!("échec"))
    );
    assert!(vu["cout"]["usd"].as_f64().expect("coût") > 0.0, "{vu}");
    let historique = lu(projet.memoire("factory/suivis/historique.js"));
    assert!(
        historique.contains("\"arguments\": \"export\""),
        "{historique}"
    );

    // Un autre ticket est développé et arrive dans le projet.
    lever_la_pause(&projet);
    let autre = session(&projet, 2);
    assert_eq!(courant(&autre), code);
    assert!(!code.join("neuf.rs").exists() && code.join("vieux.rs").exists());
    coder(&autre, "tri.rs", "// tri\n");
    verdict(&autre, &["fait", "2"]);
    attendre_statut(&projet, 2, "fait");

    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    let _kabiri = lancer(&projet, "0");
    remettre_dans_pret(&projet, 1);
    let reprise = session(&projet, 3);
    assert_eq!(courant(&reprise), code);
    let consigne = reprise.option("--append-system-prompt");
    assert!(consigne.contains("s'est interrompue"), "{consigne}");
    assert_eq!(
        sortie(&code, &["status", "--porcelain"]),
        "D vieux.rs\n?? neuf.rs"
    );
    assert_eq!(lu(code.join("neuf.rs")), "// neuf\n");
    assert_eq!(lu(code.join("export.rs")), "// export\n");
    assert_eq!(lu(code.join(".kabiri/factory/plan.md")), PLAN_A_FAIRE);

    let master = tete(&projet.dossier, "master");
    commiter(&code, "fini");
    verdict(&reprise, &["fait", "1"]);
    let cause = attendre_blocage(&projet, 1);
    assert_eq!(
        cause,
        "la branche master a avancé depuis le départ du ticket. Clique sur « Repartir de zéro », dans le ticket, pour le refaire depuis le projet à jour."
    );
    assert_eq!(tete(&projet.dossier, "master"), master);
    assert!(!projet.dossier.join("export.rs").exists());
    assert_eq!(ticket(&projet, 1)["travail"], "fini");
    assert!(references(&projet).contains("refs/heads/kabiri/ticket-1"));
}

#[test]
fn REQ014_AC6_AC9_REQ015_AC2_REQ088_AC1_AC6_un_ticket_arrete_garde_son_travail_a_part() {
    let projet = projet_git();
    let mut kabiri = lancer(&projet, "0");
    agir(&projet, json!({"action": "creer", "texte": "idée"}));
    demande(&projet, "export");
    demande(&projet, "tri");
    let appel = session(&projet, 1);
    let code = dans_la_copie(&projet, &appel);
    let processus = appel.processus();
    let avant = etat_du_projet(&projet);
    coder(&appel, "export.rs", "// export\n");
    poser(code.join("neuf.rs"), "// neuf\n");
    ecrire_dans(&code, "factory/plan.md", PLAN_A_FAIRE);
    let mut relais = Relais::de_la_session(&appel);
    relais.appeler(1, "Bash", json!({"command": "ls"}));
    attendre_que("question", || kanban(&projet)["questions"][0].is_object());

    agir(&projet, json!({"action": "arreter-le-ticket", "id": 2}));
    assert!(!processus.iter().any(|p| vit(p)), "{processus:?}");
    assert_eq!(kanban(&projet)["questions"][0], Value::Null);
    let arrete = ticket(&projet, 2);
    assert_eq!(
        (&arrete["statut"], &arrete["cause"], &arrete["travail"]),
        (
            &json!("à-trier"),
            &json!("arrêté à ta demande"),
            &json!("gardé")
        )
    );
    assert_eq!(kanban(&projet)["tickets"][0]["id"], 2);
    let vu = donnees(&projet, "suivi");
    assert_eq!(
        (&vu["arguments"], &vu["statut"]),
        (&json!("export"), &json!("arrêté"))
    );
    // Le plan et les fichiers sont gardés tels quels, le projet n'en reçoit rien.
    assert_eq!(lu(code.join(".kabiri/factory/plan.md")), PLAN_A_FAIRE);
    assert_eq!(etat_du_projet(&projet), avant);
    // Rien à « Terminer » : le travail gardé n'est pas une évolution inachevée.
    assert_eq!(donnees(&projet, "traitement")["attente"], Value::Null);
    aucune_session(&projet, 2);

    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    let _kabiri = lancer(&projet, "0");
    let suivante = session(&projet, 2);
    assert_eq!(suivante.lire("entree"), "/factory:improve tri");
    assert_eq!(ticket(&projet, 2)["statut"], "à-trier");
    let gardees = references(&projet);
    for reference in ["refs/heads/kabiri/ticket-2", "refs/kabiri/travail/2"] {
        assert!(gardees.contains(reference), "{gardees}");
    }
}

#[test]
fn REQ014_AC4_REQ088_AC8_le_ticket_d_un_kabiri_tue_reprend_dans_la_meme_copie() {
    let projet = projet_git();
    let mut kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    demande(&projet, "tri");
    let premiere = session(&projet, 1);
    let code = dans_la_copie(&projet, &premiere);
    let identifiant = premiere.option("--session-id");
    coder(&premiere, "export.rs", "// export\n");
    poser(code.join("neuf.rs"), "// neuf\n");
    ecrire_dans(&code, "factory/plan.md", PLAN_A_FAIRE);
    ecrire_dans(&code, "factory/spec.md", "AC-700-1\n");

    kabiri.arreter_par("KILL");
    let _kabiri = lancer(&projet, "0");
    let reprise = session(&projet, 2);
    assert_eq!(reprise.lire("entree"), "/factory:improve export");
    assert_ne!(reprise.option("--session-id"), identifiant);
    assert_eq!(courant(&reprise), code);
    assert_eq!(sortie(&code, &["log", "-1", "--format=%s"]), "export.rs");
    assert_eq!(sortie(&code, &["status", "--porcelain"]), "?? neuf.rs");
    assert_eq!(lu(code.join(".kabiri/factory/plan.md")), PLAN_A_FAIRE);
    // Ses numéros sont relevés avant la session.
    assert!(lu(projet.memoire("factory/numeros.json")).contains("700"));
}

#[test]
fn REQ087_AC6_un_retour_coupe_se_termine_ou_s_annule_au_lancement() {
    let projet = projet_git();
    let tue = |etape: &str| lancer_et(&projet, "0", &[("KABIRI_ARRET_DU_RETOUR", etape)]);
    let mut kabiri = tue("avance");
    demande(&projet, "tri");
    let appel = session(&projet, 1);
    dans_la_copie(&projet, &appel);
    coder(&appel, "tri.rs", "// tri\n");
    ecrire_dans(&courant(&appel), "factory/spec.md", "tri\n");
    verdict(&appel, &["fait", "1"]);
    attendre_la_fin(&mut kabiri);
    assert_eq!(ticket(&projet, 1)["statut"], "en-cours");
    assert_eq!(lu(projet.memoire("factory/spec.md")), "Produit: demo\n");

    let mut kabiri = lancer(&projet, "0");
    attendre_statut(&projet, 1, "fait");
    assert_eq!(lu(projet.dossier.join("tri.rs")), "// tri\n");
    assert_eq!(lu(projet.memoire("factory/spec.md")), "tri\n");
    attendre_que("branche effacée", || {
        !references(&projet).contains("kabiri/")
    });
    pas_de_session(&projet, 2);

    // Coupé avant l'avance : un fichier modifié entre-temps n'est pas écrasé.
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    let mut kabiri = tue("note");
    demande(&projet, "filtre");
    let appel = session(&projet, 2);
    coder(&appel, "main.rs", "// filtre\n");
    verdict(&appel, &["fait", "2"]);
    attendre_la_fin(&mut kabiri);
    ecrire(&projet, "main.rs", "// à moi\n");

    let _kabiri = lancer(&projet, "0");
    let cause = attendre_blocage(&projet, 2);
    assert!(cause.contains("main.rs"), "{cause}");
    assert_eq!(lu(projet.dossier.join("main.rs")), "// à moi\n");
    pas_de_session(&projet, 3);
}

#[test]
fn REQ087_AC2_AC3_des_fichiers_non_commites_retiennent_le_retour_seul_retente() {
    let projet = projet_git();
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "tri");
    let appel = session(&projet, 1);
    dans_la_copie(&projet, &appel);
    coder(&appel, "tri.rs", "// tri\n");
    ecrire(&projet, "main.rs", "// à moi\n");
    let master = tete(&projet.dossier, "master");
    verdict(&appel, &["fait", "1"]);

    let cause = attendre_blocage(&projet, 1);
    assert_eq!(
        cause,
        "des fichiers du projet ne sont pas commités : main.rs. Mets-les de côté avec git stash -u, sans les commiter, puis remets le ticket dans « Prêt »."
    );
    assert_eq!(tete(&projet.dossier, "master"), master);
    assert_eq!(lu(projet.dossier.join("main.rs")), "// à moi\n");
    assert!(!projet.dossier.join("tri.rs").exists());
    assert_eq!(ticket(&projet, 1)["travail"], "fini");

    git(&projet, &["stash", "-u", "--quiet"]);
    remettre_dans_pret(&projet, 1);
    attendre_statut(&projet, 1, "fait");
    assert_eq!(lu(projet.dossier.join("tri.rs")), "// tri\n");
    pas_de_session(&projet, 2);
    // Sa carte « Fait » reste reliée à la commande, et à son coût.
    let commande = ticket(&projet, 1)["commande"].clone();
    let commande = commande.as_str().expect("commande");
    let historique = lu(projet.memoire("factory/suivis/historique.js"));
    assert!(
        historique.contains(&format!("\"debut\": \"{commande}\"")),
        "{historique}"
    );
}

#[test]
fn REQ087_AC4_une_demande_sans_commit_ramene_sa_memoire() {
    let projet = projet_git();
    let _kabiri = lancer(&projet, "0");
    let master = tete(&projet.dossier, "master");
    demande(&projet, "tri");
    let appel = session(&projet, 1);
    dans_la_copie(&projet, &appel);
    ecrire_dans(&courant(&appel), "factory/decisions.md", "DEC-001\n");
    verdict(&appel, &["fait", "1"]);
    attendre_statut(&projet, 1, "fait");
    assert_eq!(lu(projet.memoire("factory/decisions.md")), "DEC-001\n");
    assert_eq!(tete(&projet.dossier, "master"), master);
}

#[test]
fn REQ077_AC22_REQ080_AC10_la_reprise_garde_l_analyse_lue_dans_la_copie() {
    let projet = projet_git();
    fs::create_dir_all(projet.memoire("faux-analyses")).expect("faux claude");
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    let premier = session(&projet, 1);
    demande(&projet, "tri");
    analyse(&projet, 1).finir(r#"{"is_error": false, "result": "Trier.\nDépend de: aucun"}"#);
    attendre_que("analysé", || {
        ticket(&projet, 2)["analyse"]["etat"] == "terminée"
    });
    verdict(&premier, &["fait", "1"]);

    let chemin = ".kabiri/analyses/2.md";
    let lire_dans_la_session = |rang: usize| {
        let appel = session(&projet, rang);
        dans_la_copie(&projet, &appel);
        let consigne = appel.option("--append-system-prompt");
        assert!(consigne.contains(chemin), "{consigne}");
        assert_eq!(
            lu(courant(&appel).join(chemin)),
            lu(projet.dossier.join(chemin))
        );
        appel
    };
    let appel = lire_dans_la_session(2);
    verdict(&appel, &["bloqué", "2", "test rouge"]);
    attendre_echec(&projet, 2);
    remettre_dans_pret(&projet, 2);
    lire_dans_la_session(3);
    assert_eq!(ticket(&projet, 2)["analyse"]["etat"], "terminée");
    assert!(!dossier_d_analyse(&projet, 2).exists());
}

#[test]
fn REQ086_AC10_sans_copie_possible_le_ticket_revient_dans_a_trier() {
    let projet = projet_git();
    git(&projet, &["checkout", "--quiet", "--detach"]);
    let detache = tete(&projet.dossier, "HEAD");
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "tri");
    attendre_echec(&projet, 1);
    let cause = ticket(&projet, 1)["cause"].clone();
    assert_eq!(
        cause,
        "le projet n'est sur aucune branche : reviens sur une branche, puis réessaie"
    );
    pas_de_session(&projet, 1);
    assert_eq!(tete(&projet.dossier, "HEAD"), detache);
    assert_eq!(sortie(&projet.dossier, &["status", "--porcelain"]), "");
    assert!(!references(&projet).contains("kabiri/"));
    git(&projet, &["checkout", "--quiet", "master"]);

    // Un fichier à la place du dossier des copies.
    let code = copie_du_serveur(&projet).code();
    let copies = code.parent().and_then(Path::parent).expect("copies");
    let avant = etat_du_projet(&projet);
    fs::remove_dir_all(copies).expect("sans copie");
    poser(copies.to_path_buf(), "");
    remettre_dans_pret(&projet, 1);
    attendre_echec(&projet, 1);
    let cause = ticket(&projet, 1)["cause"].as_str().map(String::from);
    let cause = cause.expect("cause");
    assert!(
        cause.starts_with("Impossible de préparer la copie de travail"),
        "{cause}"
    );
    assert_eq!(etat_du_projet(&projet), avant);
    pas_de_session(&projet, 1);
    fs::remove_file(copies).expect("retiré");

    // Une session coupée, puis sa copie effacée : ni session, ni évolution inachevée.
    remettre_dans_pret(&projet, 1);
    session(&projet, 1).finir(&format!(r#"{{"is_error": true, "result": "{INSTANT}"}}"#));
    attendre_que("coupure", || pause(&projet)["genre"] == "coupure");
    fs::remove_dir_all(&code).expect("copie effacée");
    lever_la_pause(&projet);
    attendre_statut(&projet, 1, "à-trier");
    pas_de_session(&projet, 2);
    lever_la_pause(&projet);
    assert_eq!(donnees(&projet, "traitement")["attente"], Value::Null);

    // Effacée à la main, elle est recréée pour le ticket suivant.
    demande(&projet, "filtre");
    let appel = session(&projet, 2);
    dans_la_copie(&projet, &appel);
    assert_eq!(lu(code.join("main.rs")), "fn main() {}\n");
}

/// La session travaille dans le projet, sans copie.
fn dans_le_projet(projet: &Projet, appel: &Appel) {
    assert_eq!(courant(appel), projet.dossier);
    assert_eq!(appel.variable("KABIRI_PROJET"), None);
    let consigne = appel.option("--append-system-prompt");
    assert!(!consigne.contains("copie du projet"), "{consigne}");
}

#[test]
fn REQ086_AC9_un_ticket_commence_dans_le_projet_y_finit() {
    let projet = projet_git();
    reussie(projet.kanban(&["soumettre", "prêt"], "tri"));
    noter_le_travail(&projet, 1, Statut::EnCours, None);
    let _kabiri = lancer(&projet, "0");
    let appel = session(&projet, 1);
    dans_le_projet(&projet, &appel);
    verdict(&appel, &["fait", "1"]);
    attendre_statut(&projet, 1, "fait");
}

#[test]
fn REQ086_AC9_sans_depot_ni_commit_et_hors_des_demandes_rien_ne_change() {
    for avec_depot in [false, true] {
        let projet = projet();
        if avec_depot {
            git(&projet, &["init", "--quiet"]);
        }
        let _kabiri = lancer(&projet, "0");
        demande(&projet, "tri");
        dans_le_projet(&projet, &session(&projet, 1));
    }
    let projet = projet_git();
    let _kabiri = lancer(&projet, "0");
    agir(
        &projet,
        json!({"action": "creer", "statut": "prêt", "type": "audit"}),
    );
    let audit = session(&projet, 1);
    dans_le_projet(&projet, &audit);
    verdict(&audit, &["bloqué", "1", "rien"]);
    attendre_statut(&projet, 1, "à-trier");
    // « Terminer » finit une évolution du dossier principal, dans celui-ci.
    evolution_inachevee(&projet);
    let terminer = json!({"action": "terminer"}).to_string();
    attendre_que("terminer", || page(&projet, &terminer).0 == 200);
    let evolution = session(&projet, 2);
    dans_le_projet(&projet, &evolution);
    ecrire(&projet, ".kabiri/factory/plan.md", "Produit: demo\n");
    evolution.finir(REUSSIE);
    // L'atelier attend que la session du ticket soit finie.
    let atelier = json!({"action": "commencer-atelier", "idee": "outil"}).to_string();
    attendre_que("atelier", || page(&projet, &atelier).0 == 200);
    dans_le_projet(&projet, &session(&projet, 3));
}
