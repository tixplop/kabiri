//! Les tickets : par la page (`/api/kanban`) et par les sessions (`kabiri kanban`).
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::path::Path;

use commun::depot::{copie_du_serveur, noter_le_travail, retenir_le_traitement};
use kabiri::tickets::{EtatTravail, Statut};

use commun::{
    FICHIER_KANBAN, KABIRI, Projet, attendre_que, depot, ecrire, git, kanban, page, poster_gros,
    refusee, refuser_sans_type, reussie, suivi, suivi_sh, texte, ticket,
};
use serde_json::{Value, json};

/// Un projet qui a une mémoire, un plan et un dépôt avec la version v0.1.0.
fn projet() -> Projet {
    let projet = Projet::nouveau();
    fs::create_dir_all(projet.memoire("factory")).expect("mémoire");
    fs::write(projet.memoire("factory/plan.md"), "Produit: demo\n").expect("plan");
    fs::write(projet.memoire(".gitignore"), "*\n").expect("gitignore");
    git(&projet, &["init", "--quiet"]);
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", "socle"],
    );
    git(&projet, &["tag", "v0.1.0"]);
    projet
}

/// La commande que le suivi a démarrée et ses arguments.
fn lance(projet: &Projet) -> (Value, Value) {
    let suivi = suivi(projet);
    (suivi["commande"].clone(), suivi["arguments"].clone())
}

/// Les clés d'une ligne de ticket, dans l'ordre du fichier.
fn cles(projet: &Projet, id: u64) -> Vec<String> {
    let debut = format!("    {{\"id\":{id},");
    let fichier = texte(projet);
    let ligne = fichier
        .lines()
        .find(|l| l.starts_with(&debut))
        .expect("ligne");
    let mut positions: Vec<(usize, String)> = ticket(projet, id)
        .as_object()
        .expect("objet")
        .keys()
        .map(|cle| {
            (
                ligne.find(&format!("\"{cle}\":")).expect("clé"),
                cle.clone(),
            )
        })
        .collect();
    positions.sort();
    positions.into_iter().map(|(_, cle)| cle).collect()
}

#[test]
fn REQ012_AC1_les_quatre_types_champs_controles_et_messages() {
    let projet = projet();
    let _kabiri = projet.lancer(&[]);

    let (statut, reponse) = page(
        &projet,
        r#"{"action":"creer","texte":"  trier la liste. "}"#,
    );
    assert_eq!((statut, &reponse["ticket"]), (200, &json!(1)));
    assert_eq!(reponse["kanban"], kanban(&projet));
    for corps in [
        r#"{"action":"creer","type":"livraison","version":"v1.2.0","local":true,"statut":"prêt"}"#,
        r#"{"action":"creer","type":"revue"}"#,
        r#"{"action":"creer","type":"audit","statut":"prêt","avant":2}"#,
    ] {
        assert_eq!(page(&projet, corps).0, 200, "{corps}");
    }

    let communs = [
        "id",
        "type",
        "titre",
        "titre_auto",
        "texte",
        "statut",
        "version",
        "local",
        "cree",
        "pret",
        "pris",
        "fini",
        "commande",
        "session",
        "cause",
        "bloque",
    ];
    assert_eq!(cles(&projet, 1), communs);
    assert_eq!(cles(&projet, 2), communs);
    let avec_perimetre: Vec<&str> = communs.iter().copied().chain(["perimetre"]).collect();
    assert_eq!(cles(&projet, 3), avec_perimetre);
    assert_eq!(cles(&projet, 4), avec_perimetre);

    let cree = ticket(&projet, 1)["cree"]
        .as_str()
        .expect("date")
        .to_string();
    assert_eq!(cree.len(), "2026-01-01T09:00:00Z".len(), "{cree}");
    assert_eq!(
        ticket(&projet, 1),
        json!({"id": 1, "type": "demande", "titre": "Trier la liste", "titre_auto": true,
            "texte": "trier la liste.", "statut": "à-trier", "version": null, "local": false,
            "cree": cree, "pret": null, "pris": null, "fini": null, "commande": null,
            "session": null, "cause": null, "bloque": null})
    );
    let livraison = ticket(&projet, 2);
    assert_eq!(
        (
            &livraison["type"],
            &livraison["version"],
            &livraison["local"]
        ),
        (&json!("livraison"), &json!("v1.2.0"), &json!(true))
    );
    assert!(livraison["pret"].is_string());
    assert_eq!(ticket(&projet, 3)["perimetre"], "non-livré");
    assert_eq!(ticket(&projet, 4)["perimetre"], "tout");

    // Un en-tête indenté, une ligne par ticket dans l'ordre des colonnes, et son double.
    let fichier = texte(&projet);
    assert!(fichier.starts_with(
        "{\n  \"$schema\": \"https://raw.githubusercontent.com/tixplop/simple-factory/master/\
         schemas/kanban.schema.json\",\n  \"format\": 1,\n  \"suivant\": 5,\n  \"tickets\": [\n    {\"id\":1,"
    ));
    assert!(fichier.ends_with("}\n  ]\n}\n"));
    let place = |id: u64| fichier.find(&format!("{{\"id\":{id},")).expect("ticket");
    assert!(place(4) < place(2), "le 4 est avant le 2");
    let double = fs::read_to_string(projet.memoire("factory/suivis/kanban.js")).expect("double");
    assert_eq!(double, format!("kanbanRecu({});\n", fichier.trim_end()));

    let longue = "x".repeat(4001);
    let titre = "t".repeat(81);
    let refus = [
        (
            json!({"texte": "  "}),
            "écris ta demande avant de créer le ticket",
        ),
        (json!({}), "écris ta demande avant de créer le ticket"),
        (
            json!({"texte": longue}),
            "demande trop longue : 4 000 caractères au plus",
        ),
        (
            json!({"texte": "x", "titre": titre}),
            "titre trop long : 80 caractères au plus",
        ),
        (
            json!({"type": "livraison", "version": "v1; rm"}),
            "version attendue : vX.Y.Z",
        ),
        (
            json!({"type": "revue", "perimetre": "partout"}),
            "périmètre attendu : tout, non-livré, ou une version vX.Y.Z",
        ),
        (
            json!({"type": "audit", "perimetre": "v9.9.9"}),
            "la version v9.9.9 n'existe pas",
        ),
        (
            json!({"texte": "x", "statut": "fait"}),
            "un ticket se range dans « À trier » ou dans « Prêt »",
        ),
    ];
    for (mut corps, message) in refus {
        corps["action"] = json!("creer");
        let (statut, reponse) = page(&projet, &corps.to_string());
        assert_eq!((statut, reponse), (400, json!({"erreur": message})));
    }
    for (corps, message) in [
        ("{", "requête illisible"),
        (r#"{"action":"vider"}"#, "action inconnue"),
    ] {
        assert_eq!(page(&projet, corps), (400, json!({"erreur": message})));
    }
    // Sans le type JSON, même un corps bien formé n'est pas lu.
    let creer = r#"{"action":"creer","texte":"x"}"#;
    refuser_sans_type(&projet, "/api/kanban", creer);
    // Au-delà de 64 Ko, le corps n'est pas reçu.
    let gros = json!({"action": "creer", "texte": "x", "titre": "t".repeat(64 * 1024)});
    let recu = poster_gros(&projet, "/api/kanban", &gros.to_string());
    assert_eq!(recu.statut, 413);
    assert_eq!(texte(&projet), fichier, "un refus n'écrit rien");

    // Les bornes sont admises, comme une version qui existe.
    let bornes = json!({"action": "creer", "texte": "x".repeat(4000), "titre": "t".repeat(80)});
    assert_eq!(page(&projet, &bornes.to_string()).0, 200);
    let version = r#"{"action":"creer","type":"revue","perimetre":"v0.1.0"}"#;
    assert_eq!(page(&projet, version).0, 200);

    // La page modifie, range et supprime un ticket qui attend.
    for corps in [
        r#"{"action":"modifier","id":1,"titre":"Autre titre","texte":"autre demande"}"#,
        r#"{"action":"deplacer","id":1,"statut":"prêt","avant":4}"#,
        r#"{"action":"supprimer","id":2}"#,
    ] {
        assert_eq!(page(&projet, corps).0, 200, "{corps}");
    }
    let modifie = ticket(&projet, 1);
    assert_eq!(
        (&modifie["titre"], &modifie["texte"], &modifie["statut"]),
        (
            &json!("Autre titre"),
            &json!("autre demande"),
            &json!("prêt")
        )
    );
    let fichier = texte(&projet);
    let place = |id: u64| fichier.find(&format!("{{\"id\":{id},"));
    assert!(place(1) < place(4), "le 1 est avant le 4");
    assert_eq!(place(2), None);

    let avant = texte(&projet);
    let origine = "Origin: https://exemple.com";
    let autre = projet.requete_retenue(
        "/api/kanban",
        &[
            "-H",
            origine,
            "--data-raw",
            r#"{"action":"supprimer","id":1}"#,
        ],
    );
    assert_eq!((autre.statut, texte(&projet)), (403, avant));
}

#[test]
fn REQ085_AC3_une_correction_refusee_par_la_page_n_enregistre_rien() {
    let projet = projet();
    let _kabiri = projet.lancer(&[]);
    for texte in ["champ", "affichage"] {
        let corps = json!({"action": "creer", "texte": texte});
        assert_eq!(page(&projet, &corps.to_string()).0, 200);
    }
    let corriger = |id: u64, liste: &[u64]| {
        let corps = json!({"action": "modifier", "id": id, "titre": "Autre",
            "texte": "autre demande", "depend_de": liste});
        page(&projet, &corps.to_string())
    };
    assert_eq!(corriger(2, &[1]).0, 200);
    assert_eq!(ticket(&projet, 2)["depend_de"], json!([1]));
    assert_eq!(ticket(&projet, 2)["depend_corrige"], true);
    assert_eq!(ticket(&projet, 2)["texte"], "autre demande");

    let avant = texte(&projet);
    let boucle = "#2 attend déjà #1 : ces tickets s'attendraient sans fin. Rien n'a été \
                  enregistré. Décoche #2, puis réessaie.";
    assert_eq!(corriger(1, &[2]), (400, json!({"erreur": boucle})));
    assert_eq!(texte(&projet), avant, "un refus n'écrit rien");
}

#[test]
fn REQ012_AC1_AC6_les_commandes_des_sessions() {
    let projet = projet();

    let prochain = reussie(projet.kanban(&["prochain"], ""));
    assert_eq!(prochain, "TICKET: aucun\nRESTE: 0 dans « Prêt »\n");
    assert!(
        !projet.memoire(FICHIER_KANBAN).exists(),
        "lire n'écrit rien"
    );

    let demande = "l'export \"csv\" ; $HOME `id`";
    let soumis = reussie(projet.kanban(&["soumettre", "à-trier"], demande));
    assert_eq!(
        soumis,
        "TICKET: #1 · demande · à-trier\nTITRE: L'export \"csv\" ; $HOME `id`\n\
         PLACE: 1 dans « À trier »\nTRAITEMENT: arrêté\n"
    );
    assert_eq!(ticket(&projet, 1)["texte"], demande);
    assert_eq!(
        reussie(projet.kanban(&["ajouter", "tri"], "")),
        "TICKET: #2 · demande · à-trier\n"
    );
    let avec_titre = format!("Mon titre\n{demande}");
    let titre = reussie(projet.kanban(&["soumettre", "prêt", "titre"], &avec_titre));
    assert!(
        titre.starts_with("TICKET: #3 · demande · prêt\nTITRE: Mon titre\n"),
        "{titre}"
    );
    let livraison = reussie(projet.kanban(&["soumettre", "livraison", "minor", "local"], ""));
    assert_eq!(
        livraison,
        "TICKET: #4 · livraison · prêt\nARGUMENTS: minor local\n\
         PLACE: 2 dans « Prêt »\nTRAITEMENT: arrêté\n"
    );
    let revue = reussie(projet.kanban(&["soumettre", "revue"], ""));
    assert!(
        revue.contains("PÉRIMÈTRE: ce qui n'est pas livré\n"),
        "{revue}"
    );

    // Refus : rien n'est écrit.
    let fichier = texte(&projet);
    for (args, entree, message) in [
        (
            &["soumettre", "prêt"][..],
            "",
            "écris ta demande avant de créer le ticket",
        ),
        (
            &["soumettre", "prêt", "titre"],
            "sans demande",
            "titre attendu sur la première ligne, la demande ensuite",
        ),
        (
            &["soumettre", "livraison", "v1", "v2"],
            "",
            "arguments attendus : [patch | minor | major | vX.Y.Z] [local]",
        ),
        (
            &["soumettre", "revue", "tout", "v0.1.0"],
            "",
            "périmètre attendu : tout, non-livré, ou une version vX.Y.Z",
        ),
        (
            &["soumettre", "ailleurs"],
            "x",
            "usage : kanban.sh soumettre",
        ),
        (
            &["ajouter", "  "],
            "",
            "écris ta demande avant de créer le ticket",
        ),
        (
            &["prendre", "1"],
            "",
            "le ticket #1 n'est pas dans « Prêt »",
        ),
        (&["prendre", "99"], "", "ticket #99 introuvable"),
        (&["fait", "3"], "", "le ticket #3 n'est pas en cours"),
        (
            &["bloqué", "3"],
            "",
            "usage : kanban.sh bloqué <n> \"<cause>\"",
        ),
        (&["traiter"], "", "usage : kanban.sh"),
    ] {
        let erreur = refusee(projet.kanban(args, entree));
        assert!(
            erreur.starts_with(&format!("ERREUR: {message}")),
            "{args:?} : {erreur}"
        );
    }
    let session = projet.kanban_avec(&[("KANBAN_TICKET", "3")], &["soumettre", "prêt"], "x");
    assert_eq!(
        refusee(session),
        "ERREUR: réservé à l'humain : une session de ticket ne peut pas le faire\n"
    );
    assert_eq!(texte(&projet), fichier);

    let pris = reussie(projet.kanban(&["prendre", "3", "une-session"], ""));
    let attendu =
        format!("TICKET: #3 · demande · en cours\nTITRE: Mon titre\nDEMANDE: {demande}\n");
    assert!(pris.starts_with(&attendu), "{pris}");
    assert_eq!(lance(&projet), (json!("improve"), json!(demande)));
    let en_cours = ticket(&projet, 3);
    assert_eq!(
        (
            &en_cours["statut"],
            &en_cours["session"],
            &en_cours["commande"]
        ),
        (
            &json!("en-cours"),
            &json!("une-session"),
            &suivi(&projet)["debut"]
        )
    );
    assert!(en_cours["pris"].is_string());
    assert_eq!(
        refusee(projet.kanban(&["prendre", "4"], "")),
        "ERREUR: le ticket #3 est déjà en cours\n"
    );
    let repris = reussie(projet.kanban(&["prochain"], ""));
    assert!(
        repris.starts_with("TICKET: #3 · demande · en cours, à reprendre\n"),
        "{repris}"
    );

    // #2 le temps de la liste dans « Analyse », où seul Kabiri range un ticket.
    let fichier = texte(&projet);
    let avec_analyse: String = fichier
        .lines()
        .map(|l| {
            if l.starts_with("    {\"id\":2,") {
                l.replace("\"à-trier\"", "\"analyse\"") + "\n"
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    fs::write(projet.memoire(FICHIER_KANBAN), avec_analyse).expect("kanban");
    let liste = reussie(projet.kanban(&["liste"], ""));
    fs::write(projet.memoire(FICHIER_KANBAN), fichier).expect("kanban");
    assert_eq!(
        liste,
        "DÉVELOPPEMENT: #3 Mon titre\nANALYSE: #2 Tri\nPRÊT: #4 Livraison minor local\n\
         PRÊT: #5 Revue : ce qui n'est pas livré\n\
         À TRIER: #1 L'export \"csv\" ; $HOME `id`\nFAITS: 0\n"
    );

    // Un travail non commité : le ticket n'est pas fait.
    fs::write(projet.dossier.join("sale"), "z").expect("fichier");
    assert_eq!(
        refusee(projet.kanban(&["fait", "3"], "")),
        "ERREUR: le code a des modifications non commitées : le ticket #3 n'est pas fait\n"
    );
    fs::remove_file(projet.dossier.join("sale")).expect("fichier");
    assert_eq!(
        reussie(projet.kanban(&["fait", "3"], "")),
        "TICKET: #3 · fait\n"
    );
    let fait = ticket(&projet, 3);
    assert_eq!(fait["statut"], "fait");
    assert!(fait["fini"].is_string());
    assert_eq!(suivi(&projet)["statut"], "terminé");

    reussie(projet.kanban(&["soumettre", "audit"], ""));
    reussie(projet.kanban(&["prendre", "6"], ""));
    assert_eq!(lance(&projet), (json!("security"), json!("dépôt entier")));
    assert_eq!(
        reussie(projet.kanban(&["bloqué", "6", "test rouge"], "")),
        "TICKET: #6 · à-trier · bloqué : test rouge\n"
    );
    let bloque = ticket(&projet, 6);
    assert_eq!(
        (
            &bloque["statut"],
            &bloque["cause"],
            &bloque["pris"],
            &bloque["commande"]
        ),
        (
            &json!("à-trier"),
            &json!("test rouge"),
            &Value::Null,
            &Value::Null
        )
    );
    assert!(bloque["bloque"].is_string());
    let liste = reussie(projet.kanban(&["liste"], ""));
    assert!(
        liste.contains(
            "À TRIER: #6 Audit de sécurité : tout le projet · bloqué : test rouge\nÀ TRIER: #1 "
        ),
        "en tête : {liste}"
    );
    assert!(liste.ends_with("FAITS: 1\n"), "{liste}");

    let livraison = reussie(projet.kanban(&["prochain"], ""));
    assert_eq!(
        livraison,
        "TICKET: #4 · livraison · prêt\nARGUMENTS: minor local\n\
         À CONFIRMER: #6 est bloqué (test rouge) et ne partira pas : Audit de sécurité : tout le projet\n\
         RESTE: 1 dans « Prêt »\n"
    );
    let pris = reussie(projet.kanban(&["prendre", "4"], ""));
    assert!(
        pris.starts_with("TICKET: #4 · livraison · en cours\n"),
        "{pris}"
    );
    assert_eq!(lance(&projet), (json!("release"), json!("minor local")));
    reussie(projet.kanban(&["fait", "4"], ""));
    // Du travail depuis v0.1.0 : « non-livré » se résout au lancement de la revue.
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", "suite"],
    );
    reussie(projet.kanban(&["prendre", "5"], ""));
    assert_eq!(lance(&projet), (json!("review"), json!("v0.1.0..HEAD")));
    assert_eq!(
        refusee(projet.kanban(&["fait", "5"], "")),
        "ERREUR: le ticket #5 n'a pas de rapport : « kanban.sh rapport <chemin> » d'abord\n"
    );

    fs::write(projet.memoire(FICHIER_KANBAN), "{").expect("fichier abîmé");
    assert_eq!(
        refusee(projet.kanban(&["ajouter", "x"], "")),
        "ERREUR: .kabiri/factory/suivis/kanban.json est illisible : corrige-le ou restaure-le, \
         rien n'a été écrit\n"
    );
    assert_eq!(texte(&projet), "{");

    let ailleurs = Projet::nouveau();
    assert_eq!(
        refusee(ailleurs.kanban(&["soumettre", "prêt"], "x")),
        "ERREUR: pas de .kabiri/ ici : lance depuis la racine du projet\n"
    );
    assert!(!ailleurs.memoire("").exists(), "rien de créé");
}

#[test]
fn REQ012_AC4_page_et_sessions_ensemble_aucun_ticket_perdu() {
    let projet = projet();
    let _kabiri = projet.lancer(&[]);

    std::thread::scope(|fils| {
        for i in 0..6 {
            let projet = &projet;
            fils.spawn(move || reussie(projet.kanban(&["ajouter", &format!("session {i}")], "")));
            fils.spawn(move || {
                let corps = json!({"action": "creer", "texte": format!("page {i}")});
                assert_eq!(page(projet, &corps.to_string()).0, 200);
            });
        }
    });

    let kanban = kanban(&projet);
    let tickets = kanban["tickets"].as_array().expect("tickets");
    let mut textes: Vec<&str> = tickets.iter().filter_map(|t| t["texte"].as_str()).collect();
    textes.sort_unstable();
    let attendus: Vec<String> = ["page", "session"]
        .iter()
        .flat_map(|qui| (0..6).map(move |i| format!("{qui} {i}")))
        .collect();
    assert_eq!(textes, attendus);
    let mut numeros: Vec<u64> = tickets.iter().filter_map(|t| t["id"].as_u64()).collect();
    numeros.sort_unstable();
    assert_eq!(numeros, (1..=12).collect::<Vec<u64>>());
    assert_eq!(kanban["suivant"], 13);
}

#[test]
fn REQ030_AC14_l_erreur_du_perimetre_est_notee_dans_le_suivi_en_cours() {
    let projet = Projet::nouveau();
    let erreurs = || {
        let suivi = suivi(&projet);
        let messages = suivi["messages"].as_array().expect("messages").clone();
        let du_perimetre: Vec<&Value> = messages
            .iter()
            .filter(|m| m["source"] == "perimetre-review")
            .collect();
        for message in &du_perimetre {
            assert_eq!(message["niveau"], "erreur");
            let texte = message["texte"].as_str().expect("texte");
            assert!(texte.contains("pas de .kabiri/factory/plan.md"), "{texte}");
        }
        du_perimetre.len()
    };
    suivi_sh(&projet, &["début", "improve"], None);
    // Sans plan, le périmètre « non-livré » d'une revue ne se résout pas.
    reussie(projet.kanban(&["soumettre", "revue"], ""));
    let faux = ("KABIRI_PROGRAMME", "/nulle/part/kabiri");

    // Par `kabiri kanban`.
    refusee(projet.kanban_avec(&[faux], &["prendre", "1"], ""));
    assert_eq!(erreurs(), 1);

    // Par le traitement de « Prêt », une fois la commande close.
    suivi_sh(&projet, &["fin", "terminé"], None);
    let claude = projet.cache.join("claude");
    let _kabiri = projet.lancer_avec(&[
        faux,
        ("KABIRI_DELAI", "0"),
        ("CLAUDE_CONFIG_DIR", claude.to_str().expect("chemin")),
        ("GIT_CEILING_DIRECTORIES", env!("CARGO_MANIFEST_DIR")),
    ]);
    attendre_que("revue écartée", || {
        ticket(&projet, 1)["statut"] == "à-trier"
    });
    assert_eq!(erreurs(), 2);
}

#[test]
fn REQ013_AC3_kanban_fait_depuis_la_copie_attend_le_retour() {
    let projet = depot::projet();
    ecrire(&projet, ".kabiri/factory/plan.md", "Produit: demo\n");
    reussie(projet.kanban(&["soumettre", "prêt"], "trier"));
    let copie = depot::copie(&projet);
    drop(copie.occuper(1, true, None).expect("préparation"));
    let code = copie.code();
    let principal = projet.dossier.to_str().expect("chemin");
    let etat = depot::etat(&projet);
    let reglages = [
        ("KABIRI_PROJET", principal),
        ("XDG_STATE_HOME", etat.to_str().expect("chemin")),
    ];
    let dans_la_copie = |args: &[&str]| {
        let mut commande = projet.interne(&[KABIRI, "kanban"], &reglages, args);
        commande.current_dir(&code).output().expect("kabiri")
    };
    let suivi_de = |racine: &Path| {
        fs::read_to_string(racine.join(".kabiri/factory/suivis/suivi.json")).unwrap_or_default()
    };

    reussie(dans_la_copie(&["prendre", "1"]));
    assert_eq!(ticket(&projet, 1)["statut"], "en-cours");
    assert_eq!(ticket(&projet, 1)["travail"], "en-cours");
    assert!(suivi_de(&code).contains("improve"));
    assert_eq!(suivi_de(&projet.dossier), "");

    depot::poser(code.join("neuf.rs"), "neuf");
    let refus = refusee(dans_la_copie(&["fait", "1"]));
    assert!(refus.contains("non commitées"), "{refus}");
    depot::sortie(&code, &["add", "neuf.rs"]);
    depot::committer_en_session(&code, "neuf");

    assert_eq!(
        reussie(dans_la_copie(&["fait", "1"])),
        "TICKET: #1 · fait\n"
    );
    let fini = ticket(&projet, 1);
    assert_eq!(
        (&fini["statut"], &fini["travail"], &fini["fini"]),
        (&json!("en-cours"), &json!("fini"), &Value::Null)
    );
    assert!(suivi_de(&code).contains("terminé"));
    assert!(!code.join(".kabiri/factory/suivis/kanban.json").exists());
}

/// Deux demandes dans « À trier », la première avec un travail mis de côté dans sa branche, ses
/// fichiers et sa mémoire, la seconde dans la copie.
fn avec_des_travaux_gardes() -> Projet {
    let projet = depot::projet();
    ecrire(&projet, ".kabiri/factory/plan.md", "Produit: demo\n");
    retenir_le_traitement(&projet);
    for demande in ["trier", "filtrer"] {
        reussie(projet.kanban(&["soumettre", "prêt"], demande));
    }
    let copie = copie_du_serveur(&projet);
    drop(copie.occuper(1, true, None).expect("préparation"));
    depot::poser(copie.code().join("entame.rs"), "du ticket 1");
    drop(copie.occuper(2, true, None).expect("préparation"));
    for id in [1, 2] {
        noter_le_travail(&projet, id, Statut::ATrier, Some(EtatTravail::Garde));
    }
    projet
}

/// La branche, la référence et le dossier de travail du ticket qui restent.
fn restes(projet: &Projet, id: u64) -> (bool, bool, bool) {
    let refs = depot::references(projet);
    let est_la = |nom: String| refs.lines().any(|ligne| ligne == nom);
    let code = copie_du_serveur(projet).code();
    (
        est_la(format!("refs/heads/kabiri/ticket-{id}")),
        est_la(format!("refs/kabiri/travail/{id}")),
        code.with_file_name(format!("tickets/{id}")).exists(),
    )
}

const REPARTIR: &str =
    r#"{"action":"repartir","id":1,"titre":"Neuf","texte":"autre demande","depend_de":[2]}"#;

#[test]
fn REQ088_AC4_repartir_de_zero_enregistre_la_saisie_et_efface_le_travail() {
    let projet = avec_des_travaux_gardes();
    let _kabiri = projet.lancer(&[]);
    assert_eq!(restes(&projet, 1), (true, true, true));

    let (statut, reponse) = page(&projet, REPARTIR);

    assert_eq!((statut, &reponse["ticket"]), (200, &json!(1)), "{reponse}");
    assert_eq!(reponse["kanban"], kanban(&projet));
    let refait = ticket(&projet, 1);
    assert_eq!(
        (&refait["statut"], &refait["titre"], &refait["texte"]),
        (&json!("prêt"), &json!("Neuf"), &json!("autre demande"))
    );
    assert_eq!(refait["depend_de"], json!([2]));
    assert_eq!(refait.get("travail"), None);
    assert_eq!(refait.get("analyse"), None);
    assert_eq!(restes(&projet, 1), (false, false, false));
    // Le travail d'un autre ticket reste.
    assert_eq!(ticket(&projet, 2)["travail"], "gardé");
    assert!(restes(&projet, 2).0);
    // Refait comme un ticket neuf, depuis le projet à jour.
    ecrire(&projet, "avance.rs", "la branche avance");
    depot::commiter(&projet, "avance");
    let copie = copie_du_serveur(&projet);
    drop(copie.occuper(1, true, None).expect("préparation"));
    assert!(!copie.code().join("entame.rs").exists());
    assert!(copie.code().join("avance.rs").exists());
}

#[test]
fn REQ088_AC4_AC13_repartir_refuse_ne_change_rien() {
    let projet = avec_des_travaux_gardes();
    let _kabiri = projet.lancer(&[]);
    let refus = |corps: &str, message: &str| {
        let avant = texte(&projet);
        assert_eq!(page(&projet, corps), (400, json!({"erreur": message})));
        assert_eq!(texte(&projet), avant);
        assert_eq!(restes(&projet, 1), (true, true, true));
    };

    // Une saisie refusée n'enregistre ni n'efface rien.
    refus(
        r#"{"action":"repartir","id":1,"titre":"Neuf","texte":" "}"#,
        "écris ta demande avant de créer le ticket",
    );
    noter_le_travail(&projet, 1, Statut::Pret, Some(EtatTravail::Garde));
    refus(
        REPARTIR,
        "Le ticket #1 n'est plus dans « À trier » : rien n'a changé. Ferme ce panneau pour voir \
         où il en est.",
    );
    noter_le_travail(&projet, 1, Statut::ATrier, None);
    refus(
        REPARTIR,
        "Le ticket #1 n'a plus de travail gardé : rien n'a changé. Clique sur « Mettre dans \
         Prêt » pour le développer.",
    );
}

#[test]
fn REQ088_AC7_supprimer_le_ticket_supprime_sa_branche_et_son_travail() {
    let projet = avec_des_travaux_gardes();
    let _kabiri = projet.lancer(&[]);

    let (statut, reponse) = page(&projet, r#"{"action":"supprimer","id":1}"#);

    assert_eq!(statut, 200, "{reponse}");
    assert_eq!(restes(&projet, 1), (false, false, false));
    assert!(restes(&projet, 2).0, "le travail d'un autre ticket reste");
}

#[test]
fn REQ088_AC7_un_nettoyage_impossible_ne_fait_pas_echouer_la_suppression() {
    let projet = avec_des_travaux_gardes();
    let _kabiri = projet.lancer(&[]);
    // Git refuse d'effacer une branche extraite ailleurs.
    let ailleurs = projet.dossier.with_file_name("ailleurs");
    let ailleurs = ailleurs.to_str().expect("chemin");
    git(
        &projet,
        &["worktree", "add", "--quiet", ailleurs, "kabiri/ticket-1"],
    );

    let (statut, reponse) = page(&projet, r#"{"action":"supprimer","id":1}"#);

    assert_eq!(statut, 200, "{reponse}");
    let restants = kanban(&projet)["tickets"].as_array().map(Vec::len);
    assert_eq!(restants, Some(1));
    assert!(restes(&projet, 1).0);
    // Refait à la suppression suivante.
    git(&projet, &["worktree", "remove", "--force", ailleurs]);
    assert_eq!(page(&projet, r#"{"action":"supprimer","id":2}"#).0, 200);
    assert_eq!(restes(&projet, 1), (false, false, false));
}
