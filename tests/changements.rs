// Les noms des tests citent l'exigence et le critère d'acceptation qu'ils prouvent.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::json;

use commun::depot::{self, copie_du_serveur, noter_le_travail, poser, retenir_le_traitement};
use kabiri::tickets::{EtatTravail, Statut};

use commun::{
    Connexion, Projet, Relais, attendre_que, changer_le_reseau, connecter, donnees, ecrire, git,
    poster, pret, projet, reussie, revue, session, suivi_sh,
};

/// Millisecondes entre deux comparaisons, à la place d'une seconde.
const PERIODE: &str = "50";
/// Assez de comparaisons à cette période pour que tout changement fait soit annoncé.
const SILENCE: Duration = Duration::from_millis(150);
/// Ce que Kabiri laisse à un changement pour paraître.
const DELAI: Duration = Duration::from_secs(2);

fn lancer(projet: &Projet, reglages: &[(&str, &str)]) -> commun::Kabiri {
    let claude = projet.cache.join("claude");
    let mut tous = vec![
        ("CLAUDE_CONFIG_DIR", claude.to_str().expect("chemin")),
        ("GIT_CEILING_DIRECTORIES", env!("CARGO_MANIFEST_DIR")),
    ];
    tous.extend(reglages);
    projet.lancer_avec(&tous)
}

#[test]
fn REQ032_AC1_un_ticket_modifie_par_kanban_est_annonce_en_moins_de_2_secondes() {
    let projet = projet();
    let mut kabiri = lancer(&projet, &[]);
    // Le budget lu au lancement ne sera plus un changement.
    attendre_que("budget lu", || {
        donnees(&projet, "budget")["etat"] != "lecture"
    });
    let mut page = Connexion::suivre(&projet, &projet.cookie());

    let debut = Instant::now();
    reussie(projet.kanban(&["ajouter", "titre secret"], ""));
    assert!(page.message(DELAI), "ticket ajouté : {}", page.recu());
    assert!(debut.elapsed() < DELAI, "{:?}", debut.elapsed());
    // Aucune donnée du projet dans le flux.
    assert!(!page.recu().contains("secret"), "{}", page.recu());
    // Le flux encore ouvert ne retient pas l'arrêt.
    assert_eq!(kabiri.arreter_par("INT"), Some(0));
}

#[test]
fn REQ032_AC1_question_pause_suivi_rapport_budget_specs_et_fichiers_sont_annonces() {
    let projet = projet();
    git(&projet, &["init", "--quiet"]);
    let budget = projet.cache.join("budget");
    fs::create_dir_all(&budget).expect("budget");
    // Un rapport écrit alors qu'aucune page n'est ouverte : la surveillance est au repos.
    revue(&projet, "avant.md", "conforme", &[], &[]);
    let _kabiri = lancer(
        &projet,
        &[
            ("KABIRI_SURVEILLANCE", PERIODE),
            ("KABIRI_DELAI", "0"),
            ("KABIRI_PERIODE_BUDGET", PERIODE),
            ("FAUX_CLAUDE_BUDGET", budget.to_str().expect("chemin")),
        ],
    );
    let publies = projet.memoire("factory/suivis/revues.json");
    sleep(Duration::from_millis(300));
    assert!(!publies.exists(), "surveillance sans page ouverte");
    let mut page = Connexion::suivre(&projet, &projet.cookie());
    attendre_que("rapports publiés", || publies.exists());
    let annonce = |page: &mut Connexion, quoi: &str| {
        assert!(page.message(DELAI), "{quoi} : {}", page.recu());
        page.calme(SILENCE);
    };
    page.calme(SILENCE);

    let reponse = json!({"is_error": false, "result": "Current session: 40% used\n"});
    fs::write(budget.join("budget"), reponse.to_string()).expect("budget");
    annonce(&mut page, "budget");

    revue(&projet, "r.md", "conforme", &[], &[]);
    annonce(&mut page, "rapport");
    let texte = fs::read_to_string(&publies).expect("revues.json");
    assert!(texte.contains("r.md"), "{texte}");

    // Seul l'atelier le lit : aucun suivi ne change.
    ecrire(
        &projet,
        ".kabiri/specs/idee.md",
        "# Spec\nStatut: validée\n",
    );
    annonce(&mut page, "spécification");

    // Aucun fichier de `.kabiri/` ne change.
    ecrire(&projet, "brouillon.txt", "x");
    annonce(&mut page, "fichier non commité");
    fs::remove_file(projet.dossier.join("brouillon.txt")).expect("brouillon");
    fs::remove_file(projet.memoire("specs/idee.md")).expect("spec");
    page.calme(SILENCE);

    pret(&projet, json!({"texte": "trier"}));
    let appel = session(&projet, 1);
    page.calme(SILENCE);
    let mut relais = Relais::de_la_session(&appel);
    relais.appeler(
        1,
        "AskUserQuestion",
        json!({"questions": [{"question": "Quelle base ?", "options": []}]}),
    );
    annonce(&mut page, "question");

    appel.finir(r#"{"is_error": true, "result": "panne"}"#);
    attendre_que("pause", || {
        donnees(&projet, "traitement")["pauses"][0].is_object()
    });
    annonce(&mut page, "pause");

    suivi_sh(&projet, &["début", "build"], None);
    assert!(
        page.message(DELAI),
        "suivi écrit par un script : {}",
        page.recu()
    );
}

/// Une page peut lire l'état du milieu sans que la surveillance l'ait vu : elle doit relire.
#[test]
fn REQ032_AC1_un_choix_change_puis_remis_entre_deux_comparaisons_est_annonce() {
    let projet = projet();
    let fichiers = [
        (
            ".kabiri/reglages.json",
            r#"{"accepterRecommandations": true}"#,
            r#"{"accepterRecommandations": false}"#,
        ),
        (
            ".kabiri/modeles.json",
            r#"{"modeles": [{"nom": "Bug", "texte": "a"}]}"#,
            r#"{"modeles": []}"#,
        ),
    ];
    for (fichier, choix, _) in fichiers {
        ecrire(&projet, fichier, choix);
    }
    // Assez long pour que les deux écritures tiennent entre deux comparaisons.
    let _kabiri = lancer(&projet, &[("KABIRI_SURVEILLANCE", "300")]);
    attendre_que("budget lu", || {
        donnees(&projet, "budget")["etat"] != "lecture"
    });
    let mut page = Connexion::suivre(&projet, &projet.cookie());
    for (fichier, choix, autre) in fichiers {
        page.calme(Duration::from_millis(400));
        ecrire(&projet, fichier, autre);
        ecrire(&projet, fichier, choix);
        assert!(page.message(DELAI), "{fichier} : {}", page.recu());
    }
}

#[test]
fn REQ109_AC5_AC6_le_taux_change_puis_efface_est_annonce_aux_pages_ouvertes() {
    let projet = projet();
    let _kabiri = lancer(&projet, &[("KABIRI_SURVEILLANCE", PERIODE)]);
    attendre_que("budget lu", || {
        donnees(&projet, "budget")["etat"] != "lecture"
    });
    let mut page = Connexion::suivre(&projet, &projet.cookie());
    page.calme(SILENCE);
    let enregistrer = |corps: &str| poster(&projet, "/api/reglages", corps).0;

    assert_eq!(enregistrer(r#"{"taux": 0.92}"#), 200);
    assert!(page.message(DELAI), "taux choisi : {}", page.recu());
    assert_eq!(donnees(&projet, "reglages")["taux"]["valeur"], 0.92);
    page.calme(SILENCE);

    // « Revenir au taux de Kabiri » : le choix et sa date s'effacent.
    assert_eq!(enregistrer(r#"{"taux": null}"#), 200);
    assert!(page.message(DELAI), "taux effacé : {}", page.recu());
    let lues = donnees(&projet, "reglages");
    assert_eq!(lues["etat"], "lu");
    assert_eq!(lues.get("taux"), None);
    let fichier = fs::read_to_string(projet.dossier.join(".kabiri/reglages.json"));
    assert!(!fichier.expect("reglages.json").contains("taux"));
}

#[test]
fn REQ032_AC2_sans_changement_seul_le_signe_de_vie_est_envoye() {
    let projet = projet();
    let _kabiri = lancer(&projet, &[("KABIRI_SURVEILLANCE", PERIODE)]);
    let mut page = Connexion::suivre(&projet, &projet.cookie());
    // Le budget lu au lancement peut arriver après l'ouverture.
    page.calme(SILENCE);
    assert!(
        !page.message(Duration::from_millis(2000)),
        "{}",
        page.recu()
    );
    let recu = page.recu();
    assert!(recu.contains("event: vie\ndata: vie\n\n"), "{recu}");
    // Toutes les 2 secondes, pas plus souvent : une ou deux en moins de 4 secondes.
    assert!(recu.matches("event: vie").count() <= 2, "{recu}");
}

#[test]
fn REQ032_AC4_sans_cookie_refus_et_le_flux_se_ferme_quand_le_mot_de_passe_change() {
    let projet = projet();
    let _kabiri = lancer(&projet, &[("KABIRI_SURVEILLANCE", PERIODE)]);
    let sans = projet.requete("localhost", "/donnees/changements", &[]);
    assert_eq!(sans.statut, 401);
    assert_eq!(sans.corps, "Connexion requise.");

    let mut page = Connexion::suivre(&projet, &projet.cookie());
    page.calme(SILENCE);
    // Mot de passe fixé.
    changer_le_reseau(&projet, "courgette farcie");
    page.flux_ferme();

    // Changé, puis retiré.
    let changes = [
        ("courgette farcie", "poireau vinaigrette"),
        ("poireau vinaigrette", ""),
    ];
    for (actuel, nouveau) in changes {
        let cookie = connecter(&projet, actuel);
        let mut page = Connexion::suivre(&projet, &cookie);
        page.calme(SILENCE);
        changer_le_reseau(&projet, nouveau);
        page.flux_ferme();
        let entete = format!("Cookie: {cookie}");
        let refus = projet.requete("localhost", "/donnees/changements", &["-H", &entete]);
        assert_eq!(refus.statut, 401);
    }
}

/// Ce que la page reçoit à cette adresse de `/donnees/`.
fn recu(projet: &Projet, nom: &str) -> (u16, String) {
    let reponse = projet.requete_retenue(&format!("/donnees/{nom}"), &[]);
    (reponse.statut, reponse.corps)
}

/// Un projet dont le ticket #1 a sa copie, avec les mêmes suivis des deux côtés, marqués.
fn avec_une_copie() -> (Projet, std::path::PathBuf) {
    let projet = depot::projet();
    ecrire(&projet, ".kabiri/factory/plan.md", "Produit: demo\n");
    retenir_le_traitement(&projet);
    reussie(projet.kanban(&["soumettre", "prêt"], "trier"));
    let copie = copie_du_serveur(&projet);
    drop(copie.occuper(1, true, None).expect("préparation"));
    let code = copie.code().canonicalize().expect("copie");
    for (racine, qui) in [(&projet.dossier, "principal"), (&code, "copie")] {
        let suivis = racine.join(".kabiri/factory/suivis");
        poser(suivis.join("suivi.json"), &format!(r#"{{"qui":"{qui}"}}"#));
        poser(suivis.join("tests.js"), &format!("testsRecus('{qui}');"));
        poser(
            suivis.join("historique.js"),
            &format!("historique('{qui}');"),
        );
    }
    (projet, code)
}

#[test]
fn REQ090_AC1_le_suivi_et_les_tests_de_la_copie_sont_lus_et_annonces() {
    let (projet, code) = avec_une_copie();
    noter_le_travail(&projet, 1, Statut::EnCours, Some(EtatTravail::EnCours));
    let _kabiri = lancer(&projet, &[("KABIRI_SURVEILLANCE", PERIODE)]);

    let suivi = (200, r#"{"qui":"copie"}"#.to_string());
    assert_eq!(recu(&projet, "suivi.json"), suivi);
    let tests = (200, "testsRecus('copie');".to_string());
    assert_eq!(recu(&projet, "tests.js"), tests);
    assert_eq!(
        donnees(&projet, "projet")["copies"],
        json!({"1": code.to_str().expect("chemin")})
    );
    assert_eq!(
        donnees(&projet, "suivis"),
        json!({"1": {"suivi": {"qui": "copie"}, "attend_tests": null}})
    );

    attendre_que("budget lu", || {
        donnees(&projet, "budget")["etat"] != "lecture"
    });
    let mut page = Connexion::suivre(&projet, &projet.cookie());
    page.calme(SILENCE);
    for fichier in ["suivi.json", "tests.js"] {
        let chemin = code.join(".kabiri/factory/suivis").join(fichier);
        poser(chemin, "{\"qui\":\"la copie, plus tard\"}");
        assert!(page.message(DELAI), "{fichier} : {}", page.recu());
        page.calme(SILENCE);
    }
}

#[test]
fn REQ090_AC2_fini_bloque_ou_arrete_la_page_relit_le_principal() {
    let (projet, code) = avec_une_copie();
    noter_le_travail(&projet, 1, Statut::EnCours, Some(EtatTravail::Fini));
    revue(&projet, "r.md", "conforme", &[], &[]);
    poser(
        code.join(".kabiri/reglages.json"),
        r#"{"accepterRecommandations": true}"#,
    );
    let _kabiri = lancer(&projet, &[("KABIRI_SURVEILLANCE", PERIODE)]);
    let principal = (200, r#"{"qui":"principal"}"#.to_string());
    let de_la_copie = (200, r#"{"qui":"copie"}"#.to_string());

    // Pendant le développement, le reste vient déjà du dossier principal.
    assert_eq!(recu(&projet, "suivi.json"), de_la_copie);
    let historique = (200, "historique('principal');".to_string());
    assert_eq!(recu(&projet, "historique.js"), historique);
    let kanban = fs::read_to_string(projet.memoire("factory/suivis/kanban.json")).expect("kanban");
    assert_eq!(recu(&projet, "kanban.json"), (200, kanban));
    let revues = recu(&projet, "revues.json");
    assert!(revues.1.contains("r.md"), "{revues:?}");
    assert_eq!(
        donnees(&projet, "reglages")["accepterRecommandations"],
        false
    );

    // Fini, bloqué ou arrêté, puis développé dans le dossier principal.
    for (statut, travail) in [
        (Statut::Fait, None),
        (Statut::ATrier, Some(EtatTravail::Garde)),
        (Statut::ATrier, Some(EtatTravail::Fini)),
        (Statut::EnCours, None),
    ] {
        noter_le_travail(&projet, 1, statut, travail);
        assert_eq!(recu(&projet, "suivi.json"), principal);
        let tests = (200, "testsRecus('principal');".to_string());
        assert_eq!(recu(&projet, "tests.js"), tests);
    }

    // Deux tickets en développement : aucune copie n'est « la » sienne.
    noter_le_travail(&projet, 1, Statut::EnCours, Some(EtatTravail::EnCours));
    assert_eq!(recu(&projet, "suivi.json"), de_la_copie);
    depot::en_developpement(&projet, 2);
    assert_eq!(recu(&projet, "suivi.json"), principal);
    noter_le_travail(&projet, 2, Statut::ATrier, None);

    // La copie effacée à la main : rien à lire, sans erreur.
    noter_le_travail(&projet, 1, Statut::EnCours, Some(EtatTravail::EnCours));
    fs::remove_dir_all(&code).expect("copie effacée");
    for nom in ["suivi.json", "tests.js"] {
        assert_eq!(recu(&projet, nom), (204, String::new()), "{nom}");
    }
    assert_eq!(donnees(&projet, "projet")["copies"], json!({}));
    let vide = json!({"1": {"suivi": null, "attend_tests": null}});
    assert_eq!(donnees(&projet, "suivis"), vide);
}

/// Comme `avec_une_copie`, puis une demande #2 dans le second emplacement, les deux en
/// développement.
fn avec_deux_copies() -> (Projet, [std::path::PathBuf; 2]) {
    let (projet, une) = avec_une_copie();
    noter_le_travail(&projet, 1, Statut::EnCours, Some(EtatTravail::EnCours));
    depot::en_developpement(&projet, 2);
    let (seconde, _verrou) = copie_du_serveur(&projet)
        .reserver(2, true, None)
        .expect("seconde copie");
    let deux = seconde.code().canonicalize().expect("copie");
    assert_ne!(une, deux);
    let suivis = deux.join(".kabiri/factory/suivis");
    poser(suivis.join("suivi.json"), r#"{"qui":"seconde"}"#);
    (projet, [une, deux])
}

/// Ce que `suivis.json` doit donner des deux tickets : leur suivi et qui ils attendent.
fn les_deux(un: (&str, Option<u64>), deux: (&str, Option<u64>)) -> serde_json::Value {
    let ticket =
        |(qui, attend): (&str, Option<u64>)| json!({"suivi": {"qui": qui}, "attend_tests": attend});
    json!({"1": ticket(un), "2": ticket(deux)})
}

#[test]
fn REQ101_AC6_REQ090_AC1_les_deux_copies_sont_lues_et_annoncees() {
    let (projet, codes) = avec_deux_copies();
    let _kabiri = lancer(&projet, &[("KABIRI_SURVEILLANCE", PERIODE)]);

    let attendus = les_deux(("copie", None), ("seconde", None));
    assert_eq!(donnees(&projet, "suivis"), attendus);
    let dossiers = json!({"1": codes[0].to_str(), "2": codes[1].to_str()});
    assert_eq!(donnees(&projet, "projet")["copies"], dossiers);
    // Deux tickets : `suivi.json` est celui du dossier principal.
    let principal = (200, r#"{"qui":"principal"}"#.to_string());
    assert_eq!(recu(&projet, "suivi.json"), principal);

    attendre_que("budget lu", || {
        donnees(&projet, "budget")["etat"] != "lecture"
    });
    let mut page = Connexion::suivre(&projet, &projet.cookie());
    page.calme(SILENCE);
    for code in &codes {
        for fichier in ["suivi.json", "tests.js"] {
            let chemin = code.join(".kabiri/factory/suivis").join(fichier);
            poser(chemin, "{\"qui\":\"plus tard\"}");
            assert!(page.message(DELAI), "{fichier} : {}", page.recu());
            page.calme(SILENCE);
        }
    }
    let attendus = les_deux(("plus tard", None), ("plus tard", None));
    assert_eq!(donnees(&projet, "suivis"), attendus);
}

#[test]
fn REQ090_AC2_un_des_deux_tickets_fini_l_autre_ne_change_pas() {
    let (projet, codes) = avec_deux_copies();
    let _kabiri = lancer(&projet, &[]);
    noter_le_travail(&projet, 2, Statut::ATrier, Some(EtatTravail::Garde));

    let seul = json!({"1": {"suivi": {"qui": "copie"}, "attend_tests": null}});
    assert_eq!(donnees(&projet, "suivis"), seul);
    let de_la_copie = (200, r#"{"qui":"copie"}"#.to_string());
    assert_eq!(recu(&projet, "suivi.json"), de_la_copie);
    // Le suivi final de l'autre, reporté dans le projet, s'y lit quand même (AC-101-11).
    let principal = (200, r#"{"qui":"principal"}"#.to_string());
    assert_eq!(recu(&projet, "suivi-projet.json"), principal);
    let reporte = projet.dossier.join(".kabiri/factory/suivis/suivi.json");
    fs::remove_file(reporte).expect("suivi du projet");
    assert_eq!(recu(&projet, "suivi-projet.json"), (204, String::new()));
    // Son travail gardé se rouvre toujours depuis son dernier emplacement.
    let dossiers = json!({"1": codes[0].to_str(), "2": codes[1].to_str()});
    assert_eq!(donnees(&projet, "projet")["copies"], dossiers);
}

#[test]
fn REQ098_AC8_le_suivi_dit_qui_attend_la_fin_des_tests_de_l_autre() {
    let (projet, codes) = avec_deux_copies();
    let _kabiri = lancer(&projet, &[("KABIRI_SURVEILLANCE", PERIODE)]);
    attendre_que("budget lu", || {
        donnees(&projet, "budget")["etat"] != "lecture"
    });
    let mut page = Connexion::suivre(&projet, &projet.cookie());
    page.calme(SILENCE);
    let libres = les_deux(("copie", None), ("seconde", None));
    let marque = |code: &std::path::Path| code.join(".kabiri/factory/.tests.attente");

    for (rang, attendus) in [
        les_deux(("copie", Some(2)), ("seconde", None)),
        les_deux(("copie", None), ("seconde", Some(1))),
    ]
    .into_iter()
    .enumerate()
    {
        let mut attente = Command::new("sleep").arg("30").spawn().expect("sleep");
        poser(marque(&codes[rang]), &format!("{}\n", attente.id()));
        assert!(page.message(DELAI), "attente : {}", page.recu());
        page.calme(SILENCE);
        assert_eq!(donnees(&projet, "suivis"), attendus);

        // Le processus mort, sa marque ne compte plus, même restée là.
        attente.kill().expect("arrêt");
        attente.wait().expect("fin");
        assert!(page.message(DELAI), "fin : {}", page.recu());
        page.calme(SILENCE);
        assert_eq!(donnees(&projet, "suivis"), libres);
    }

    // La mention part avec la marque, dès que les tests commencent.
    poser(marque(&codes[0]), &format!("{}\n", std::process::id()));
    assert!(page.message(DELAI), "attente : {}", page.recu());
    page.calme(SILENCE);
    fs::remove_file(marque(&codes[0])).expect("marque");
    assert!(page.message(DELAI), "tour pris : {}", page.recu());
    assert_eq!(donnees(&projet, "suivis"), libres);

    // Une marque illisible ne compte pas.
    for illisible in ["", "0", "-1", "abc"] {
        poser(marque(&codes[0]), illisible);
        assert_eq!(donnees(&projet, "suivis"), libres, "{illisible:?}");
    }
}
