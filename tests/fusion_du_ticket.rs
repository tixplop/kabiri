//! Un ticket fini dont le projet a avancé, fusionné puis ramené à travers Kabiri, sur un vrai
//! dépôt dont les commandes d'installation, de test et de lint sont de petits scripts.
#![allow(non_snake_case)]

mod commun;

use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use commun::depot::{
    commiter, commiter_en_copie, completer, copie_du_serveur, lu, noter_le_travail, poser,
    projet_a_fusionner, references, sortie, tete,
};
use commun::{
    Appel, Projet, RETOUR_LOINTAIN, REUSSIE, Relais, accepter_les_recommandations, agir, alertes,
    attendre_la_fin, attendre_que, attendre_statut, avec_une_commande, courant, dans_la_session,
    demande, donnees, ecrire, ecrire_fin_de_tour, ecrire_limite, kanban, kanban_sh, lancer,
    lancer_et, lancer_surveille, lever_la_pause, pas_de_session, pause, remettre_dans_pret,
    reussie, script, session, ticket, transcrire, verdict, vit,
};
use kabiri::tickets::{EtatTravail, Statut};

const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/factory/plugin/scripts");

fn temoin(projet: &Projet, nom: &str) -> PathBuf {
    projet.dossier.with_file_name(nom)
}

fn poser_le_temoin(projet: &Projet, nom: &str) {
    fs::write(temoin(projet, nom), "").expect("témoin");
}

fn retirer_le_temoin(projet: &Projet, nom: &str) {
    fs::remove_file(temoin(projet, nom)).expect("témoin");
}

/// Ce que les scripts du projet ont fait, ligne par ligne.
fn journal(projet: &Projet) -> Vec<String> {
    let texte = fs::read_to_string(temoin(projet, "journal")).unwrap_or_default();
    texte.lines().map(String::from).collect()
}

/// Les premiers mots du journal : quels scripts ont tourné, dans l'ordre.
fn scripts_lances(projet: &Projet) -> Vec<String> {
    let premiers = |ligne: &String| ligne.split(' ').next().unwrap_or_default().to_string();
    journal(projet).iter().map(premiers).collect()
}

/// Attend la suite retenue de rang `rang`, et rend son processus.
fn suite_retenue(projet: &Projet, rang: usize) -> String {
    attendre_que(&format!("suite {rang}"), || {
        let tests = scripts_lances(projet);
        tests.iter().filter(|l| *l == "test").count() == rang && temoin(projet, "pid").exists()
    });
    let pid = lu(temoin(projet, "pid")).trim().to_string();
    retirer_le_temoin(projet, "pid");
    pid
}

/// Les parents de la dernière fusion, sous l'alignement de version : le ticket, puis le projet.
fn fusionnes(dossier: &Path) -> Vec<String> {
    let ligne = sortie(dossier, &["log", "-1", "--merges", "--format=%P"]);
    ligne.split_whitespace().map(String::from).collect()
}

/// Un commit de l'humain dans le projet ; rend le nouveau `master`.
fn avancer(projet: &Projet, nom: &str) -> String {
    ecrire(projet, nom, &format!("// {nom}\n"));
    commiter(projet, nom);
    tete(&projet.dossier, "master")
}

/// La session écrit ce fichier dans sa copie et le commite ; rend le commit.
fn coder(appel: &Appel, nom: &str) -> String {
    let code = courant(appel);
    poser(code.join(nom), &format!("// {nom}\n"));
    commiter_en_copie(&code, &format!("feat: {nom}"));
    tete(&code, "HEAD")
}

fn decider(dossier: &Path, id: &str) {
    completer(
        dossier.join(".kabiri/factory/decisions.md"),
        &format!("\n### {id} — choix\nchoix\n"),
    );
}

/// La session du rang `rang` sur une demande neuve.
fn nouvelle_demande(projet: &Projet, texte: &str, rang: usize) -> Appel {
    demande(projet, texte);
    session(projet, rang)
}

/// Attend le ticket revenu dans « À trier » sans être ramené, et rend sa cause.
fn attendre_blocage(projet: &Projet, id: u64) -> String {
    attendre_statut(projet, id, "à-trier");
    attendre_que("pause", || pause(projet)["genre"] == "retour");
    let bloque = ticket(projet, id);
    assert_eq!(bloque["travail"], "fini");
    bloque["cause"].as_str().expect("cause").to_string()
}

/// L'état et le détail de l'étape « Fusion » du suivi montré par la page.
fn etape(projet: &Projet) -> (String, String) {
    let suivi = donnees(projet, "suivi");
    let etapes = suivi["etapes"].as_array().expect("étapes");
    let rang = |id: &str| etapes.iter().position(|e| e["id"] == id);
    let fusion = rang("fusion").expect("étape fusion");
    assert!(rang("validation") < Some(fusion), "{suivi}");
    assert_eq!(etapes[fusion]["titre"], "Fusion");
    let champ = |nom: &str| etapes[fusion][nom].as_str().unwrap_or_default().to_string();
    (champ("statut"), champ("detail"))
}

fn attendre_etape(projet: &Projet, statut: &str, detail: &str) {
    attendre_que(&format!("étape {statut} : {detail}"), || {
        etape(projet) == (statut.to_string(), detail.to_string())
    });
}

#[test]
fn REQ091_AC2_AC3_AC6_REQ087_AC1_REQ095_AC1_AC3_le_projet_qui_a_avance_est_fusionne() {
    let projet = projet_a_fusionner();
    let mut kabiri = lancer(&projet, "0");
    let appel = nouvelle_demande(&projet, "tri", 1);
    let code = courant(&appel);
    let du_ticket = coder(&appel, "tri.rs");
    let plan = code.join(".kabiri/factory/plan.md");
    poser(
        plan.clone(),
        &lu(plan).replace("Produit: demo\n", "Produit: demo\nBump à livrer: minor\n"),
    );
    poser(code.join(".kabiri/factory/bump-du-ticket"), "minor\n");
    decider(&code, "DEC-002");
    let du_projet = avancer(&projet, "autre.rs");
    decider(&projet.dossier, "DEC-001");
    let plan = projet.memoire("factory/plan.md");
    poser(
        plan.clone(),
        &lu(plan).replace("Produit: demo\n", "Produit: demo\nBump à livrer: patch\n"),
    );
    let memoire = lu(projet.memoire("factory/decisions.md"));
    poser_le_temoin(&projet, "retenir");
    verdict(&appel, &["fait", "1"]);

    // La suite tourne : rien n'est arrivé, et aucune session n'est ouverte.
    suite_retenue(&projet, 1);
    attendre_etape(
        &projet,
        "en-cours",
        "Sans conflit · suite complète en cours",
    );
    assert_eq!(donnees(&projet, "suivi")["statut"], "en-cours");
    assert_eq!(donnees(&projet, "traitement")["sessions"], json!([]));
    assert_eq!(ticket(&projet, 1)["statut"], "en-cours");
    assert_eq!(tete(&projet.dossier, "master"), du_projet);
    assert_eq!(lu(projet.memoire("factory/decisions.md")), memoire);
    assert!(!projet.dossier.join("tri.rs").exists());
    pas_de_session(&projet, 2);
    poser_le_temoin(&projet, "lacher");
    attendre_statut(&projet, 1, "fait");

    let arrivee = tete(&projet.dossier, "master");
    let lances = scripts_lances(&projet);
    assert_eq!(lances, ["install", "test", "fin", "lint"]);
    // La suite a porté sur le commit arrivé, sans fichier modifié.
    assert_eq!(journal(&projet)[1], format!("test {arrivee} 0"));
    // Version alignée sur le plus fort, par son commit, après la fusion.
    assert!(lu(projet.dossier.join("package.json")).contains("\"version\": \"1.1.0\""));
    assert_eq!(fusionnes(&projet.dossier), [du_ticket, du_projet.clone()]);
    let dernier = sortie(&projet.dossier, &["log", "-1", "--format=%s"]);
    assert_eq!(dernier, "chore(version): v1.1.0");
    for nom in ["tri.rs", "autre.rs"] {
        assert!(projet.dossier.join(nom).exists(), "{nom}");
    }
    let decisions = lu(projet.memoire("factory/decisions.md"));
    assert!(decisions.contains("DEC-001") && decisions.contains("DEC-002"));
    assert_eq!(ticket(&projet, 1)["fusion"], json!({"conflits": []}));
    assert_eq!(etape(&projet), ("fait".into(), "Sans conflit".into()));
    assert_eq!(donnees(&projet, "suivi")["statut"], "terminé");
    attendre_que("branche effacée", || {
        !references(&projet).contains("kabiri/")
    });
    pas_de_session(&projet, 2);

    // Le projet inchangé : ni fusion, ni suite, et l'étape est ignorée.
    retirer_le_temoin(&projet, "retenir");
    let appel = nouvelle_demande(&projet, "filtre", 2);
    let filtre = coder(&appel, "filtre.rs");
    verdict(&appel, &["fait", "2"]);
    attendre_statut(&projet, 2, "fait");
    assert_eq!(tete(&projet.dossier, "master"), filtre);
    assert_eq!(scripts_lances(&projet), lances);
    assert_eq!(
        etape(&projet),
        ("ignorée".into(), "Le projet n'a pas changé".into())
    );
    assert_eq!(ticket(&projet, 2)["fusion"], Value::Null);

    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    let _kabiri = lancer(&projet, "0");
    assert_eq!(ticket(&projet, 1)["fusion"], json!({"conflits": []}));
    assert_eq!(ticket(&projet, 2)["fusion"], Value::Null);
}

#[test]
fn REQ091_AC4_le_projet_qui_change_pendant_la_suite_est_fusionne_de_nouveau() {
    let projet = projet_a_fusionner();
    let _kabiri = lancer(&projet, "0");
    let appel = nouvelle_demande(&projet, "tri", 1);
    coder(&appel, "tri.rs");
    avancer(&projet, "autre.rs");
    poser_le_temoin(&projet, "retenir");
    verdict(&appel, &["fait", "1"]);

    suite_retenue(&projet, 1);
    let encore = avancer(&projet, "encore.rs");
    poser_le_temoin(&projet, "lacher");
    suite_retenue(&projet, 2);
    // Rien n'est revenu entre les deux ; la mémoire change sans commit pendant la seconde.
    assert_eq!(tete(&projet.dossier, "master"), encore);
    decider(&projet.dossier, "DEC-009");
    poser_le_temoin(&projet, "lacher");
    attendre_statut(&projet, 1, "fait");

    let arrivee = tete(&projet.dossier, "master");
    assert_eq!(fusionnes(&projet.dossier).get(1), Some(&encore));
    let tests: Vec<String> = journal(&projet)
        .into_iter()
        .filter(|l| l.starts_with("test "))
        .collect();
    assert_eq!(tests.len(), 2, "{tests:?}");
    assert_eq!(tests[1], format!("test {arrivee} 0"));
    for nom in ["tri.rs", "autre.rs", "encore.rs"] {
        assert!(projet.dossier.join(nom).exists(), "{nom}");
    }
    assert!(lu(projet.memoire("factory/decisions.md")).contains("DEC-009"));
}

#[test]
fn REQ091_AC8_la_memoire_seule_est_reunie_sans_version_ni_suite() {
    let projet = projet_a_fusionner();
    let _kabiri = lancer(&projet, "0");
    let depart = tete(&projet.dossier, "master");

    // La mémoire du projet seule a changé, sans commit.
    let appel = nouvelle_demande(&projet, "tri", 1);
    let du_ticket = coder(&appel, "tri.rs");
    decider(&courant(&appel), "DEC-002");
    decider(&projet.dossier, "DEC-001");
    verdict(&appel, &["fait", "1"]);
    attendre_statut(&projet, 1, "fait");
    assert_eq!(tete(&projet.dossier, "master"), du_ticket);
    assert_ne!(du_ticket, depart);

    // Une demande sans commit, le projet ayant avancé.
    let appel = nouvelle_demande(&projet, "décider", 2);
    decider(&courant(&appel), "DEC-003");
    let du_projet = avancer(&projet, "autre.rs");
    verdict(&appel, &["fait", "2"]);
    attendre_statut(&projet, 2, "fait");
    assert_eq!(tete(&projet.dossier, "master"), du_projet);

    let decisions = lu(projet.memoire("factory/decisions.md"));
    for id in ["DEC-001", "DEC-002", "DEC-003"] {
        assert!(decisions.contains(id), "{decisions}");
    }
    assert_eq!(journal(&projet), Vec::<String>::new());
    assert!(lu(projet.dossier.join("package.json")).contains("\"version\": \"1.0.0\""));
    assert_eq!(etape(&projet), ("fait".into(), "Sans conflit".into()));
    for id in [1, 2] {
        assert_eq!(ticket(&projet, id)["fusion"], json!({"conflits": []}));
    }
}

#[test]
fn REQ091_AC9_REQ087_AC3_des_fichiers_non_commites_arretent_avant_la_suite_puis_au_retour() {
    let projet = projet_a_fusionner();
    let _kabiri = lancer(&projet, "0");
    let appel = nouvelle_demande(&projet, "tri", 1);
    coder(&appel, "tri.rs");
    let du_projet = avancer(&projet, "autre.rs");
    ecrire(&projet, "brouillon.txt", "x");
    verdict(&appel, &["fait", "1"]);
    let cause = "des fichiers du projet ne sont pas commités : brouillon.txt. Commite-les, ou mets-les de côté avec git stash -u, puis remets le ticket dans « Prêt ».";
    assert_eq!(attendre_blocage(&projet, 1), cause);
    assert_eq!(journal(&projet), Vec::<String>::new());

    // Repris à la fusion, sans session ; un fichier non commité pendant la suite bloque le retour.
    fs::remove_file(projet.dossier.join("brouillon.txt")).expect("retiré");
    poser_le_temoin(&projet, "retenir");
    remettre_dans_pret(&projet, 1);
    suite_retenue(&projet, 1);
    ecrire(&projet, "brouillon.txt", "x");
    poser_le_temoin(&projet, "lacher");
    assert_eq!(attendre_blocage(&projet, 1), cause);
    assert_eq!(tete(&projet.dossier, "master"), du_projet);
    assert!(!projet.dossier.join("tri.rs").exists());

    // La suite déjà verte sur ce commit suffit.
    fs::remove_file(projet.dossier.join("brouillon.txt")).expect("retiré");
    remettre_dans_pret(&projet, 1);
    attendre_statut(&projet, 1, "fait");
    assert!(projet.dossier.join("tri.rs").exists());
    assert_eq!(
        scripts_lances(&projet),
        ["install", "test", "fin", "lint", "install"]
    );
    pas_de_session(&projet, 2);
}

#[test]
fn REQ091_AC3_REQ093_AC4_sans_suite_ni_lint_verts_sur_le_commit_la_branche_n_avance_pas() {
    let projet = projet_a_fusionner();
    let _kabiri = lancer(&projet, "0");
    let appel = nouvelle_demande(&projet, "tri", 1);
    let code = courant(&appel);
    poser(code.join("main.rs"), "// ticket\n");
    coder(&appel, "tri.rs");
    ecrire(&projet, "main.rs", "// projet\n");
    commiter(&projet, "conflit");
    let conflit = tete(&projet.dossier, "master");
    let du_ticket = tete(&code, "HEAD");
    verdict(&appel, &["fait", "1"]);
    // La session se dit finie en laissant les marques : rien n'est commité.
    let resolution = session(&projet, 2);
    sortie(&code, &["add", "-A"]);
    verdict(&resolution, &["fait", "1"]);

    let echoue = |projet: &Projet, attendue: &str, du_projet: &str| {
        assert_eq!(attendre_blocage(projet, 1), attendue);
        assert_eq!(tete(&projet.dossier, "master"), du_projet);
        assert_eq!(
            etape(projet),
            ("échec".into(), "Pas encore dans le projet".into())
        );
        assert_eq!(donnees(projet, "suivi")["statut"], "échec");
    };
    echoue(
        &projet,
        "il reste un conflit après la fusion : main.rs. Remets le ticket dans « Prêt » pour réessayer.",
        &conflit,
    );
    assert_eq!(tete(&code, "HEAD"), du_ticket);
    // Le conflit levé, chaque échec l'un après l'autre.
    ecrire(&projet, "main.rs", "fn main() {}\n");
    commiter(&projet, "sans conflit");
    let du_projet = tete(&projet.dossier, "master");
    let mut rang = 2;
    for (temoin_d_echec, attendue) in [
        (
            "install-rouge",
            "la fusion avec le projet a échoué : réseau coupé. Remets le ticket dans « Prêt » pour réessayer.",
        ),
        (
            "rouge",
            "la suite complète échoue encore après la fusion et deux corrections. Remets le ticket dans « Prêt » : Kabiri essaiera encore, deux fois au plus.",
        ),
        (
            "lint-rouge",
            "le contrôle du code (lint) échoue encore après la fusion et deux corrections. Remets le ticket dans « Prêt » : Kabiri essaiera encore, deux fois au plus.",
        ),
        (
            "commite",
            "la fusion avec le projet a échoué : la suite complète a changé le commit de la copie. Remets le ticket dans « Prêt » pour réessayer.",
        ),
        (
            "modifie",
            "la fusion avec le projet a échoué : la suite complète a modifié la copie : main.rs. Remets le ticket dans « Prêt » pour réessayer.",
        ),
    ] {
        poser_le_temoin(&projet, temoin_d_echec);
        remettre_dans_pret(&projet, 1);
        attendre_statut(&projet, 1, "en-cours");
        // Rouge, deux sessions corrigent avant de renoncer.
        if ["rouge", "lint-rouge"].contains(&temoin_d_echec) {
            for _ in 0..2 {
                rang += 1;
                verdict(&session(&projet, rang), &["fait", "1"]);
            }
        }
        echoue(&projet, attendue, &du_projet);
        retirer_le_temoin(&projet, temoin_d_echec);
    }
    // Verte sur des fichiers modifiés, la suite ne vaut pas : elle et le lint tournent de nouveau.
    let avant = journal(&projet).len();
    remettre_dans_pret(&projet, 1);
    attendre_statut(&projet, 1, "fait");
    assert_eq!(
        scripts_lances(&projet)[avant..],
        ["install", "test", "fin", "lint"]
    );
    assert_eq!(lu(projet.dossier.join("tri.rs")), "// tri.rs\n");
    pas_de_session(&projet, 7);
}

/// Tient le verrou des tests de la copie, comme une suite restée en marche, tant que le fichier
/// rendu vit.
fn tenir_le_verrou_des_tests(projet: &Projet) -> File {
    let code = copie_du_serveur(projet).code();
    let verrou = File::create(code.join(".kabiri/factory/.tests.lock")).expect("verrou");
    verrou.lock().expect("verrou tenu");
    verrou
}

#[test]
fn REQ094_AC1_AC3_AC4_arreter_ou_tuer_pendant_la_suite_ne_touche_pas_au_projet() {
    let projet = projet_a_fusionner();
    let mut kabiri = lancer(&projet, "0");
    let appel = nouvelle_demande(&projet, "tri", 1);
    let du_ticket = coder(&appel, "tri.rs");
    let du_projet = avancer(&projet, "autre.rs");
    let memoire = lu(projet.memoire("factory/decisions.md"));
    poser_le_temoin(&projet, "retenir");
    verdict(&appel, &["fait", "1"]);

    // « Arrêter et remettre à trier » arrête la suite et ses enfants.
    let suite = suite_retenue(&projet, 1);
    agir(&projet, json!({"action": "arreter-le-ticket", "id": 1}));
    assert!(!vit(&suite), "{suite}");
    let arrete = ticket(&projet, 1);
    assert_eq!(
        (&arrete["statut"], &arrete["cause"], &arrete["travail"]),
        (
            &json!("à-trier"),
            &json!("arrêté à ta demande"),
            &json!("fini")
        )
    );
    assert_eq!(pause(&projet)["genre"], "demande");
    assert_eq!(
        etape(&projet),
        ("échec".into(), "Pas encore dans le projet".into())
    );
    assert_eq!(donnees(&projet, "suivi")["statut"], "arrêté");
    assert_eq!(tete(&projet.dossier, "master"), du_projet);
    assert_eq!(lu(projet.memoire("factory/decisions.md")), memoire);

    // Tué pendant la suite : au lancement, elle est arrêtée puis relancée, une seule fois.
    remettre_dans_pret(&projet, 1);
    let restee = suite_retenue(&projet, 2);
    kabiri.arreter_par("KILL");
    assert!(vit(&restee));
    assert_eq!(tete(&projet.dossier, "master"), du_projet);
    assert_eq!(lu(projet.memoire("factory/decisions.md")), memoire);
    let code = copie_du_serveur(&projet).code();
    assert!(code.join("tri.rs").exists());
    assert_eq!(fusionnes(&code).first(), Some(&du_ticket));
    let mut kabiri = lancer(&projet, "0");
    let relancee = suite_retenue(&projet, 3);
    assert!(!vit(&restee), "{restee}");
    assert!(vit(&relancee));
    poser_le_temoin(&projet, "lacher");
    attendre_statut(&projet, 1, "fait");
    let fins = scripts_lances(&projet)
        .iter()
        .filter(|l| *l == "fin")
        .count();
    assert_eq!(fins, 1, "{:?}", journal(&projet));
    pas_de_session(&projet, 2);
    retirer_le_temoin(&projet, "retenir");

    // Une autre suite tient le verrou : Kabiri attend, sans la dire rouge.
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    let _kabiri = lancer(&projet, "0");
    let appel = nouvelle_demande(&projet, "filtre", 2);
    coder(&appel, "filtre.rs");
    avancer(&projet, "encore.rs");
    let verrou = tenir_le_verrou_des_tests(&projet);
    let avant = journal(&projet).len();
    verdict(&appel, &["fait", "2"]);
    attendre_etape(
        &projet,
        "en-cours",
        "Sans conflit · suite complète en cours",
    );
    attendre_que("installation", || {
        scripts_lances(&projet)[avant..] == ["install"]
    });
    // Chaque lancement note sa marque : la troisième, après celles de l'installation et de la
    // suite, prouve que `suite.sh`, trouvant le verrou pris, a été relancée.
    let mut marques = HashSet::new();
    attendre_que("suite relancée", || {
        marques.extend(fs::read_to_string(projet.memoire("commande")).ok());
        marques.len() >= 3
    });
    assert_eq!(ticket(&projet, 2)["statut"], "en-cours");
    assert_eq!(scripts_lances(&projet)[avant..], ["install"]);
    drop(verrou);
    attendre_statut(&projet, 2, "fait");
}

#[test]
fn REQ094_AC1_AC2_une_fusion_ou_un_retour_coupes_reprennent_sans_redevelopper() {
    let projet = projet_a_fusionner();
    let mut kabiri = lancer(&projet, "0");
    let appel = nouvelle_demande(&projet, "tri", 1);
    coder(&appel, "tri.rs");
    decider(&courant(&appel), "DEC-002");
    avancer(&projet, "autre.rs");
    ecrire(&projet, "brouillon.txt", "x");
    verdict(&appel, &["fait", "1"]);
    attendre_blocage(&projet, 1);
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    fs::remove_file(projet.dossier.join("brouillon.txt")).expect("retiré");

    // Une fusion commencée puis abandonnée là, comme par un Kabiri tué avant son commit.
    let copie = copie_du_serveur(&projet);
    kabiri::fusion::reunir(&copie, &projet.dossier, 1, Path::new(SCRIPTS)).expect("réunion");
    noter_le_travail(&projet, 1, Statut::EnCours, Some(EtatTravail::Fini));
    let mut kabiri = lancer(&projet, "0");
    attendre_statut(&projet, 1, "fait");
    assert!(projet.dossier.join("tri.rs").exists() && projet.dossier.join("autre.rs").exists());
    assert!(lu(projet.memoire("factory/decisions.md")).contains("DEC-002"));
    pas_de_session(&projet, 2);

    // Tué pendant le retour qui suit la fusion.
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    let mut kabiri = lancer_et(&projet, "0", &[("KABIRI_ARRET_DU_RETOUR", "avance")]);
    let appel = nouvelle_demande(&projet, "filtre", 2);
    coder(&appel, "filtre.rs");
    decider(&courant(&appel), "DEC-003");
    avancer(&projet, "encore.rs");
    verdict(&appel, &["fait", "2"]);
    attendre_la_fin(&mut kabiri);
    assert!(!lu(projet.memoire("factory/decisions.md")).contains("DEC-003"));
    let avance = tete(&projet.dossier, "master");
    let mut kabiri = lancer(&projet, "0");
    attendre_statut(&projet, 2, "fait");
    assert_eq!(tete(&projet.dossier, "master"), avance);
    assert!(lu(projet.memoire("factory/decisions.md")).contains("DEC-003"));
    assert_eq!(ticket(&projet, 2)["fusion"], json!({"conflits": []}));
    pas_de_session(&projet, 3);

    // Coupé avant l'avance, le projet reçoit un commit : le traitement fusionne d'abord.
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    let mut kabiri = lancer_et(&projet, "0", &[("KABIRI_ARRET_DU_RETOUR", "note")]);
    let appel = nouvelle_demande(&projet, "export", 3);
    coder(&appel, "export.rs");
    verdict(&appel, &["fait", "3"]);
    attendre_la_fin(&mut kabiri);
    let du_projet = avancer(&projet, "tard.rs");
    let _kabiri = lancer(&projet, "0");
    attendre_statut(&projet, 3, "fait");
    assert!(projet.dossier.join("export.rs").exists());
    assert_eq!(fusionnes(&projet.dossier).get(1), Some(&du_projet));
    pas_de_session(&projet, 4);
}

#[test]
fn REQ088_AC3_REQ087_AC3_REQ095_AC4_un_ticket_repris_apres_que_le_projet_a_avance_est_fusionne() {
    let projet = projet_a_fusionner();
    let _kabiri = lancer(&projet, "0");
    let appel = nouvelle_demande(&projet, "export", 1);
    let code = courant(&appel);
    poser(code.join("neuf.rs"), "// neuf\n");
    verdict(&appel, &["bloqué", "1", "test rouge"]);
    attendre_statut(&projet, 1, "à-trier");
    attendre_que("pause", || pause(&projet)["genre"] == "echec");

    lever_la_pause(&projet);
    let autre = nouvelle_demande(&projet, "tri", 2);
    coder(&autre, "tri.rs");
    verdict(&autre, &["fait", "2"]);
    attendre_statut(&projet, 2, "fait");
    let du_projet = tete(&projet.dossier, "master");

    remettre_dans_pret(&projet, 1);
    let reprise = session(&projet, 3);
    coder(&reprise, "export.rs");
    kanban_sh(&reprise, &["fait", "1"]);
    // Un suivi commencé avant cette version n'a pas l'étape.
    let chemin = code.join(".kabiri/factory/suivis/suivi.json");
    let mut ancien: Value = serde_json::from_str(&lu(chemin.clone())).expect("suivi");
    let etapes = ancien["etapes"].as_array_mut().expect("étapes");
    let avant = etapes.len();
    etapes.retain(|etape| etape["id"] != "fusion");
    assert_eq!(etapes.len(), avant - 1);
    poser(chemin, &ancien.to_string());
    reprise.finir(REUSSIE);
    attendre_statut(&projet, 1, "fait");

    for nom in ["neuf.rs", "export.rs", "tri.rs"] {
        assert!(projet.dossier.join(nom).exists(), "{nom}");
    }
    assert_eq!(fusionnes(&projet.dossier).get(1), Some(&du_projet));
    assert_eq!(ticket(&projet, 1)["fusion"], json!({"conflits": []}));
    let suivi = donnees(&projet, "suivi");
    assert_eq!(suivi["statut"], "terminé");
    assert!(!suivi["etapes"].to_string().contains("fusion"), "{suivi}");
}

/// La session de fusion indexe sa résolution, puis donne son verdict.
fn resoudre(appel: &Appel, fichiers: &[(&str, &str)]) {
    indexer(appel, fichiers);
    verdict(appel, &["fait", "1"]);
}

/// La session de fusion écrit sa résolution et l'indexe.
fn indexer(appel: &Appel, fichiers: &[(&str, &str)]) {
    let code = courant(appel);
    for (nom, contenu) in fichiers {
        poser(code.join(nom), contenu);
    }
    sortie(&code, &["add", "-A"]);
}

fn spec(liste: &str) -> String {
    format!("Interface: web\n\n### REQ-009 — Liste\n{liste}\n")
}

#[test]
fn REQ093_AC1_AC3_AC8_REQ095_AC2_un_conflit_est_resolu_par_une_session_dans_la_copie() {
    let projet = projet_a_fusionner();
    ecrire(&projet, ".kabiri/factory/spec.md", &spec("Une liste."));
    let _kabiri = lancer(&projet, "0");
    // Le ticket est commencé puis bloqué ; un autre passe, et l'humain commite.
    let appel = nouvelle_demande(&projet, "trie la liste", 1);
    let code = courant(&appel);
    poser(code.join("main.rs"), "// ticket\n");
    poser(
        code.join("package.json"),
        "{\n  \"name\": \"demo\",\n  \"version\": \"1.0.1\"\n}\n",
    );
    coder(&appel, "tri.rs");
    poser(code.join(".kabiri/factory/spec.md"), &spec("Triée."));
    verdict(&appel, &["bloqué", "1", "test rouge"]);
    attendre_statut(&projet, 1, "à-trier");
    attendre_que("pause", || pause(&projet)["genre"] == "echec");
    lever_la_pause(&projet);
    let autre = nouvelle_demande(&projet, "agrandis la liste", 2);
    let autre_code = courant(&autre);
    coder(&autre, "grande.rs");
    poser(autre_code.join(".kabiri/factory/spec.md"), &spec("Grande."));
    verdict(&autre, &["fait", "2"]);
    attendre_statut(&projet, 2, "fait");
    poser(projet.dossier.join("main.rs"), "// humain\n");
    poser(
        projet.dossier.join("package.json"),
        "{\n  \"name\": \"demo\",\n  \"version\": \"1.0.2\"\n}\n",
    );
    commiter(&projet, "à la main : le point d'entrée");
    accepter_les_recommandations(&projet);
    poser_le_temoin(&projet, "retenir");
    remettre_dans_pret(&projet, 1);
    let reprise = session(&projet, 3);
    verdict(&reprise, &["fait", "1"]);

    let fusion = session(&projet, 4);
    assert_eq!(fusion.lire("entree"), "/factory:fusion");
    assert_eq!(courant(&fusion), code);
    assert_eq!(fusion.variable("KANBAN_TICKET").as_deref(), Some("1"));
    let dossier = code.join(".kabiri/factory/fusion");
    let demandes = lu(dossier.join("demandes.md"));
    for attendu in [
        "trie la liste",
        "agrandis la liste",
        "à la main : le point d'entrée",
        "main.rs",
        "REQ-009",
        "Garde le comportement voulu par chaque demande",
    ] {
        assert!(demandes.contains(attendu), "{attendu} :\n{demandes}");
    }
    for (version, main, liste) in [
        ("depart", "fn main() {}\n", "Une liste."),
        ("ticket", "// ticket\n", "Triée."),
        ("projet", "// humain\n", "Grande."),
    ] {
        assert_eq!(lu(dossier.join(version).join("main.rs")), main, "{version}");
        let memoire = dossier.join(version).join(".kabiri/factory/spec.md");
        assert_eq!(lu(memoire), spec(liste), "{version}");
    }
    assert!(!dossier.join("projet/package.json").exists());
    attendre_etape(&projet, "en-cours", "Conflit à résoudre : main.rs, REQ-009");
    // Son journal, ses questions et ses autorisations sont ceux d'un développement.
    assert_eq!(donnees(&projet, "traitement")["sessions"], json!([1]));
    let journal_lu = projet.requete_retenue("/donnees/journal.json?ticket=1", &[]);
    assert_eq!(journal_lu.statut, 200, "{}", journal_lu.corps);
    let mut relais = Relais::de_la_session(&fusion);
    // Sans option recommandée, la question attend l'humain.
    let question = json!({"question": "Trier ou agrandir ?", "header": "Liste", "multiSelect": false,
        "options": [{"label": "Trier", "description": "#1"}, {"label": "Agrandir", "description": "#2"}]});
    relais.appeler(1, "AskUserQuestion", json!({"questions": [question]}));
    repondre_a_la_page(
        &projet,
        json!({"reponses": {"Trier ou agrandir ?": "Trier"}}),
    );
    let decision = relais.decision(1);
    assert_eq!(
        decision["updatedInput"]["answers"]["Trier ou agrandir ?"],
        "Trier"
    );
    relais.appeler(2, "Bash", json!({"command": "cargo build"}));
    repondre_a_la_page(&projet, json!({"accord": true}));
    assert_eq!(relais.decision(2)["behavior"], "allow");
    drop(relais);
    let ici = lu(code.join(".kabiri/factory/suivis/suivi.json"));
    let ici: Value = serde_json::from_str(&ici).expect("suivi");
    let debut = ici["debut"].as_str().expect("début");
    transcrire(&projet, &fusion.option("--session-id"), debut);
    resoudre(
        &fusion,
        &[
            ("main.rs", "// ticket et humain\n"),
            (".kabiri/factory/spec.md", &spec("Triée et grande.")),
        ],
    );

    suite_retenue(&projet, 1);
    attendre_etape(
        &projet,
        "en-cours",
        "Conflit résolu : main.rs, REQ-009 · suite complète en cours",
    );
    pas_de_session(&projet, 5);
    poser_le_temoin(&projet, "lacher");
    attendre_statut(&projet, 1, "fait");
    assert_eq!(lu(projet.dossier.join("main.rs")), "// ticket et humain\n");
    assert_eq!(
        lu(projet.memoire("factory/spec.md")),
        spec("Triée et grande.")
    );
    assert_eq!(
        ticket(&projet, 1)["fusion"],
        json!({"conflits": ["main.rs", "REQ-009"]})
    );
    assert_eq!(
        etape(&projet),
        ("fait".into(), "Conflit résolu : main.rs, REQ-009".into())
    );
    // Son coût est compté dans celui du ticket.
    let cout = donnees(&projet, "suivi")["cout"].clone();
    assert_eq!(cout["appels"], 1, "{cout}");
    assert!(!dossier.exists());
    assert!(!projet.memoire("factory/fusion").exists());
}

/// Attend la question posée sur la page et y répond.
fn repondre_a_la_page(projet: &Projet, reponse: Value) {
    attendre_que("question", || kanban(projet)["questions"][0].is_object());
    let mut envoi = json!({"action": "repondre", "question": kanban(projet)["questions"][0]["id"]});
    let champs = reponse.as_object().expect("réponse").clone();
    envoi.as_object_mut().expect("envoi").extend(champs);
    agir(projet, envoi);
}

/// La session de correction de rang `rang`, à la correction `correction` de la fusion.
fn session_de_correction(projet: &Projet, rang: usize, correction: u32) -> Appel {
    let appel = session(projet, rang);
    assert_eq!(appel.lire("entree"), "/factory:fusion");
    attendre_etape(
        projet,
        "en-cours",
        &format!("Sans conflit · correction {correction} sur 2"),
    );
    appel
}

fn attendre_cause(projet: &Projet, tests: &str) {
    let cause = format!(
        "des tests échouent encore après la fusion et deux corrections : {tests}. Remets le ticket dans « Prêt » : Kabiri essaiera encore, deux fois au plus."
    );
    assert_eq!(attendre_blocage(projet, 1), cause);
}

#[test]
fn REQ093_AC5_AC6_AC7_AC9_une_suite_rouge_est_corrigee_deux_fois_au_plus() {
    let projet = projet_a_fusionner();
    let _kabiri = lancer(&projet, "0");
    let appel = nouvelle_demande(&projet, "trie la liste", 1);
    let code = courant(&appel);
    coder(&appel, "tri.rs");
    avancer(&projet, "autre.rs");
    poser_le_temoin(&projet, "rouge");
    let echecs = temoin(&projet, "echecs");
    poser(echecs.clone(), "trie par durée\nimporte une photo\n");
    verdict(&appel, &["fait", "1"]);

    // Sans conflit au départ, une session corrige la suite rouge.
    let premiere = session_de_correction(&projet, 2, 1);
    assert_eq!(courant(&premiere), code);
    let demandes = lu(code.join(".kabiri/factory/fusion/demandes.md"));
    for attendu in ["trie la liste", "trie par durée", "importe une photo"] {
        assert!(demandes.contains(attendu), "{attendu} :\n{demandes}");
    }
    poser(code.join("correctif.rs"), "// correctif\n");
    verdict(&premiere, &["fait", "1"]);
    let seconde = session_de_correction(&projet, 3, 2);
    let sujet = sortie(&code, &["log", "-1", "--format=%s"]);
    assert_eq!(sujet, "fix: corriger après la fusion du ticket #1");
    assert_eq!(
        journal(&projet).last().map(String::as_str),
        Some("fin"),
        "la suite est relancée"
    );
    // La fusion qui recommence rend deux corrections.
    let du_projet = avancer(&projet, "encore.rs");
    let memoire = lu(projet.memoire("factory/decisions.md"));
    verdict(&seconde, &["fait", "1"]);
    verdict(&session_de_correction(&projet, 4, 1), &["fait", "1"]);
    verdict(&session_de_correction(&projet, 5, 2), &["fait", "1"]);

    attendre_cause(&projet, "trie par durée, importe une photo");
    assert_eq!(tete(&projet.dossier, "master"), du_projet);
    assert_eq!(lu(projet.memoire("factory/decisions.md")), memoire);
    assert!(!projet.dossier.join("tri.rs").exists());
    let branche = sortie(&projet.dossier, &["log", "--format=%s", "kabiri/ticket-1"]);
    assert!(branche.contains("fix: corriger"), "{branche}");
    assert!(branche.contains("chore: fusionner le projet"), "{branche}");
    assert_eq!(
        etape(&projet),
        ("échec".into(), "Pas encore dans le projet".into())
    );
    pas_de_session(&projet, 6);

    // Remis dans « Prêt », il reprend à la fusion, avec deux corrections.
    poser(echecs, "a\nb\nc\nd\ne\nf\ng\n");
    remettre_dans_pret(&projet, 1);
    verdict(&session_de_correction(&projet, 6, 1), &["fait", "1"]);
    verdict(&session_de_correction(&projet, 7, 2), &["fait", "1"]);
    attendre_cause(&projet, "a, b, c, d, e et 2 autres");

    remettre_dans_pret(&projet, 1);
    let derniere = session_de_correction(&projet, 8, 1);
    retirer_le_temoin(&projet, "rouge");
    retirer_le_temoin(&projet, "echecs");
    verdict(&derniere, &["fait", "1"]);
    attendre_statut(&projet, 1, "fait");
    for nom in ["tri.rs", "correctif.rs", "encore.rs"] {
        assert!(projet.dossier.join(nom).exists(), "{nom}");
    }
}

/// Un ticket fini alors que le projet a changé le même fichier : sa session de fusion, de rang 2,
/// suit. Rend la copie.
fn finir_sur_un_conflit(projet: &Projet) -> PathBuf {
    let appel = nouvelle_demande(projet, "tri", 1);
    let code = courant(&appel);
    poser(code.join("main.rs"), "// ticket\n");
    coder(&appel, "tri.rs");
    ecrire(projet, "main.rs", "// projet\n");
    commiter(projet, "conflit");
    verdict(&appel, &["fait", "1"]);
    code
}

#[test]
fn REQ014_AC19_la_limite_arrete_la_session_de_fusion_dans_la_copie_en_5_s() {
    let projet = projet_a_fusionner();
    let _kabiri = lancer(&projet, "0");
    let code = finir_sur_un_conflit(&projet);
    let fusion = session(&projet, 2);
    assert_eq!(fusion.lire("entree"), "/factory:fusion");
    assert_eq!(courant(&fusion), code);
    let processus = avec_une_commande(&fusion);

    ecrire_limite(&projet, &fusion, RETOUR_LOINTAIN);
    let ecrite = Instant::now();
    attendre_que("processus arrêtés", || !processus.iter().any(|p| vit(p)));
    let duree = ecrite.elapsed();
    assert!(duree < Duration::from_secs(5), "{duree:?}");
    attendre_que("limite", || pause(&projet)["genre"] == "limite");
    assert_eq!(pause(&projet)["cause"], "Limite de 5 h atteinte");
    assert_eq!(pause(&projet)["fin"], "2100-01-01T00:00:00Z");
    assert_eq!(ticket(&projet, 1)["statut"], "en-cours");
}

#[test]
fn REQ093_AC8_une_session_de_fusion_sans_verdict_ou_bloquee_suit_les_regles_des_autres() {
    let projet = projet_a_fusionner();
    let _kabiri = lancer(&projet, "0");
    let code = finir_sur_un_conflit(&projet);
    let du_projet = tete(&projet.dossier, "master");

    // Sans verdict, la session est relancée une fois, puis le ticket reste en cours.
    let fusion = session(&projet, 2);
    let id = fusion.option("--session-id");
    fusion.finir(REUSSIE);
    let relance = session(&projet, 3);
    assert_eq!(relance.option("--resume"), id);
    relance.finir(REUSSIE);
    attendre_que("coupure", || pause(&projet)["genre"] == "coupure");
    assert_eq!(pause(&projet)["cause"], "session terminée sans verdict");
    assert_eq!(ticket(&projet, 1)["statut"], "en-cours");

    lever_la_pause(&projet);
    let neuve = session(&projet, 4);
    assert_ne!(neuve.option("--session-id"), id);
    assert!(lu(code.join("main.rs")).contains("<<<<<<< "));
    // Ce que la session écrit au suivi reste, la réunion annulée.
    let session_id = neuve.option("--session-id");
    let mut suivi_de_la_session = std::process::Command::new("bash");
    suivi_de_la_session
        .arg(script(&neuve).with_file_name("suivi.sh"))
        .args(["message", "info", "vu par la session"]);
    let ecrit = dans_la_session(&mut suivi_de_la_session, &neuve)
        .env("CLAUDE_CODE_SESSION_ID", session_id)
        .output();
    reussie(ecrit.expect("suivi.sh"));
    verdict(
        &neuve,
        &["bloqué", "1", "les demandes ne vont pas ensemble"],
    );
    assert_eq!(
        attendre_blocage(&projet, 1),
        "les demandes ne vont pas ensemble"
    );
    assert_eq!(tete(&projet.dossier, "master"), du_projet);
    assert_eq!(
        etape(&projet),
        ("échec".into(), "Pas encore dans le projet".into())
    );
    assert_eq!(lu(code.join("main.rs")), "// ticket\n");
    assert!(!code.join(".kabiri/factory/fusion").exists());
    let messages = donnees(&projet, "suivi")["messages"].to_string();
    assert!(messages.contains("vu par la session"), "{messages}");

    // Arrêté une fois coupée, la fusion ne reste pas dans la copie.
    remettre_dans_pret(&projet, 1);
    session(&projet, 5).finir(REUSSIE);
    session(&projet, 6).finir(REUSSIE);
    attendre_que("coupure", || pause(&projet)["genre"] == "coupure");
    assert!(code.join(".kabiri/factory/fusion/demandes.md").exists());
    agir(&projet, json!({"action": "arreter-le-ticket", "id": 1}));
    assert_eq!(ticket(&projet, 1)["statut"], "à-trier");
    assert_eq!(lu(code.join("main.rs")), "// ticket\n");
    assert_eq!(sortie(&code, &["status", "--porcelain"]), "");
    assert!(!code.join(".kabiri/factory/fusion").exists());
}

#[test]
fn REQ104_AC1_AC15_une_session_de_fusion_bloquee_a_sa_propre_relance() {
    let projet = projet_a_fusionner();
    let _kabiri = lancer_surveille(&projet);
    let appel = nouvelle_demande(&projet, "tri", 1);
    let code = courant(&appel);
    poser(code.join("main.rs"), "// ticket\n");
    ecrire(&projet, "main.rs", "// projet\n");
    commiter(&projet, "conflit");
    // Le ticket prend sa relance, faute de verdict.
    appel.finir(REUSSIE);
    let du_ticket = session(&projet, 2);
    coder(&du_ticket, "tri.rs");
    verdict(&du_ticket, &["fait", "1"]);

    let fusion = session(&projet, 3);
    assert_eq!(fusion.lire("entree"), "/factory:fusion");
    let id = fusion.option("--session-id");
    let processus = avec_une_commande(&fusion);
    ecrire_fin_de_tour(&projet, &fusion);

    let relance = session(&projet, 4);
    assert!(!processus.iter().any(|p| vit(p)), "{processus:?}");
    assert_eq!(relance.option("--resume"), id);
    let demande_de_reprise = relance.lire("entree");
    assert!(
        demande_de_reprise.contains("Claude s'est arrêté avant la fin"),
        "{demande_de_reprise}"
    );
    let dit = "Session bloquée : Claude s'est arrêté avant la fin. Kabiri la relance.";
    assert_eq!(alertes(&projet), [dit]);

    // Le conflit résolu, la session restée ouverte est arrêtée et la fusion aboutit.
    indexer(&relance, &[("main.rs", "// les deux\n")]);
    kanban_sh(&relance, &["fait", "1"]);
    ecrire_fin_de_tour(&projet, &relance);
    attendre_statut(&projet, 1, "fait");
    assert_eq!(lu(projet.dossier.join("main.rs")), "// les deux\n");
    assert_eq!(pause(&projet), Value::Null);
    pas_de_session(&projet, 5);
}
