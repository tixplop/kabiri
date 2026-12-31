//! Le journal d'un ticket en cours, lu par la page pendant que sa session tourne.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use serde_json::{Value, json};

use commun::depot;

use commun::{
    Projet, REUSSIE, analyse, attendre_que, courant, demande, donnees, ecrire, ecrire_message, git,
    kanban_sh, lancer, lancer_et, lire_exige_la_connexion, pret, projet, projet_avec_analyses,
    revue, session, ticket, verdict,
};

fn lire(projet: &Projet, parametres: &str) -> (u16, Value) {
    let chemin = format!("/donnees/journal.json?{parametres}");
    let reponse = projet.requete_retenue(&chemin, &[]);
    let valeur = serde_json::from_str(&reponse.corps).unwrap_or(Value::Null);
    (reponse.statut, valeur)
}

fn journal(projet: &Projet, parametres: &str) -> Value {
    let (statut, corps) = lire(projet, parametres);
    assert_eq!(statut, 200, "{corps}");
    corps
}

fn textes(reponse: &Value) -> Vec<&str> {
    let entrees = reponse["entrees"].as_array().expect("entrées");
    entrees.iter().filter_map(|e| e["texte"].as_str()).collect()
}

fn session_montree(projet: &Projet) -> Value {
    donnees(projet, "traitement")["sessions"][0].clone()
}

#[test]
fn REQ045_AC1_le_journal_de_la_session_se_lit_pour_les_quatre_types_de_ticket() {
    let projet = projet();
    git(&projet, &["init", "--quiet"]);
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", "socle"],
    );
    fs::create_dir_all(projet.memoire("factory")).expect("factory");
    fs::write(projet.memoire("factory/plan.md"), "Produit: demo\n").expect("plan");
    revue(&projet, "bon.md", "livrable", &[], &[]);
    let rapport = projet.memoire("reviews/bon.md");
    let rapport = rapport.to_str().expect("chemin");
    let _kabiri = lancer(&projet, "0");
    assert_eq!(session_montree(&projet), Value::Null);
    demande(&projet, "tri");
    pret(&projet, json!({"type": "revue"}));
    pret(&projet, json!({"type": "audit"}));
    pret(
        &projet,
        json!({"type": "livraison", "version": "minor", "local": true}),
    );

    let taches = [
        "tri",
        "Revue : ce qui n'est pas livré",
        "Audit de sécurité : tout le projet",
        "Livraison minor local",
    ];
    for (rang, tache) in taches.iter().enumerate() {
        let id = rang as u64 + 1;
        let appel = session(&projet, rang + 1);
        assert_eq!(session_montree(&projet), id);
        ecrire_message(&projet, &appel, ".jsonl", &format!("session {id}"));
        let reponse = journal(&projet, &format!("ticket={id}"));
        assert_eq!(textes(&reponse), [format!("session {id}")]);
        // Le titre, une fois trouvé, remplace la demande.
        if id > 1 {
            assert_eq!(reponse["journaux"][0]["tache"], *tache);
        } else {
            let titre = ticket(&projet, 1)["titre"].clone();
            let attendue = titre.as_str().unwrap_or(tache);
            assert_eq!(reponse["journaux"][0]["tache"], attendue);
        }
        if id == 2 || id == 3 {
            kanban_sh(&appel, &["rapport", rapport]);
        }
        verdict(&appel, &["fait", &id.to_string()]);
        attendre_que("session finie", || session_montree(&projet) != id);
        assert_eq!(lire(&projet, &format!("ticket={id}")).0, 404);
    }
}

#[test]
fn REQ045_AC4_AC5_AC7_la_suite_se_lit_sans_toucher_et_seul_le_ticket_en_cours_est_admis() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "tri");
    demande(&projet, "filtre");
    let premiere = session(&projet, 1);
    let principale = ecrire_message(&projet, &premiere, ".jsonl", "un");

    // AC-045-4 : la suite à partir de la position, et les nouveaux sous-agents.
    let reponse = journal(&projet, "ticket=1");
    assert_eq!(textes(&reponse), ["un"]);
    assert_eq!(reponse["journaux"].as_array().map(Vec::len), Some(1));
    let position = reponse["position"].as_u64().expect("position");
    ecrire_message(&projet, &premiere, ".jsonl", "deux");
    let agent = ecrire_message(&projet, &premiere, "/subagents/agent-a1.jsonl", "aide");
    let suite = journal(&projet, &format!("ticket=1&depuis={position}"));
    assert_eq!(textes(&suite), ["deux"]);
    assert_eq!(suite["journaux"][1]["id"], "a1");
    assert_eq!(textes(&journal(&projet, "ticket=1&agent=a1")), ["aide"]);

    // AC-045-5 : plusieurs lectures ne touchent à rien.
    let suivis = |nom: &str| projet.memoire(&format!("factory/suivis/{nom}"));
    let observes = [
        principale,
        agent,
        suivis("kanban.json"),
        suivis("suivi.json"),
    ];
    let etat = || -> Vec<(Vec<u8>, SystemTime)> {
        let lu = |f: &PathBuf| {
            let date = fs::metadata(f).and_then(|m| m.modified()).expect("date");
            (fs::read(f).expect("contenu"), date)
        };
        observes.iter().map(lu).collect()
    };
    let sessions = || fs::read_dir(projet.memoire("sessions")).map(Iterator::count);
    attendre_que("suivi", || observes[3].is_file());
    // L'analyse de #2, à côté, écrit dans le kanban : elle est finie avant la comparaison.
    attendre_que("analyse finie", || {
        ticket(&projet, 2)["analyse"]["etat"] == "terminée"
    });
    let avant = (etat(), sessions().expect("sessions"));
    for parametres in ["ticket=1", "ticket=1&agent=a1", "ticket=1&depuis=3"] {
        journal(&projet, parametres);
    }
    assert_eq!((etat(), sessions().expect("sessions")), avant);
    assert_eq!(premiere.lire("appels"), "appel\n");

    // AC-045-7 : un autre ticket, un sous-agent inconnu, un chemin.
    let pas_de_session = json!({"erreur": "Ce ticket n'a pas de session qui tourne."});
    assert_eq!(lire(&projet, "ticket=2"), (404, pas_de_session.clone()));
    assert_eq!(lire(&projet, "ticket=9"), (404, pas_de_session.clone()));
    let absolu = format!("ticket=1&agent={}", observes[1].display());
    for parametres in [
        "ticket=1&agent=b2",
        "ticket=1&agent=",
        "ticket=1&agent=../agent-a1",
        "ticket=1&agent=../../../kanban.json",
        "ticket=1&agent=/etc/passwd",
        absolu.as_str(),
    ] {
        let attendu = json!({"erreur": "sous-agent inconnu"});
        assert_eq!(lire(&projet, parametres), (400, attendu), "{parametres}");
    }
    for parametres in ["", "ticket=../1", "ticket=1&depuis=-1", "agent=a1"] {
        let attendu = json!({"erreur": "requête illisible"});
        assert_eq!(lire(&projet, parametres), (400, attendu), "{parametres}");
    }

    // Avec un mot de passe, il faut être connecté.
    lire_exige_la_connexion(&projet, "/donnees/journal.json?ticket=1");

    // Un ticket en cours dont la session est coupée : pendant la relance il se lit encore.
    premiere.finir(REUSSIE);
    let relance = session(&projet, 2);
    assert_eq!(textes(&journal(&projet, "ticket=1")), ["un", "deux"]);
    relance.finir(REUSSIE);
    attendre_que("coupure", || ticket(&projet, 1)["cause"].is_string());
    attendre_que("session finie", || session_montree(&projet).is_null());
    assert_eq!(ticket(&projet, 1)["statut"], "en-cours");
    assert_eq!(lire(&projet, "ticket=1"), (404, pas_de_session));
}

#[test]
fn REQ045_AC7_AC19_le_journal_d_une_analyse_se_lit_sans_celui_du_developpement() {
    let projet = projet_avec_analyses();
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "tri");
    demande(&projet, "filtre");
    let developpement = session(&projet, 1);
    let en_cours = analyse(&projet, 1);

    // Pas encore de transcription.
    assert_eq!(journal(&projet, "ticket=2&analyse=true")["existe"], false);
    ecrire_message(&projet, &developpement, ".jsonl", "développement");
    ecrire_message(&projet, &developpement, "/subagents/agent-d1.jsonl", "aide");
    ecrire_message(&projet, &en_cours, ".jsonl", "analyse");
    ecrire_message(&projet, &en_cours, "/subagents/agent-a1.jsonl", "lecture");

    // AC-045-19 : chacun les siennes, sous-agents compris.
    let reponse = journal(&projet, "ticket=2&analyse=true");
    assert_eq!(textes(&reponse), ["analyse"]);
    assert_eq!(reponse["journaux"].as_array().map(Vec::len), Some(2));
    assert_eq!(reponse["journaux"][1]["id"], "a1");
    let position = reponse["position"].as_u64().expect("position");
    ecrire_message(&projet, &en_cours, ".jsonl", "suite");
    let suite = journal(&projet, &format!("ticket=2&analyse=true&depuis={position}"));
    assert_eq!(textes(&suite), ["suite"]);
    let sous_agent = journal(&projet, "ticket=2&analyse=true&agent=a1");
    assert_eq!(textes(&sous_agent), ["lecture"]);
    assert_eq!(textes(&journal(&projet, "ticket=1")), ["développement"]);
    assert_eq!(
        textes(&journal(&projet, "ticket=1&analyse=false")),
        ["développement"]
    );

    // AC-045-7 : l'autre session, un autre ticket, un sous-agent inconnu.
    let pas_de_session = json!({"erreur": "Ce ticket n'a pas de session qui tourne."});
    for parametres in ["ticket=2", "ticket=1&analyse=true", "ticket=9&analyse=true"] {
        let attendu = (404, pas_de_session.clone());
        assert_eq!(lire(&projet, parametres), attendu, "{parametres}");
    }
    for parametres in [
        "ticket=2&analyse=true&agent=d1",
        "ticket=1&agent=a1",
        "ticket=2&analyse=true&agent=../../../kanban.json",
    ] {
        let attendu = json!({"erreur": "sous-agent inconnu"});
        assert_eq!(lire(&projet, parametres), (400, attendu), "{parametres}");
    }
    let illisible = json!({"erreur": "requête illisible"});
    assert_eq!(lire(&projet, "ticket=2&analyse=oui"), (400, illisible));
    lire_exige_la_connexion(&projet, "/donnees/journal.json?ticket=2&analyse=true");

    // Finie, son journal ne se lit plus ; celui du développement reste.
    en_cours.finir(r#"{"is_error": false, "result": "Texte"}"#);
    attendre_que("analyse finie", || {
        ticket(&projet, 2)["analyse"]["etat"] == "terminée"
    });
    assert_eq!(
        lire(&projet, "ticket=2&analyse=true"),
        (404, pas_de_session)
    );
    assert_eq!(textes(&journal(&projet, "ticket=1")), ["développement"]);
}

/// Claude Code range ses transcriptions depuis le dossier de sa session quand
/// `CLAUDE_CONFIG_DIR` est relatif : le journal les lit dans la copie.
#[test]
fn REQ090_AC1_le_journal_d_un_ticket_developpe_dans_la_copie_est_lu_depuis_elle() {
    let projet = depot::projet();
    ecrire(&projet, ".kabiri/factory/plan.md", "Produit: demo\n");
    fs::create_dir_all(projet.memoire("sessions")).expect("faux claude");
    let _kabiri = lancer_et(&projet, "0", &[("CLAUDE_CONFIG_DIR", "claude-relatif")]);
    demande(&projet, "tri");
    let appel = session(&projet, 1);
    let code = courant(&appel);
    assert_ne!(code, projet.dossier);
    let id = appel.option("--session-id");
    let ligne = json!({"type": "assistant", "timestamp": "2026-01-02T10:00:00Z",
        "message": {"content": [{"type": "text", "text": "dans la copie"}]}});
    let transcription = format!("claude-relatif/projects/p/{id}.jsonl");
    depot::poser(code.join(transcription), &format!("{ligne}\n"));

    let reponse = journal(&projet, "ticket=1");
    assert_eq!(textes(&reponse), ["dans la copie"]);
}

#[test]
fn REQ101_AC5_REQ045_AC7_AC19_avec_deux_developpements_chaque_journal_est_celui_du_ticket_demande()
{
    let projet = depot::projet();
    ecrire(&projet, ".kabiri/factory/plan.md", "Produit: demo\n");
    fs::create_dir_all(projet.memoire("sessions")).expect("faux claude");
    let _kabiri = lancer_et(&projet, "0", &[("CLAUDE_CONFIG_DIR", "claude-relatif")]);
    demande(&projet, "un");
    let premiere = session(&projet, 1);
    demande(&projet, "deux");
    let seconde = session(&projet, 2);
    let codes = [courant(&premiere), courant(&seconde)];
    assert_ne!(codes[0], codes[1]);
    for (appel, (code, texte)) in [premiere, seconde]
        .iter()
        .zip(codes.iter().zip(["du premier", "du second"]))
    {
        let id = appel.option("--session-id");
        let ligne = json!({"type": "assistant", "timestamp": "2026-01-02T10:00:00Z",
            "message": {"content": [{"type": "text", "text": texte}]}});
        let transcription = format!("claude-relatif/projects/p/{id}.jsonl");
        depot::poser(code.join(transcription), &format!("{ligne}\n"));
    }

    assert_eq!(textes(&journal(&projet, "ticket=1")), ["du premier"]);
    assert_eq!(textes(&journal(&projet, "ticket=2")), ["du second"]);
    // Un numéro, jamais un chemin, et seulement d'un ticket en développement.
    let pas_de_session = json!({"erreur": "Ce ticket n'a pas de session qui tourne."});
    assert_eq!(lire(&projet, "ticket=3"), (404, pas_de_session));
    for parametres in ["ticket=../1", "ticket=code-2", "ticket=2%2F.."] {
        let illisible = json!({"erreur": "requête illisible"});
        assert_eq!(lire(&projet, parametres), (400, illisible), "{parametres}");
    }
}
