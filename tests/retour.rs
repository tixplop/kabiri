//! Le retour d'un travail fini dans le projet (`kabiri::retour`), sur de vrais dépôts.
#![allow(non_snake_case)]

mod commun;

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use commun::depot::{commiter, committer_en_session, copie, lu, poser, projet, sortie};
use commun::{Projet, ecrire, git};
use kabiri::retour::{
    Reprise, controler, oublier, ramener, reporter_le_suivi, reprendre_le_retour,
};

const ARRET: &str = "KABIRI_ARRET_DU_RETOUR";
const PROJET_COUPE: &str = "KABIRI_TEST_PROJET";

/// La mémoire du projet, puis le ticket 1 développé dans la copie : un commit qui modifie, ajoute
/// et supprime du code, et une mémoire modifiée, ajoutée et supprimée.
fn travail() -> (Projet, PathBuf) {
    let projet = projet();
    ecrire(&projet, "vieux.rs", "vieux\n");
    commiter(&projet, "de quoi supprimer");
    ecrire(&projet, ".kabiri/factory/spec.md", "spec du projet");
    ecrire(&projet, ".kabiri/factory/plan.md", "plan du projet");
    ecrire(&projet, ".kabiri/reviews/ancienne.md", "revue");
    let code = occuper(&projet, 1);
    poser(code.join("main.rs"), "fn main() { ticket(); }\n");
    poser(code.join("neuf/ticket.rs"), "fn ticket() {}\n");
    fs::remove_file(code.join("vieux.rs")).expect("suppression");
    commiter_en_copie(&code);
    let memoire = code.join(".kabiri");
    poser(memoire.join("factory/spec.md"), "spec du ticket");
    poser(memoire.join("specs/neuve.md"), "spec neuve");
    fs::remove_file(memoire.join("reviews/ancienne.md")).expect("suppression");
    (projet, code)
}

/// Prépare la copie pour le ticket `id`, verrou relâché.
fn occuper(projet: &Projet, id: u64) -> PathBuf {
    let copie = copie(projet);
    copie.occuper(id, true, None).expect("préparation");
    copie.code()
}

fn commiter_en_copie(code: &Path) {
    sortie(code, &["add", "-A"]);
    committer_en_session(code, "feat(T-001): ticket");
}

fn revision(projet: &Projet, nom: &str) -> String {
    sortie(&projet.dossier, &["rev-parse", nom])
}

fn statut(projet: &Projet) -> String {
    sortie(&projet.dossier, &["status", "--porcelain"])
}

fn ramene(projet: &Projet) -> Result<(), String> {
    ramener(&copie(projet), &projet.dossier, 1).map_err(|b| b.to_string())
}

fn repris(projet: &Projet) -> Option<Reprise> {
    reprendre_le_retour(&copie(projet), &projet.dossier).expect("reprise")
}

fn bloque(projet: &Projet) -> String {
    match repris(projet) {
        Some(Reprise::Bloque(1, cause)) => cause.to_string(),
        autre => panic!("le retour devait bloquer : {autre:?}"),
    }
}

fn note(projet: &Projet) -> PathBuf {
    copie(projet).code().with_file_name("retour.json")
}

/// La branche extraite, `master` et les fichiers, avec leur droit d'exécution.
type Photo = (String, String, BTreeMap<String, (Vec<u8>, bool)>);

/// Tout ce que le retour peut changer : HEAD, la branche et les fichiers du projet, mémoire
/// comprise.
fn photo(projet: &Projet) -> Photo {
    let tete = lu(projet.dossier.join(".git/HEAD"));
    let mut fichiers = commun::fichiers(&projet.dossier);
    fichiers.retain(|nom, _| !nom.starts_with(".git/"));
    (tete, revision(projet, "master"), fichiers)
}

fn le_ticket_est_la(projet: &Projet) {
    let dossier = &projet.dossier;
    assert_eq!(
        revision(projet, "HEAD"),
        revision(projet, "kabiri/ticket-1")
    );
    assert_eq!(lu(dossier.join("main.rs")), "fn main() { ticket(); }\n");
    assert_eq!(lu(dossier.join("neuf/ticket.rs")), "fn ticket() {}\n");
    assert!(!dossier.join("vieux.rs").exists());
    assert_eq!(statut(projet), "");
    assert_eq!(lu(projet.memoire("factory/spec.md")), "spec du ticket");
    assert_eq!(lu(projet.memoire("specs/neuve.md")), "spec neuve");
    assert!(!projet.memoire("reviews/ancienne.md").exists());
    assert_eq!(lu(projet.memoire("factory/plan.md")), "plan du projet");
}

#[test]
fn REQ087_AC1_la_branche_avance_sans_fusion_et_la_memoire_revient() {
    let (projet, code) = travail();
    let maquette = code.join(".kabiri/factory/maquettes/V-001.png");
    fs::create_dir_all(maquette.parent().expect("parent")).expect("dossier");
    fs::write(&maquette, [0x89, 0, 0xff]).expect("maquette");
    poser(code.join(".kabiri/factory/last-test.log"), "exit: 0");
    ecrire(&projet, ".kabiri/factory/suivis/kanban.json", "kanban");
    let trace = projet.dossier.join("../crochet-lance");
    for crochet in ["post-merge", "post-checkout", "reference-transaction"] {
        let chemin = projet.dossier.join(".git/hooks").join(crochet);
        poser(
            chemin.clone(),
            &format!("#!/bin/sh\ntouch {}\n", trace.display()),
        );
        fs::set_permissions(&chemin, fs::Permissions::from_mode(0o755)).expect("droits");
    }

    assert_eq!(ramene(&projet), Ok(()));

    le_ticket_est_la(&projet);
    assert_eq!(
        sortie(&projet.dossier, &["rev-list", "--merges", "HEAD"]),
        ""
    );
    let branche = ["symbolic-ref", "--short", "HEAD"];
    assert_eq!(sortie(&projet.dossier, &branche), "master");
    let image = fs::read(projet.memoire("factory/maquettes/V-001.png")).expect("maquette");
    assert_eq!(image, [0x89, 0, 0xff]);
    assert_eq!(lu(projet.memoire("factory/last-test.log")), "exit: 0");
    assert_eq!(lu(projet.memoire("factory/suivis/kanban.json")), "kanban");
    assert!(!trace.exists(), "un hook du dépôt a été lancé");
    // La note reste jusqu'au rangement du ticket.
    assert!(note(&projet).exists());
    oublier(&copie(&projet)).expect("oubli");
    assert!(!note(&projet).exists());
    assert_eq!(repris(&projet).map(|r| format!("{r:?}")), None);
}

#[test]
fn REQ087_AC4_sans_commit_la_memoire_revient_meme_mise_de_cote() {
    let projet = projet();
    ecrire(&projet, ".kabiri/factory/spec.md", "spec du projet");
    let code = occuper(&projet, 1);
    poser(code.join(".kabiri/factory/spec.md"), "spec du ticket");
    let depart = revision(&projet, "HEAD");
    occuper(&projet, 2);

    assert_eq!(ramene(&projet), Ok(()));

    assert_eq!(revision(&projet, "HEAD"), depart);
    assert_eq!(statut(&projet), "");
    assert_eq!(lu(projet.memoire("factory/spec.md")), "spec du ticket");
}

#[test]
fn REQ087_AC5_le_kanban_les_reglages_les_secrets_et_les_discussions_restent() {
    let (projet, code) = travail();
    let proteges = [
        "factory/suivis/kanban.json",
        "factory/suivis/kanban.js",
        "factory/suivis/revues.json",
        "factory/suivis/discussion.json",
        "factory/suivis/discussions/fil.json",
        "discussions/note.md",
        "reglages.json",
        "modeles.json",
        "mcp.json",
        "jeton",
        "acces",
        "marque",
        "cle.pem",
    ];
    for nom in proteges {
        ecrire(&projet, &format!(".kabiri/{nom}"), "du projet");
        poser(code.join(".kabiri").join(nom), "de la copie");
    }
    let ligne =
        |debut: &str| format!("demande({{\"debut\": \"{debut}\", \"fin\": \"{debut}\"}});\n");
    let entete = "projet({});\n";
    let historique = "factory/suivis/historique.js";
    let pendant = format!("{entete}{}{}", ligne("2026-01-01"), ligne("2026-01-02"));
    ecrire(&projet, &format!(".kabiri/{historique}"), &pendant);
    let du_ticket = format!("{entete}{}{}", ligne("2026-01-01"), ligne("2026-01-03"));
    poser(code.join(".kabiri").join(historique), &du_ticket);

    assert_eq!(ramene(&projet), Ok(()));

    for nom in proteges {
        assert_eq!(lu(projet.memoire(nom)), "du projet", "{nom}");
    }
    let attendu = format!("{pendant}{}", ligne("2026-01-03"));
    assert_eq!(lu(projet.memoire(historique)), attendu);
}

#[test]
fn REQ087_AC2_AC10_chaque_blocage_dit_sa_cause_et_rien_ne_change() {
    let verifier = |cas: &str, preparer: fn(&Projet, &Path), attendue: &str| {
        let (projet, code) = travail();
        preparer(&projet, &code);
        let avant = photo(&projet);
        assert_eq!(ramene(&projet), Err(attendue.to_string()), "{cas}");
        assert_eq!(photo(&projet), avant, "{cas}");
        assert!(!note(&projet).exists(), "{cas}");
    };
    verifier(
        "deux fichiers non commités",
        |projet, _| {
            ecrire(projet, "main.rs", "de l'humain");
            ecrire(projet, "notes.md", "notes");
        },
        "des fichiers du projet ne sont pas commités : main.rs, notes.md. Commite-les, ou mets-les de côté avec git stash -u, puis remets le ticket dans « Prêt ».",
    );
    verifier(
        "sept fichiers non commités",
        |projet, _| {
            for nom in ["a", "b", "c", "d", "e", "f", "g"] {
                ecrire(projet, nom, nom);
            }
        },
        "des fichiers du projet ne sont pas commités : a, b, c, d, e et 2 autres. Commite-les, ou mets-les de côté avec git stash -u, puis remets le ticket dans « Prêt ».",
    );
    verifier(
        "fichier ignoré",
        |projet, code| {
            poser(code.join(".env"), "CLE=ticket");
            sortie(code, &["add", "-f", ".env"]);
            committer_en_session(code, "env");
            ecrire(projet, ".env", "CLE=humain");
        },
        "le fichier .env, ignoré par git, serait remplacé. Déplace-le, puis remets le ticket dans « Prêt ».",
    );
    verifier(
        "fichier ignoré à la place d'un dossier",
        |projet, code| {
            poser(code.join("conf/x"), "du ticket");
            sortie(code, &["add", "-f", "conf/x"]);
            committer_en_session(code, "conf");
            // `conf/` n'ignore que des dossiers.
            ecrire(projet, ".git/info/exclude", "conf\n");
            ecrire(projet, "conf", "de l'humain");
        },
        "le fichier conf, ignoré par git, serait remplacé. Déplace-le, puis remets le ticket dans « Prêt ».",
    );
    let avancee = "la branche master a avancé depuis le départ du ticket. Clique sur « Repartir de zéro », dans le ticket, pour le refaire depuis le projet à jour.";
    verifier(
        "branche avancée",
        |projet, _| {
            ecrire(projet, "autre.rs", "autre");
            commiter(projet, "autre");
        },
        avancee,
    );
    verifier(
        "branche avancée avant les fichiers et la mémoire",
        |projet, _| {
            ecrire(projet, "autre.rs", "autre");
            commiter(projet, "autre");
            ecrire(projet, "notes.md", "notes");
            ecrire(projet, ".kabiri/factory/spec.md", "de l'humain");
        },
        avancee,
    );
    let reecrite = "la branche master a été réécrite : elle ne contient plus le départ du ticket. Clique sur « Repartir de zéro », dans le ticket, pour le refaire depuis le projet à jour.";
    verifier("branche réécrite", |projet, _| reecrire(projet), reecrite);
    verifier(
        "branche réécrite, avant les autres blocages",
        |projet, _| {
            reecrire(projet);
            git(projet, &["branch", "--quiet", "autre"]);
            git(projet, &["checkout", "--quiet", "autre"]);
            ecrire(projet, "notes.md", "notes");
        },
        reecrite,
    );
    let ailleurs = "le projet n'est plus sur la branche master. Reviens dessus, puis remets le ticket dans « Prêt ».";
    verifier(
        "autre branche",
        |projet, _| git(projet, &["checkout", "--quiet", "-b", "autre"]),
        ailleurs,
    );
    verifier(
        "aucune branche",
        |projet, _| git(projet, &["checkout", "--quiet", "--detach"]),
        ailleurs,
    );
    verifier(
        "mémoire changée des deux côtés",
        |projet, _| {
            ecrire(projet, ".kabiri/factory/spec.md", "de l'humain");
            ecrire(projet, "notes.md", "notes");
        },
        "des fichiers de .kabiri/ ont changé depuis le départ du ticket : factory/spec.md. Clique sur « Repartir de zéro », dans le ticket, pour le refaire depuis le projet à jour.",
    );
    verifier(
        "fichier supprimé par le ticket, changé dans le projet",
        |projet, _| ecrire(projet, ".kabiri/reviews/ancienne.md", "de l'humain"),
        "des fichiers de .kabiri/ ont changé depuis le départ du ticket : reviews/ancienne.md. Clique sur « Repartir de zéro », dans le ticket, pour le refaire depuis le projet à jour.",
    );

    let (projet, _) = travail();
    // Le verrou d'un autre git, sans note de retour : il reste.
    poser(projet.dossier.join(".git/index.lock"), "");
    let avant = photo(&projet);
    let cause = ramene(&projet).expect_err("git en échec");
    let debut = "le retour dans le projet a échoué : git merge : ";
    assert!(cause.starts_with(debut), "{cause}");
    assert!(cause.contains("index.lock"), "{cause}");
    let fin = ". Remets le ticket dans « Prêt » pour réessayer.";
    assert!(cause.ends_with(fin), "{cause}");
    assert_eq!(photo(&projet), avant);
    assert!(projet.dossier.join(".git/index.lock").exists());
}

#[test]
fn REQ087_AC2_le_suivi_les_durees_et_les_journaux_ne_bloquent_jamais() {
    let (projet, code) = travail();
    let noms = [
        "factory/durees/tests.tsv",
        "factory/suivis/tests.js",
        "factory/last-test.log",
        "factory/full-test.log",
    ];
    for nom in noms {
        ecrire(&projet, &format!(".kabiri/{nom}"), "du projet");
        poser(code.join(".kabiri").join(nom), "de la copie");
    }
    let suivi = "factory/suivis/suivi.json";
    ecrire(
        &projet,
        &format!(".kabiri/{suivi}"),
        &suivi_du("2026-01-02"),
    );
    poser(code.join(".kabiri").join(suivi), &suivi_du("2026-01-01"));

    assert_eq!(ramene(&projet), Ok(()));

    for nom in noms {
        assert_eq!(lu(projet.memoire(nom)), "de la copie", "{nom}");
    }
    assert_eq!(lu(projet.memoire(suivi)), suivi_du("2026-01-02"));
}

fn suivi_du(date: &str) -> String {
    format!("{{\"mise_a_jour\": \"{date}T00:00:00Z\"}}\n")
}

#[test]
fn REQ088_AC6_le_suivi_d_un_ticket_non_abouti_reste_visible() {
    let (projet, code) = travail();
    let memoire = code.join(".kabiri/factory/suivis");
    let ligne =
        |fin: &str| format!("demande({{\"debut\": \"d\", \"fin\": \"{fin}\", \"usd\": 1}});\n");
    ecrire(
        &projet,
        ".kabiri/factory/suivis/suivi.json",
        &suivi_du("2026-01-01"),
    );
    poser(memoire.join("suivi.json"), &suivi_du("2026-01-02"));
    poser(memoire.join("suivi.js"), "suiviRecu(ticket);\n");
    poser(memoire.join("suivi-precedent.json"), "précédent");
    poser(
        memoire.join("historique.js"),
        &format!("projet({{}});\n{}", ligne("1")),
    );
    let code_avant = (
        revision(&projet, "HEAD"),
        lu(projet.dossier.join("main.rs")),
    );
    let reporter = || {
        reporter_le_suivi(&copie(&projet), &projet.dossier, 1).expect("report");
    };

    reporter();

    let lue = |nom: &str| lu(projet.memoire(&format!("factory/suivis/{nom}")));
    assert_eq!(lue("suivi.json"), suivi_du("2026-01-02"));
    assert_eq!(lue("suivi.js"), "suiviRecu(ticket);\n");
    assert_eq!(lue("suivi-precedent.json"), "précédent");
    assert_eq!(
        lue("historique.js"),
        format!("projet({{}});\n{}", ligne("1"))
    );
    // Rien d'autre n'arrive dans le projet.
    assert_eq!(
        (
            revision(&projet, "HEAD"),
            lu(projet.dossier.join("main.rs"))
        ),
        code_avant
    );
    assert_eq!(statut(&projet), "");
    assert_eq!(lu(projet.memoire("factory/spec.md")), "spec du projet");
    assert!(!projet.memoire("specs").exists());

    // Repris et mis de côté, le ticket complète sa ligne ; un suivi plus récent reste.
    poser(
        memoire.join("historique.js"),
        &format!("projet({{}});\n{}", ligne("2")),
    );
    occuper(&projet, 2);
    let recent = suivi_du("2026-01-03");
    ecrire(&projet, ".kabiri/factory/suivis/suivi.json", &recent);
    ecrire(
        &projet,
        ".kabiri/factory/suivis/suivi.js",
        "suiviRecu(autre);\n",
    );

    reporter();

    assert_eq!(lue("suivi.json"), recent);
    assert_eq!(lue("suivi.js"), "suiviRecu(autre);\n");
    assert_eq!(
        lue("historique.js"),
        format!("projet({{}});\n{}", ligne("2"))
    );
}

/// Le dernier commit du projet, refait à la main : le départ du ticket n'y est plus.
fn reecrire(projet: &Projet) {
    git(projet, &["commit", "--quiet", "--amend", "-m", "refait"]);
}

#[test]
fn REQ087_AC2_AC10_les_controles_seuls_ne_ramenent_rien_et_admettent_un_projet_avance() {
    let (projet, code) = travail();
    let controles = || controler(&copie(&projet), &projet.dossier, 1).map_err(|b| b.to_string());
    // Le même fichier, ajouté des deux côtés et suivi : un conflit de fusion, pas un fichier ignoré.
    ecrire(&projet, "neuf/ticket.rs", "fn projet() {}\n");
    commiter(&projet, "projet");
    ecrire(&projet, ".kabiri/factory/spec.md", "de l'humain");
    let avant = photo(&projet);
    assert_eq!(controles(), Ok(()));
    assert_eq!(photo(&projet), avant);
    assert!(!note(&projet).exists());

    poser(code.join(".env"), "CLE=ticket");
    sortie(&code, &["add", "-f", ".env"]);
    committer_en_session(&code, "env");
    ecrire(&projet, ".env", "CLE=humain");
    let ignore = "le fichier .env, ignoré par git, serait remplacé. Déplace-le, puis remets le ticket dans « Prêt ».";
    assert_eq!(controles(), Err(ignore.to_string()));
    ecrire(&projet, "notes.md", "notes");
    let non_commites = "des fichiers du projet ne sont pas commités : notes.md. Commite-les, ou mets-les de côté avec git stash -u, puis remets le ticket dans « Prêt ».";
    assert_eq!(controles(), Err(non_commites.to_string()));
    git(&projet, &["checkout", "--quiet", "-b", "autre"]);
    let ailleurs = "le projet n'est plus sur la branche master.";
    assert!(controles().is_err_and(|c| c.starts_with(ailleurs)));
}

/// Lancé par les tests de coupure dans un autre processus, que `ARRET` arrête.
#[test]
#[ignore = "processus coupé par les tests du retour"]
fn retour_coupe() {
    let dossier = PathBuf::from(env::var_os(PROJET_COUPE).expect("projet"));
    let etat = dossier.with_file_name("etat");
    let copie = kabiri::copie::Copie::de(&dossier, &etat);
    let _ = ramener(&copie, &dossier, 1);
}

/// Le binaire de ces tests, sur le seul test ignoré `nom`, pour ce projet.
fn relance(nom: &str, projet: &Projet) -> Command {
    let mut commande = Command::new(env::current_exe().expect("binaire"));
    commande
        .args(["--exact", nom, "--ignored"])
        .env(PROJET_COUPE, &projet.dossier);
    commande
}

/// Ramène le ticket 1 dans un processus tué à cette étape.
fn couper(projet: &Projet, etape: &str) {
    let sortie = relance("retour_coupe", projet)
        .env(ARRET, etape)
        .output()
        .expect("processus");
    assert_eq!(sortie.status.code(), Some(137), "{etape}");
}

#[test]
fn REQ087_AC6_tue_a_chaque_etape_le_retour_se_termine_au_lancement() {
    for etape in ["note", "avance", "memoire", "suivi"] {
        let (projet, _) = travail();
        couper(&projet, etape);
        let avance = revision(&projet, "HEAD") == revision(&projet, "kabiri/ticket-1");
        assert_eq!(avance, etape != "note", "{etape}");

        let reprise = repris(&projet);

        assert!(
            matches!(reprise, Some(Reprise::Ramene(1))),
            "{etape} : {reprise:?}"
        );
        le_ticket_est_la(&projet);
    }
}

#[test]
fn REQ087_AC6_un_git_coupe_en_pleine_avance_est_repris() {
    // L'index pas encore écrit, puis écrit ; la branche n'a pas bougé.
    for index_ecrit in [false, true] {
        let (projet, _) = travail();
        couper(&projet, "note");
        let dossier = &projet.dossier;
        if index_ecrit {
            git(&projet, &["read-tree", "kabiri/ticket-1"]);
        }
        poser(dossier.join("main.rs"), "fn main() { tick");
        poser(dossier.join("neuf/ticket.rs"), "");
        fs::remove_file(dossier.join("vieux.rs")).expect("suppression");
        // Restés là une fois : leur attente dure.
        let verrous = ["index.lock", "HEAD.lock", "refs/heads/master.lock"];
        for verrou in verrous.iter().filter(|_| index_ecrit) {
            poser(dossier.join(".git").join(verrou), "");
        }

        let reprise = repris(&projet);

        assert!(matches!(reprise, Some(Reprise::Ramene(1))), "{reprise:?}");
        le_ticket_est_la(&projet);
    }
}

#[test]
fn REQ087_AC6_un_git_encore_en_marche_garde_son_verrou_le_temps_de_finir() {
    let (projet, _) = travail();
    couper(&projet, "note");
    let verrou = projet.dossier.join(".git/index.lock");
    poser(verrou.clone(), "");
    let dossier = projet.dossier.clone();
    // Il finit son avance : index, fichiers, branche, puis son verrou.
    let git_finit = thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        let fin = "set -e; export GIT_INDEX_FILE=.git/index.neuf
            git read-tree kabiri/ticket-1; git checkout-index -a -f; rm vieux.rs
            mv .git/index.neuf .git/index; git update-ref refs/heads/master kabiri/ticket-1
            rm .git/index.lock";
        let mut git = Command::new("sh");
        let sortie = git
            .args(["-c", fin])
            .current_dir(dossier)
            .output()
            .expect("sh");
        commun::reussie(sortie);
    });

    assert!(matches!(repris(&projet), Some(Reprise::Ramene(1))));

    git_finit.join().expect("git");
    le_ticket_est_la(&projet);
}

#[test]
fn REQ087_AC6_un_fichier_de_l_humain_n_est_jamais_ecrase() {
    let sorti_du_commit = "des fichiers du projet ne sont pas commités : ";
    // Sur un fichier que git écrivait, ou à la place d'un fichier à ajouter.
    for nom in ["main.rs", "neuf/ticket.rs", "vieux.rs"] {
        let (projet, _) = travail();
        couper(&projet, "note");
        ecrire(&projet, "neuf/ticket.rs", "fn tick");
        ecrire(&projet, nom, "de l'humain");
        let avant = photo(&projet);

        let cause = bloque(&projet);

        assert!(cause.starts_with(sorti_du_commit), "{nom} : {cause}");
        assert_eq!(photo(&projet), avant, "{nom}");
        assert!(!note(&projet).exists());
    }

    // Une mémoire changée après l'avance du code.
    let (projet, _) = travail();
    couper(&projet, "avance");
    ecrire(&projet, ".kabiri/factory/spec.md", "de l'humain");
    let cause = bloque(&projet);
    let debut = "des fichiers de .kabiri/ ont changé depuis le départ du ticket : factory/spec.md.";
    assert!(cause.starts_with(debut), "{cause}");
    assert_eq!(lu(projet.memoire("factory/spec.md")), "de l'humain");
    assert!(!projet.memoire("specs/neuve.md").exists());

    // Une autre branche extraite après l'avance du code : sans le code, pas de mémoire.
    let (projet, _) = travail();
    couper(&projet, "avance");
    git(&projet, &["checkout", "--quiet", "-b", "autre", "HEAD~1"]);
    let avant = photo(&projet);
    let cause = bloque(&projet);
    let ailleurs = "le projet n'est plus sur la branche master.";
    assert!(cause.starts_with(ailleurs), "{cause}");
    assert_eq!(photo(&projet), avant);
    assert_eq!(lu(projet.memoire("factory/spec.md")), "spec du projet");

    // Un commit fait avant le relancement.
    let (projet, _) = travail();
    couper(&projet, "note");
    ecrire(&projet, "autre.rs", "autre");
    commiter(&projet, "autre");
    let avant = photo(&projet);
    let cause = bloque(&projet);
    assert!(cause.starts_with("la branche master a avancé"), "{cause}");
    assert_eq!(photo(&projet), avant);
}

#[test]
fn REQ087_AC6_sans_le_travail_du_ticket_le_retour_est_annule() {
    let (projet, _) = travail();
    couper(&projet, "note");
    copie(&projet).nettoyer(|| Ok(vec![])).expect("nettoyage");
    let avant = photo(&projet);

    let reprise = repris(&projet);

    assert!(matches!(reprise, Some(Reprise::Annule(1))), "{reprise:?}");
    assert_eq!(photo(&projet), avant);
    assert!(!note(&projet).exists());
}

#[test]
fn REQ087_AC6_tue_apres_l_effacement_du_travail_le_retour_reste_fini() {
    for avec_commit in [true, false] {
        let projet = if avec_commit {
            travail().0
        } else {
            let projet = projet();
            let code = occuper(&projet, 1);
            poser(code.join(".kabiri/factory/spec.md"), "spec du ticket");
            projet
        };
        assert_eq!(ramene(&projet), Ok(()));
        // Le ticket est rangé et son travail effacé ; la note est encore là.
        copie(&projet).nettoyer(|| Ok(vec![])).expect("nettoyage");
        let avant = photo(&projet);

        let reprise = repris(&projet);

        assert!(
            matches!(reprise, Some(Reprise::Ramene(1))),
            "{avec_commit} : {reprise:?}"
        );
        assert_eq!(photo(&projet), avant);
        assert_eq!(lu(projet.memoire("factory/spec.md")), "spec du ticket");
        assert!(note(&projet).exists());
    }
}

/// Lancé avec un git qui ne remonte pas jusqu'au dépôt de Kabiri, où sont les projets de test.
#[test]
#[ignore = "processus lancé par le test du projet sans dépôt"]
fn reprise_sans_depot() {
    let dossier = PathBuf::from(env::var_os(PROJET_COUPE).expect("projet"));
    let copie = kabiri::copie::Copie::de(&dossier, &dossier.with_file_name("etat"));
    let reprise = reprendre_le_retour(&copie, &dossier);
    assert!(matches!(reprise, Ok(None)), "{reprise:?}");
}

#[test]
fn REQ087_AC6_sans_depot_git_il_n_y_a_rien_a_reprendre() {
    let projet = Projet::nouveau_dans("code");
    let plafond = projet.dossier.parent().expect("parent");

    let sortie = relance("reprise_sans_depot", &projet)
        .env("GIT_CEILING_DIRECTORIES", plafond)
        .output()
        .expect("processus");

    commun::reussie(sortie);
}
