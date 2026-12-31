//! Deux demandes en développement en même temps, à travers Kabiri : départs, indépendance,
//! fins et arrêts.
#![allow(non_snake_case)]

mod commun;

use std::collections::HashSet;
use std::fs;
use std::process::Command;

use serde_json::{Value, json};

use commun::depot::{
    coder, commiter, commiter_en_copie, depenser_dans_la_copie, lu, poser, projet_a_fusionner,
    projet_git, projet_git_avec_analyses, sortie, tete,
};
use commun::{
    Appel, Projet, RETOUR_LOINTAIN, REUSSIE, Relais, agir, analyse, attendre_analyse,
    attendre_la_fin, attendre_que, attendre_statut, aucune_session, avec_une_commande,
    conclure_l_analyse, continuer, courant, dans_la_session, demande, donnees, dossier_d_analyse,
    dossier_de_session, ecrire, ecrire_limite, ecrire_message, git, kanban, lancer, lancer_et,
    lever_la_pause, pas_de_session, pause, projet, regler_les_developpements, remettre_dans_pret,
    reussie, script, session, ticket, verdict, vit,
};

/// Mène « un » puis « deux », chacun dans sa copie ; le faux claude tient leurs analyses.
fn deux_en_developpement(projet: &Projet) -> [Appel; 2] {
    demande(projet, "un");
    let une = session_de(projet, "un");
    demande(projet, "deux");
    analyser(projet, 1, "deux", "aucun");
    [une, session_de(projet, "deux")]
}

const COUPEE: &str = r#"{"is_error": true, "result": "limite"}"#;

/// La session en cours de la demande de ce texte.
fn session_de(projet: &Projet, texte: &str) -> Appel {
    let attendu = format!("/factory:improve {texte}");
    let mut rang = 0;
    attendre_que(&format!("session de « {texte} »"), || {
        let trouvee = (1..20).find(|&r| {
            let dossier = dossier_de_session(projet, r);
            // Tuée avec Kabiri, une session n'a pas écrit sa fin.
            fs::read_to_string(dossier.join("pid")).is_ok_and(|pid| vit(pid.trim()))
                && !dossier.join("fin").exists()
                && fs::read_to_string(dossier.join("entree")).is_ok_and(|e| e == attendu)
        });
        rang = trouvee.unwrap_or_default();
        trouvee.is_some()
    });
    session(projet, rang)
}

/// Le nombre de sessions lancées.
fn lancees(projet: &Projet) -> usize {
    let sessions = fs::read_dir(projet.memoire("sessions")).expect("sessions");
    sessions.count()
}

/// Attend la seconde qui suit le départ du ticket : un autre départ n'est plus retenu par son
/// heure, et un Kabiri qui peut en donner un le donne alors.
fn passer_son_heure(projet: &Projet, id: u64) {
    let depart = ticket(projet, id)["commande"]
        .as_str()
        .expect("départ")
        .to_string();
    attendre_que("la seconde suivante", || {
        let date = Command::new("date")
            .args(["-u", "+%Y-%m-%dT%H:%M:%SZ"])
            .output();
        reussie(date.expect("date")).trim() > depart.as_str()
    });
}

/// Finit l'analyse de rang `rang`, qui doit être celle de cette demande.
fn analyser(projet: &Projet, rang: usize, texte: &str, depend_de: &str) {
    let appel = analyse(projet, rang);
    let entree = appel.lire("entree");
    assert!(entree.contains(texte), "{entree}");
    conclure_l_analyse(&appel, depend_de);
}

fn en_developpement(projet: &Projet) -> Vec<u64> {
    let kanban = kanban(projet);
    let tickets = kanban["tickets"].as_array().expect("tickets").iter();
    let mut ids: Vec<u64> = tickets
        .filter(|t| t["statut"] == "en-cours")
        .filter_map(|t| t["id"].as_u64())
        .collect();
    ids.sort_unstable();
    ids
}

#[test]
fn REQ096_AC1_AC2_AC9_REQ077_AC3_AC21_REQ013_AC1_deux_demandes_avancent_la_troisieme_est_analysee()
{
    let projet = projet_git_avec_analyses();
    for texte in ["un", "deux", "trois"] {
        reussie(projet.kanban(&["soumettre", "prêt"], texte));
    }
    let _kabiri = lancer(&projet, "0");

    // #1 part sans analyse ; #2 puis #3 sont analysées pendant ce temps.
    let une = session_de(&projet, "un");
    analyse(&projet, 1);
    assert!(!dossier_d_analyse(&projet, 2).exists(), "une à la fois");
    analyser(&projet, 1, "deux", "#1");
    analyser(&projet, 2, "trois", "aucun");
    let trois = session_de(&projet, "trois");
    assert_eq!(en_developpement(&projet), [1, 3]);
    assert_eq!(ticket(&projet, 2)["statut"], "analyse");
    assert_eq!(ticket(&projet, 2)["depend_de"], json!([1]));
    let (code_1, code_3) = (courant(&une), courant(&trois));
    let dossier = projet.dossier.canonicalize().expect("chemin réel");
    assert_ne!(code_1, code_3);
    assert!(code_1 != dossier && code_3 != dossier);
    assert_ne!(une.option("--session-id"), trois.option("--session-id"));

    // Une analyse tourne à côté des deux développements ; aucun troisième ne démarre.
    demande(&projet, "quatre");
    let analyse_4 = analyse(&projet, 3);
    assert_eq!(en_developpement(&projet), [1, 3]);
    analyse_4.finir(COUPEE);
    attendre_analyse(&projet, 4, "échouée");
    passer_son_heure(&projet, 3);
    aucune_session(&projet, 3);

    // #2 attend que #1 soit dans « Fait », son travail arrivé dans le projet.
    coder(&une, "un.rs", "// un\n");
    verdict(&une, &["fait", "1"]);
    let deux = session_de(&projet, "deux");
    assert_eq!(ticket(&projet, 1)["statut"], "fait");
    assert_eq!(lu(courant(&deux).join("un.rs")), "// un\n");
    assert_eq!(en_developpement(&projet), [2, 3]);

    // #4, son analyse échouée, attend tous ceux qui la précédaient.
    verdict(&trois, &["fait", "3"]);
    attendre_statut(&projet, 3, "fait");
    aucune_session(&projet, 4);
    verdict(&deux, &["fait", "2"]);
    session_de(&projet, "quatre");
}

#[test]
fn REQ097_AC1_AC2_AC4_AC7_REQ096_AC3_AC8_REQ014_AC1_deux_tickets_separes_jusqu_a_la_fusion() {
    let projet = projet_a_fusionner();
    let lignes = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
    ecrire(&projet, "commun.txt", lignes);
    commiter(&projet, "commun");
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "un");
    demande(&projet, "deux");
    let appels = [session_de(&projet, "un"), session_de(&projet, "deux")];

    // Leurs commandes n'ont jamais la même heure, et chacun a sa session et son journal.
    let commande = |id| ticket(&projet, id)["commande"].clone();
    assert!(commande(1).is_string() && commande(2).is_string());
    assert_ne!(commande(1), commande(2));
    assert_eq!(donnees(&projet, "traitement")["sessions"], json!([1, 2]));
    let couts = [("journal un", "10"), ("journal deux", "11")];
    for (appel, (texte, heure)) in appels.iter().zip(couts) {
        let avant = format!("2026-01-02T{heure}:00:00Z");
        depenser_dans_la_copie(&projet, appel, &avant);
        ecrire_message(&projet, appel, ".jsonl", texte);
    }
    for (id, sien, autre) in [
        (1, "journal un", "journal deux"),
        (2, "journal deux", "journal un"),
    ] {
        let chemin = format!("/donnees/journal.json?ticket={id}");
        let journal = projet.requete_retenue(&chemin, &[]).corps;
        assert!(journal.contains(sien), "{journal}");
        assert!(!journal.contains(autre), "{journal}");
    }

    // Deux questions à la fois, répondues dans l'ordre inverse.
    let mut relais = appels.each_ref().map(Relais::de_la_session);
    relais[0].appeler(1, "Bash", json!({"command": "question-un"}));
    relais[1].appeler(1, "Bash", json!({"command": "question-deux"}));
    attendre_que("deux questions", || {
        kanban(&projet)["questions"][1].is_object()
    });
    let question = |marque: &str| {
        let questions = kanban(&projet)["questions"].clone();
        let mut questions = questions.as_array().expect("questions").iter();
        let trouvee = questions.find(|q| q["entree"]["command"] == marque);
        trouvee.expect("question")["id"].clone()
    };
    for (marque, accord) in [("question-deux", true), ("question-un", false)] {
        let action = json!({"action": "repondre", "question": question(marque), "accord": accord});
        agir(&projet, action);
    }
    assert_eq!(relais[0].decision(1)["behavior"], "deny");
    assert_eq!(relais[1].decision(1)["behavior"], "allow");

    // Les numéros ne se répètent pas.
    let numeros: Vec<String> = appels
        .iter()
        .map(|appel| {
            let mut commande = Command::new("bash");
            commande
                .arg(script(appel).with_file_name("numeros.sh"))
                .args(["réserver", "T=1", "REQ=1"]);
            let sortie = dans_la_session(&mut commande, appel).output();
            reussie(sortie.expect("numeros.sh"))
        })
        .collect();
    let tous: Vec<&str> = numeros.iter().flat_map(|n| n.split_whitespace()).collect();
    let distincts: HashSet<&str> = tous.iter().copied().filter(|m| m.contains('-')).collect();
    assert_eq!(distincts.len(), 4, "{numeros:?}");

    // Le même fichier, à deux endroits : les deux finissent en même temps.
    coder(&appels[0], "commun.txt", &lignes.replace("1\n", "un\n"));
    coder(&appels[1], "commun.txt", &lignes.replace("9\n", "neuf\n"));
    for (appel, id) in appels.iter().zip(["1", "2"]) {
        commun::kanban_sh(appel, &["fait", id]);
    }
    for appel in &appels {
        appel.finir(REUSSIE);
    }
    attendre_statut(&projet, 1, "fait");
    attendre_statut(&projet, 2, "fait");
    let attendu = "un\n2\n3\n4\n5\n6\n7\n8\nneuf\n";
    assert_eq!(lu(projet.dossier.join("commun.txt")), attendu);
    // L'un est entré tel quel, l'autre a été fusionné avec le projet à jour.
    let fusionnes = [1, 2].map(|id| ticket(&projet, id)["fusion"].is_object());
    assert_ne!(fusionnes[0], fusionnes[1]);
    assert_eq!(lancees(&projet), 2, "aucune session de fusion");

    // Le coût de chacun n'est compté qu'une fois.
    let historique = lu(projet.memoire("factory/suivis/historique.js"));
    let couts: Vec<f64> = ["un", "deux"]
        .iter()
        .map(|texte| {
            let marque = format!("\"arguments\": \"{texte}\"");
            let ligne = historique.lines().find(|l| l.contains(&marque));
            let ligne = ligne.expect("commande").trim_start_matches("demande(");
            let commande: Value = serde_json::from_str(ligne.trim_end_matches(");")).expect("JSON");
            let agents = commande["agents"].as_array().expect("agents").iter();
            agents.filter_map(|a| a["usd"].as_f64()).sum()
        })
        .collect();
    assert_eq!(couts, [0.75, 0.75]);

    // #4 n’aboutit pas : il revient en tête de « À trier », et Kabiri se met en pause.
    agir(&projet, json!({"action": "creer", "texte": "idée"}));
    demande(&projet, "trois");
    demande(&projet, "quatre");
    let trois = session_de(&projet, "trois");
    let quatre = session_de(&projet, "quatre");
    verdict(&trois, &["bloqué", "4", "test rouge"]);
    attendre_statut(&projet, 4, "à-trier");
    attendre_que("pause", || pause(&projet)["genre"] == "echec");
    let kanban = kanban(&projet);
    let tickets = kanban["tickets"].as_array().expect("tickets").iter();
    let a_trier: Vec<&Value> = tickets
        .filter(|t| t["statut"] == "à-trier")
        .map(|t| &t["id"])
        .collect();
    assert_eq!(a_trier, [4, 3]);

    // Pendant la pause, #5 va jusqu'à « Fait » : fusion, suite rouge et correction comprises.
    let rouge = projet.dossier.with_file_name("rouge");
    coder(&quatre, "quatre.rs", "// quatre\n");
    ecrire(&projet, "humain.rs", "// humain\n");
    commiter(&projet, "à la main");
    fs::write(&rouge, "").expect("témoin");
    verdict(&quatre, &["fait", "5"]);
    let correction = session(&projet, 5);
    assert_eq!(correction.lire("entree"), "/factory:fusion");
    assert_eq!(pause(&projet)["ticket"], 4);
    fs::remove_file(&rouge).expect("témoin");
    poser(courant(&correction).join("correctif.rs"), "// correctif\n");
    verdict(&correction, &["fait", "5"]);
    attendre_statut(&projet, 5, "fait");
    assert!(ticket(&projet, 5)["fusion"].is_object());
    for nom in ["quatre.rs", "humain.rs", "correctif.rs"] {
        assert!(projet.dossier.join(nom).exists(), "{nom}");
    }
    assert_eq!(pause(&projet)["genre"], "echec");
}

#[test]
fn REQ097_AC2_AC3_AC6_REQ014_AC1_AC3_l_echec_la_coupure_et_l_arret_d_un_ticket_laissent_l_autre() {
    let projet = projet_git_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    let [une, deux] = deux_en_developpement(&projet);

    // #1 n'aboutit pas : pause. Rien ne démarre ni ne s'analyse, #2 va jusqu'à « Fait ».
    verdict(&une, &["bloqué", "1", "test rouge"]);
    attendre_statut(&projet, 1, "à-trier");
    attendre_que("pause", || pause(&projet)["genre"] == "echec");
    assert_eq!(ticket(&projet, 1)["cause"], "test rouge");
    // Mise dans « Prêt » : la pause se lève, puis revient avec une coupure.
    assert_eq!(continuer(&projet).0, 200);
    demande(&projet, "trois");
    analyser(&projet, 2, "trois", "aucun");
    let trois = session_de(&projet, "trois");
    trois.finir(COUPEE);
    attendre_que("coupure", || pause(&projet)["genre"] == "coupure");
    demande(&projet, "quatre");
    attendre_que("pause levée", || pause(&projet).is_null());
    analyser(&projet, 3, "quatre", "aucun");
    // Repris en premier, il a gardé sa place : « quatre » attend.
    let reprise = session_de(&projet, "trois");
    attendre_analyse(&projet, 4, "terminée");
    assert_eq!(en_developpement(&projet), [2, 3]);
    assert_eq!(lancees(&projet), 4);

    // Coupé de nouveau, il reste dans « Développement » avec sa cause.
    reprise.finir(COUPEE);
    attendre_que("coupure", || pause(&projet)["genre"] == "coupure");
    assert_eq!(ticket(&projet, 3)["statut"], "en-cours");
    assert!(ticket(&projet, 3)["cause"].is_string());
    demande(&projet, "cinq");
    attendre_que("pause levée", || pause(&projet).is_null());
    let reprise = session_de(&projet, "trois");
    analyse(&projet, 4);
    demande(&projet, "six");
    reprise.finir(COUPEE);
    attendre_que("coupure", || pause(&projet)["genre"] == "coupure");

    // En pause, l'analyse en cours finit, aucune autre ne commence, et #2 va au bout.
    analyser(&projet, 4, "cinq", "aucun");
    attendre_analyse(&projet, 5, "terminée");
    verdict(&deux, &["fait", "2"]);
    attendre_statut(&projet, 2, "fait");
    aucune_session(&projet, lancees(&projet) + 1);
    assert!(!dossier_d_analyse(&projet, 5).exists());
    assert_eq!(ticket(&projet, 6)["statut"], "prêt");
    assert_eq!(pause(&projet)["genre"], "coupure");

    // La coupée s'arrête pendant que rien ne la gêne, puis #4 et #5 partent ensemble.
    agir(&projet, json!({"action": "arreter-le-ticket", "id": 3}));
    assert_eq!(ticket(&projet, 3)["cause"], "arrêté à ta demande");
    lever_la_pause(&projet);
    let quatre = session_de(&projet, "quatre");
    let cinq = session_de(&projet, "cinq");

    // Un ticket coupé s'arrête pendant que l'autre travaille.
    quatre.finir(COUPEE);
    attendre_que("coupure", || pause(&projet)["genre"] == "coupure");
    agir(&projet, json!({"action": "arreter-le-ticket", "id": 4}));
    assert_eq!(ticket(&projet, 4)["statut"], "à-trier");
    assert!(cinq.processus().iter().all(|p| vit(p)));
    assert_eq!(en_developpement(&projet), [5]);

    // Un ticket à la session active aussi.
    lever_la_pause(&projet);
    demande(&projet, "six");
    analyser(&projet, 5, "six", "aucun");
    let six = session_de(&projet, "six");
    let processus = six.processus();
    agir(&projet, json!({"action": "arreter-le-ticket", "id": 6}));
    assert!(!processus.iter().any(|p| vit(p)), "{processus:?}");
    assert_eq!(ticket(&projet, 6)["statut"], "à-trier");
    assert!(cinq.processus().iter().all(|p| vit(p)));
    coder(&cinq, "cinq.rs", "// cinq\n");
    verdict(&cinq, &["fait", "5"]);
    attendre_statut(&projet, 5, "fait");
}

#[test]
fn REQ079_AC5_REQ001_AC4_l_analyse_arretee_laisse_le_developpement_et_l_arret_de_kabiri_les_arrete_tous()
 {
    let projet = projet_git_avec_analyses();
    let mut kabiri = lancer(&projet, "0");
    demande(&projet, "un");
    let une = session_de(&projet, "un");
    demande(&projet, "deux");
    let analyse_2 = analyse(&projet, 1);
    demande(&projet, "trois");
    let processus = analyse_2.processus();

    agir(&projet, json!({"action": "arreter-l-analyse", "id": 2}));
    assert!(!processus.iter().any(|p| vit(p)), "{processus:?}");
    assert_eq!(ticket(&projet, 2)["statut"], "à-trier");
    assert_eq!(pause(&projet), Value::Null);
    assert!(une.processus().iter().all(|p| vit(p)));
    // La demande suivante avance.
    analyser(&projet, 2, "trois", "aucun");
    let trois = session_de(&projet, "trois");
    assert_eq!(en_developpement(&projet), [1, 3]);

    let mut vivants = une.processus().to_vec();
    vivants.extend(trois.processus());
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    assert!(!vivants.iter().any(|p| vit(p)), "{vivants:?}");
    assert_eq!(en_developpement(&projet), [1, 3]);
}

#[test]
fn REQ099_AC2_a_un_developpement_les_suivantes_sont_analysees_puis_developpees_une_a_une() {
    let projet = projet_git();
    commun::un_seul_developpement(&projet);
    let _kabiri = lancer(&projet, "0");
    for texte in ["un", "deux", "trois"] {
        demande(&projet, texte);
    }
    let une = session_de(&projet, "un");
    attendre_analyse(&projet, 2, "terminée");
    attendre_analyse(&projet, 3, "terminée");
    passer_son_heure(&projet, 1);
    aucune_session(&projet, 2);
    verdict(&une, &["fait", "1"]);
    let deux = session_de(&projet, "deux");
    passer_son_heure(&projet, 2);
    aucune_session(&projet, 3);
    assert_eq!(en_developpement(&projet), [2]);
    verdict(&deux, &["fait", "2"]);
    session_de(&projet, "trois");
}

#[test]
fn REQ096_AC6_sans_copie_possible_un_seul_ticket_est_en_developpement() {
    // Sans dépôt.
    let sans_depot = projet();
    let _kabiri = lancer(&sans_depot, "0");
    demande(&sans_depot, "un");
    let _une = session_de(&sans_depot, "un");
    demande(&sans_depot, "deux");
    attendre_analyse(&sans_depot, 2, "terminée");
    passer_son_heure(&sans_depot, 1);
    aucune_session(&sans_depot, 2);

    // Un sous-module arrivé pendant qu'un ticket est dans sa copie.
    let avec_module = projet_git();
    let _kabiri = lancer(&avec_module, "0");
    demande(&avec_module, "un");
    let _une = session_de(&avec_module, "un");
    let module = format!("160000,{},module", tete(&avec_module.dossier, "HEAD"));
    git(
        &avec_module,
        &["update-index", "--add", "--cacheinfo", &module],
    );
    fs::create_dir(avec_module.dossier.join("module")).expect("sous-module");
    git(&avec_module, &["commit", "--quiet", "-m", "module"]);
    assert_eq!(sortie(&avec_module.dossier, &["status", "--porcelain"]), "");
    demande(&avec_module, "deux");
    attendre_analyse(&avec_module, 2, "terminée");
    passer_son_heure(&avec_module, 1);
    aucune_session(&avec_module, 2);
    pas_de_session(&avec_module, 3);
    assert_eq!(pause(&avec_module), Value::Null);
    assert_eq!(ticket(&avec_module, 2)["statut"], "analyse");
}

#[test]
fn REQ100_AC1_REQ001_AC8_REQ014_AC4_deux_tickets_reprennent_chacun_dans_sa_copie() {
    let projet = projet_git_avec_analyses();
    let mut kabiri = lancer(&projet, "0");
    let mut appels = deux_en_developpement(&projet);
    let codes = appels.each_ref().map(courant);
    assert_ne!(codes[0], codes[1]);
    for (code, nom) in codes.iter().zip(["un", "deux"]) {
        poser(code.join(format!("{nom}.rs")), nom);
        commiter_en_copie(code, nom);
        poser(code.join("neuf.rs"), nom);
        poser(
            code.join(".kabiri/factory/plan.md"),
            &format!("plan {nom}\n"),
        );
    }

    // Tué, puis arrêté normalement.
    for (signal, deja) in [("KILL", 2), ("TERM", 4)] {
        let mut anciens = Vec::new();
        for appel in &appels {
            anciens.extend(avec_une_commande(appel));
        }
        kabiri.arreter_par(signal);
        if signal == "KILL" {
            assert!(anciens.iter().all(|p| vit(p)), "{anciens:?}");
        }
        kabiri = lancer(&projet, "0");
        let reprises = ["un", "deux"].map(|texte| session_de(&projet, texte));
        assert!(!anciens.iter().any(|p| vit(p)), "{signal} {anciens:?}");
        for ((reprise, ancienne), (code, nom)) in reprises
            .iter()
            .zip(&appels)
            .zip(codes.iter().zip(["un", "deux"]))
        {
            assert_eq!(&courant(reprise), code);
            assert_ne!(
                reprise.option("--session-id"),
                ancienne.option("--session-id")
            );
            assert_eq!(sortie(code, &["log", "-1", "--format=%s"]), nom);
            assert_eq!(sortie(code, &["status", "--porcelain"]), "?? neuf.rs");
            assert_eq!(lu(code.join("neuf.rs")), nom);
            let plan = lu(code.join(".kabiri/factory/plan.md"));
            assert_eq!(plan, format!("plan {nom}\n"));
        }
        aucune_session(&projet, deja + 3);
        assert_eq!(en_developpement(&projet), [1, 2]);
        appels = reprises;
    }
}

#[test]
fn REQ100_AC2_les_sessions_restees_puis_le_retour_coupe_puis_les_tickets() {
    let projet = projet_git_avec_analyses();
    let mut kabiri = lancer_et(&projet, "0", &[("KABIRI_ARRET_DU_RETOUR", "note")]);
    let [une, deux] = deux_en_developpement(&projet);
    let code = courant(&une);
    let anciens = une.processus();
    coder(&deux, "deux.rs", "// deux\n");
    verdict(&deux, &["fait", "2"]);
    attendre_la_fin(&mut kabiri);
    assert!(anciens.iter().all(|p| vit(p)), "{anciens:?}");
    assert_eq!(en_developpement(&projet), [1, 2]);
    assert!(!projet.dossier.join("deux.rs").exists());

    let _kabiri = lancer(&projet, "0");
    // Arrêtées dès avant l'annonce de la page, que le retour et les tickets suivent.
    assert!(!anciens.iter().any(|p| vit(p)), "{anciens:?}");
    let reprise = session_de(&projet, "un");
    assert_eq!(ticket(&projet, 2)["statut"], "fait");
    assert_eq!(lu(projet.dossier.join("deux.rs")), "// deux\n");
    assert_eq!(courant(&reprise), code);
    aucune_session(&projet, 4);
}

#[test]
fn REQ100_AC3_REQ099_AC3_le_reglage_vaut_a_la_reprise_et_a_chaque_depart() {
    let projet = projet_git_avec_analyses();
    let mut kabiri = lancer(&projet, "0");
    deux_en_developpement(&projet);
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));

    // Réglé sur 1 : l'un après l'autre, et « trois » ne passe pas devant.
    regler_les_developpements(&projet, 1);
    let _kabiri = lancer(&projet, "0");
    let une = session_de(&projet, "un");
    demande(&projet, "trois");
    analyser(&projet, 2, "trois", "aucun");
    attendre_analyse(&projet, 3, "terminée");
    passer_son_heure(&projet, 1);
    aucune_session(&projet, 4);
    verdict(&une, &["fait", "1"]);
    let deux = session_de(&projet, "deux");
    passer_son_heure(&projet, 2);
    aucune_session(&projet, 5);

    // De 1 à 2 sans relancer : la demande prête démarre.
    regler_les_developpements(&projet, 2);
    let trois = session_de(&projet, "trois");
    assert_eq!(en_developpement(&projet), [2, 3]);

    // De 2 à 1 : les deux finissent, et aucune autre ne démarre avant.
    regler_les_developpements(&projet, 1);
    demande(&projet, "quatre");
    analyser(&projet, 3, "quatre", "aucun");
    attendre_analyse(&projet, 4, "terminée");
    verdict(&deux, &["fait", "2"]);
    attendre_statut(&projet, 2, "fait");
    aucune_session(&projet, 6);
    assert!(trois.processus().iter().all(|p| vit(p)));
    verdict(&trois, &["fait", "3"]);
    attendre_statut(&projet, 3, "fait");
    session_de(&projet, "quatre");
}

#[test]
fn REQ100_AC4_le_travail_d_avant_la_mise_a_jour_est_retrouve() {
    let projet = projet_git();
    let mut kabiri = lancer(&projet, "0");
    demande(&projet, "gardé");
    let garde = session_de(&projet, "gardé");
    coder(&garde, "garde.rs", "// gardé\n");
    verdict(&garde, &["bloqué", "1", "test rouge"]);
    attendre_statut(&projet, 1, "à-trier");
    lever_la_pause(&projet);
    demande(&projet, "en cours");
    let en_cours = session_de(&projet, "en cours");
    let code = courant(&en_cours);
    coder(&en_cours, "cours.rs", "// cours\n");
    poser(code.join("neuf.rs"), "// neuf\n");
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    // Une version précédente ne notait pas l'emplacement d'un ticket.
    let etat = code.parent().expect("dossier des copies");
    for id in [1, 2] {
        fs::remove_file(etat.join(format!("tickets/{id}/emplacement"))).expect("note");
    }

    let _kabiri = lancer(&projet, "0");
    let reprise = session_de(&projet, "en cours");
    assert_eq!(courant(&reprise), code);
    assert_eq!(lu(code.join("cours.rs")), "// cours\n");
    assert_eq!(lu(code.join("neuf.rs")), "// neuf\n");
    coder(&reprise, "neuf.rs", "// neuf\n");
    verdict(&reprise, &["fait", "2"]);
    attendre_statut(&projet, 2, "fait");
    remettre_dans_pret(&projet, 1);
    let reprise = session_de(&projet, "gardé");
    assert_eq!(lu(courant(&reprise).join("garde.rs")), "// gardé\n");
}

#[test]
fn REQ097_AC2_la_limite_d_un_ticket_laisse_l_autre_aller_jusqu_a_fait() {
    let projet = projet_git_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    let [une, deux] = deux_en_developpement(&projet);
    ecrire_limite(&projet, &une, RETOUR_LOINTAIN);
    attendre_que("limite", || pause(&projet)["genre"] == "limite");
    assert!(deux.processus().iter().all(|p| vit(p)));

    coder(&deux, "deux.rs", "// deux\n");
    verdict(&deux, &["fait", "2"]);
    attendre_statut(&projet, 2, "fait");
    assert_eq!(lu(projet.dossier.join("deux.rs")), "// deux\n");
    assert_eq!(ticket(&projet, 1)["statut"], "en-cours");
    assert_eq!(pause(&projet)["ticket"], 1);
    assert_eq!(pause(&projet)["fin"], "2100-01-01T00:00:00Z");
}

#[test]
fn REQ100_AC2_REQ014_AC1_AC4_REQ097_AC2_un_retour_bloque_au_lancement_laisse_reprendre_l_autre() {
    let projet = projet_git_avec_analyses();
    let mut kabiri = lancer_et(&projet, "0", &[("KABIRI_ARRET_DU_RETOUR", "note")]);
    let [une, deux] = deux_en_developpement(&projet);
    let code = courant(&une);
    // « trois » est prête à partir, « quatre » en cours d'analyse.
    demande(&projet, "trois");
    analyser(&projet, 2, "trois", "aucun");
    attendre_analyse(&projet, 3, "terminée");
    demande(&projet, "quatre");
    analyse(&projet, 3);
    coder(&deux, "deux.rs", "// deux\n");
    verdict(&deux, &["fait", "2"]);
    attendre_la_fin(&mut kabiri);
    ecrire(&projet, "deux.rs", "// à moi\n");

    let _kabiri = lancer(&projet, "0");
    let reprise = session_de(&projet, "un");
    assert_eq!(courant(&reprise), code);
    assert_eq!(ticket(&projet, 2)["statut"], "à-trier");
    let cause = ticket(&projet, 2)["cause"].to_string();
    assert!(cause.contains("deux.rs"), "{cause}");
    assert_eq!(lu(projet.dossier.join("deux.rs")), "// à moi\n");
    // Sans « Continuer » : la pause reste, et rien d'autre ne démarre ni ne s'analyse.
    assert_eq!(pause(&projet)["ticket"], 2);
    aucune_session(&projet, 4);
    assert!(!dossier_d_analyse(&projet, 4).exists());
    assert_eq!(ticket(&projet, 3)["statut"], "analyse");
    assert_eq!(en_developpement(&projet), [1]);
}
