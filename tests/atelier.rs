//! L'atelier mené depuis la page : le commencer, l'arrêter, le reprendre, un seul à la fois.
#![allow(non_snake_case)]

mod commun;

use std::fs;

use serde_json::{Value, json};

use commun::{
    ARRETEE, FICHIER_KANBAN, KANBAN_ILLISIBLE, MCP_ILLISIBLE, Projet, RELANCEE, REUSSIE, Relais,
    SANS_MARGE, TOUR_FINI, atelier, attendre_que, attente, aucune_session, blocages,
    bloquer_deux_fois, bloquer_le_travail_fini, couper_a_la_limite, demande, depenser, ecrire,
    kanban, lancer, lancer_et, lancer_surveille, lire_traitement, page, pas_de_session, projet,
    refus, reussie, rien_apres_le_retour, session, suivi, suivi_sh, texte, ticket, vit,
};

const IDEE: &str = "un carnet de recettes pour retrouver vite ce que je cuisine";
const EN_COURS: &str =
    "Un atelier est en cours. Finis-le ou arrête-le avant d'en commencer un autre.";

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

fn attendre_etat(projet: &Projet, etat: &str) {
    attendre_que(etat, || atelier(projet)["etat"] == etat);
}

/// La spec telle que `factory:ideate` la tient.
fn spec(projet: &Projet, statut: &str) {
    let texte = format!("# Recettes\nAtelier: {statut}\nSlug: recettes\n\n## But\n");
    ecrire(projet, ".kabiri/specs/produit.md", &texte);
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

/// Le kanban abîmé, la page reçoit son avis à la place de l'attente ; remis, elle la retrouve.
fn verifier_kanban_illisible(projet: &Projet, genre: &str) {
    let fichier = projet.memoire(FICHIER_KANBAN);
    let avant = texte(projet);
    fs::write(&fichier, "{").expect("kanban.json");
    refus(lire_traitement(projet), KANBAN_ILLISIBLE);
    assert_eq!(texte(projet), "{");
    fs::write(&fichier, avant).expect("kanban.json");
    assert_eq!(attente(projet), json!({"genre": genre}));
}

#[test]
fn REQ015_AC1_AC5_aucun_ticket_ne_demarre_pendant_un_atelier_ou_une_construction() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    fait(commencer(&projet));
    let _atelier = session(&projet, 1);
    assert_eq!(attente(&projet), json!({"genre": "atelier"}));
    // Le suivi clos à la validation, la session encore là : le ticket attend sa fin.
    suivi_sh(&projet, &["fin", "terminé"], None);
    // Créé maintenant : le traitement le relit pendant la pause, sans dormir sur l'atelier.
    demande(&projet, "export");
    assert_eq!(attente(&projet), json!({"genre": "atelier"}));
    aucune_session(&projet, 2);
    assert_eq!(ticket(&projet, 1)["statut"], "prêt");
    verifier_kanban_illisible(&projet, "atelier");

    construction(&projet);
    fait(arreter(&projet));
    attendre_etat(&projet, "arrete");
    assert_eq!(attente(&projet), json!({"genre": "construction"}));
    pas_de_session(&projet, 2);
    assert_eq!(ticket(&projet, 1)["statut"], "prêt");
    verifier_kanban_illisible(&projet, "construction");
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

    let mut relais = Relais::de_la_session(&appel);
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
    depenser(&projet, &premiere, "comportements");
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

/// Les tokens de l'appel que `depenser` écrit : 100 000 en entrée, 10 000 en sortie.
const TOKENS_DEPENSES: u64 = 110_000;

/// Un atelier commencé avant que Kabiri garde les tokens : arrêté, sa spec à la phase 3.
fn atelier_d_avant(projet: &Projet) {
    let etat = r#"{"idee":"x","debut":null,"cout":1.5,"cause":"","validees":[],"validee":null}"#;
    ecrire(projet, ".kabiri/factory/suivis/atelier.json", etat);
    spec(projet, "en cours · Phase: 3");
}

/// Les tokens de la vue, dont le champ est toujours là.
fn tokens(vue: &Value) -> &Value {
    vue.get("tokens").expect("champ tokens")
}

#[test]
fn REQ107_AC7_un_atelier_garde_le_total_des_tokens_de_ses_sessions() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    fait(commencer(&projet));
    let premiere = session(&projet, 1);
    assert_eq!(*tokens(&atelier(&projet)), json!(0));

    antidater(&projet);
    depenser(&projet, &premiere, "comportements");
    assert_eq!(*tokens(&atelier(&projet)), json!(TOKENS_DEPENSES));

    spec(&projet, "en cours · Phase: 3");
    fait(arreter(&projet));
    attendre_etat(&projet, "arrete");
    assert_eq!(*tokens(&atelier(&projet)), json!(TOKENS_DEPENSES));

    fait(reprendre(&projet));
    let seconde = session(&projet, 2);
    assert_eq!(*tokens(&atelier(&projet)), json!(TOKENS_DEPENSES));
    antidater(&projet);
    depenser(&projet, &seconde, "interface");
    assert_eq!(*tokens(&atelier(&projet)), json!(2 * TOKENS_DEPENSES));
    fait(arreter(&projet));
    attendre_etat(&projet, "arrete");
    assert_eq!(*tokens(&atelier(&projet)), json!(2 * TOKENS_DEPENSES));
}

#[test]
fn REQ107_AC8_des_tokens_inconnus_sont_nuls_et_le_cout_reste() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    // Aucun atelier : ni coût ni tokens.
    let vue = atelier(&projet);
    assert_eq!((&vue["cout"], tokens(&vue)), (&Value::Null, &Value::Null));

    atelier_d_avant(&projet);
    let vue = atelier(&projet);
    assert_eq!((&vue["cout"], tokens(&vue)), (&json!(1.5), &Value::Null));
}

#[test]
fn REQ107_AC9_un_atelier_d_avant_ou_un_cout_sans_tokens_n_a_pas_de_total() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    atelier_d_avant(&projet);
    fait(reprendre(&projet));
    let premiere = session(&projet, 1);
    antidater(&projet);
    depenser(&projet, &premiere, "comportements");
    let vue = atelier(&projet);
    assert!(vue["cout"].as_f64().expect("coût") > 1.5, "{vue}");
    assert_eq!(*tokens(&vue), Value::Null);
    fait(arreter(&projet));
    attendre_etat(&projet, "arrete");
    let vue = atelier(&projet);
    assert!(vue["cout"].as_f64().expect("coût") > 1.5, "{vue}");
    assert_eq!(*tokens(&vue), Value::Null);
    let fichier = projet.memoire("factory/suivis/atelier.json");
    let garde = fs::read_to_string(fichier).expect("atelier.json");
    assert!(!garde.contains("tokens"), "{garde}");

    // Un atelier neuf, dont le suivi donne un coût sans ses tokens.
    for fichier in ["factory/suivis/atelier.json", "specs/produit.md"] {
        fs::remove_file(projet.memoire(fichier)).expect(fichier);
    }
    fait(commencer(&projet));
    session(&projet, 2);
    assert_eq!(*tokens(&atelier(&projet)), json!(0));
    let mut sans_tokens = suivi(&projet);
    sans_tokens["cout"] = json!({"usd": 2.0});
    ecrire(
        &projet,
        ".kabiri/factory/suivis/suivi.json",
        &sans_tokens.to_string(),
    );
    let vue = atelier(&projet);
    assert_eq!((&vue["cout"], tokens(&vue)), (&json!(2.0), &Value::Null));
}

#[test]
fn REQ017_AC1_arreter_libere_les_tickets_et_l_atelier_reprend_a_la_meme_phase() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    fait(commencer(&projet));
    let premiere = session(&projet, 1);
    let processus = premiere.processus();
    assert_eq!(attente(&projet), json!({"genre": "atelier"}));
    // Arrêté avant que la spec existe : l'idée est redonnée à la reprise.
    fait(arreter(&projet));
    attendre_etat(&projet, "arrete");
    // Créé une fois l'atelier arrêté : avant, le traitement pouvait dormir sur lui avant de relire.
    demande(&projet, "export");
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
fn REQ017_AC2_REQ001_AC8_kabiri_arrete_en_phase_3_propose_de_reprendre_en_phase_3() {
    // Arrêt demandé, puis programme tué sans pouvoir rien faire.
    for signal in ["TERM", "KILL"] {
        let projet = projet();
        let mut kabiri = lancer(&projet, "0");
        fait(commencer(&projet));
        let processus = session(&projet, 1).processus();
        spec(&projet, "en cours · Phase: 3");
        kabiri.arreter_par(signal);

        let _kabiri = lancer(&projet, "0");
        assert!(!processus.iter().any(|p| vit(p)), "{signal}: {processus:?}");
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
        let raison = format!(
            "L'atelier pourra {verbe} quand « Analyse » et « Développement » seront vides. Il y reste #1."
        );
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

#[test]
fn REQ046_AC19_AC21_des_choix_de_mcp_illisibles_refusent_de_commencer_et_de_reprendre() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    ecrire(&projet, ".kabiri/mcp.json", "");
    refus(commencer(&projet), MCP_ILLISIBLE);
    assert_eq!(atelier(&projet)["etat"], "aucun");
    assert!(!projet.memoire("factory/suivis/suivi.json").exists());

    spec(&projet, "en cours · Phase: 2");
    refus(reprendre(&projet), MCP_ILLISIBLE);
    assert!(!projet.memoire("factory/suivis/suivi.json").exists());
    pas_de_session(&projet, 1);

    fs::remove_file(projet.dossier.join(".kabiri/mcp.json")).expect("choix");
    fait(reprendre(&projet));
    session(&projet, 1);
}

#[test]
fn REQ014_AC29_l_atelier_coupe_par_la_limite_donne_son_heure_et_ne_reprend_pas() {
    let projet = projet();
    let _kabiri = lancer_et(&projet, "0", SANS_MARGE);
    fait(commencer(&projet));
    let premiere = session(&projet, 1);
    spec(&projet, "en cours · Phase: 2");
    let (limite, retour) = couper_a_la_limite(&projet, &premiere);
    attendre_etat(&projet, "arrete");
    let lu = atelier(&projet);
    assert_eq!(
        (&lu["cause"], &lu["limite"]),
        (&limite["nom"], &limite),
        "{lu}"
    );

    rien_apres_le_retour(&projet, retour, 2);
    assert_eq!(atelier(&projet)["etat"], "arrete");
    assert_eq!(atelier(&projet)["limite"], limite);

    // Reprise sur un clic : la limite est oubliée.
    fait(reprendre(&projet));
    session(&projet, 2);
    let lu = atelier(&projet);
    assert_eq!((&lu["cause"], lu.get("limite")), (&json!(""), None));
}

#[test]
fn REQ104_AC1_AC13_un_atelier_bloque_est_relance_une_fois_puis_arrete_avec_sa_cause() {
    let projet = projet();
    let _kabiri = lancer_surveille(&projet);
    fait(commencer(&projet));
    session(&projet, 1);
    spec(&projet, "en cours · Phase: 2");
    bloquer_deux_fois(&projet, 1);
    attendre_etat(&projet, "arrete");
    let lu = atelier(&projet);
    let cause = format!("{TOUR_FINI}, même après une relance");
    assert_eq!(
        (&lu["cause"], &lu["bloquee"]),
        (&json!(cause), &json!(true)),
        "{lu}"
    );
    assert_eq!(suivi(&projet)["statut"], "échec");
    assert_eq!(blocages(&projet), [RELANCEE, ARRETEE]);
    aucune_session(&projet, 3);

    // Reprise sur un clic : le blocage est oublié.
    fait(reprendre(&projet));
    session(&projet, 3);
    let lu = atelier(&projet);
    assert_eq!((&lu["cause"], lu.get("bloquee")), (&json!(""), None));
}

#[test]
fn REQ104_AC1_AC15_un_atelier_deja_valide_au_blocage_suit_son_issue_sans_relance() {
    let projet = projet();
    let _kabiri = lancer_surveille(&projet);
    fait(commencer(&projet));
    let appel = session(&projet, 1);
    spec(&projet, "terminé");
    bloquer_le_travail_fini(&projet, &appel);
    attendre_etat(&projet, "aucun");
    let lu = atelier(&projet);
    assert_eq!(
        (&lu["validee"], &lu["cause"], lu.get("bloquee")),
        (&json!(true), &json!(""), None),
        "{lu}"
    );
    assert_eq!(suivi(&projet)["statut"], "terminé");
    assert_eq!(blocages(&projet), [""; 0]);
    aucune_session(&projet, 2);
}
