//! Un ticket fini dont le projet a avancé, fusionné puis ramené à travers Kabiri, sur un vrai
//! dépôt dont les commandes d'installation, de test et de lint sont de petits scripts.
#![allow(non_snake_case)]

mod commun;

use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use commun::depot::{
    self, commiter, commiter_en_copie, completer, copie_du_serveur, lu, noter_le_travail, poser,
    references, sortie, tete,
};
use commun::{
    Appel, Projet, REUSSIE, agir, attendre_la_fin, attendre_que, attendre_statut, courant, demande,
    donnees, ecrire, git, kanban_sh, lancer, lancer_et, lever_la_pause, pas_de_session, pause,
    remettre_dans_pret, session, ticket, verdict, vit,
};
use kabiri::tickets::{EtatTravail, Statut};

const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/factory/plugin/scripts");

const PLAN: &str = "Produit: demo\n\n## Commandes\n- install: timeout -k 10 30 bash outils/install.sh\n- test: timeout -k 10 60 bash outils/test.sh\n- lint: timeout -k 10 30 bash outils/lint.sh\n";

/// Les témoins que les scripts du projet lisent et écrivent sont à côté de lui : `journal`, ce
/// qui a tourné ; `retenir`, la suite attend `lacher` ; `rouge`, `lint-rouge`, `commite`,
/// `modifie` et `install-rouge`, les échecs.
const INSTALL: &str = r#"j=$KABIRI_PROJET/..
echo "install $(git rev-parse HEAD)" >>"$j/journal"
[ ! -e "$j/install-rouge" ] || { echo "réseau coupé." ; exit 1; }
"#;
const TEST: &str = r#"j=$KABIRI_PROJET/..
echo "test $(git rev-parse HEAD) $(git status --porcelain | wc -l)" >>"$j/journal"
if [ -e "$j/retenir" ]; then
  echo $$ >"$j/pid.tmp" && mv "$j/pid.tmp" "$j/pid"
  until [ -e "$j/lacher" ] || [ ! -d "$j" ]; do sleep 0.02; done
  rm -f "$j/lacher"
fi
echo fin >>"$j/journal"
[ ! -e "$j/modifie" ] || echo // modifié >>main.rs
[ ! -e "$j/commite" ] || git commit --quiet --allow-empty -m "de la suite"
[ ! -e "$j/rouge" ]
"#;
const LINT: &str = r#"j=$KABIRI_PROJET/..
echo lint >>"$j/journal"
[ ! -e "$j/lint-rouge" ]
"#;

/// Un projet sous git avec ses commandes, sa mémoire et la version 1.0.0 livrée.
fn projet_a_fusionner() -> Projet {
    let projet = depot::projet();
    fs::create_dir_all(projet.memoire("sessions")).expect("faux claude");
    for (cle, valeur) in [("user.name", "t"), ("user.email", "t@example.invalid")] {
        git(&projet, &["config", cle, valeur]);
    }
    ecrire(&projet, "outils/install.sh", INSTALL);
    ecrire(&projet, "outils/test.sh", TEST);
    ecrire(&projet, "outils/lint.sh", LINT);
    ecrire(
        &projet,
        "package.json",
        "{\n  \"name\": \"demo\",\n  \"version\": \"1.0.0\"\n}\n",
    );
    commiter(&projet, "socle du produit");
    git(&projet, &["tag", "v1.0.0"]);
    ecrire(&projet, ".kabiri/factory/spec.md", "Interface: web\n");
    ecrire(&projet, ".kabiri/factory/plan.md", PLAN);
    ecrire(&projet, ".kabiri/factory/design.md", "# Design\n");
    ecrire(&projet, ".kabiri/factory/decisions.md", "# Décisions\n");
    projet
}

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
    assert_eq!(donnees(&projet, "traitement")["session"], Value::Null);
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
fn REQ091_AC3_sans_suite_ni_lint_verts_sur_le_commit_la_branche_n_avance_pas() {
    let projet = projet_a_fusionner();
    let _kabiri = lancer(&projet, "0");
    let appel = nouvelle_demande(&projet, "tri", 1);
    let code = courant(&appel);
    poser(code.join("main.rs"), "// ticket\n");
    coder(&appel, "tri.rs");
    ecrire(&projet, "main.rs", "// projet\n");
    commiter(&projet, "conflit");
    let conflit = tete(&projet.dossier, "master");
    verdict(&appel, &["fait", "1"]);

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
    // Le conflit levé, chaque échec l'un après l'autre.
    ecrire(&projet, "main.rs", "fn main() {}\n");
    commiter(&projet, "sans conflit");
    let du_projet = tete(&projet.dossier, "master");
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
    pas_de_session(&projet, 2);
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
