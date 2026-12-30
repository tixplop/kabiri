//! La copie de travail (`kabiri::copie`), préparée pour un ticket neuf sur un vrai dépôt.
#![allow(non_snake_case)]

mod commun;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use commun::{Projet, ecrire, git, reussie};
use kabiri::copie::{Copie, possible};
use serde_json::{Value, json};

/// Un projet avec un premier commit sur `master`, et à côté le dossier d'état.
fn projet() -> Projet {
    let projet = Projet::nouveau_dans("code");
    git(&projet, &["init", "--quiet", "--initial-branch=master"]);
    ecrire(&projet, ".gitignore", "target/\n.env\nconf/\n*.secret\n");
    ecrire(&projet, "main.rs", "fn main() {}\n");
    commiter(&projet, "socle");
    ecrire(&projet, ".kabiri/.gitignore", "*\n");
    projet
}

fn commiter(projet: &Projet, message: &str) {
    git(projet, &["add", "-A"]);
    git(projet, &["commit", "--quiet", "-m", message]);
}

fn etat(projet: &Projet) -> PathBuf {
    projet.dossier.with_file_name("etat")
}

fn copie(projet: &Projet) -> Copie {
    Copie::de(&projet.dossier, &etat(projet))
}

/// Prépare la copie pour le ticket `id` et rend son dossier de code, verrou relâché.
fn preparer(projet: &Projet, id: u64) -> PathBuf {
    let copie = copie(projet);
    copie.preparer(id, None).expect("préparation");
    copie.code()
}

/// La sortie de `git` dans ce dossier, qui doit réussir.
fn sortie(dossier: &Path, args: &[&str]) -> String {
    let mut git = Command::new("git");
    let sortie = git.arg("-C").arg(dossier).args(args).output().expect("git");
    reussie(sortie).trim().to_string()
}

fn lu(chemin: PathBuf) -> String {
    fs::read_to_string(&chemin).unwrap_or_else(|e| panic!("{} : {e}", chemin.display()))
}

fn poser(chemin: PathBuf, contenu: &str) {
    fs::create_dir_all(chemin.parent().expect("parent")).expect("dossier");
    fs::write(chemin, contenu).expect("écriture");
}

/// Les noms des dossiers de copies.
fn copies(projet: &Projet) -> Vec<String> {
    fs::read_dir(etat(projet).join("kabiri/copies"))
        .expect("copies")
        .map(|e| e.expect("entrée").file_name().into_string().expect("nom"))
        .collect()
}

/// Les chemins de tout ce qui n'est pas un dossier sous `racine`.
fn sous(racine: &Path) -> BTreeSet<String> {
    commun::fichiers(racine).into_keys().collect()
}

#[test]
fn REQ086_AC1_AC3_la_copie_revient_a_l_etat_du_commit_de_depart() {
    let projet = projet();
    let crochet = projet.dossier.join(".git/hooks/post-checkout");
    let trace = projet.dossier.join("../crochet-lance");
    poser(
        crochet.clone(),
        &format!("#!/bin/sh\ntouch {}\n", trace.display()),
    );
    let droits = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    fs::set_permissions(&crochet, droits).expect("droits");

    let premiere = copie(&projet);
    let verrou = premiere.preparer(1, None).expect("préparation");
    let code = premiere.code();
    let fichier_verrou = code.parent().expect("dossier").join("verrou");
    let autre = File::options()
        .write(true)
        .open(&fichier_verrou)
        .expect("verrou");
    assert!(autre.try_lock().is_err(), "le verrou de la copie est tenu");
    drop(verrou);
    assert!(autre.try_lock().is_ok());
    drop(autre);
    assert_eq!(
        sortie(&code, &["symbolic-ref", "--short", "HEAD"]),
        "kabiri/ticket-1"
    );

    // Le travail du ticket 1 : commité, modifié, nouveau, un dépôt imbriqué et de l'ignoré.
    poser(code.join("commite.rs"), "du ticket 1");
    sortie(&code, &["add", "commite.rs"]);
    sortie(
        &code,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-qm",
            "t1",
        ],
    );
    poser(code.join("main.rs"), "modifié");
    poser(code.join("nouveau.rs"), "nouveau");
    poser(code.join("imbrique/f"), "f");
    sortie(&code.join("imbrique"), &["init", "--quiet"]);
    poser(code.join("target/compile"), "gardé");
    // Un arrêt brutal de git a laissé son verrou.
    let admin = sortie(&code, &["rev-parse", "--absolute-git-dir"]);
    poser(Path::new(&admin).join("index.lock"), "");
    ecrire(&projet, "avance.rs", "la branche avance");
    commiter(&projet, "avance");
    let depart = sortie(&projet.dossier, &["rev-parse", "master"]);

    assert_eq!(preparer(&projet, 2), code, "une seule copie");

    assert_eq!(copies(&projet).len(), 1);
    assert_eq!(sortie(&code, &["rev-parse", "HEAD"]), depart);
    assert_eq!(
        sortie(&code, &["symbolic-ref", "--short", "HEAD"]),
        "kabiri/ticket-2"
    );
    assert_eq!(sortie(&code, &["status", "--porcelain"]), "");
    assert_eq!(lu(code.join("main.rs")), "fn main() {}\n");
    assert_eq!(lu(code.join("avance.rs")), "la branche avance");
    for absent in ["commite.rs", "nouveau.rs", "imbrique"] {
        assert!(!code.join(absent).exists(), "{absent}");
    }
    assert_eq!(lu(code.join("target/compile")), "gardé");
    assert!(!trace.exists(), "un hook du dépôt a été lancé");
    assert_eq!(
        sortie(&projet.dossier, &["symbolic-ref", "--short", "HEAD"]),
        "master"
    );
    assert_eq!(sortie(&projet.dossier, &["status", "--porcelain"]), "");
}

#[test]
fn REQ086_AC4_AC5_la_copie_recoit_la_memoire_permise_et_elle_seule() {
    let projet = projet();
    let permis = [
        "factory/spec.md",
        "factory/spec-archive.md",
        "factory/plan.md",
        "factory/plan-archive.md",
        "factory/design.md",
        "factory/design-system.md",
        "factory/design-archive.md",
        "factory/design-proposal.md",
        "factory/decisions.md",
        "factory/preparation.md",
        "factory/prise-en-charge.tsv",
        "factory/relectures.tsv",
        "factory/maquettes/V-001.png",
        "factory/maquettes/archive/V-000.png",
        "factory/durees/tests.tsv",
        "factory/suivis/suivi.json",
        "factory/suivis/suivi.js",
        "factory/suivis/suivi-precedent.json",
        "factory/suivis/historique.js",
        "factory/suivis/tests.js",
        "reviews/2026-01-01-revue.md",
        "specs/evolution.md",
        "analyses/1.md",
        "discussions/note-1.md",
    ];
    let interdits = [
        "cle.pem",
        "certificat.pem",
        "jeton",
        "acces",
        "marque",
        "mcp.json",
        "modeles.json",
        "reglages.json",
        "inconnu.txt",
        "factory/inconnu.md",
        "factory/suivis/kanban.json",
        "factory/suivis/kanban.js",
        "factory/suivis/revues.json",
        "factory/suivis/discussion.json",
        "factory/suivis/discussions/fil.json",
        "discussions/autre.md",
        "analyses/2.md",
    ];
    for nom in permis.iter().chain(&interdits) {
        ecrire(
            &projet,
            &format!(".kabiri/{nom}"),
            &format!("contenu de {nom}"),
        );
    }
    symlink("../../jeton", projet.memoire("factory/maquettes/lien.png")).expect("lien");

    let premiere = copie(&projet);
    premiere
        .preparer(1, Some("note-1.md"))
        .expect("préparation");
    let memoire = premiere.code().join(".kabiri");

    let mut attendus: BTreeSet<String> = permis.iter().map(|n| n.to_string()).collect();
    attendus.insert(".gitignore".into());
    assert_eq!(sous(&memoire), attendus);
    for nom in permis {
        assert_eq!(lu(memoire.join(nom)), format!("contenu de {nom}"));
    }
    let dossier = premiere.code().join("..");
    assert_eq!(lu(dossier.join("occupant")), "1");
    let depart: Value =
        serde_json::from_str(&lu(dossier.join("tickets/1/depart.json"))).expect("json");
    let empreintes: BTreeMap<&str, String> = permis
        .iter()
        .map(|nom| {
            let empreinte = digest(&SHA256, format!("contenu de {nom}").as_bytes());
            let hexa = empreinte
                .as_ref()
                .iter()
                .map(|o| format!("{o:02x}"))
                .collect();
            (*nom, hexa)
        })
        .collect();
    let commit = sortie(&projet.dossier, &["rev-parse", "HEAD"]);
    assert_eq!(
        depart,
        json!({"branche": "master", "commit": commit, "memoire": empreintes})
    );

    // Le ticket suivant ne trouve rien de la mémoire du précédent.
    poser(memoire.join("factory/reste.md"), "du ticket 1");
    // Une note au nom trafiqué ne fait rien sortir de la mémoire.
    let seconde = copie(&projet);
    seconde.preparer(2, Some("../jeton")).expect("préparation");
    let mut attendus_2 = attendus;
    attendus_2.remove("analyses/1.md");
    attendus_2.remove("discussions/note-1.md");
    attendus_2.insert("analyses/2.md".into());
    assert_eq!(sous(&memoire), attendus_2);
    assert_eq!(lu(dossier.join("occupant")), "2");
}

#[test]
fn REQ086_AC6_la_memoire_de_la_copie_n_est_jamais_commitee() {
    let projet = projet();
    ecrire(&projet, ".kabiri/factory/spec.md", "spec");
    let code = preparer(&projet, 1);
    assert_eq!(lu(code.join(".kabiri/factory/spec.md")), "spec");
    assert_eq!(lu(code.join(".kabiri/.gitignore")), "*\n");
    sortie(&code, &["add", "-A"]);
    assert_eq!(sortie(&code, &["status", "--porcelain"]), "");
}

#[test]
fn REQ086_AC7_worktreeinclude_copie_les_seuls_fichiers_ignores_qu_il_designe() {
    let projet = projet();
    ecrire(&projet, "suivi.secret", "suivi");
    ecrire(&projet, "retire.secret", "du commit");
    git(&projet, &["add", "-f", "suivi.secret", "retire.secret"]);
    commiter(&projet, "suivi");
    ecrire(&projet, "suivi.secret", "modifié sans commit");
    // Retiré de git sans commit : ignoré ici, mais encore suivi au commit de départ.
    git(&projet, &["rm", "--quiet", "--cached", "retire.secret"]);
    ecrire(&projet, "retire.secret", "du projet");
    ecrire(&projet, ".env", "CLE=1");
    fs::create_dir_all(projet.dossier.join("conf/sous")).expect("conf");
    ecrire(&projet, "conf/sous/local.toml", "local");
    ecrire(&projet, "autre.secret", "non désigné");
    ecrire(&projet, "libre.txt", "pas ignoré");
    // La cible du lien, à côté du projet : le lien mène bien à un fichier.
    poser(projet.dossier.join("../dehors.txt"), "hors du projet");
    symlink("../dehors.txt", projet.dossier.join("lien.secret")).expect("lien");
    ecrire(&projet, ".kabiri/jeton", "jeton");

    // Sans le fichier, rien n'est copié.
    let code = preparer(&projet, 1);
    for absent in [".env", "conf", "autre.secret"] {
        assert!(!code.join(absent).exists(), "{absent}");
    }

    let designes =
        ".env\nconf/\nsuivi.secret\nretire.secret\nlien.secret\nlibre.txt\n.kabiri/\n.git\n";
    ecrire(&projet, ".worktreeinclude", designes);
    // Un reste ignoré, lien vers l'extérieur : il est remplacé, pas suivi.
    let cible = projet.dossier.join("../cible.txt");
    poser(cible.clone(), "intacte");
    symlink(&cible, code.join(".env")).expect("lien");
    preparer(&projet, 2);

    assert_eq!(lu(code.join(".env")), "CLE=1");
    assert!(!code.join(".env").is_symlink());
    assert_eq!(lu(cible), "intacte");
    assert_eq!(lu(code.join("conf/sous/local.toml")), "local");
    assert_eq!(lu(code.join("suivi.secret")), "suivi");
    assert_eq!(lu(code.join("retire.secret")), "du commit");
    for absent in ["autre.secret", "libre.txt", "lien.secret", ".kabiri/jeton"] {
        assert!(code.join(absent).symlink_metadata().is_err(), "{absent}");
    }
}

#[test]
fn REQ086_AC9_sans_depot_sans_commit_ou_avec_un_sous_module_pas_de_copie() {
    let vide = Projet::nouveau();
    assert!(!possible(&vide.dossier).expect("sans dépôt"));
    git(&vide, &["init", "--quiet"]);
    assert!(!possible(&vide.dossier).expect("sans commit"));
    let projet = projet();
    assert!(possible(&projet.dossier).expect("un commit"));
    let commit = sortie(&projet.dossier, &["rev-parse", "HEAD"]);
    let entree = format!("160000,{commit},module");
    git(&projet, &["update-index", "--add", "--cacheinfo", &entree]);
    git(&projet, &["commit", "--quiet", "-m", "sous-module"]);
    assert!(!possible(&projet.dossier).expect("sous-module"));
}

#[test]
fn REQ086_AC10_une_copie_effacee_ou_coupee_est_recreee() {
    let projet = projet();
    let code = preparer(&projet, 1);

    fs::remove_dir_all(&code).expect("effacée");
    assert_eq!(preparer(&projet, 2), code);
    assert_eq!(lu(code.join("main.rs")), "fn main() {}\n");

    // Sans son `.git`, la copie ne laisse pas git remonter vers un autre dépôt.
    fs::remove_file(code.join(".git")).expect("sans .git");
    poser(code.join("reste"), "reste");
    preparer(&projet, 3);
    assert_eq!(
        sortie(&code, &["symbolic-ref", "--short", "HEAD"]),
        "kabiri/ticket-3"
    );

    // Une création coupée : entrée verrouillée par git, dossier à moitié fait.
    let admin = PathBuf::from(sortie(&code, &["rev-parse", "--absolute-git-dir"]));
    poser(admin.join("locked"), "initializing");
    fs::remove_dir_all(&code).expect("coupée");
    preparer(&projet, 4);
    assert_eq!(lu(code.join("main.rs")), "fn main() {}\n");
}

#[test]
fn REQ086_AC10_un_projet_deplace_retrouve_sa_copie() {
    let mut projet = projet();
    let ancienne = preparer(&projet, 1);
    poser(ancienne.join("target/compile"), "gardé");
    let nouveau = projet.dossier.with_file_name("ailleurs");
    fs::rename(&projet.dossier, &nouveau).expect("déplacement");
    projet.dossier = nouveau;

    // Le verrou de l'ancien dossier est tenu : il n'est pas renommé avant d'être libre.
    let verrou = File::options()
        .write(true)
        .open(ancienne.with_file_name("verrou"))
        .expect("verrou");
    verrou.lock().expect("verrou libre");
    let deplacee = copie(&projet);
    let (fini, preparation) = channel();
    let fil = thread::spawn(move || {
        deplacee.preparer(2, None).expect("préparation");
        fini.send(deplacee.code()).expect("envoi");
    });
    let attente = preparation.recv_timeout(Duration::from_millis(300));
    assert_eq!(attente, Err(RecvTimeoutError::Timeout));
    assert!(ancienne.exists(), "renommée sous un verrou tenu");
    drop(verrou);
    let code = preparation
        .recv_timeout(Duration::from_secs(30))
        .expect("préparée");
    fil.join().expect("fil");

    assert_ne!(code, ancienne);
    assert!(!ancienne.exists());
    assert_eq!(copies(&projet).len(), 1);
    assert_eq!(lu(code.join("target/compile")), "gardé");
    assert_eq!(
        sortie(&code, &["symbolic-ref", "--short", "HEAD"]),
        "kabiri/ticket-2"
    );
}

#[test]
fn REQ086_AC10_deux_worktrees_d_un_depot_gardent_chacun_leur_copie() {
    let mut projet = projet();
    let premier = projet.dossier.clone();
    let second = premier.with_file_name("second");
    let chemin = second.to_str().expect("chemin");
    git(&projet, &["worktree", "add", "--quiet", chemin]);
    let tenue = copie(&projet);
    // Un ticket est en cours sur le premier : son verrou est tenu.
    let _verrou = tenue.preparer(1, None).expect("préparation");
    poser(tenue.code().join("travail"), "du premier");

    projet.dossier = second;
    let autre = preparer(&projet, 2);

    assert_ne!(autre, tenue.code());
    assert_eq!(lu(tenue.code().join("travail")), "du premier");
    assert_eq!(copies(&projet).len(), 2);
    let branche = ["symbolic-ref", "--short", "HEAD"];
    assert_eq!(sortie(&tenue.code(), &branche), "kabiri/ticket-1");
    assert_eq!(sortie(&autre, &branche), "kabiri/ticket-2");
}

#[test]
fn REQ086_AC10_un_projet_recopie_en_a_une_neuve() {
    let mut projet = projet();
    let originale = preparer(&projet, 1);
    poser(originale.join("travail"), "du projet d'origine");
    let recopie = projet.dossier.with_file_name("recopie");
    let statut = Command::new("cp")
        .arg("-a")
        .args([&projet.dossier, &recopie])
        .status()
        .expect("cp");
    assert!(statut.success());
    projet.dossier = recopie;

    let neuve = preparer(&projet, 1);

    assert_ne!(neuve, originale);
    assert_eq!(copies(&projet).len(), 2);
    assert_eq!(lu(originale.join("travail")), "du projet d'origine");
    assert!(!neuve.join("travail").exists());
    let depot = sortie(&neuve, &["rev-parse", "--git-common-dir"]);
    let attendu = projet.dossier.join(".git").canonicalize().expect(".git");
    assert_eq!(Path::new(&depot), attendu);
}

#[test]
fn REQ086_AC10_sans_branche_ou_sans_copie_possible_la_cause_est_dite_et_le_projet_ne_change_pas() {
    let projet = projet();
    let photo = || {
        (
            sortie(&projet.dossier, &["for-each-ref"]),
            sortie(&projet.dossier, &["worktree", "list"]),
            sous(&projet.dossier),
        )
    };
    git(&projet, &["checkout", "--quiet", "--detach"]);
    let avant = photo();
    let cause = copie(&projet).preparer(1, None).expect_err("sans branche");
    assert_eq!(
        cause.to_string(),
        "le projet n'est sur aucune branche : reviens sur une branche, puis réessaie"
    );
    assert_eq!(photo(), avant);
    assert!(!copie(&projet).code().exists());

    git(&projet, &["checkout", "--quiet", "master"]);
    // Le dossier d'état est un fichier : rien ne peut y être créé.
    fs::remove_dir_all(etat(&projet)).expect("état effacé");
    poser(etat(&projet), "");
    let avant = photo();
    let cause = copie(&projet)
        .preparer(1, None)
        .expect_err("état impossible");
    let debut = "Impossible de préparer la copie de travail : ";
    assert!(cause.to_string().starts_with(debut), "{cause}");
    assert_eq!(photo(), avant);
}
