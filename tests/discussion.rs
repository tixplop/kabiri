//! La discussion : ses messages, envoyés, arrêtés et renvoyés depuis la page, et ses questions,
//! posées par le vrai `kabiri mcp discussion` et gardées dans le fil.
#![allow(non_snake_case)]

mod commun;

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use kabiri::discussion;
use kabiri::memoire::Memoire;
use kabiri::questions::Reponse;
use serde_json::{Value, json};

use commun::{
    Connexion, FICHIER_KANBAN, KABIRI, Kabiri, Projet, REUSSIE, Relais, TYPE_JSON, atelier,
    attendre_que, connecter, demande, donnees, ecrire, exiger_la_connexion, fichiers, git, kanban,
    lancer, livrer, pas_de_session, poster, projet, refus, session, texte, ticket, vit,
};

const FIL: &str = ".kabiri/factory/suivis/discussion.json";

fn fil(projet: &Projet) -> Value {
    let texte = fs::read_to_string(projet.dossier.join(FIL)).expect("discussion.json");
    serde_json::from_str(&texte).expect("discussion.json lisible")
}

/// Un fil au seul message, qui attend sa réponse.
fn fil_en_cours() -> Value {
    json!({
        "session": null, "cout_anterieur": 0.0, "cout_session": 0.0,
        "messages": [{
            "id": "m1", "date": "2026-01-01T00:00:00Z", "texte": "Une idée",
            "etat": "en-cours", "cause": null, "questions": [], "reponse": null,
        }],
    })
}

#[test]
fn REQ053_AC6_AC7_AC8_REQ054_AC5_REQ050_AC2_la_question_de_la_discussion_attend_dans_le_fil() {
    let projet = Projet::nouveau();
    let depart = fil_en_cours();
    ecrire(&projet, FIL, &depart.to_string());
    // Ni le réglage des recommandations ni un kanban illisible ne changent rien ici.
    let active = r#"{"accepterRecommandations": true}"#;
    ecrire(&projet, ".kabiri/reglages.json", active);
    ecrire(&projet, &format!(".kabiri/{FICHIER_KANBAN}"), "{abîmé");
    let mut relais = Relais::lancer(&projet.dossier, KABIRI, &["mcp", "discussion"]);

    // Toute autre demande est refusée aussitôt, sans rien afficher.
    let refus = json!({"behavior": "deny", "message":
        "La discussion est en lecture seule : continue sans cet outil."});
    for (id, outil) in [(1, "Read"), (2, "Bash")] {
        relais.appeler(id, outil, json!({"file_path": "/etc/hostname"}));
        assert_eq!(relais.decision(id), refus, "{outil}");
    }
    assert_eq!(fil(&projet), depart);

    let entree = json!({"questions": [{
        "question": "Quelle base ?",
        "header": "Stack",
        "multiSelect": false,
        "options": [
            {"label": "Aucune", "description": "Des fichiers JSON."},
            {"label": "SQLite (Recommandé)", "description": "Un fichier."},
        ],
    }]});
    relais.appeler(3, "AskUserQuestion", entree.clone());
    attendre_que("la question dans le fil", || {
        fil(&projet)["messages"][0]["questions"][0].is_object()
    });
    let posee = fil(&projet)["messages"][0]["questions"][0].clone();
    assert_eq!(posee["questions"], entree["questions"]);
    assert_eq!(posee["reponses"], Value::Null);
    assert_eq!(posee["attend"], true);
    // Sans réponse de l'humain, le relais n'a rien décidé.
    relais.envoyer(json!({"jsonrpc": "2.0", "id": 4, "method": "ping"}));
    assert_eq!(relais.recevoir()["id"], 4);

    // La réponse libre arrive à l'agent, qui continue.
    let memoire = Memoire::ouvrir(&projet.dossier).expect("mémoire");
    let libre = Reponse {
        question: posee["id"].as_str().expect("id").to_string(),
        reponses: HashMap::from([(
            "Quelle base ?".to_string(),
            "  Plutôt des fichiers TOML ".to_string(),
        )]),
        ..Reponse::default()
    };
    discussion::repondre(&memoire, &libre).expect("réponse");
    let mut attendue = entree.clone();
    attendue["answers"] = json!({"Quelle base ?": "Plutôt des fichiers TOML"});
    assert_eq!(
        relais.decision(3),
        json!({"behavior": "allow", "updatedInput": attendue})
    );

    // La question et la réponse restent dans le fil ; le kanban n'a rien reçu.
    let gardee = fil(&projet)["messages"][0]["questions"][0].clone();
    assert_eq!(gardee["questions"], entree["questions"]);
    assert_eq!(
        gardee["reponses"],
        json!({"Quelle base ?": "Plutôt des fichiers TOML"})
    );
    assert_eq!(gardee["attend"], false);
    assert_eq!(texte(&projet), "{abîmé");
}

const DEJA: &str = "Message non envoyé : l'agent répond déjà. Attends la fin de sa réponse.";
const SANS_PRODUIT: &str =
    "Message non envoyé : il n'y a pas encore de produit livré. Commence par l'atelier.";

/// Un Kabiri dans un projet au produit livré.
fn livre() -> (Projet, Kabiri) {
    let projet = projet();
    git(&projet, &["init", "--quiet"]);
    livrer(&projet);
    let kabiri = lancer(&projet, "0");
    (projet, kabiri)
}

fn vue(projet: &Projet) -> Value {
    donnees(projet, "discussion")
}

fn demander(projet: &Projet, action: &Value) -> (u16, Value) {
    poster(projet, "/api/discussion", &action.to_string())
}

/// Une action qui doit réussir : la vue qu'elle rend.
fn faire(projet: &Projet, action: Value) -> Value {
    let (statut, corps) = demander(projet, &action);
    assert_eq!(statut, 200, "{action} : {corps}");
    corps
}

fn envoyer(projet: &Projet, texte: &str) -> Value {
    faire(projet, json!({"action": "envoyer", "texte": texte}))
}

fn renvoyer(projet: &Projet, message: &Value) -> Value {
    faire(
        projet,
        json!({"action": "renvoyer", "message": message["id"]}),
    )
}

/// Refusée avec ce message, sans rien changer au fichier du fil.
fn sans_effet(projet: &Projet, action: Value, message: &str) {
    let avant = fs::read_to_string(projet.dossier.join(FIL)).ok();
    refus(demander(projet, &action), message);
    let apres = fs::read_to_string(projet.dossier.join(FIL)).ok();
    assert_eq!(apres, avant, "{action}");
}

/// Attend que le message de ce rang ait cet état, et le rend.
fn attendre_etat(projet: &Projet, rang: usize, etat: &str) -> Value {
    attendre_que(etat, || vue(projet)["messages"][rang]["etat"] == etat);
    vue(projet)["messages"][rang].clone()
}

#[test]
fn REQ053_AC1_AC2_AC4_AC10_un_message_recoit_sa_reponse_puis_le_fil_recommence() {
    let (projet, _kabiri) = livre();
    let vide = json!({
        "produit": true, "illisible": false, "cout": 0.0, "messages": [], "proposition": null,
    });
    assert_eq!(vue(&projet), vide);

    // Vide ou trop long : un message clair, et rien n'est écrit ni lancé.
    for blanc in ["", "  \n\t "] {
        let action = json!({"action": "envoyer", "texte": blanc});
        sans_effet(&projet, action, "Écris ton message avant de l'envoyer.");
    }
    let trop = json!({"action": "envoyer", "texte": "é".repeat(4001)});
    sans_effet(
        &projet,
        trop,
        "Message trop long : 4 000 caractères au plus.",
    );
    sans_effet(&projet, json!({"action": "effacer"}), "action inconnue");
    refus(poster(&projet, "/api/discussion", "{"), "requête illisible");
    // Sans le type JSON, même un corps bien formé n'est pas lu.
    let origine = commun::origine(&projet);
    let sans_type = ["-H", origine.as_str(), "--data-raw", "{}"];
    let reponse = projet.requete_retenue("/api/discussion", &sans_type);
    assert_eq!(reponse.statut, 400, "{}", reponse.corps);
    assert!(
        reponse.corps.contains("requête illisible"),
        "{}",
        reponse.corps
    );
    // 256 Ko au plus : juste en dessous le corps est lu, au-dessus il est refusé.
    let gros = |longueur: usize| {
        let action = json!({"action": "effacer", "texte": "x".repeat(longueur)});
        ecrire(&projet, "corps.json", &action.to_string());
        let fichier = format!("@{}", projet.dossier.join("corps.json").display());
        // Sans « Expect », curl ne reçoit qu'une réponse, et non d'abord « 100 Continue ».
        let args = ["-H", &origine, "-H", TYPE_JSON, "-H", "Expect:"];
        let args = [args.as_slice(), &["--data-binary", &fichier]].concat();
        projet.requete_retenue("/api/discussion", &args)
    };
    let lu = gros(256 * 1024 - 100);
    assert_eq!(lu.statut, 400, "{}", lu.corps);
    assert!(lu.corps.contains("action inconnue"), "{}", lu.corps);
    assert_eq!(gros(256 * 1024).statut, 413);
    pas_de_session(&projet, 1);

    let rendue = envoyer(&projet, "Une idée\nsur deux lignes");
    let message = &rendue["messages"][0];
    assert_eq!(message["texte"], "Une idée\nsur deux lignes");
    assert_eq!(message["etat"], "en-cours");
    assert_eq!(message["reponse"], Value::Null);
    assert!(rendue.get("session").is_none(), "{rendue}");
    let premiere = session(&projet, 1);
    assert!(
        premiere
            .lire("entree")
            .ends_with("\nUne idée\nsur deux lignes")
    );
    let id = premiere.option("--session-id");
    assert_eq!(fil(&projet)["session"], id.as_str());

    // Pendant la réponse, rien d'autre ne part et le fil ne change pas.
    sans_effet(
        &projet,
        json!({"action": "envoyer", "texte": "Autre"}),
        DEJA,
    );
    sans_effet(
        &projet,
        json!({"action": "renvoyer", "message": message["id"]}),
        DEJA,
    );
    sans_effet(
        &projet,
        json!({"action": "nouvelle"}),
        "La discussion n'a pas changé. L'agent répond encore. Réessaie.",
    );
    pas_de_session(&projet, 2);

    premiere.finir(r#"{"is_error": false, "result": "**Oui**\n\n- un point"}"#);
    let repondu = attendre_etat(&projet, 0, "repondu");
    assert_eq!(repondu["reponse"]["texte"], "**Oui**\n\n- un point");
    assert_eq!(repondu["cause"], Value::Null);

    // La relance reprend la même session : l'agent se souvient. 4 000 caractères passent.
    let long = "é".repeat(4000);
    let rendue = envoyer(&projet, &long);
    assert_eq!(rendue["messages"][1]["texte"], long.as_str());
    assert_eq!(rendue["messages"][0], repondu);
    let seconde = session(&projet, 2);
    assert_eq!(seconde.option("--resume"), id);
    assert_eq!(
        seconde.lire("entree"),
        format!("Écrit dans l'onglet « Discussion » de Kabiri :\n{long}")
    );
    seconde.finir(REUSSIE);
    attendre_etat(&projet, 1, "repondu");

    // Nouvelle discussion : fil vide, coût à zéro, session neuve.
    let mut couteux = fil(&projet);
    couteux["cout_anterieur"] = json!(0.25);
    couteux["cout_session"] = json!(0.5);
    ecrire(&projet, FIL, &couteux.to_string());
    assert_eq!(vue(&projet)["cout"], 0.75);
    assert_eq!(faire(&projet, json!({"action": "nouvelle"})), vide);
    assert_eq!(fil(&projet)["session"], Value::Null);
    envoyer(&projet, "Une autre idée");
    let neuve = session(&projet, 3);
    assert_ne!(neuve.option("--session-id"), id);
    neuve.finir(REUSSIE);
    attendre_etat(&projet, 0, "repondu");
}

#[test]
fn REQ053_AC3_AC6_REQ055_AC4_une_reponse_arretee_ou_en_erreur_se_renvoie() {
    let (projet, mut kabiri) = livre();
    demande(&projet, "exporter les recettes");
    let travail = session(&projet, 1);
    sans_effet(
        &projet,
        json!({"action": "arreter"}),
        "aucune réponse à arrêter",
    );

    let rendue = envoyer(&projet, "Une idée");
    let message = rendue["messages"][0].clone();
    let discussion = session(&projet, 2);
    let processus = discussion.processus();
    let id = discussion.option("--session-id");

    // Une question posée et répondue depuis la page, une autre laissée sans réponse.
    let entree_de_question = json!({"questions": [{"question": "Quelle base ?"}]});
    let mut relais = Relais::de_la_session(&projet, &discussion);
    relais.appeler(1, "AskUserQuestion", entree_de_question.clone());
    attendre_que("question", || {
        vue(&projet)["messages"][0]["questions"][0].is_object()
    });
    let premiere = vue(&projet)["messages"][0]["questions"][0]["id"].clone();
    let rendue = faire(
        &projet,
        json!({"action": "repondre", "question": premiere,
               "reponses": {"Quelle base ?": "Aucune"}}),
    );
    let gardee = &rendue["messages"][0]["questions"][0];
    assert_eq!(gardee["reponses"], json!({"Quelle base ?": "Aucune"}));
    assert_eq!(relais.decision(1)["behavior"], "allow");
    relais.appeler(2, "AskUserQuestion", entree_de_question);
    attendre_que("seconde question", || {
        vue(&projet)["messages"][0]["questions"][1]["attend"] == true
    });
    drop(relais);

    // L'arrêt ne répond qu'une fois la session finie, et ne coupe qu'elle.
    let rendue = faire(&projet, json!({"action": "arreter"}));
    let arrete = rendue["messages"][0].clone();
    assert_eq!(arrete["etat"], "arrete");
    assert_eq!(arrete["id"], message["id"]);
    assert_eq!(arrete["texte"], "Une idée");
    assert_eq!(arrete["questions"][1]["attend"], false);
    assert!(!processus.iter().any(|p| vit(p)), "{processus:?}");
    let autres = travail.processus();
    assert!(autres.iter().all(|p| vit(p)), "{autres:?}");

    // Renvoyé : même place, même identifiant, questions gardées, même session.
    let rendue = renvoyer(&projet, &message);
    assert_eq!(rendue["messages"].as_array().map(Vec::len), Some(1));
    assert_eq!(rendue["messages"][0]["etat"], "en-cours");
    assert_eq!(rendue["messages"][0]["id"], message["id"]);
    assert_eq!(rendue["messages"][0]["questions"], arrete["questions"]);
    let reprise = session(&projet, 3);
    assert_eq!(reprise.option("--resume"), id);
    assert!(reprise.lire("entree").ends_with("\nUne idée"));

    // Claude Code rend une erreur : le message le dit avec la cause, et se renvoie.
    reprise.finir(r#"{"is_error": true, "result": "API Error: quota"}"#);
    let erreur = attendre_etat(&projet, 0, "erreur");
    assert_eq!(erreur["cause"], "API Error: quota");
    assert_eq!(erreur["reponse"], Value::Null);
    let rendue = renvoyer(&projet, &message);
    assert_eq!(rendue["messages"][0]["cause"], Value::Null);
    session(&projet, 4).finir(REUSSIE);
    attendre_etat(&projet, 0, "repondu");

    // Ni un message répondu, ni un message qui n'est plus le dernier ne se renvoient.
    let plus_renvoyable = "Message non envoyé : il ne peut plus être renvoyé.";
    let action = json!({"action": "renvoyer", "message": message["id"]});
    sans_effet(&projet, action, plus_renvoyable);
    envoyer(&projet, "La suite");
    session(&projet, 5);
    let rendue = faire(&projet, json!({"action": "arreter"}));
    let ancien = rendue["messages"][1].clone();
    envoyer(&projet, "Encore");
    session(&projet, 6).finir(r#"{"is_error": true, "result": "coupé"}"#);
    attendre_etat(&projet, 2, "erreur");
    let action = json!({"action": "renvoyer", "message": ancien["id"]});
    sans_effet(&projet, action, plus_renvoyable);

    // Kabiri s'arrête : la session aussi, et le message reste en cours.
    envoyer(&projet, "Dernier");
    let processus = session(&projet, 7).processus();
    assert_eq!(kabiri.arreter_par("INT"), Some(0));
    assert!(!processus.iter().any(|p| vit(p)), "{processus:?}");
    assert_eq!(fil(&projet)["messages"][3]["etat"], "en-cours");
}

/// Les fichiers de la mémoire de la factory, sans ceux de la discussion.
fn hors_discussion(projet: &Projet) -> std::collections::BTreeMap<String, (Vec<u8>, bool)> {
    let mut tous = fichiers(&projet.memoire("factory"));
    tous.retain(|nom, _| !nom.contains("discussion"));
    tous
}

#[test]
fn REQ054_AC6_AC7_la_discussion_vit_a_cote_du_travail_sans_suivi_ni_cout() {
    let (projet, _kabiri) = livre();
    // Au repos, un échange qui a coûté ne laisse rien ailleurs que dans son fil.
    let (avant, travaux) = (hors_discussion(&projet), atelier(&projet));
    let attente = donnees(&projet, "traitement");
    envoyer(&projet, "Une idée");
    let appel = session(&projet, 1);
    assert_eq!(atelier(&projet), travaux);
    assert_eq!(donnees(&projet, "traitement"), attente);
    appel.finir(r#"{"is_error": false, "result": "fini", "total_cost_usd": 0.42}"#);
    attendre_etat(&projet, 0, "repondu");
    assert_eq!(hors_discussion(&projet), avant);

    // Une réponse en cours ne retarde pas un atelier, et lui répond pendant qu'il tourne.
    envoyer(&projet, "Avant l'atelier");
    let discussion = session(&projet, 2);
    let commence = r#"{"action":"commencer-atelier","idee":"des menus"}"#;
    let (statut, corps) = commun::page(&projet, commence);
    assert_eq!(statut, 200, "{corps}");
    session(&projet, 3);
    discussion.finir(REUSSIE);
    attendre_etat(&projet, 1, "repondu");
    envoyer(&projet, "Pendant l'atelier");
    session(&projet, 4).finir(REUSSIE);
    attendre_etat(&projet, 2, "repondu");
    assert_eq!(atelier(&projet)["etat"], "en-cours");
    let (statut, corps) = commun::page(&projet, r#"{"action":"arreter-atelier"}"#);
    assert_eq!(statut, 200, "{corps}");
    attendre_que("atelier arrêté", || {
        atelier(&projet)["etat"] != "en-cours"
    });

    // De même avec un ticket.
    envoyer(&projet, "Avant le ticket");
    let discussion = session(&projet, 5);
    demande(&projet, "exporter les recettes");
    session(&projet, 6);
    discussion.finir(REUSSIE);
    attendre_etat(&projet, 3, "repondu");
    envoyer(&projet, "Le ticket tourne");
    session(&projet, 7).finir(REUSSIE);
    attendre_etat(&projet, 4, "repondu");
    assert_eq!(ticket(&projet, 1)["statut"], "en-cours");
}

#[test]
fn REQ053_AC11_AC12_REQ055_AC8_REQ058_AC10_sans_produit_fil_illisible_puis_mot_de_passe() {
    let projet = projet();
    git(&projet, &["init", "--quiet"]);
    let _kabiri = lancer(&projet, "0");
    assert_eq!(vue(&projet)["produit"], false);
    let action = json!({"action": "envoyer", "texte": "Une idée"});
    sans_effet(&projet, action.clone(), SANS_PRODUIT);
    assert!(!projet.dossier.join(FIL).exists());
    pas_de_session(&projet, 1);
    livrer(&projet);
    assert_eq!(vue(&projet)["produit"], true);

    // Fil illisible : la page le dit, il n'est pas touché et les messages sont refusés.
    ecrire(&projet, FIL, "{abîmé");
    let illisible = json!({
        "produit": true, "illisible": true, "cout": 0.0, "messages": [], "proposition": null,
    });
    assert_eq!(vue(&projet), illisible);
    let non_envoye = "Message non envoyé : le fichier .kabiri/factory/suivis/discussion.json est illisible. Réessaie.";
    sans_effet(&projet, action.clone(), non_envoye);
    sans_effet(
        &projet,
        json!({"action": "renvoyer", "message": "m1"}),
        non_envoye,
    );
    pas_de_session(&projet, 1);
    let remplacee = faire(&projet, json!({"action": "nouvelle"}));
    assert_eq!(remplacee["illisible"], false);
    assert_eq!(fil(&projet)["messages"], json!([]));

    // Devenu illisible pendant une réponse : le fichier reste, la réponse est perdue.
    envoyer(&projet, "Une idée");
    let appel = session(&projet, 1);
    ecrire(&projet, FIL, "{abîmé");
    appel.finir(REUSSIE);
    // L'arrêt ne rend la main qu'une fois la fin traitée.
    demander(&projet, &json!({"action": "arreter"}));
    let reste = fs::read_to_string(projet.dossier.join(FIL)).expect("fil");
    assert_eq!(reste, "{abîmé");
    faire(&projet, json!({"action": "nouvelle"}));
    envoyer(&projet, "secret de famille");

    // Avec un mot de passe, lire, écrire, arrêter, recommencer et créer les tickets demandent
    // d'être connecté.
    let session = session(&projet, 2);
    let mut propose = fil(&projet);
    propose["proposition"] = proposition_gardee();
    ecrire(&projet, FIL, &propose.to_string());
    let creation = creer(json!([{"titre": "Exporter", "texte": "En CSV."}])).to_string();
    exiger_la_connexion(
        &projet,
        "/donnees/discussion.json",
        "/api/discussion",
        r#"{"action":"arreter"}"#,
        "secret de famille",
        || {
            let origine = commun::origine(&projet);
            for corps in [
                r#"{"action":"envoyer","texte":"intrus"}"#,
                r#"{"action":"nouvelle"}"#,
                creation.as_str(),
            ] {
                let args = ["-H", origine.as_str(), "--data-raw", corps];
                let reponse = projet.requete("localhost", "/api/discussion", &args);
                assert_eq!(reponse.statut, 401, "{corps}");
            }
            assert_eq!(fil(&projet)["messages"][0]["etat"], "en-cours");
            assert_eq!(fil(&projet)["messages"][0]["texte"], "secret de famille");
            pas_de_ticket(&projet);
        },
    );
    let cookie = format!("Cookie: {}", connecter(&projet, "courgette farcie"));
    let origine = commun::origine(&projet);
    let args = [
        "-H",
        origine.as_str(),
        "-H",
        &cookie,
        "-H",
        TYPE_JSON,
        "--data-raw",
        &creation,
    ];
    let reponse = projet.requete("localhost", "/api/discussion", &args);
    assert_eq!(reponse.statut, 200, "{}", reponse.corps);
    assert_eq!(ticket(&projet, 1)["titre"], "Exporter");
    assert!(!session.processus().iter().any(|p| vit(p)));
    assert_eq!(fil(&projet)["messages"][0]["etat"], "arrete");
}

#[test]
fn REQ055_AC7_un_changement_du_fil_est_annonce_aux_pages_ouvertes() {
    let projet = projet();
    git(&projet, &["init", "--quiet"]);
    livrer(&projet);
    let claude = projet.cache.join("claude");
    let _kabiri = projet.lancer_avec(&[
        ("CLAUDE_CONFIG_DIR", claude.to_str().expect("chemin")),
        ("GIT_CEILING_DIRECTORIES", env!("CARGO_MANIFEST_DIR")),
        ("KABIRI_SURVEILLANCE", "50"),
    ]);
    attendre_que("budget lu", || {
        donnees(&projet, "budget")["etat"] != "lecture"
    });
    let mut page = Connexion::suivre(&projet, &projet.cookie());
    let delai = Duration::from_secs(2);
    let calme = Duration::from_millis(150);

    page.calme(calme);
    envoyer(&projet, "Une idée");
    assert!(page.message(delai), "message envoyé : {}", page.recu());
    let appel = session(&projet, 1);
    page.calme(calme);
    let mut relais = Relais::de_la_session(&projet, &appel);
    relais.appeler(
        1,
        "AskUserQuestion",
        json!({"questions": [{"question": "Nom ?"}]}),
    );
    assert!(page.message(delai), "question : {}", page.recu());
    drop(relais);
    page.calme(calme);
    appel.finir(REUSSIE);
    assert!(page.message(delai), "réponse : {}", page.recu());
    page.calme(calme);
    faire(&projet, json!({"action": "nouvelle"}));
    assert!(page.message(delai), "nouvelle : {}", page.recu());
}

const INCONNUE: &str = r#"{"is_error": true, "startup_failure_reason": "resume_target_not_found"}"#;

#[test]
fn REQ055_AC1_AC3_AC8_kabiri_arrete_ou_tue_le_fil_est_repris_au_lancement_suivant() {
    for signal in ["INT", "KILL"] {
        let (projet, mut kabiri) = livre();
        envoyer(&projet, "Une idée");
        let appel = session(&projet, 1);
        let id = appel.option("--session-id");
        appel.finir(r#"{"is_error": false, "result": "Oui", "total_cost_usd": 0.42}"#);
        attendre_etat(&projet, 0, "repondu");

        // Au repos : le même fil et le même coût, et la même session est reprise.
        let avant = vue(&projet);
        assert_eq!(avant["cout"], 0.42, "{signal}");
        if signal == "INT" {
            kabiri.arreter_par(signal);
            drop(kabiri);
            kabiri = lancer(&projet, "0");
            assert_eq!(vue(&projet), avant);
        }
        envoyer(&projet, "La suite");
        let appel = session(&projet, 2);
        assert_eq!(appel.option("--resume"), id, "{signal}");

        // Coupé pendant la réponse, une question en attente.
        let mut relais = Relais::de_la_session(&projet, &appel);
        relais.appeler(
            1,
            "AskUserQuestion",
            json!({"questions": [{"question": "Nom ?"}]}),
        );
        attendre_que("question", || {
            vue(&projet)["messages"][1]["questions"][0]["attend"] == true
        });
        let coupe = vue(&projet)["messages"][1].clone();
        kabiri.arreter_par(signal);
        drop((kabiri, relais));
        let mut kabiri = lancer(&projet, "0");
        let apres = vue(&projet);
        let interrompu = &apres["messages"][1];
        assert_eq!(interrompu["etat"], "interrompu", "{signal}");
        assert_eq!(interrompu["id"], coupe["id"], "{signal}");
        assert_eq!(interrompu["questions"][0]["attend"], false, "{signal}");
        assert_eq!(apres["messages"][0], avant["messages"][0], "{signal}");
        assert_eq!(apres["cout"], 0.42, "{signal}");

        // Renvoyé : à la même place, sans double.
        let rendue = renvoyer(&projet, interrompu);
        assert_eq!(rendue["messages"].as_array().map(Vec::len), Some(2));
        assert_eq!(rendue["messages"][1]["id"], coupe["id"], "{signal}");
        let appel = session(&projet, 3);
        assert_eq!(appel.option("--resume"), id, "{signal}");
        appel.finir(r#"{"is_error": false, "result": "Voilà", "total_cost_usd": 0.6}"#);
        attendre_etat(&projet, 1, "repondu");
        assert_eq!(vue(&projet)["cout"], 0.6, "{signal}");

        // Un fil illisible n'est pas touché au lancement, et la page est servie.
        if signal == "INT" {
            kabiri.arreter_par(signal);
            drop(kabiri);
            ecrire(&projet, FIL, "{abîmé");
            let _kabiri = lancer(&projet, "0");
            assert_eq!(vue(&projet)["illisible"], true);
            let reste = fs::read_to_string(projet.dossier.join(FIL)).expect("fil");
            assert_eq!(reste, "{abîmé");
        }
    }
}

#[test]
fn REQ055_AC2_AC5_une_session_perdue_repart_du_fil_et_chaque_reponse_est_comptee_une_fois() {
    let (projet, _kabiri) = livre();
    envoyer(&projet, "Première idée");
    let appel = session(&projet, 1);
    let ancienne = appel.option("--session-id");
    let mut relais = Relais::de_la_session(&projet, &appel);
    relais.appeler(
        1,
        "AskUserQuestion",
        json!({"questions": [{"question": "Quelle base ?"}]}),
    );
    attendre_que("question", || {
        vue(&projet)["messages"][0]["questions"][0].is_object()
    });
    let question = vue(&projet)["messages"][0]["questions"][0]["id"].clone();
    faire(
        &projet,
        json!({"action": "repondre", "question": question,
               "reponses": {"Quelle base ?": "Des fichiers"}}),
    );
    assert_eq!(relais.decision(1)["behavior"], "allow");
    drop(relais);
    appel.finir(r#"{"is_error": false, "result": "Premier avis", "total_cost_usd": 0.25}"#);
    attendre_etat(&projet, 0, "repondu");

    // Le coût est celui de la session entière : jamais additionné, compté aussi sur une erreur.
    let suites = [
        (
            r#"{"is_error": false, "result": "Deuxième avis", "total_cost_usd": 0.4}"#,
            "repondu",
            0.4,
        ),
        (
            r#"{"is_error": true, "result": "quota", "total_cost_usd": 0.5}"#,
            "erreur",
            0.5,
        ),
    ];
    for (rang, (sortie, etat, cout)) in suites.into_iter().enumerate() {
        envoyer(&projet, &format!("Suite {rang}"));
        session(&projet, rang + 2).finir(sortie);
        attendre_etat(&projet, rang + 1, etat);
        assert_eq!(vue(&projet)["cout"], cout);
    }

    // Session perdue : une neuve repart du fil et répond, sans rien montrer.
    let dernier = vue(&projet)["messages"][2].clone();
    renvoyer(&projet, &dernier);
    let perdue = session(&projet, 4);
    assert_eq!(perdue.option("--resume"), ancienne);
    perdue.finir(INCONNUE);
    let neuve = session(&projet, 5);
    let nouvelle = neuve.option("--session-id");
    assert_ne!(nouvelle, ancienne);
    assert_eq!(fil(&projet)["session"], nouvelle.as_str());
    let entree = neuve.lire("entree");
    let (histoire, a_traiter) = entree
        .split_once("Message à traiter :")
        .expect("message à traiter séparé");
    for attendu in [
        "Première idée",
        "Quelle base ?",
        "Des fichiers",
        "Premier avis",
        "Suite 0",
        "Deuxième avis",
    ] {
        assert!(histoire.contains(attendu), "{attendu} : {entree}");
    }
    assert!(a_traiter.contains("Suite 1"), "{entree}");
    assert_eq!(entree.matches("Suite 1").count(), 1, "{entree}");
    let en_cours = vue(&projet);
    assert_eq!(en_cours["messages"][2]["etat"], "en-cours");
    assert_eq!(en_cours["messages"][2]["cause"], Value::Null);
    assert_eq!(en_cours["cout"], 0.5);
    neuve.finir(r#"{"is_error": false, "result": "Repris", "total_cost_usd": 0.25}"#);
    let repris = attendre_etat(&projet, 2, "repondu");
    assert_eq!(repris["reponse"]["texte"], "Repris");
    assert_eq!(vue(&projet)["cout"], 0.75);

    // La session neuve est reprise ensuite, et son coût n'est toujours compté qu'une fois.
    envoyer(&projet, "Après");
    let appel = session(&projet, 6);
    assert_eq!(appel.option("--resume"), nouvelle);
    appel.finir(r#"{"is_error": false, "result": "ok", "total_cost_usd": 0.375}"#);
    attendre_etat(&projet, 3, "repondu");
    assert_eq!(vue(&projet)["cout"], 0.875);

    // Perdue deux fois de suite : le message est en erreur, sans troisième session.
    envoyer(&projet, "Perdu");
    session(&projet, 7).finir(INCONNUE);
    session(&projet, 8).finir(INCONNUE);
    let erreur = attendre_etat(&projet, 4, "erreur");
    assert_eq!(erreur["cause"], "session introuvable");
    pas_de_session(&projet, 9);
}

#[test]
fn REQ055_AC5_l_arret_demande_entre_les_deux_tentatives_est_suivi() {
    let (projet, _kabiri) = livre();
    envoyer(&projet, "Une idée");
    let appel = session(&projet, 1);
    // Le verrou du fil, pris par le test, retient la seconde tentative.
    let processus = appel.processus();
    let memoire = Memoire::ouvrir(&projet.dossier).expect("mémoire");
    let verrou = memoire
        .attendre_verrou("factory/suivis/.discussion.lock")
        .expect("verrou");
    appel.finir(INCONNUE);
    attendre_que("première tentative finie", || !vit(&processus[0]));
    std::thread::scope(|portee| {
        let arret = portee.spawn(|| faire(&projet, json!({"action": "arreter"})));
        std::thread::sleep(Duration::from_millis(300));
        drop(verrou);
        let rendue = arret.join().expect("arrêt");
        assert_eq!(rendue["messages"][0]["etat"], "arrete");
    });
}

/// Une demande de `proposer`, et ce que Kabiri doit en garder.
fn demandes(titres: &[&str]) -> Value {
    let demandes = titres
        .iter()
        .map(|titre| json!({"titre": titre, "texte": format!("But : {titre}.\n<b>Exemple</b>")}));
    Value::Array(demandes.collect())
}

#[test]
fn REQ056_AC1_AC3_AC6_AC9_AC10_REQ053_AC10_une_proposition_se_garde_se_remplace_et_s_efface() {
    let (projet, mut kabiri) = livre();
    // Un fil enregistré avant cette évolution, sans le champ, reste lisible.
    let ancien = json!({
        "session": null, "cout_anterieur": 0.0, "cout_session": 0.0, "messages": [],
    });
    ecrire(&projet, FIL, &ancien.to_string());
    assert_eq!(vue(&projet)["illisible"], false);
    assert_eq!(vue(&projet)["proposition"], Value::Null);

    envoyer(&projet, "Une idée");
    let appel = session(&projet, 1);
    let avant = hors_discussion(&projet);
    let mut relais = Relais::de_la_session(&projet, &appel);
    let premiere = json!({
        "besoin": "  Exporter les recettes ",
        "decisions": ["CSV"], "ecartees": ["PDF"], "sources": ["https://exemple.fr/csv"],
        "demandes": [
            {"titre": "  Ajouter\n l'export ", "texte": "\n But : exporter.\nEn CSV. \n"},
            {"titre": "Ajouter le bouton", "texte": "Sur la page."},
            {"titre": "Écrire le guide", "texte": "Une page."},
        ],
    });
    let (rendu, erreur) = relais.proposer(premiere);
    assert!(!erreur, "{rendu}");
    assert!(rendu.contains("3 demandes"), "{rendu}");

    // Visible avant la fin de la réponse, dans l'ordre, sans le contenu de la note.
    let montree = vue(&projet);
    assert_eq!(montree["messages"][0]["etat"], "en-cours");
    assert_eq!(montree["messages"][0]["questions"], json!([]));
    let proposition = montree["proposition"].clone();
    let gardee = fil(&projet)["proposition"].clone();
    assert_eq!(
        proposition,
        json!({
            "id": gardee["id"], "message": montree["messages"][0]["id"],
            "texte_max": proposition["texte_max"], "tickets": null,
            "demandes": [
                {"titre": "Ajouter l'export", "texte": "But : exporter.\nEn CSV."},
                {"titre": "Ajouter le bouton", "texte": "Sur la page."},
                {"titre": "Écrire le guide", "texte": "Une page."},
            ],
        })
    );
    assert_eq!(gardee["besoin"], "Exporter les recettes");
    assert_eq!(gardee["decisions"], json!(["CSV"]));
    assert_eq!(gardee["ecartees"], json!(["PDF"]));
    assert_eq!(gardee["sources"], json!(["https://exemple.fr/csv"]));
    let id = gardee["id"].as_str().expect("id");
    let note = gardee["note"].as_str().expect("note");
    let (date, reste) = note.split_at(10);
    assert!(
        date.chars().all(|c| c.is_ascii_digit() || c == '-'),
        "{note}"
    );
    assert_eq!(reste, format!("-{id}.md"));
    // Rien n'est créé : ni ticket, ni question, ni note, ni fichier hors de la discussion.
    assert!(!projet.memoire("discussions").exists());
    assert_eq!(hors_discussion(&projet), avant);

    // Refusée : l'agent en apprend la cause, et la précédente reste.
    let fil_avant = fil(&projet);
    let mut trop = demandes(&["Une", "Deux"]);
    trop[1]["texte"] = json!("é".repeat(4000));
    let (rendu, erreur) = relais.proposer(json!({"besoin": "b", "demandes": trop}));
    assert!(erreur, "{rendu}");
    let limite = &proposition["texte_max"];
    assert_eq!(
        rendu,
        format!("Demande 2 : Texte trop long : {limite} caractères au plus.")
    );
    let (rendu, erreur) = relais.proposer(json!({"besoin": "b", "demandes": "une"}));
    assert!(erreur, "{rendu}");
    assert_eq!(fil(&projet), fil_avant);
    drop(relais);

    // La réponse finie, sans message en cours, plus rien n'est accepté.
    appel.finir(REUSSIE);
    attendre_etat(&projet, 0, "repondu");
    let mut relais = Relais::de_la_session(&projet, &appel);
    let (rendu, erreur) = relais.proposer(json!({"besoin": "b", "demandes": demandes(&["X"])}));
    assert!(erreur, "{rendu}");
    assert_eq!(rendu, "aucun message n'attend de réponse");
    drop(relais);

    // Une réponse sans proposition laisse l'ancienne ; un redémarrage aussi.
    envoyer(&projet, "Et ensuite ?");
    session(&projet, 2).finir(REUSSIE);
    attendre_etat(&projet, 1, "repondu");
    assert_eq!(vue(&projet)["proposition"], proposition);
    kabiri.arreter_par("INT");
    drop(kabiri);
    let _kabiri = lancer(&projet, "0");
    assert_eq!(vue(&projet)["proposition"], proposition);

    // Une nouvelle proposition remplace l'ancienne en entier, même créée.
    let mut creee = fil(&projet);
    creee["proposition"]["tickets"] = json!([{"id": 1, "titre": "Ajouter l'export"}]);
    ecrire(&projet, FIL, &creee.to_string());
    assert_eq!(
        vue(&projet)["proposition"]["tickets"],
        creee["proposition"]["tickets"]
    );
    envoyer(&projet, "Une autre liste");
    let appel = session(&projet, 3);
    let mut relais = Relais::de_la_session(&projet, &appel);
    let (rendu, erreur) =
        relais.proposer(json!({"besoin": "Importer", "demandes": demandes(&["Importer"])}));
    assert!(!erreur, "{rendu}");
    assert!(rendu.contains("1 demande,"), "{rendu}");
    let seconde = vue(&projet)["proposition"].clone();
    assert_ne!(seconde["id"], proposition["id"]);
    assert_eq!(seconde["message"], vue(&projet)["messages"][2]["id"]);
    assert_eq!(seconde["demandes"], demandes(&["Importer"]));
    assert_eq!(seconde["tickets"], Value::Null);
    let gardee = fil(&projet)["proposition"].clone();
    for liste in ["decisions", "ecartees", "sources"] {
        assert_eq!(gardee[liste], json!([]), "{liste}");
    }
    drop(relais);
    appel.finir(REUSSIE);
    attendre_etat(&projet, 2, "repondu");

    // Nouvelle discussion : plus de proposition.
    let rendue = faire(&projet, json!({"action": "nouvelle"}));
    assert_eq!(rendue["proposition"], Value::Null);
    assert_eq!(fil(&projet).get("proposition"), None);
}

#[test]
fn REQ056_AC2_seule_la_discussion_recoit_l_outil_qui_propose() {
    let projet = Projet::nouveau();
    let depart = fil_en_cours();
    ecrire(&projet, FIL, &depart.to_string());
    let proposee = json!({"besoin": "b", "demandes": demandes(&["Une"])});
    let autres = [
        "7",
        "atelier",
        "construction",
        "evolution",
        "prise-en-charge",
    ];
    for sujet in autres.into_iter().chain(["discussion"]) {
        let discute = sujet == "discussion";
        let mut relais = Relais::lancer(&projet.dossier, KABIRI, &["mcp", sujet]);
        relais.envoyer(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}));
        let outils = relais.recevoir()["result"]["tools"].clone();
        let noms: Vec<&str> = outils
            .as_array()
            .expect("outils")
            .iter()
            .filter_map(|outil| outil["name"].as_str())
            .collect();
        let attendus: &[&str] = if discute {
            &["demander", "proposer"]
        } else {
            &["demander"]
        };
        assert_eq!(noms, attendus, "{sujet}");
        let (rendu, erreur) = relais.proposer(proposee.clone());
        assert_eq!(erreur, !discute, "{sujet} : {rendu}");
        if !discute {
            assert_eq!(rendu, "Seule la discussion peut proposer des tickets.");
            assert_eq!(fil(&projet), depart, "{sujet}");
        }
    }
    assert_eq!(fil(&projet)["proposition"]["demandes"], demandes(&["Une"]));
}

const REMPLACEE: &str =
    "Aucun ticket créé. Cette proposition a été remplacée. Relis la nouvelle avant de créer.";
const EFFACEE: &str =
    "Aucun ticket créé. Cette proposition a été effacée par une nouvelle discussion.";
const NOTE: &str = "2026-01-02-0123456789abcdef.md";

/// Une proposition d'une demande, telle que le fil la garde.
fn proposition_gardee() -> Value {
    json!({
        "id": "0123456789abcdef", "message": "m1", "note": NOTE, "besoin": "Exporter",
        "decisions": [], "ecartees": [], "sources": [],
        "demandes": [{"titre": "Exporter", "texte": "En CSV."}], "tickets": null,
    })
}

/// Un produit livré dont le fil porte cette proposition, sans session.
fn propose() -> (Projet, Kabiri) {
    let (projet, kabiri) = livre();
    // Un fichier non commité : les tickets créés attendent dans « Prêt ».
    ecrire(&projet, "brouillon.txt", "en cours");
    let fil = json!({
        "session": null, "cout_anterieur": 0.0, "cout_session": 0.0, "messages": [],
        "proposition": proposition_gardee(),
    });
    ecrire(&projet, FIL, &fil.to_string());
    (projet, kabiri)
}

fn creer(demandes: Value) -> Value {
    json!({"action": "creer", "proposition": "0123456789abcdef", "demandes": demandes})
}

fn une_demande() -> Value {
    creer(json!([{"titre": "Exporter", "texte": "En CSV."}]))
}

/// Les tickets du kanban ; aucun s'il n'existe pas.
fn tickets_ecrits(projet: &Projet) -> Vec<Value> {
    if !projet.memoire(FICHIER_KANBAN).exists() {
        return Vec::new();
    }
    kanban(projet)["tickets"]
        .as_array()
        .expect("tickets")
        .clone()
}

fn notes(projet: &Projet) -> Vec<String> {
    let Ok(entrees) = fs::read_dir(projet.memoire("discussions")) else {
        return Vec::new();
    };
    entrees
        .map(|e| e.expect("note").file_name().to_string_lossy().into_owned())
        .collect()
}

fn pas_de_ticket(projet: &Projet) {
    assert_eq!(tickets_ecrits(projet), Vec::<Value>::new());
    assert_eq!(notes(projet), Vec::<String>::new());
}

#[test]
fn REQ058_AC1_AC3_AC6_AC8_AC9_les_tickets_sont_crees_dans_pret_avec_leur_note() {
    let (projet, mut kabiri) = livre();
    // Un fichier non commité : les tickets attendent dans « Prêt ».
    ecrire(&projet, "brouillon.txt", "en cours");
    demande(&projet, "déjà là");
    envoyer(&projet, "Une idée");
    let appel = session(&projet, 1);
    let mut relais = Relais::de_la_session(&projet, &appel);
    let longue = |lettre: &str, fois: usize| lettre.repeat(fois);
    let (rendu, erreur) = relais.proposer(json!({
        "besoin": "Exporter les recettes",
        "decisions": ["CSV", "Une seule\n colonne"],
        "sources": ["https://exemple.fr/csv"],
        "demandes": vec![json!({"titre": "Avant", "texte": "Avant retouche"}); 10],
    }));
    assert!(!erreur, "{rendu}");
    let proposition = vue(&projet)["proposition"].clone();
    let texte_max =
        usize::try_from(proposition["texte_max"].as_u64().expect("limite")).expect("usize");
    // Sans le clic, rien n'est créé.
    assert_eq!(tickets_ecrits(&projet).len(), 1);
    assert_eq!(notes(&projet), Vec::<String>::new());

    // Les retouches, dans l'ordre affiché : titres et textes accentués à la longueur maximale.
    let lettres = ["é", "è", "à", "ù", "â", "ê", "î", "ô", "û", "ç"];
    let demandes: Vec<Value> = lettres
        .iter()
        .map(|l| json!({"titre": longue(l, 80), "texte": longue(l, texte_max)}))
        .collect();
    // La réponse de l'agent n'est pas finie : créer reste permis.
    let rendue = faire(
        &projet,
        json!({"action": "creer", "proposition": proposition["id"], "demandes": demandes}),
    );
    assert_eq!(rendue.get("deja"), None);
    assert_eq!(rendue["messages"][0]["etat"], "en-cours");
    let attendus: Vec<Value> = (2..)
        .zip(lettres)
        .map(|(id, l)| json!({"id": id, "titre": longue(l, 80)}))
        .collect();
    assert_eq!(rendue["proposition"]["tickets"], json!(attendus));

    let note = fil(&projet)["proposition"]["note"]
        .as_str()
        .expect("note")
        .to_string();
    let ecrits = tickets_ecrits(&projet);
    assert_eq!(ecrits.len(), 11);
    assert_eq!(ecrits[0]["id"], 1);
    assert_eq!(ecrits[0].get("discussion"), None);
    for ((ticket, id), l) in ecrits[1..].iter().zip(2..).zip(lettres) {
        assert_eq!(ticket["id"], id);
        assert_eq!(ticket["type"], "demande");
        assert_eq!(ticket["statut"], "prêt");
        assert_eq!(ticket["titre"], longue(l, 80));
        let entier = format!(
            "{}\n\nNote de la discussion : .kabiri/discussions/{note}",
            longue(l, texte_max)
        );
        assert_eq!(ticket["texte"], entier);
        assert_eq!(entier.encode_utf16().count(), 4000);
        assert_eq!(ticket["discussion"], note.as_str());
    }

    assert_eq!(notes(&projet), std::slice::from_ref(&note));
    let lue = fs::read_to_string(projet.memoire("discussions").join(&note)).expect("note");
    let crees: String = (2..)
        .zip(lettres)
        .map(|(id, l)| format!("- #{id} {}\n", longue(l, 80)))
        .collect();
    assert_eq!(
        lue,
        format!(
            "# Note de la discussion\n\n## Besoin\n\nExporter les recettes\n\n\
             ## Décisions prises\n\n- CSV\n- Une seule colonne\n\n\
             ## Options écartées\n\nAucune.\n\n\
             ## Sources\n\n- https://exemple.fr/csv\n\n\
             ## Tickets créés\n\n{crees}"
        )
    );

    // Le schéma décrit le champ, facultatif, et tous ceux des tickets écrits.
    let schema: Value = serde_json::from_str(include_str!("../factory/schemas/kanban.schema.json"))
        .expect("schéma");
    let decrit = &schema["properties"]["tickets"]["items"];
    assert_eq!(decrit["properties"]["discussion"]["type"], "string");
    let requis = decrit["required"].as_array().expect("requis");
    assert!(!requis.contains(&json!("discussion")));
    for champ in ecrits
        .iter()
        .flat_map(|t| t.as_object().expect("ticket").keys())
    {
        assert!(decrit["properties"][champ].is_object(), "{champ}");
    }

    // La liste reste après un redémarrage, donc après un rechargement.
    drop(relais);
    appel.finir(REUSSIE);
    attendre_etat(&projet, 0, "repondu");
    kabiri.arreter_par("INT");
    drop(kabiri);
    let _kabiri = lancer(&projet, "0");
    assert_eq!(vue(&projet)["proposition"]["tickets"], json!(attendus));
}

#[test]
fn REQ058_AC2_AC5_une_demande_refusee_ou_une_proposition_perimee_ne_cree_rien() {
    let (projet, _kabiri) = propose();
    let limite = vue(&projet)["proposition"]["texte_max"].clone();
    let trop = usize::try_from(limite.as_u64().expect("limite")).expect("usize") + 1;
    let bonne = json!({"titre": "Titre", "texte": "Texte"});
    let defauts = [
        (
            json!({"titre": " ", "texte": "Texte"}),
            "Donne un titre à ce ticket".to_string(),
        ),
        (
            json!({"titre": "é".repeat(81), "texte": "Texte"}),
            "Titre trop long : 80 caractères au plus".to_string(),
        ),
        (
            json!({"titre": "Titre", "texte": " \n"}),
            "Écris le texte de ce ticket".to_string(),
        ),
        (
            json!({"titre": "Titre", "texte": "é".repeat(trop)}),
            format!("Texte trop long : {limite} caractères au plus"),
        ),
    ];
    for (defaut, cause) in defauts {
        let message = format!("Aucun ticket créé : demande 2 : {cause}. Réessaie.");
        sans_effet(&projet, creer(json!([bonne, defaut])), &message);
        pas_de_ticket(&projet);
    }

    // Remplacée entre-temps : un autre identifiant.
    let mut perimee = une_demande();
    perimee["proposition"] = json!("fedcba9876543210");
    sans_effet(&projet, perimee, REMPLACEE);
    pas_de_ticket(&projet);

    // Effacée par une nouvelle discussion.
    faire(&projet, json!({"action": "nouvelle"}));
    sans_effet(&projet, une_demande(), EFFACEE);
    pas_de_ticket(&projet);
}

#[test]
fn REQ058_AC4_deux_envois_un_redemarrage_ou_un_arret_brutal_ne_creent_qu_une_fois() {
    let (projet, mut kabiri) = propose();
    // Tué entre la note et le kanban : la note est réécrite, et les tickets créés.
    ecrire(&projet, &format!(".kabiri/discussions/{NOTE}"), "à moitié");
    let envois = std::thread::scope(|portee| {
        let envois = [(); 2].map(|()| portee.spawn(|| faire(&projet, une_demande())));
        envois.map(|envoi| envoi.join().expect("envoi"))
    });
    let attendus = json!([{"id": 1, "titre": "Exporter"}]);
    let deja: Vec<Option<&Value>> = envois.iter().map(|vue| vue.get("deja")).collect();
    assert_eq!(deja.iter().filter(|d| d.is_none()).count(), 1, "{deja:?}");
    assert!(deja.contains(&Some(&json!(true))), "{deja:?}");
    for vue in &envois {
        assert_eq!(vue["proposition"]["tickets"], attendus);
    }
    assert_eq!(tickets_ecrits(&projet).len(), 1);
    let note = fs::read_to_string(projet.memoire("discussions").join(NOTE)).expect("note");
    assert!(note.contains("- #1 Exporter"), "{note}");

    // Arrêt brutal après le kanban : le fil n'a pas les numéros, la page les reçoit quand même.
    kabiri.arreter_par("KILL");
    drop(kabiri);
    let mut coupe = fil(&projet);
    coupe["proposition"]["tickets"] = Value::Null;
    ecrire(&projet, FIL, &coupe.to_string());
    let _kabiri = lancer(&projet, "0");
    assert_eq!(vue(&projet)["proposition"]["tickets"], attendus);
    let second = faire(&projet, une_demande());
    assert_eq!(second["deja"], true);
    assert_eq!(second["proposition"]["tickets"], attendus);
    assert_eq!(tickets_ecrits(&projet).len(), 1);
    assert_eq!(fil(&projet)["proposition"]["tickets"], attendus);
}

#[test]
fn REQ058_AC7_note_ou_kanban_non_ecrit_aucun_ticket_puis_on_reessaie() {
    let (projet, _kabiri) = propose();
    let echec = |statut_attendu: u16, debut: &str| {
        let (statut, corps) = demander(&projet, &une_demande());
        assert_eq!(statut, statut_attendu, "{corps}");
        let message = corps["erreur"].as_str().expect("erreur");
        assert!(message.starts_with(debut), "{message}");
        assert!(message.ends_with(". Réessaie."), "{message}");
        assert_eq!(fil(&projet)["proposition"]["tickets"], Value::Null);
    };

    // La note ne s'écrit pas : un fichier tient la place de son dossier.
    ecrire(&projet, ".kabiri/discussions", "");
    let debut = format!("Aucun ticket créé : la note .kabiri/discussions/{NOTE} ne s'écrit pas (");
    echec(500, &debut);
    assert_eq!(tickets_ecrits(&projet), Vec::<Value>::new());
    fs::remove_file(projet.memoire("discussions")).expect("fichier retiré");

    // Le kanban est illisible.
    let kanban = projet.memoire(FICHIER_KANBAN);
    ecrire(&projet, &format!(".kabiri/{FICHIER_KANBAN}"), "{abîmé");
    echec(
        400,
        "Aucun ticket créé : .kabiri/factory/suivis/kanban.json est illisible",
    );
    assert_eq!(texte(&projet), "{abîmé");
    assert_eq!(notes(&projet), Vec::<String>::new());
    fs::remove_file(&kanban).expect("kanban retiré");

    // Le kanban ne s'écrit pas : la note écrite avant lui est retirée.
    for verrou in [".kanban.lock", ".discussion.lock"] {
        ecrire(&projet, &format!(".kabiri/factory/suivis/{verrou}"), "");
    }
    let suivis = projet.memoire("factory/suivis");
    let droits =
        |mode| fs::set_permissions(&suivis, fs::Permissions::from_mode(mode)).expect("droits");
    droits(0o500);
    echec(500, "Aucun ticket créé : le kanban ne s'écrit pas (");
    droits(0o700);
    pas_de_ticket(&projet);

    // Réessayé, c'est créé. Son double `kanban.js` non écrit ne défait rien.
    fs::create_dir_all(projet.memoire("factory/suivis/kanban.js")).expect("dossier");
    let rendue = faire(&projet, une_demande());
    assert_eq!(rendue.get("deja"), None);
    assert_eq!(
        rendue["proposition"]["tickets"],
        json!([{"id": 1, "titre": "Exporter"}])
    );
    assert_eq!(tickets_ecrits(&projet).len(), 1);
    assert_eq!(notes(&projet), [NOTE]);
}
