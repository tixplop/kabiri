//! L'atelier mené depuis la page : le commencer, l'arrêter, le reprendre, un seul à la fois.
#![allow(non_snake_case)]

mod commun;

use std::fs;

use serde_json::{Value, json};

use commun::{
    Appel, FICHIER_KANBAN, Projet, REUSSIE, Relais, attendre_que, attente, aucune_session, demande,
    donnees, ecrire, kanban, lancer, page, projet, reussie, session, suivi_sh, ticket, vit,
};

const IDEE: &str = "un carnet de recettes pour retrouver vite ce que je cuisine";
const EN_COURS: &str =
    "Un atelier est en cours. Finis-le ou arrête-le avant d'en commencer un autre.";

/// Ce que la page lit de l'atelier.
fn atelier(projet: &Projet) -> Value {
    donnees(projet, "atelier")
}

fn action(projet: &Projet, action: Value) -> (u16, Value) {
    page(projet, &action.to_string())
}

fn commencer(projet: &Projet) -> (u16, Value) {
    action(projet, json!({"action": "commencer-atelier", "idee": IDEE}))
}

fn reprendre(projet: &Projet) -> (u16, Value) {
    action(projet, json!({"action": "reprendre-atelier"}))
}

fn arreter(projet: &Projet) -> (u16, Value) {
    action(projet, json!({"action": "arreter-atelier"}))
}

fn fait(reponse: (u16, Value)) -> Value {
    assert_eq!(reponse.0, 200, "{}", reponse.1);
    reponse.1
}

fn refus(reponse: (u16, Value), message: &str) {
    assert_eq!((reponse.0, &reponse.1["erreur"]), (400, &json!(message)));
}

fn attendre_etat(projet: &Projet, etat: &str) {
    attendre_que(etat, || atelier(projet)["etat"] == etat);
}

/// La spec telle que `factory:ideate` la tient.
fn spec(projet: &Projet, statut: &str) {
    let texte = format!("# Recettes\nAtelier: {statut}\nSlug: recettes\n\n## But\n");
    ecrire(projet, ".kabiri/specs/produit.md", &texte);
}

fn suivi(projet: &Projet) -> Value {
    let texte = fs::read_to_string(projet.memoire("factory/suivis/suivi.json")).expect("suivi");
    serde_json::from_str(&texte).expect("JSON")
}

/// Le suivi d'une construction lancée hors de Kabiri.
fn construction(projet: &Projet) {
    let texte = json!({"commande": "build", "statut": "en-cours", "debut": "2026-01-02T10:00:00Z"});
    ecrire(
        projet,
        ".kabiri/factory/suivis/suivi.json",
        &texte.to_string(),
    );
}

/// Fait commencer la session en cours dans le passé : suivi.sh date à la seconde, et un appel daté
/// du début d'un suivi clos dans la même seconde ne compterait pas.
fn antidater(projet: &Projet) {
    let debut = suivi(projet)["debut"].as_str().expect("début").to_string();
    for nom in ["suivi.json", "atelier.json"] {
        let fichier = projet.memoire("factory/suivis").join(nom);
        let texte = fs::read_to_string(&fichier).expect(nom);
        fs::write(&fichier, texte.replace(&debut, "2026-01-02T10:00:00Z")).expect(nom);
    }
}

/// Un appel au modèle dans la transcription de la session, puis une étape, comme la session
/// l'écrit : le suivi en tire le coût.
fn depenser(projet: &Projet, session: &Appel) {
    let id = session.option("--session-id");
    let claude = projet.cache.join("claude");
    let dossier = claude.join("projects/p");
    fs::create_dir_all(&dossier).expect("transcriptions");
    let date = suivi(projet)["debut"].as_str().expect("début").to_string();
    let ligne = format!(
        r#"{{"timestamp":"{date}","message":{{"id":"m1","model":"claude-opus-4-8","usage":{{"input_tokens":100000,"output_tokens":10000}}}}}}"#
    );
    fs::write(dossier.join(format!("{id}.jsonl")), ligne + "\n").expect("transcription");
    suivi_sh(projet, &["étape", "comportements", "en-cours"], Some(&id));
}

#[test]
fn REQ015_AC1_aucun_ticket_ne_demarre_pendant_un_atelier_ou_une_construction() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    fait(commencer(&projet));
    let _atelier = session(&projet, 1);
    demande(&projet, "export");
    assert_eq!(attente(&projet), json!({"genre": "atelier"}));
    // Le suivi clos à la validation, la session encore là : le ticket attend sa fin.
    suivi_sh(&projet, &["fin", "terminé"], None);
    assert_eq!(attente(&projet), json!({"genre": "atelier"}));
    aucune_session(&projet, 2);
    assert_eq!(ticket(&projet, 1)["statut"], "prêt");

    construction(&projet);
    fait(arreter(&projet));
    attendre_etat(&projet, "arrete");
    assert_eq!(attente(&projet), json!({"genre": "construction"}));
    aucune_session(&projet, 2);
    assert_eq!(ticket(&projet, 1)["statut"], "prêt");
}

#[test]
fn REQ016_AC1_l_atelier_demarre_et_ses_questions_vont_dans_l_onglet_atelier() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    for vide in [json!({}), json!({"idee": " \n "})] {
        let mut demande = vide;
        demande["action"] = json!("commencer-atelier");
        refus(
            action(&projet, demande),
            "Écris ton idée en une phrase avant de commencer.",
        );
    }
    refus(reprendre(&projet), "aucun atelier à reprendre");
    refus(arreter(&projet), "aucun atelier à arrêter");
    assert_eq!(atelier(&projet)["etat"], "aucun");

    let corps = fait(commencer(&projet));
    assert_eq!(corps["atelier"]["etat"], "en-cours");
    let appel = session(&projet, 1);
    assert_eq!(appel.lire("entree"), format!("/factory:ideate {IDEE}"));
    assert!(
        appel
            .option("--append-system-prompt")
            .contains("mène l'atelier")
    );
    assert_eq!(suivi(&projet)["commande"], "ideate");
    assert_eq!(suivi(&projet)["arguments"], IDEE);

    let mut relais = Relais::de_la_session(&projet, &appel);
    let question = json!({"questions": [{"question": "Pour qui ?"}]});
    relais.appeler(1, "AskUserQuestion", question.clone());
    attendre_que("question", || {
        projet.memoire(FICHIER_KANBAN).exists() && kanban(&projet)["questions"][0].is_object()
    });
    let posee = kanban(&projet)["questions"][0].clone();
    assert_eq!(posee["activite"], "atelier");
    assert_eq!(posee["entree"], question);
}

#[test]
fn REQ016_AC3_la_page_lit_les_phases_celle_en_cours_et_le_cout() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    fait(commencer(&projet));
    let premiere = session(&projet, 1);
    let lu = atelier(&projet);
    assert_eq!(
        lu["phases"],
        json!([
            "Problème",
            "Périmètre",
            "Comportements",
            "Contraintes",
            "Interface",
            "Relecture",
            "Validation"
        ])
    );
    // La spec pas encore écrite : la première phase.
    assert_eq!(lu["phase"], 1);
    assert_eq!(lu["cout"], 0.0);

    spec(&projet, "en cours · Phase: 3");
    antidater(&projet);
    depenser(&projet, &premiere);
    let cout = suivi(&projet)["cout"]["usd"].as_f64().expect("coût");
    assert!(cout > 0.0);
    let lu = atelier(&projet);
    assert_eq!((&lu["phase"], &lu["cout"]), (&json!(3), &json!(cout)));

    // Arrêté puis repris : le coût de l'atelier reste, pas seulement celui de la dernière session.
    fait(arreter(&projet));
    attendre_etat(&projet, "arrete");
    assert_eq!(atelier(&projet)["cout"], json!(cout));
    fait(reprendre(&projet));
    session(&projet, 2);
    assert_eq!(atelier(&projet)["cout"], json!(cout));

    // La spec validée, la session pas encore finie : la dernière phase.
    spec(&projet, "terminé");
    let lu = atelier(&projet);
    assert_eq!((&lu["etat"], &lu["phase"]), (&json!("en-cours"), &json!(7)));
}

#[test]
fn REQ017_AC1_arreter_libere_les_tickets_et_l_atelier_reprend_a_la_meme_phase() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    fait(commencer(&projet));
    let premiere = session(&projet, 1);
    let processus = premiere.processus();
    demande(&projet, "export");
    // Arrêté avant que la spec existe : l'idée est redonnée à la reprise.
    fait(arreter(&projet));
    attendre_etat(&projet, "arrete");
    attendre_que("session arrêtée", || !processus.iter().any(|p| vit(p)));
    let export = session(&projet, 2);
    assert_eq!(export.lire("entree"), "/factory:improve export");
    reussie(projet.kanban(&["fait", "1"], ""));
    export.finir(REUSSIE);
    attendre_que("atelier possible", || atelier(&projet)["raison"].is_null());

    fait(reprendre(&projet));
    let deuxieme = session(&projet, 3);
    assert_eq!(deuxieme.lire("entree"), format!("/factory:ideate {IDEE}"));
    spec(&projet, "en cours · Phase: 2");
    fait(arreter(&projet));
    attendre_etat(&projet, "arrete");
    let lu = atelier(&projet);
    assert_eq!(
        (&lu["phase"], &lu["raison"], &lu["cause"]),
        (&json!(2), &Value::Null, &json!(""))
    );
    assert_eq!(suivi(&projet)["statut"], "arrêté");

    fait(reprendre(&projet));
    assert_eq!(session(&projet, 4).lire("entree"), "/factory:ideate");
    let lu = atelier(&projet);
    assert_eq!((&lu["etat"], &lu["phase"]), (&json!("en-cours"), &json!(2)));
}

#[test]
fn REQ017_AC2_kabiri_arrete_en_phase_3_propose_de_reprendre_en_phase_3() {
    // Arrêt demandé, puis programme tué sans pouvoir rien faire.
    for signal in ["TERM", "KILL"] {
        let projet = projet();
        let mut kabiri = lancer(&projet, "0");
        fait(commencer(&projet));
        session(&projet, 1);
        spec(&projet, "en cours · Phase: 3");
        kabiri.arreter_par(signal);

        let _kabiri = lancer(&projet, "0");
        let lu = atelier(&projet);
        assert_eq!(
            (&lu["etat"], &lu["phase"]),
            (&json!("arrete"), &json!(3)),
            "{signal}"
        );
        assert_eq!(suivi(&projet)["statut"], "arrêté", "{signal}");
        // Les tickets ne l'attendent pas.
        assert_eq!(attente(&projet), Value::Null, "{signal}");
        fait(reprendre(&projet));
        assert_eq!(session(&projet, 2).lire("entree"), "/factory:ideate");
    }
}

#[test]
fn REQ017_AC3_un_ticket_ou_une_construction_en_cours_empeche_l_atelier_avec_la_raison() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    let export = session(&projet, 1);
    for (verbe, faire) in [
        ("commencer", commencer as fn(&Projet) -> (u16, Value)),
        ("reprendre", reprendre),
    ] {
        if verbe == "reprendre" {
            spec(&projet, "en cours · Phase: 2");
        }
        let raison =
            format!("Le ticket #1 est en cours. L'atelier pourra {verbe} quand il sera fini.");
        assert_eq!(atelier(&projet)["raison"], json!(raison));
        refus(faire(&projet), &raison);
    }
    reussie(projet.kanban(&["fait", "1"], ""));
    export.finir(REUSSIE);
    attendre_que("atelier possible", || atelier(&projet)["raison"].is_null());

    construction(&projet);
    let raison = "Une construction est en cours. L'atelier pourra reprendre quand elle sera finie.";
    assert_eq!(atelier(&projet)["raison"], raison);
    refus(reprendre(&projet), raison);
    fs::remove_dir_all(projet.memoire("specs")).expect("specs");
    let raison = "Une construction est en cours. L'atelier pourra commencer quand elle sera finie.";
    assert_eq!(atelier(&projet)["raison"], raison);
    refus(commencer(&projet), raison);
    aucune_session(&projet, 2);
}

#[test]
fn REQ017_AC4_pas_de_second_atelier_tant_que_le_premier_n_est_pas_valide() {
    const INACHEVE: &str =
        "Un atelier n'est pas terminé. Reprends-le avant d'en commencer un autre.";
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    fait(commencer(&projet));
    let premiere = session(&projet, 1);
    refus(commencer(&projet), EN_COURS);
    refus(reprendre(&projet), EN_COURS);

    // Coupée : la cause est dite, et l'atelier reste à finir.
    premiere.finir(r#"{"is_error": true, "result": "limite d'usage atteinte"}"#);
    attendre_etat(&projet, "arrete");
    assert_eq!(atelier(&projet)["cause"], "limite d'usage atteinte");
    refus(commencer(&projet), INACHEVE);

    // Une session finie sans validation ne le termine pas.
    fait(reprendre(&projet));
    let deuxieme = session(&projet, 2);
    spec(&projet, "en cours · Phase: 7");
    deuxieme.finir(REUSSIE);
    attendre_etat(&projet, "arrete");
    refus(commencer(&projet), INACHEVE);

    fait(reprendre(&projet));
    let troisieme = session(&projet, 3);
    spec(&projet, "terminé");
    troisieme.finir(REUSSIE);
    attendre_etat(&projet, "aucun");
    fait(commencer(&projet));
    session(&projet, 4);
}

#[test]
fn REQ017_AC1_un_atelier_de_terminal_reste_ouvert_s_arrete_depuis_la_page() {
    let projet = projet();
    suivi_sh(&projet, &["début", "ideate", IDEE], None);
    spec(&projet, "en cours · Phase: 4");
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");
    let lu = atelier(&projet);
    assert_eq!((&lu["etat"], &lu["phase"]), (&json!("en-cours"), &json!(4)));
    refus(commencer(&projet), EN_COURS);
    refus(reprendre(&projet), EN_COURS);

    let corps = fait(arreter(&projet));
    assert_eq!(corps["atelier"]["etat"], "arrete");
    // Le ticket repart : son suivi remplace celui de l'atelier, rangé dans l'historique.
    let export = session(&projet, 1);
    assert_eq!(export.lire("entree"), "/factory:improve export");
    let historique =
        fs::read_to_string(projet.memoire("factory/suivis/historique.js")).expect("historique");
    let atelier_clos = historique.lines().any(|ligne| {
        ligne.contains(r#""commande": "ideate""#) && ligne.contains(r#""statut": "arrêté""#)
    });
    assert!(atelier_clos, "{historique}");
    reussie(projet.kanban(&["fait", "1"], ""));
    export.finir(REUSSIE);
    attendre_que("atelier possible", || atelier(&projet)["raison"].is_null());
    fait(reprendre(&projet));
    assert_eq!(session(&projet, 2).lire("entree"), "/factory:ideate");
}

#[test]
fn REQ017_AC4_une_session_reussie_sans_spec_ne_valide_pas_l_atelier() {
    let projet = projet();
    // La spec d'un atelier validé avant celui-ci.
    ecrire(
        &projet,
        ".kabiri/specs/ancienne.md",
        "# Ancienne\nAtelier: terminé\n",
    );
    let _kabiri = lancer(&projet, "0");
    fait(commencer(&projet));
    session(&projet, 1).finir(REUSSIE);
    attendre_etat(&projet, "arrete");
    assert_eq!(suivi(&projet)["statut"], "arrêté");
    refus(
        commencer(&projet),
        "Un atelier n'est pas terminé. Reprends-le avant d'en commencer un autre.",
    );
    fait(reprendre(&projet));
    assert_eq!(
        session(&projet, 2).lire("entree"),
        format!("/factory:ideate {IDEE}")
    );
}

#[test]
fn REQ017_AC4_une_idee_abandonnee_termine_l_atelier() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    fait(commencer(&projet));
    let premiere = session(&projet, 1);
    // L'abandon tel que `factory:ideate` le fait.
    spec(&projet, "en cours · Phase: 1");
    let abandonnees = projet.memoire("factory/idees-abandonnees");
    fs::create_dir_all(&abandonnees).expect("idées abandonnées");
    fs::rename(
        projet.memoire("specs/produit.md"),
        abandonnees.join("produit.md"),
    )
    .expect("spec déplacée");
    suivi_sh(&projet, &["fin", "terminé", "idée abandonnée"], None);
    premiere.finir(REUSSIE);

    attendre_etat(&projet, "aucun");
    fait(commencer(&projet));
    assert_eq!(
        session(&projet, 2).lire("entree"),
        format!("/factory:ideate {IDEE}")
    );
}
