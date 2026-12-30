//! La fusion d'un ticket fini avec le projet qui a avancé (`kabiri::fusion`), sur de vrais dépôts.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use commun::depot::{
    commiter, commiter_en_copie, committer_en_session, completer, copie, lu, poser, projet,
    references, sortie,
};
use commun::{Projet, ecrire, git};
use kabiri::fusion::{self, Conflit, Etat};
use kabiri::retour::ramener;
use serde_json::Value;

const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/factory/plugin/scripts");

const SPEC: &str =
    "Interface: web\n\n## Liste\n### REQ-001 — un\nStatut: active\n- AC-001-1: fait\n";
const PLAN: &str = "Produit: essai\n\n## Commandes\n- install: timeout -k 10 5 true\n- lint: timeout -k 10 5 true\n- test: timeout -k 10 5 true .test-data\n- test rapide: timeout -k 10 5 true .test-data\n- Limite données de test: 1 Go\n\n## Tâches\n### T-001 — socle\nStatut: fait\nREQ: REQ-001\nTests: AC-001-1\n";

/// La mémoire de départ, puis le ticket 1 préparé dans la copie.
fn preparer(projet: &Projet) -> PathBuf {
    ecrire(projet, ".kabiri/factory/spec.md", SPEC);
    ecrire(projet, ".kabiri/factory/plan.md", PLAN);
    ecrire(
        projet,
        ".kabiri/factory/decisions.md",
        "# Décisions\n\n## Liste\n",
    );
    let copie = copie(projet);
    copie.occuper(1, true, None).expect("préparation");
    copie.code()
}

fn tache(id: &str) -> String {
    format!("\n### {id} — suite\nStatut: fait\nREQ: REQ-001\nTests: AC-001-1\n")
}

fn decision(id: &str, texte: &str) -> String {
    format!("\n### {id} — {texte}\n{texte}\n")
}

/// Un ticket avec un commit et une décision ; le projet reçoit les siens.
fn divergence() -> (Projet, PathBuf) {
    let projet = projet();
    let code = preparer(&projet);
    poser(code.join("ticket.rs"), "// ticket\n");
    commiter_en_copie(&code, "feat(T-002): ticket");
    completer(
        code.join(".kabiri/factory/decisions.md"),
        &decision("DEC-002", "ticket"),
    );
    ecrire(&projet, "projet.rs", "// projet\n");
    commiter(&projet, "projet");
    completer(
        projet.memoire("factory/decisions.md"),
        &decision("DEC-001", "projet"),
    );
    (projet, code)
}

fn etat(projet: &Projet) -> Etat {
    fusion::etat(&copie(projet), &projet.dossier, 1).expect("état")
}

fn reunir(projet: &Projet) -> Vec<Conflit> {
    fusion::reunir(&copie(projet), &projet.dossier, 1, Path::new(SCRIPTS)).expect("réunion")
}

fn valider(projet: &Projet) {
    fusion::valider(&copie(projet), 1, Path::new(SCRIPTS)).expect("validation");
}

fn reprendre(projet: &Projet) {
    fusion::reprendre(&copie(projet), 1).expect("reprise");
}

fn revision(dossier: &Path, nom: &str) -> String {
    sortie(dossier, &["rev-parse", nom])
}

fn parents(projet: &Projet) -> Vec<String> {
    let ligne = sortie(
        &projet.dossier,
        &["log", "-1", "--format=%P", "kabiri/ticket-1"],
    );
    ligne.split_whitespace().map(String::from).collect()
}

fn fusion_en_cours(code: &Path) -> bool {
    let admin = sortie(code, &["rev-parse", "--absolute-git-dir"]);
    Path::new(&admin).join("MERGE_HEAD").exists()
}

fn tenue(projet: &Projet) -> PathBuf {
    copie(projet).code().with_file_name("tickets").join("1")
}

fn depart(projet: &Projet) -> Value {
    serde_json::from_str(&lu(tenue(projet).join("depart.json"))).expect("départ")
}

fn note(projet: &Projet) -> Value {
    serde_json::from_str(&lu(tenue(projet).join("fusion.json"))).expect("fusion.json")
}

/// Les branches, les références et les fichiers du projet, mémoire comprise, hors de `.git/`.
fn photo(projet: &Projet) -> (String, String, Vec<(String, Vec<u8>)>) {
    let mut fichiers = commun::fichiers(&projet.dossier);
    fichiers.retain(|nom, _| !nom.starts_with(".git/"));
    (
        lu(projet.dossier.join(".git/HEAD")),
        revision(&projet.dossier, "master"),
        fichiers.into_iter().map(|(n, (o, _))| (n, o)).collect(),
    )
}

fn decisions(code: &Path) -> String {
    lu(code.join(".kabiri/factory/decisions.md"))
}

const REUNIES: &str =
    "# Décisions\n\n## Liste\n\n### DEC-001 — projet\nprojet\n\n### DEC-002 — ticket\nticket\n";

#[test]
fn REQ091_AC1_le_projet_est_fusionne_dans_la_copie_sans_toucher_le_dossier_principal() {
    let projet = projet();
    ecrire(&projet, ".kabiri/analyses/1.md", "analyse");
    ecrire(&projet, ".kabiri/discussions/idee.md", "idée");
    ecrire(&projet, ".kabiri/factory/spec.md", SPEC);
    ecrire(&projet, ".kabiri/factory/plan.md", PLAN);
    let copie_ = copie(&projet);
    copie_
        .occuper(1, true, Some("idee.md"))
        .expect("préparation");
    let code = copie_.code();
    poser(code.join("ticket.rs"), "// ticket\n");
    commiter_en_copie(&code, "feat(T-002): ticket");
    poser(code.join(".kabiri/factory/bump-du-ticket"), "patch\n");
    poser(code.join(".kabiri/specs/ticket.md"), "du ticket");
    ecrire(&projet, "projet.rs", "// projet\n");
    commiter(&projet, "projet");
    ecrire(&projet, ".kabiri/specs/projet.md", "du projet");
    let (ticket, commit) = (revision(&code, "HEAD"), revision(&projet.dossier, "master"));
    // Aucun hook du dépôt ne passe, et sans identité sur le poste, le commit est signé Kabiri.
    let trace = projet.dossier.join("../crochet-lance");
    for crochet in [
        "pre-merge-commit",
        "commit-msg",
        "post-commit",
        "post-merge",
    ] {
        let chemin = projet.dossier.join(".git/hooks").join(crochet);
        poser(
            chemin.clone(),
            &format!("#!/bin/sh\ntouch {}\n", trace.display()),
        );
        fs::set_permissions(&chemin, fs::Permissions::from_mode(0o755)).expect("droits");
    }
    git(&projet, &["config", "user.name", ""]);
    git(&projet, &["config", "user.email", ""]);
    let avant = photo(&projet);
    assert_eq!(etat(&projet), Etat::Code);

    assert_eq!(reunir(&projet), []);

    assert!(fusion_en_cours(&code));
    assert_eq!(revision(&code, "HEAD"), ticket, "sans commit");
    assert_eq!(lu(code.join("projet.rs")), "// projet\n");
    assert_eq!(lu(code.join("ticket.rs")), "// ticket\n");
    assert_eq!(lu(code.join(".kabiri/specs/projet.md")), "du projet");
    assert_eq!(lu(code.join(".kabiri/specs/ticket.md")), "du ticket");
    assert_eq!(photo(&projet), avant);

    valider(&projet);

    assert!(!fusion_en_cours(&code));
    assert_eq!(parents(&projet), [ticket, commit.clone()]);
    let auteur = sortie(&code, &["log", "-1", "--format=%an %ae"]);
    assert_eq!(auteur, "Kabiri kabiri@localhost");
    assert!(!trace.exists(), "un hook du dépôt a été lancé");
    assert_eq!(depart(&projet)["commit"], commit.as_str());
    assert_eq!(photo(&projet), avant);
    // Ce que la réunion ne rend pas reste dans la copie.
    for (nom, contenu) in [
        ("factory/bump-du-ticket", "patch\n"),
        ("analyses/1.md", "analyse"),
        ("discussions/idee.md", "idée"),
    ] {
        assert_eq!(lu(code.join(".kabiri").join(nom)), contenu, "{nom}");
    }
    assert_eq!(etat(&projet), Etat::Inchange);
    ramener(&copie_, &projet.dossier, 1).expect("retour");
    assert_eq!(lu(projet.dossier.join("ticket.rs")), "// ticket\n");
    assert_eq!(lu(projet.memoire("specs/ticket.md")), "du ticket");
    assert_eq!(lu(projet.memoire("specs/projet.md")), "du projet");
}

#[test]
fn REQ091_AC5_une_fusion_a_la_fois_sans_forcer_ni_supprimer_ni_pousser() {
    let (projet, code) = divergence();
    let distant = projet.dossier.with_file_name("distant");
    sortie(
        projet.dossier.parent().expect("parent"),
        &["init", "--quiet", "--bare", "distant"],
    );
    git(
        &projet,
        &["remote", "add", "origin", distant.to_str().expect("chemin")],
    );
    git(&projet, &["push", "--quiet", "-u", "origin", "master"]);
    let pousse = revision(&distant, "master");
    ecrire(&projet, "autre.rs", "// autre\n");
    commiter(&projet, "autre");
    let (ticket, master) = (revision(&code, "HEAD"), revision(&projet.dossier, "master"));
    let avant = references(&projet);
    assert_eq!(reunir(&projet), []);

    let seconde = fusion::reunir(&copie(&projet), &projet.dossier, 1, Path::new(SCRIPTS));

    let refus = seconde
        .expect_err("une fusion est déjà en cours")
        .to_string();
    assert_eq!(refus, "une fusion est déjà en cours pour le ticket #1");
    assert!(fusion_en_cours(&code), "la première reste");

    valider(&projet);

    assert_eq!(references(&projet), avant);
    assert_eq!(revision(&projet.dossier, "master"), master);
    for commit in [&ticket, &master] {
        sortie(
            &projet.dossier,
            &["merge-base", "--is-ancestor", commit, "kabiri/ticket-1"],
        );
    }
    assert_eq!(revision(&distant, "master"), pousse);
    assert_eq!(sortie(&distant, &["for-each-ref"]).lines().count(), 1);
}

/// Chaque manifeste et son verrou : la version et une ligne propre à chaque côté.
fn manifestes(version: &str, build: u32, tete: &str, queue: &str) -> [(&'static str, String); 7] {
    let lignes = "a = 1\nb = 2\nc = 3\nd = 4\ne = 5\nf = 6";
    [
        (
            "package.json",
            format!(
                "{{\n  \"name\": \"essai\",\n  \"tete\": \"{tete}\",\n  \"version\": \"{version}\",\n  \"a\": 1,\n  \"b\": 2,\n  \"c\": 3,\n  \"queue\": \"{queue}\"\n}}\n"
            ),
        ),
        (
            "package-lock.json",
            format!(
                "{{\n  \"name\": \"essai\",\n  \"version\": \"{version}\",\n  \"tete\": \"{tete}\",\n  \"packages\": {{\n    \"\": {{\n      \"name\": \"essai\",\n      \"version\": \"{version}\"\n    }}\n  }},\n  \"a\": 1,\n  \"b\": 2,\n  \"c\": 3,\n  \"queue\": \"{queue}\"\n}}\n"
            ),
        ),
        (
            "Cargo.toml",
            format!(
                "# {tete}\n[package]\nname = \"essai\"\nversion = \"{version}\"\n{lignes}\n# {queue}\n"
            ),
        ),
        (
            "Cargo.lock",
            format!(
                "# {tete}\n{lignes}\n[[package]]\nname = \"essai\"\nversion = \"{version}\"\n{lignes}\n# {queue}\n"
            ),
        ),
        (
            "py/pyproject.toml",
            format!(
                "# {tete}\n[project]\nname = \"essai\"\nversion = \"{version}\"\n{lignes}\n# {queue}\n"
            ),
        ),
        (
            "py/uv.lock",
            format!(
                "# {tete}\n{lignes}\n[[package]]\nname = \"essai\"\nversion = \"{version}\"\n{lignes}\n# {queue}\n"
            ),
        ),
        (
            "app/pubspec.yaml",
            format!("# {tete}\nname: essai\nversion: {version}+{build}\n{lignes}\n# {queue}\n"),
        ),
    ]
}

#[test]
fn REQ091_AC7_deux_versions_differentes_ne_sont_pas_un_conflit() {
    let projet = projet();
    for (nom, texte) in manifestes("1.0.0", 1, "depart", "depart") {
        poser(projet.dossier.join(nom), &texte);
    }
    commiter(&projet, "manifestes");
    let code = preparer(&projet);
    for (nom, texte) in manifestes("1.0.1", 2, "depart", "ticket") {
        poser(code.join(nom), &texte);
    }
    commiter_en_copie(&code, "feat(T-002): ticket");
    for (nom, texte) in manifestes("1.1.0", 4, "projet", "depart") {
        poser(projet.dossier.join(nom), &texte);
    }
    commiter(&projet, "version du projet");

    assert_eq!(reunir(&projet), []);
    valider(&projet);

    // La version du projet, numéro de build compris, et les lignes des deux côtés.
    for (nom, attendu) in manifestes("1.1.0", 4, "projet", "ticket") {
        assert_eq!(lu(code.join(nom)), attendu, "{nom}");
    }
    assert_eq!(sortie(&code, &["status", "--porcelain"]), "");
}

#[test]
fn REQ091_AC7_les_autres_conflits_d_un_manifeste_restent() {
    let projet = projet();
    let manifeste = |version: &str, dependance: &str| {
        format!(
            "[package]\nname = \"essai\"\nversion = \"{version}\"\na = 1\nb = 2\nc = 3\nd = \"{dependance}\"\n"
        )
    };
    poser(
        projet.dossier.join("Cargo.toml"),
        &manifeste("1.0.0", "depart"),
    );
    commiter(&projet, "manifeste");
    let code = preparer(&projet);
    poser(code.join("Cargo.toml"), &manifeste("1.0.1", "ticket"));
    commiter_en_copie(&code, "feat(T-002): ticket");
    poser(
        projet.dossier.join("Cargo.toml"),
        &manifeste("1.1.0", "projet"),
    );
    commiter(&projet, "version du projet");

    let conflits: Vec<String> = reunir(&projet).into_iter().map(|c| c.nom).collect();

    assert_eq!(conflits, ["Cargo.toml"]);
    let texte = lu(code.join("Cargo.toml"));
    assert!(
        texte.contains("d = \"projet\"") && texte.contains("d = \"ticket\""),
        "{texte}"
    );
    assert_eq!(texte.matches("version = ").count(), 1, "{texte}");
}

#[test]
fn REQ091_AC8_la_memoire_seule_est_reunie_sans_commit() {
    // Seule la mémoire du projet a changé.
    let projet = projet();
    let code = preparer(&projet);
    poser(code.join("ticket.rs"), "// ticket\n");
    commiter_en_copie(&code, "feat(T-002): ticket");
    completer(
        code.join(".kabiri/factory/decisions.md"),
        &decision("DEC-002", "ticket"),
    );
    completer(
        projet.memoire("factory/decisions.md"),
        &decision("DEC-001", "projet"),
    );
    let ticket = revision(&code, "HEAD");
    assert_eq!(etat(&projet), Etat::Memoire);

    assert_eq!(reunir(&projet), []);
    assert!(!fusion_en_cours(&code));
    valider(&projet);

    assert_eq!(revision(&code, "HEAD"), ticket);
    assert_eq!(decisions(&code), REUNIES);
    assert_eq!(etat(&projet), Etat::Inchange);
    ramener(&copie(&projet), &projet.dossier, 1).expect("retour");
    assert_eq!(lu(projet.memoire("factory/decisions.md")), REUNIES);
}

#[test]
fn REQ091_AC8_une_demande_sans_commit_ne_fusionne_que_la_memoire() {
    let projet = projet();
    let code = preparer(&projet);
    completer(
        code.join(".kabiri/factory/decisions.md"),
        &decision("DEC-002", "ticket"),
    );
    let ticket = revision(&projet.dossier, "kabiri/ticket-1");
    // Le projet a avancé, sans toucher à sa mémoire.
    ecrire(&projet, "projet.rs", "// projet\n");
    commiter(&projet, "projet");
    let master = revision(&projet.dossier, "master");
    assert_eq!(etat(&projet), Etat::Memoire);

    assert_eq!(reunir(&projet), []);
    valider(&projet);

    assert_eq!(revision(&projet.dossier, "kabiri/ticket-1"), ticket);
    assert_eq!(etat(&projet), Etat::Inchange);
    ramener(&copie(&projet), &projet.dossier, 1).expect("retour");
    assert_eq!(revision(&projet.dossier, "master"), master);
    assert_eq!(sortie(&projet.dossier, &["status", "--porcelain"]), "");
    assert!(lu(projet.memoire("factory/decisions.md")).contains("DEC-002"));
}

#[test]
fn REQ091_AC10_une_seconde_fusion_ne_cree_ni_conflit_ni_doublon() {
    let (projet, code) = divergence();
    completer(code.join(".kabiri/factory/plan.md"), &tache("T-002"));
    assert_eq!(reunir(&projet), []);
    valider(&projet);

    ecrire(&projet, "encore.rs", "// encore\n");
    commiter(&projet, "encore");
    completer(
        projet.memoire("factory/decisions.md"),
        &decision("DEC-003", "encore"),
    );
    completer(projet.memoire("factory/plan.md"), &tache("T-003"));
    assert_eq!(etat(&projet), Etat::Code);

    assert_eq!(reunir(&projet), []);
    valider(&projet);

    let texte = decisions(&code);
    for id in ["DEC-001", "DEC-002", "DEC-003"] {
        assert_eq!(texte.matches(&format!("### {id} ")).count(), 1, "{texte}");
    }
    let plan = lu(code.join(".kabiri/factory/plan.md"));
    for id in ["T-001", "T-002", "T-003"] {
        assert_eq!(plan.matches(&format!("### {id} ")).count(), 1, "{plan}");
    }
    assert_eq!(lu(code.join("encore.rs")), "// encore\n");
    ramener(&copie(&projet), &projet.dossier, 1).expect("retour");
    assert_eq!(lu(projet.memoire("factory/decisions.md")), texte);
}

#[test]
fn REQ092_AC4_valider_refuse_les_conflits_en_les_nommant_code_d_abord() {
    let projet = projet();
    let code = preparer(&projet);
    poser(code.join("main.rs"), "// ticket\n");
    commiter_en_copie(&code, "feat(T-002): ticket");
    completer(
        code.join(".kabiri/factory/decisions.md"),
        &decision("DEC-001", "ticket"),
    );
    ecrire(&projet, "main.rs", "// projet\n");
    commiter(&projet, "projet");
    completer(
        projet.memoire("factory/decisions.md"),
        &decision("DEC-001", "projet"),
    );
    let ticket = revision(&code, "HEAD");

    let noms: Vec<String> = reunir(&projet).into_iter().map(|c| c.nom).collect();
    assert_eq!(noms, ["main.rs", "DEC-001"]);
    let refus = |attendu: &str| {
        let refus = fusion::valider(&copie(&projet), 1, Path::new(SCRIPTS)).expect_err("conflit");
        assert_eq!(refus.to_string(), attendu);
        assert_eq!(revision(&code, "HEAD"), ticket);
    };
    refus("il reste un conflit après la fusion : main.rs, DEC-001");
    // Sans marque, mais toujours en conflit pour git.
    poser(code.join("main.rs"), "// les deux\n");
    refus("il reste un conflit après la fusion : main.rs, DEC-001");
    sortie(&code, &["add", "main.rs"]);
    refus("il reste un conflit après la fusion : DEC-001");
    // Marque laissée dans un fichier que git ne dit plus en conflit.
    poser(code.join("main.rs"), "<<<<<<< projet\n");
    refus("il reste un conflit après la fusion : main.rs, DEC-001");
    poser(code.join("main.rs"), "// les deux\n");

    // Les conflits déjà nommés restent quand la fusion recommence.
    reprendre(&projet);
    ecrire(&projet, "main.rs", "fn main() {}\n");
    commiter(&projet, "retour en arrière");
    assert_eq!(
        reunir(&projet)
            .into_iter()
            .map(|c| c.nom)
            .collect::<Vec<_>>(),
        ["DEC-001"]
    );
    // Seuls les conflits résolus sont nommés : la première fusion a été annulée.
    assert_eq!(note(&projet)["conflits"], serde_json::json!([]));
    poser(code.join(".kabiri/factory/decisions.md"), REUNIES);
    valider(&projet);
    assert_eq!(note(&projet)["conflits"], serde_json::json!(["DEC-001"]));
    assert_eq!(parents(&projet).len(), 2);
}

#[test]
fn REQ092_AC4_la_correction_pas_indexee_est_commitee() {
    let projet = projet();
    let code = preparer(&projet);
    poser(code.join("main.rs"), "// ticket\n");
    commiter_en_copie(&code, "feat(T-002): ticket");
    ecrire(&projet, "main.rs", "// projet\n");
    commiter(&projet, "projet");
    assert_eq!(reunir(&projet).len(), 1);
    // Indexé avec ses marques, puis corrigé sur le disque seul.
    sortie(&code, &["add", "main.rs"]);
    poser(code.join("main.rs"), "// les deux\n");

    valider(&projet);

    let commite = sortie(&code, &["show", "HEAD:main.rs"]);
    assert_eq!(commite, "// les deux");
    assert_eq!(sortie(&code, &["status", "--porcelain"]), "");
}

#[test]
fn REQ092_AC7_un_defaut_nouveau_du_plan_est_un_conflit() {
    // Déjà là dans le projet, un défaut n'est pas un conflit.
    let (projet, _) = divergence();
    let sans_lint = PLAN.replace("- lint: timeout -k 10 5 true\n", "");
    ecrire(&projet, ".kabiri/factory/plan.md", &sans_lint);
    assert_eq!(reunir(&projet), []);

    // Le projet retire une exigence à laquelle le ticket ajoute une tâche.
    let projet = self::projet();
    let code = preparer(&projet);
    let a_faire = tache("T-002").replace("Statut: fait", "Statut: à-faire");
    completer(code.join(".kabiri/factory/plan.md"), &a_faire);
    ecrire(
        &projet,
        ".kabiri/factory/spec.md",
        &SPEC.replace("Statut: active", "Statut: retirée"),
    );
    let ticket = revision(&code, "HEAD");
    let ancien = depart(&projet);

    let attendu = Conflit {
        nom: "plan.md".into(),
        fichier: "factory/plan.md".into(),
    };
    assert_eq!(reunir(&projet), [attendu]);

    let refus = fusion::valider(&copie(&projet), 1, Path::new(SCRIPTS));
    let refus = refus.expect_err("défaut").to_string();
    assert_eq!(refus, "il reste un conflit après la fusion : plan.md");
    assert_eq!(revision(&code, "HEAD"), ticket);
    assert_eq!(depart(&projet), ancien);
    poser(code.join(".kabiri/factory/spec.md"), SPEC);
    valider(&projet);
    assert_eq!(etat(&projet), Etat::Inchange);
}

#[test]
fn REQ092_AC7_le_plan_n_est_nomme_qu_une_fois() {
    let projet = projet();
    let code = preparer(&projet);
    let noter = |qui: &str| {
        PLAN.replace(
            "Produit: essai\n",
            &format!("Produit: essai\nNote: {qui}\n"),
        )
    };
    let a_faire = tache("T-002").replace("Statut: fait", "Statut: à-faire");
    poser(
        code.join(".kabiri/factory/plan.md"),
        &format!("{}{a_faire}", noter("ticket")),
    );
    ecrire(&projet, ".kabiri/factory/plan.md", &noter("projet"));
    ecrire(
        &projet,
        ".kabiri/factory/spec.md",
        &SPEC.replace("Statut: active", "Statut: retirée"),
    );

    let noms: Vec<String> = reunir(&projet).into_iter().map(|c| c.nom).collect();

    assert_eq!(noms, ["plan.md"]);
}

/// Les fichiers de la mémoire de la copie.
fn memoire(code: &Path) -> Vec<(String, Vec<u8>)> {
    let fichiers = commun::fichiers(&code.join(".kabiri"));
    fichiers.into_iter().map(|(n, (o, _))| (n, o)).collect()
}

/// Ce qui refait l'état laissé par une coupure.
type Coupure = fn(&Path);

#[test]
fn REQ094_AC1_une_fusion_coupee_avant_son_commit_est_annulee_puis_recommence() {
    // L'état laissé par chaque coupure, refait à la main sur une réunion complète.
    let coupures: [(&str, Coupure); 5] = [
        ("tout réuni", |_| ()),
        ("fichiers écrits, sans MERGE_HEAD", |code| {
            let admin = sortie(code, &["rev-parse", "--absolute-git-dir"]);
            fs::remove_file(Path::new(&admin).join("MERGE_HEAD")).expect("MERGE_HEAD");
        }),
        ("git coupé, son verrou resté", |code| {
            let admin = sortie(code, &["rev-parse", "--absolute-git-dir"]);
            fs::write(Path::new(&admin).join("index.lock"), "").expect("verrou");
        }),
        ("mémoire à moitié posée", |code| {
            fs::remove_file(code.join(".kabiri/factory/spec.md")).expect("spec");
        }),
        ("annulation coupée après le code", |code| {
            sortie(code, &["merge", "--abort"]);
        }),
    ];
    // Annulée, la fusion laisse tout comme avant : la coupure suivante part du même projet.
    let (projet, code) = divergence();
    let ticket = revision(&code, "HEAD");
    let gardee = memoire(&code);
    let avant = photo(&projet);
    for (cas, couper) in coupures {
        assert_eq!(reunir(&projet), [], "{cas}");
        assert_ne!(memoire(&code), gardee, "{cas}");
        couper(&code);

        reprendre(&projet);

        assert!(!fusion_en_cours(&code), "{cas}");
        assert_eq!(revision(&code, "HEAD"), ticket, "{cas}");
        assert_eq!(sortie(&code, &["status", "--porcelain"]), "", "{cas}");
        assert!(!code.join("projet.rs").exists(), "{cas}");
        assert_eq!(memoire(&code), gardee, "{cas}");
        assert_eq!(photo(&projet), avant, "{cas}");
        assert_eq!(etat(&projet), Etat::Code, "{cas}");
    }
    assert_eq!(reunir(&projet), []);
    valider(&projet);
    assert_eq!(decisions(&code), REUNIES);
}

#[test]
fn REQ094_AC1_une_fusion_commitee_est_finie() {
    for marque in [false, true] {
        let (projet, code) = divergence();
        let commit = revision(&projet.dossier, "master");
        let ancien = lu(tenue(&projet).join("depart.json"));
        assert_eq!(reunir(&projet), []);
        assert!(fusion_en_cours(&code));
        committer_en_session(&code, "fusion");
        // Git tué juste après l'avance de la branche : son `MERGE_HEAD` reste.
        let admin = sortie(&code, &["rev-parse", "--absolute-git-dir"]);
        poser(Path::new(&admin).join("MERGE_HEAD"), &format!("{commit}\n"));
        if marque {
            // La marque écrite, mais pas encore le nouveau départ.
            let mut note = note(&projet);
            note["validee"] = true.into();
            fs::write(tenue(&projet).join("fusion.json"), note.to_string()).expect("note");
        }
        assert_eq!(lu(tenue(&projet).join("depart.json")), ancien);
        let tete = revision(&code, "HEAD");

        reprendre(&projet);

        assert_eq!(revision(&code, "HEAD"), tete);
        assert!(!fusion_en_cours(&code));
        assert_eq!(depart(&projet)["commit"], commit.as_str());
        assert_eq!(decisions(&code), REUNIES);
        assert_eq!(etat(&projet), Etat::Inchange);
    }
}

#[test]
fn REQ094_AC1_un_autre_ticket_prend_la_copie_le_travail_reste_entier() {
    let (projet, code) = divergence();
    let ticket = revision(&code, "HEAD");
    let gardee = memoire(&code);
    poser(code.join("brouillon.txt"), "pas commité\n");
    assert_eq!(reunir(&projet), []);
    assert!(fusion_en_cours(&code));

    copie(&projet).occuper(2, true, None).expect("ticket 2");
    copie(&projet).occuper(1, false, None).expect("reprise");

    assert!(!fusion_en_cours(&code));
    assert_eq!(revision(&code, "HEAD"), ticket);
    assert!(!code.join("projet.rs").exists());
    assert_eq!(memoire(&code), gardee);
    // Ce qui n'était pas commité avant la fusion est rendu au ticket.
    assert_eq!(lu(code.join("brouillon.txt")), "pas commité\n");

    // Refait de zéro, le ticket ne garde rien d'une fusion commencée.
    assert_eq!(reunir(&projet), []);
    copie(&projet).occuper(1, true, None).expect("à neuf");
    assert!(!tenue(&projet).join("fusion.json").exists());
}
