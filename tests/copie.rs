//! La copie de travail (`kabiri::copie`), préparée pour un ticket neuf sur un vrai dépôt.
#![allow(non_snake_case)]

mod commun;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Barrier;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use commun::depot::{
    commiter, committer_en_session, copie, en_developpement, etat, lu, poser, projet, references,
    sortie,
};
use commun::{Projet, ecrire, git};
use kabiri::copie::{Copie, possible};
use serde_json::{Value, json};

/// Prépare la copie pour le ticket `id` et rend son dossier de code, verrou relâché.
fn preparer(projet: &Projet, id: u64) -> PathBuf {
    let copie = copie(projet);
    copie.occuper(id, true, None).expect("préparation");
    copie.code()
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
    let verrou = premiere.occuper(1, true, None).expect("préparation");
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
    committer_en_session(&code, "t1");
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
        .occuper(1, true, Some("note-1.md"))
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
    let mut depart = depart;
    depart.as_object_mut().expect("objet").remove("date");
    assert_eq!(
        depart,
        json!({"branche": "master", "commit": commit, "memoire": empreintes})
    );

    // Le ticket suivant ne trouve rien de la mémoire du précédent.
    poser(memoire.join("factory/reste.md"), "du ticket 1");
    // Une note au nom trafiqué ne fait rien sortir de la mémoire.
    let seconde = copie(&projet);
    seconde
        .occuper(2, true, Some("../jeton"))
        .expect("préparation");
    let mut attendus_2 = attendus;
    attendus_2.remove("analyses/1.md");
    attendus_2.remove("discussions/note-1.md");
    attendus_2.insert("analyses/2.md".into());
    assert_eq!(sous(&memoire), attendus_2);
    assert_eq!(lu(dossier.join("occupant")), "2");
}

#[test]
fn REQ092_AC1_le_texte_de_depart_de_la_memoire_est_garde_avec_sa_date() {
    let projet = projet();
    let textes = [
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
    ];
    let sans_texte = [
        "factory/suivis/suivi.json",
        "factory/suivis/suivi.js",
        "factory/suivis/suivi-precedent.json",
        "factory/suivis/historique.js",
        "factory/suivis/tests.js",
        "factory/maquettes/V-001.png",
        "specs/evolution.md",
        "analyses/1.md",
    ];
    for nom in textes.iter().chain(&sans_texte) {
        ecrire(&projet, &format!(".kabiri/{nom}"), &format!("départ {nom}"));
    }
    let copie = copie(&projet);
    let tenue = copie.code().join("..");
    // Ce qu'a laissé une préparation coupée.
    poser(tenue.join("tickets/1/depart/factory/reste.md"), "coupée");

    let avant = maintenant();
    copie.occuper(1, true, None).expect("préparation");
    let apres = maintenant();

    let depart: Value =
        serde_json::from_str(&lu(tenue.join("tickets/1/depart.json"))).expect("json");
    let date = depart["date"].as_str().expect("date");
    assert_eq!(date.len(), 20, "{date}");
    assert!((avant.as_str()..=apres.as_str()).contains(&date), "{date}");
    for nom in textes.iter().chain(&sans_texte) {
        assert!(depart["memoire"][nom].is_string(), "empreinte de {nom}");
    }

    // La session change la mémoire, puis le ticket est mis de côté : le départ reste.
    poser(copie.code().join(".kabiri/factory/spec.md"), "du ticket");
    copie.occuper(2, true, None).expect("préparation");
    let texte = |nom: &str| copie.texte_de_depart(1, nom).expect("lecture");
    for nom in textes {
        assert_eq!(texte(nom), Some(format!("départ {nom}")));
    }
    for nom in sans_texte.iter().chain(&["factory/reste.md"]) {
        assert_eq!(texte(nom), None, "{nom}");
    }

    // Refait à neuf sans ce fichier, son ancien texte ne reste pas.
    fs::remove_file(projet.memoire("factory/design.md")).expect("design");
    copie.occuper(1, true, None).expect("préparation");
    assert_eq!(texte("factory/design.md"), None);
}

/// L'heure UTC, comme Kabiri l'écrit.
fn maintenant() -> String {
    let mut date = Command::new("date");
    let sortie = date.args(["-u", "+%Y-%m-%dT%H:%M:%SZ"]).output();
    commun::reussie(sortie.expect("date")).trim().to_string()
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
        deplacee.occuper(2, true, None).expect("préparation");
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
    let _verrou = tenue.occuper(1, true, None).expect("préparation");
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
    let cause = copie(&projet)
        .occuper(1, true, None)
        .expect_err("sans branche");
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
        .occuper(1, true, None)
        .expect_err("état impossible");
    let debut = "Impossible de préparer la copie de travail : ";
    assert!(cause.to_string().starts_with(debut), "{cause}");
    assert_eq!(photo(), avant);
}

/// Le travail du ticket 1 dans la copie : un commit, puis des fichiers modifiés, nouveaux (dont
/// ceux de dépôts imbriqués) et supprimés, et sa mémoire.
fn travailler(projet: &Projet) -> PathBuf {
    ecrire(projet, "a_supprimer.rs", "à supprimer");
    ecrire(projet, ".kabiri/factory/spec.md", "spec du projet");
    commiter(projet, "de quoi travailler");
    let code = preparer(projet, 1);
    poser(code.join("commite.rs"), "commité");
    sortie(&code, &["add", "commite.rs"]);
    committer_en_session(&code, "t1");
    poser(code.join("main.rs"), "modifié");
    poser(code.join("neuf/nouveau.rs"), "nouveau");
    // Ignoré, mais ajouté par la session.
    poser(code.join("conf/force.txt"), "forcé");
    sortie(&code, &["add", "-f", "conf/force.txt"]);
    fs::remove_file(code.join("a_supprimer.rs")).expect("suppression");
    // Sans commit, puis avec un commit : git ne prendrait ni l'un ni l'autre tels quels.
    for depot in ["vide", "plein"] {
        poser(code.join(depot).join("f"), depot);
        sortie(&code.join(depot), &["init", "--quiet"]);
    }
    sortie(&code.join("plein"), &["add", "f"]);
    committer_en_session(&code.join("plein"), "plein");
    poser(code.join(".kabiri/factory/spec.md"), "spec du ticket 1");
    code
}

/// Le travail de `travailler` est dans la copie, tel qu'il était : rien n'est commité.
fn verifier_le_travail(code: &Path) {
    assert_eq!(
        sortie(code, &["symbolic-ref", "--short", "HEAD"]),
        "kabiri/ticket-1"
    );
    assert_eq!(sortie(code, &["log", "-1", "--format=%s"]), "t1");
    assert_eq!(
        sortie(code, &["status", "--porcelain", "-uall"]),
        "D a_supprimer.rs\nA  conf/force.txt\n M main.rs\n?? neuf/nouveau.rs\n?? plein/f\n?? vide/f"
    );
    assert_eq!(lu(code.join("main.rs")), "modifié");
    assert_eq!(lu(code.join("neuf/nouveau.rs")), "nouveau");
    assert_eq!(lu(code.join("commite.rs")), "commité");
    assert_eq!(lu(code.join("conf/force.txt")), "forcé");
    assert_eq!(lu(code.join("plein/f")), "plein");
    assert_eq!(lu(code.join("vide/f")), "vide");
    assert_eq!(lu(code.join(".kabiri/factory/spec.md")), "spec du ticket 1");
}

fn memoire_lue(projet: &Projet, id: u64) -> Option<String> {
    let memoire = copie(projet).memoire_de(id)?;
    Some(lu(memoire.chemin("factory/spec.md")))
}

fn occuper(projet: &Projet, id: u64, neuf: bool) {
    let occupee = copie(projet).occuper(id, neuf, None);
    occupee.unwrap_or_else(|e| panic!("ticket {id} : {e}"));
}

#[test]
fn REQ088_AC1_le_travail_mis_de_cote_est_entier_et_le_projet_ne_recoit_rien() {
    let projet = projet();
    let code = travailler(&projet);
    let tete = sortie(&projet.dossier, &["rev-parse", "master"]);
    let branche = sortie(&code, &["rev-parse", "HEAD"]);
    let fichiers = commun::fichiers(&projet.dossier.join(".kabiri"));
    assert_eq!(memoire_lue(&projet, 1).as_deref(), Some("spec du ticket 1"));

    occuper(&projet, 2, true);

    // Le projet n'a ni commit, ni fichier, ni mémoire du ticket.
    assert_eq!(sortie(&projet.dossier, &["rev-parse", "master"]), tete);
    assert_eq!(sortie(&projet.dossier, &["status", "--porcelain"]), "");
    assert_eq!(lu(projet.dossier.join("main.rs")), "fn main() {}\n");
    assert_eq!(commun::fichiers(&projet.dossier.join(".kabiri")), fichiers);

    // Sa branche, ses fichiers non commités et sa mémoire sont gardés.
    let travail = "refs/kabiri/travail/1";
    assert!(references(&projet).contains(travail), "référence");
    let git = |args: &[&str]| sortie(&projet.dossier, args);
    assert_eq!(git(&["rev-parse", "kabiri/ticket-1"]), branche);
    assert_eq!(git(&["rev-parse", &format!("{travail}^")]), branche);
    assert_eq!(
        git(&["log", "-1", "--format=%an %cn", travail]),
        "Kabiri Kabiri"
    );
    assert_eq!(
        git(&["diff", "--name-status", "kabiri/ticket-1", travail]),
        "D\ta_supprimer.rs\nA\tconf/force.txt\nM\tmain.rs\nA\tneuf/nouveau.rs\nA\tplein/f\nA\tvide/f"
    );
    assert_eq!(memoire_lue(&projet, 1).as_deref(), Some("spec du ticket 1"));
    assert_eq!(memoire_lue(&projet, 2).as_deref(), Some("spec du projet"));
    assert_eq!(sortie(&code, &["status", "--porcelain"]), "");
}

#[test]
fn REQ088_AC2_le_travail_est_repris_tel_quel_apres_d_autres_tickets() {
    let projet = projet();
    ecrire(&projet, ".worktreeinclude", ".env\n");
    ecrire(&projet, ".env", "CLE=1");
    let code = travailler(&projet);
    // Encore en place : rien ne bouge, et rien n'est mis de côté.
    let avant = commun::fichiers(&code);
    occuper(&projet, 1, false);
    assert_eq!(commun::fichiers(&code), avant);
    assert!(!references(&projet).contains("refs/kabiri/travail"));

    occuper(&projet, 2, true);
    poser(code.join("main.rs"), "du ticket 2");
    ecrire(&projet, "avance.rs", "la branche avance");
    commiter(&projet, "avance");
    occuper(&projet, 3, true);

    occuper(&projet, 1, false);

    verifier_le_travail(&code);
    assert!(!code.join("avance.rs").exists());
    assert_eq!(lu(code.join(".env")), "CLE=1");
    assert_eq!(memoire_lue(&projet, 1).as_deref(), Some("spec du ticket 1"));
    assert!(code.parent().expect("dossier").join("occupant").is_file());
    // Celui qu'il remplace est mis de côté à son tour.
    assert!(references(&projet).contains("refs/kabiri/travail/3"));

    // La copie effacée pendant que le travail est de côté.
    occuper(&projet, 2, false);
    fs::remove_dir_all(&code).expect("copie effacée");
    occuper(&projet, 1, false);
    verifier_le_travail(&code);
}

#[test]
fn REQ088_AC2_un_travail_introuvable_est_dit_et_rien_n_est_refait() {
    let projet = projet();
    let code = travailler(&projet);
    occuper(&projet, 2, true);
    let dossier = code.parent().expect("dossier");
    let refus = |cause: &str| {
        let erreur = copie(&projet).occuper(1, false, None).expect_err(cause);
        assert_eq!(
            erreur.to_string(),
            format!(
                "Impossible de préparer la copie de travail : le travail gardé du ticket #1 est \
                 introuvable : {cause}"
            )
        );
        // La copie reste au ticket 2, ou à personne.
        assert_eq!(
            sortie(&code, &["symbolic-ref", "--short", "HEAD"]),
            "kabiri/ticket-2"
        );
        assert!(!code.join("neuf").exists());
    };
    let git = |args: &[&str]| sortie(&projet.dossier, args);

    let memoire = dossier.join("tickets/1/memoire");
    let ailleurs = dossier.join("ailleurs");
    assert!(memoire.is_dir(), "mémoire mise de côté");
    fs::rename(&memoire, &ailleurs).expect("mémoire retirée");
    refus("sa mémoire n'est plus là");
    fs::rename(&ailleurs, &memoire).expect("mémoire rendue");

    let travail = git(&["rev-parse", "refs/kabiri/travail/1"]);
    git(&["update-ref", "-d", "refs/kabiri/travail/1"]);
    refus("ses fichiers non commités ne sont plus là");
    git(&["update-ref", "refs/kabiri/travail/1", &travail]);

    git(&["branch", "--quiet", "-D", "kabiri/ticket-1"]);
    refus("sa branche kabiri/ticket-1 n'est plus là");
}

#[test]
fn REQ088_AC2_une_copie_effacee_avec_le_travail_en_place_ne_le_refait_pas() {
    let projet = projet();
    let code = travailler(&projet);
    fs::remove_dir_all(&code).expect("copie effacée");
    let erreur = copie(&projet).occuper(1, false, None).expect_err("perdu");
    assert!(
        erreur
            .to_string()
            .ends_with("la copie de travail n'est plus là"),
        "{erreur}"
    );
    assert!(!code.exists());

    // Le ticket suivant passe, et le travail perdu reste dit perdu.
    occuper(&projet, 2, true);
    let erreur = copie(&projet).occuper(1, false, None).expect_err("perdu");
    assert!(erreur.to_string().contains("introuvable"), "{erreur}");
    assert_eq!(memoire_lue(&projet, 1), None);
}

/// Il ne reste rien du ticket : branche, référence, dossier ni mémoire.
fn verifier_efface(projet: &Projet, code: &Path, id: u64) {
    let restes = references(projet);
    assert!(!restes.contains(&format!("kabiri/ticket-{id}")), "{restes}");
    assert!(
        !restes.contains(&format!("kabiri/travail/{id}")),
        "{restes}"
    );
    assert!(!code.with_file_name("tickets").join(id.to_string()).exists());
    assert_eq!(memoire_lue(projet, id), None);
}

#[test]
fn REQ088_AC7_nettoyer_efface_tout_le_travail_des_tickets_qui_ne_sont_pas_gardes() {
    let projet = projet();
    let code = travailler(&projet);
    occuper(&projet, 2, true);
    occuper(&projet, 3, true);
    poser(code.join("du-ticket-3"), "3");

    // La copie occupée : rien n'est fait.
    let verrou = copie(&projet).occuper(3, false, None).expect("verrou");
    copie(&projet).nettoyer(|| Ok(vec![])).expect("laissé");
    assert!(references(&projet).contains("refs/kabiri/travail/1"));
    assert!(code.join("du-ticket-3").exists());
    drop(verrou);

    // Le ticket 1, mis de côté, est supprimé ; le 2 et le 3, en place, sont gardés.
    copie(&projet)
        .nettoyer(|| Ok(vec![2, 3]))
        .expect("nettoyage");
    verifier_efface(&projet, &code, 1);
    assert!(references(&projet).contains("refs/kabiri/travail/2"));
    assert_eq!(memoire_lue(&projet, 2).as_deref(), Some("spec du projet"));
    assert_eq!(lu(code.join("du-ticket-3")), "3");

    // Celui qui occupe la copie : ses fichiers et sa mémoire partent aussi.
    copie(&projet).nettoyer(|| Ok(vec![2])).expect("nettoyage");
    verifier_efface(&projet, &code, 3);
    assert!(!code.join("du-ticket-3").exists());
    assert!(!code.join(".kabiri").exists());
    assert!(!code.with_file_name("occupant").exists());
    assert_eq!(sortie(&projet.dossier, &["status", "--porcelain"]), "");
    occuper(&projet, 2, false);
    assert_eq!(memoire_lue(&projet, 2).as_deref(), Some("spec du projet"));
}

#[test]
fn REQ088_AC8_une_mise_de_cote_coupee_garde_le_travail_entier() {
    // Coupée après la référence, puis après le déplacement de la mémoire.
    for memoire_deplacee in [false, true] {
        for suivant_d_abord in [false, true] {
            let projet = projet();
            let code = travailler(&projet);
            let dossier = code.parent().expect("dossier");
            let avant = commun::fichiers(&code);
            // Ancienne référence, et les verrous d'un git arrêté net.
            git(&projet, &["update-ref", "refs/kabiri/travail/1", "HEAD"]);
            poser(projet.dossier.join(".git/refs/kabiri/travail/1.lock"), "");
            poser(dossier.join("tickets/1/index.lock"), "");
            if memoire_deplacee {
                fs::rename(code.join(".kabiri"), dossier.join("tickets/1/memoire"))
                    .expect("déplacement");
            }
            if !suivant_d_abord {
                occuper(&projet, 1, false);
                assert_eq!(commun::fichiers(&code), avant);
            }

            occuper(&projet, 2, true);
            assert_eq!(memoire_lue(&projet, 1).as_deref(), Some("spec du ticket 1"));
            occuper(&projet, 1, false);
            verifier_le_travail(&code);
        }
    }
}

#[test]
fn REQ088_AC8_aucun_ticket_ne_commence_si_le_travail_du_precedent_n_est_pas_en_surete() {
    let projet = projet();
    let code = travailler(&projet);
    // La mémoire ne peut pas être mise de côté : sa place est prise.
    let place = code.with_file_name("tickets").join("1/memoire");
    poser(place.clone(), "");
    let avant = commun::fichiers(&code);

    let erreur = copie(&projet)
        .occuper(2, true, None)
        .expect_err("place prise");

    let debut = "Impossible de préparer la copie de travail : ";
    assert!(erreur.to_string().starts_with(debut), "{erreur}");
    assert_eq!(commun::fichiers(&code), avant);
    assert_eq!(lu(code.with_file_name("occupant")), "1");
    fs::remove_file(place).expect("place rendue");
    occuper(&projet, 2, true);
    occuper(&projet, 1, false);
    verifier_le_travail(&code);
}

#[test]
fn REQ088_AC8_une_reprise_coupee_garde_le_travail_entier() {
    let projet = projet();
    let code = travailler(&projet);
    let dossier = code.parent().expect("dossier");
    occuper(&projet, 2, true);

    // Coupée au milieu des fichiers rendus : personne n'occupe encore la copie.
    fs::remove_file(dossier.join("occupant")).expect("occupant");
    fs::remove_dir_all(code.join(".kabiri")).expect("mémoire du 2");
    poser(code.join("main.rs"), "à moitié");
    poser(code.join("neuf/nouveau.rs"), "nou");
    let admin = sortie(&code, &["rev-parse", "--absolute-git-dir"]);
    poser(Path::new(&admin).join("index.lock"), "");
    occuper(&projet, 1, false);
    verifier_le_travail(&code);

    // Coupée juste avant le retour de la mémoire.
    let memoire = dossier.join("tickets/1/memoire");
    fs::rename(code.join(".kabiri"), &memoire).expect("déplacement");
    occuper(&projet, 1, false);
    verifier_le_travail(&code);
    assert!(!memoire.exists());
}

#[test]
fn REQ088_AC8_un_effacement_coupe_est_fini_au_nettoyage_suivant() {
    // Coupé après la copie vidée, après la branche, puis après la référence.
    for etape in 0..3 {
        let projet = projet();
        let code = travailler(&projet);
        if etape > 0 {
            occuper(&projet, 2, true);
        }
        let git_projet = |args: &[&str]| git(&projet, args);
        match etape {
            0 => {
                sortie(&code, &["checkout", "--quiet", "--detach", "--force"]);
                sortie(&code, &["clean", "--quiet", "-ffd"]);
            }
            _ => git_projet(&["branch", "--quiet", "-D", "kabiri/ticket-1"]),
        }
        if etape == 2 {
            git_projet(&["update-ref", "-d", "refs/kabiri/travail/1"]);
        }

        copie(&projet).nettoyer(|| Ok(vec![2])).expect("nettoyage");

        verifier_efface(&projet, &code, 1);
    }
}

#[test]
fn REQ088_AC8_une_copie_effacee_n_empeche_pas_d_effacer_le_travail() {
    let projet = projet();
    let code = travailler(&projet);
    fs::remove_dir_all(&code).expect("copie effacée");
    copie(&projet).nettoyer(|| Ok(vec![])).expect("nettoyage");
    verifier_efface(&projet, &code, 1);
}

#[test]
fn REQ088_AC8_un_ticket_refait_a_neuf_oublie_son_ancien_travail() {
    let projet = projet();
    let code = travailler(&projet);
    occuper(&projet, 2, true);
    // « Repartir de zéro » sans que le nettoyage ait eu lieu.
    occuper(&projet, 1, true);
    assert_eq!(sortie(&code, &["status", "--porcelain"]), "");
    assert_eq!(memoire_lue(&projet, 1).as_deref(), Some("spec du projet"));
    occuper(&projet, 3, true);
    assert_eq!(memoire_lue(&projet, 1).as_deref(), Some("spec du projet"));
}

#[test]
fn REQ088_AC7_AC8_une_preparation_en_echec_ou_coupee_reste_effacable() {
    let projet = projet();
    let code = travailler(&projet);
    occuper(&projet, 2, true);
    // « Repartir de zéro » échoue : la mémoire du projet ne se lit pas.
    let plan = projet.memoire("factory/plan.md");
    poser(plan.clone(), "plan");
    let droits = |mode| std::os::unix::fs::PermissionsExt::from_mode(mode);
    fs::set_permissions(&plan, droits(0o000)).expect("droits");
    copie(&projet)
        .occuper(1, true, None)
        .expect_err("illisible");
    fs::set_permissions(&plan, droits(0o644)).expect("droits");
    assert!(references(&projet).contains("kabiri/ticket-1"));
    assert_eq!(memoire_lue(&projet, 1), None);

    copie(&projet).nettoyer(|| Ok(vec![2])).expect("nettoyage");

    verifier_efface(&projet, &code, 1);
}

#[test]
fn REQ088_AC8_un_ticket_dont_la_branche_resiste_ne_retient_pas_les_suivants() {
    let projet = projet();
    let code = travailler(&projet);
    occuper(&projet, 2, true);
    occuper(&projet, 3, true);
    // La branche du ticket 1 est extraite dans le projet : git refuse de la supprimer.
    git(&projet, &["checkout", "--quiet", "kabiri/ticket-1"]);

    let erreur = copie(&projet)
        .nettoyer(|| Ok(vec![3]))
        .expect_err("branche extraite");

    assert!(erreur.to_string().contains("kabiri/ticket-1"), "{erreur}");
    verifier_efface(&projet, &code, 2);
    git(&projet, &["checkout", "--quiet", "master"]);
    copie(&projet).nettoyer(|| Ok(vec![3])).expect("nettoyage");
    verifier_efface(&projet, &code, 1);
}

/// L'emplacement donné au ticket `id`, et son verrou, tenu tant que le ticket s'y développe.
fn reserver(projet: &Projet, id: u64, neuf: bool) -> (Copie, File) {
    let reserve = copie(projet).reserver(id, neuf, None);
    reserve.unwrap_or_else(|e| panic!("ticket {id} : {e}"))
}

/// Le nom du dossier de code de cet emplacement.
fn nom(copie: &Copie) -> String {
    let code = copie.code();
    let nom = code.file_name().expect("nom").to_str().expect("texte");
    nom.to_string()
}

fn branche(code: &Path) -> String {
    sortie(code, &["symbolic-ref", "--short", "HEAD"])
}

#[test]
fn REQ086_AC3_la_seconde_copie_nait_au_premier_besoin_et_rien_n_est_partage() {
    let projet = projet();
    ecrire(&projet, ".kabiri/factory/spec.md", "spec du projet");

    // Libérée, la première sert au ticket suivant : la seconde n'est pas créée.
    drop(reserver(&projet, 1, true));
    let (premiere, verrou_1) = reserver(&projet, 2, true);
    let dossier = premiere.code().parent().expect("dossier").to_path_buf();
    assert_eq!(nom(&premiere), "code");
    assert!(!dossier.join("code-2").exists());
    assert!(!dossier.join("verrou-2").exists());
    assert_eq!(copie(&projet).toutes().len(), 1);

    // La première tenue, un second développement a la sienne.
    let (seconde, verrou_2) = reserver(&projet, 3, true);
    assert_eq!(seconde.code(), dossier.join("code-2"));
    assert_eq!(lu(dossier.join("occupant")), "2");
    assert_eq!(lu(dossier.join("occupant-2")), "3");
    assert_eq!(copie(&projet).toutes().len(), 2);
    poser(premiere.code().join("main.rs"), "du ticket 2");
    poser(premiere.code().join(".kabiri/factory/spec.md"), "spec du 2");
    assert_eq!(lu(seconde.code().join("main.rs")), "fn main() {}\n");
    assert_eq!(
        lu(seconde.code().join(".kabiri/factory/spec.md")),
        "spec du projet"
    );

    // Jamais de troisième.
    let refus = copie(&projet).reserver(4, true, None).err();
    let refus = refus.expect("deux copies au plus").to_string();
    assert!(
        refus.contains("aucune copie de travail n'est libre"),
        "{refus}"
    );
    assert_eq!(copie(&projet).toutes().len(), 2);

    // Avant un ticket neuf, la seconde revient au commit de départ ; l'ignoré reste.
    let code = seconde.code();
    poser(code.join("du-ticket-3.rs"), "3");
    poser(code.join("main.rs"), "du ticket 3");
    poser(code.join("target/compile"), "gardé");
    drop(verrou_2);
    ecrire(&projet, "avance.rs", "la branche avance");
    commiter(&projet, "avance");
    let (suivante, _verrou_2) = reserver(&projet, 4, true);
    assert_eq!(suivante.code(), code);
    assert_eq!(branche(&code), "kabiri/ticket-4");
    assert_eq!(
        sortie(&code, &["rev-parse", "HEAD"]),
        sortie(&projet.dossier, &["rev-parse", "master"])
    );
    assert_eq!(sortie(&code, &["status", "--porcelain"]), "");
    assert!(!code.join("du-ticket-3.rs").exists());
    assert_eq!(lu(code.join("main.rs")), "fn main() {}\n");
    assert_eq!(lu(code.join("target/compile")), "gardé");
    assert_eq!(lu(premiere.code().join("main.rs")), "du ticket 2");
    drop(verrou_1);
}

#[test]
fn REQ088_AC2_le_travail_est_repris_tel_quel_dans_l_autre_copie() {
    let projet = projet();
    let ancien = travailler(&projet);
    let (prise, _verrou) = reserver(&projet, 2, true);
    assert_eq!(prise.code(), ancien, "le travail du 1 est mis de côté");

    let (reprise, verrou) = reserver(&projet, 1, false);

    assert_eq!(nom(&reprise), "code-2");
    verifier_le_travail(&reprise.code());
    assert_eq!(branche(&ancien), "kabiri/ticket-2");
    let note = ancien.with_file_name("tickets").join("1/emplacement");
    assert_eq!(lu(note), "code-2");
    drop(verrou);
    // Kabiri relancé : le travail est là où il a été repris.
    let relu = copie(&projet).pour(1).expect("emplacement");
    assert_eq!(relu.code(), reprise.code());
    let en_place = copie(&projet).du_ticket(1).expect("lecture");
    assert_eq!(en_place.expect("en place").code(), reprise.code());
    verifier_le_travail(&relu.code());
}

#[test]
fn REQ088_AC2_une_branche_restee_sortie_dans_l_autre_copie_ne_retient_pas_la_reprise() {
    let projet = projet();
    let code = travailler(&projet);
    drop(reserver(&projet, 2, true));
    occuper(&projet, 1, false);
    // Le ticket 2 ne se reprend pas : la copie reste sur la branche du 1, à personne.
    fs::remove_dir_all(code.with_file_name("tickets").join("2/memoire")).expect("mémoire");
    copie(&projet)
        .occuper(2, false, None)
        .expect_err("introuvable");
    assert!(!code.with_file_name("occupant").exists());
    assert_eq!(branche(&code), "kabiri/ticket-1");
    let tenue = File::open(code.with_file_name("verrou")).expect("verrou");
    tenue.lock().expect("libre");

    let (reprise, _verrou) = reserver(&projet, 1, false);

    assert_eq!(nom(&reprise), "code-2");
    verifier_le_travail(&reprise.code());
}

#[test]
fn REQ096_AC5_deux_tickets_reserves_en_meme_temps_n_ont_jamais_la_meme_copie() {
    let projet = projet();
    // Les deux places existent et se libèrent ensemble.
    let premiere = reserver(&projet, 1, true);
    let seconde = reserver(&projet, 2, true);
    drop((premiere, seconde));
    for tour in 0..3 {
        let depart = Barrier::new(2);
        let reserves: Vec<(Copie, File)> = thread::scope(|fils| {
            let fils: Vec<_> = [3 + 2 * tour, 4 + 2 * tour]
                .map(|id| {
                    let (projet, depart) = (&projet, &depart);
                    fils.spawn(move || {
                        let copie = copie(projet);
                        depart.wait();
                        let reserve = copie.reserver(id, true, None);
                        reserve.unwrap_or_else(|e| panic!("ticket {id} : {e}"))
                    })
                })
                .into_iter()
                .collect();
            fils.into_iter().map(|f| f.join().expect("fil")).collect()
        });
        let noms: BTreeSet<String> = reserves.iter().map(|(c, _)| nom(c)).collect();
        assert_eq!(noms, ["code".to_string(), "code-2".to_string()].into());
    }
}

#[test]
fn REQ096_AC5_un_meme_ticket_n_est_jamais_developpe_deux_fois() {
    let projet = projet();
    let depart = Barrier::new(2);
    let reserves: Vec<Result<(Copie, File), String>> = thread::scope(|fils| {
        let fils: Vec<_> = [(); 2]
            .map(|()| {
                fils.spawn(|| {
                    let copie = copie(&projet);
                    depart.wait();
                    copie.reserver(1, true, None).map_err(|e| e.to_string())
                })
            })
            .into_iter()
            .collect();
        fils.into_iter().map(|f| f.join().expect("fil")).collect()
    });
    let refus: Vec<&String> = reserves.iter().filter_map(|r| r.as_ref().err()).collect();
    assert_eq!(refus.len(), 1, "un seul des deux l'a");
    assert!(
        refus[0].ends_with("le ticket #1 est déjà en développement"),
        "{}",
        refus[0]
    );
    assert_eq!(copie(&projet).toutes().len(), 1);
}

#[test]
fn REQ096_AC5_la_copie_d_un_ticket_en_developpement_n_est_pas_prise_meme_libre() {
    let projet = projet();
    drop(reserver(&projet, 1, true));
    // Sa session est coupée : le verrou est libre, le ticket reste dans « Développement ».
    en_developpement(&projet, 1);
    let donnee = copie(&projet).pour(2).expect("emplacement");
    assert_eq!(nom(&donnee), "code-2");
    assert_eq!(nom(&copie(&projet).pour(1).expect("la sienne")), "code");

    let (autre, _verrou) = reserver(&projet, 2, true);
    assert_eq!(nom(&autre), "code-2");
    assert_eq!(branche(&copie(&projet).code()), "kabiri/ticket-1");
    let en_place = copie(&projet).du_ticket(1).expect("lecture");
    assert_eq!(nom(&en_place.expect("toujours en place")), "code");
}

#[test]
fn REQ100_AC4_un_travail_d_avant_la_mise_a_jour_retrouve_sa_copie() {
    let projet = projet();
    // La disposition d'avant : `code/`, `verrou`, `occupant`, et aucun emplacement noté.
    let code = travailler(&projet);
    let dossier = code.parent().expect("dossier");
    for nom in ["code", "verrou", "occupant"] {
        assert!(dossier.join(nom).exists(), "{nom}");
    }
    let note = dossier.join("tickets/1/emplacement");
    let _ = fs::remove_file(&note);
    en_developpement(&projet, 1);
    let avant = commun::fichiers(&code);
    let en_place = copie(&projet).du_ticket(1).expect("lecture");
    assert_eq!(en_place.expect("en place").code(), code);

    let (sienne, verrou) = reserver(&projet, 1, false);
    assert_eq!(sienne.code(), code);
    assert_eq!(commun::fichiers(&code), avant);
    drop(verrou);

    // Le travail gardé d'avant la mise à jour, mis de côté, revient entier.
    let autre = projet_avec_un_travail_de_cote();
    let (reprise, _verrou) = reserver(&autre, 1, false);
    assert_eq!(nom(&reprise), "code");
    verifier_le_travail(&reprise.code());
}

/// Un projet dont le ticket 1 a son travail mis de côté, comme avant la mise à jour.
fn projet_avec_un_travail_de_cote() -> Projet {
    let projet = projet();
    let code = travailler(&projet);
    occuper(&projet, 2, true);
    let note = code.with_file_name("tickets").join("1/emplacement");
    let _ = fs::remove_file(note);
    projet
}

#[test]
fn REQ088_AC7_nettoyer_ne_touche_pas_a_la_copie_tenue() {
    let projet = projet();
    let (premiere, verrou_1) = reserver(&projet, 1, true);
    let (seconde, verrou_2) = reserver(&projet, 2, true);
    poser(premiere.code().join("travail"), "1");
    poser(seconde.code().join("travail"), "2");
    drop(verrou_1);

    copie(&projet).nettoyer(|| Ok(vec![])).expect("nettoyage");

    verifier_efface(&projet, &premiere.code(), 1);
    assert!(!premiere.code().join("travail").exists());
    assert_eq!(lu(seconde.code().join("travail")), "2");
    assert_eq!(branche(&seconde.code()), "kabiri/ticket-2");
    assert_eq!(lu(seconde.code().with_file_name("occupant-2")), "2");
    assert!(references(&projet).contains("refs/heads/kabiri/ticket-2"));
    assert!(seconde.code().with_file_name("tickets").join("2").is_dir());

    // Relâchée, elle est nettoyée à son tour.
    drop(verrou_2);
    copie(&projet).nettoyer(|| Ok(vec![])).expect("nettoyage");
    verifier_efface(&projet, &seconde.code(), 2);
    assert!(!seconde.code().join("travail").exists());
    assert!(!seconde.code().with_file_name("occupant-2").exists());
}

#[test]
fn REQ086_AC10_un_projet_deplace_retrouve_ses_deux_copies() {
    let mut projet = projet();
    let (premiere, verrou_1) = reserver(&projet, 1, true);
    let (seconde, verrou_2) = reserver(&projet, 2, true);
    poser(premiere.code().join("travail"), "1");
    poser(seconde.code().join("travail"), "2");
    drop((verrou_1, verrou_2));
    let nouveau = projet.dossier.with_file_name("ailleurs");
    fs::rename(&projet.dossier, &nouveau).expect("déplacement");
    projet.dossier = nouveau;

    for (id, avant) in [(2, "2"), (1, "1")] {
        let (retrouvee, _verrou) = reserver(&projet, id, false);
        assert_eq!(lu(retrouvee.code().join("travail")), avant);
        assert_eq!(branche(&retrouvee.code()), format!("kabiri/ticket-{id}"));
    }
    assert_eq!(copies(&projet).len(), 1);
}

#[test]
fn REQ096_AC1_la_commande_d_une_session_de_la_seconde_copie_suit_le_projet() {
    let projet = projet();
    let (_premiere, _verrou) = reserver(&projet, 1, true);
    let (seconde, _verrou_2) = reserver(&projet, 2, true);
    ecrire(&projet, ".kabiri/factory/suivis/kanban.json", "{");
    let sortie = Command::new(env!("CARGO_BIN_EXE_kabiri"))
        .args(["kanban", "liste"])
        .current_dir(seconde.code())
        .env("KABIRI_PROJET", &projet.dossier)
        .env("XDG_STATE_HOME", etat(&projet))
        .output()
        .expect("kabiri");
    // Le kanban illisible du projet est bien celui qu'elle lit.
    assert!(!sortie.status.success(), "{sortie:?}");
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert!(erreur.contains("kanban.json"), "{erreur}");
}
