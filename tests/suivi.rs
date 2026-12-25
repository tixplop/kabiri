//! `kabiri suivi` avec ce qui exige un vrai processus : environnement, dossier courant, `PATH` et
//! `$PWD`. Le reste est prouvé par les tests unitaires de `src/suivi/` et par `factory/tests/`.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use commun::{KABIRI, Projet, ecrire, git, suivi as json_du_suivi};
use serde_json::{Value, json};

const PLAN: &str = ".kabiri/factory/plan.md";
const HISTORIQUE: &str = ".kabiri/factory/suivis/historique.js";
const PLAN_INITIAL: &str = "Produit: demo

## Tâches
### T-002 — ajouter la recherche
Statut: à-faire
";

fn projet() -> Projet {
    let projet = Projet::nouveau();
    ecrire(&projet, PLAN, PLAN_INITIAL);
    // Posé d'avance : aucune reprise de commandes passées.
    ecrire(&projet, HISTORIQUE, "");
    ecrire(&projet, ".kabiri/.gitignore", "*\n");
    projet
}

fn commande(projet: &Projet, reglages: &[(&str, &str)], args: &[&str]) -> Command {
    projet.interne(&[KABIRI, "suivi"], reglages, args)
}

fn lancer(projet: &Projet, reglages: &[(&str, &str)], args: &[&str]) -> Output {
    commande(projet, reglages, args)
        .output()
        .expect("lancement du suivi")
}

fn texte(octets: &[u8]) -> String {
    String::from_utf8_lossy(octets).into_owned()
}

fn resultat(sortie: &Output) -> (Option<i32>, String, String) {
    (
        sortie.status.code(),
        texte(&sortie.stdout),
        texte(&sortie.stderr),
    )
}

fn transcrire(claude: &Path, nom: &str, suite: &str) -> PathBuf {
    let chemin = claude.join("projects").join(nom);
    fs::create_dir_all(chemin.parent().expect("dossier")).expect("dossier des transcriptions");
    let mut fichier = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&chemin)
        .expect("transcription");
    fichier.write_all(suite.as_bytes()).expect("transcription");
    chemin
}

/// Une ligne de transcription d'un appel au modèle.
fn entree(date: &str, id: &str) -> String {
    format!(
        r#"{{"message":{{"model":"claude-opus-5-5","id":"{id}","usage":{{"input_tokens":1}}}},"timestamp":"2026-01-01T{date}Z"}}
"#
    )
}

fn fichier(projet: &Projet, nom: &str) -> String {
    fs::read_to_string(projet.memoire("factory/suivis").join(nom)).expect(nom)
}

/// Les objets des lignes `demande(…)` de l'historique.
fn demandes(projet: &Projet) -> Vec<Value> {
    fichier(projet, "historique.js")
        .lines()
        .filter_map(|l| l.strip_prefix("demande(")?.strip_suffix(");"))
        .map(|l| serde_json::from_str(l).expect("JSON"))
        .collect()
}

#[test]
fn REQ030_AC6_les_variables_d_environnement_gardent_leur_effet() {
    let projet = projet();
    // La même session a des transcriptions dans le dossier habituel et dans un autre.
    let maison = projet.cache.join("maison");
    let ailleurs = projet.cache.join("ailleurs");
    let habituelle = transcrire(
        &maison.join(".claude"),
        "-p/s1.jsonl",
        &entree("09:00:00", "maison"),
    );
    let autre_part = transcrire(&ailleurs, "-p/s2.jsonl", &entree("10:00:30", "ailleurs"));
    let suivi = |reglages: &[(&str, &str)], args: &[&str]| {
        let sortie = lancer(&projet, reglages, args);
        assert!(sortie.status.success(), "{}", texte(&sortie.stderr));
        json_du_suivi(&projet)
    };
    let position = |chemin: &Path| {
        let taille = fs::metadata(chemin).expect("transcription").len();
        format!("{}\t{taille}\n", chemin.display())
    };

    let ailleurs = ailleurs.display().to_string();
    let reglages = [
        ("SUIVI_MAINTENANT", "2026-01-01T10:00:00Z"),
        ("SUIVI_SOURCE", "commit-\"tache\""),
        ("CLAUDE_CODE_SESSION_ID", "s2"),
        ("CLAUDE_CONFIG_DIR", ailleurs.as_str()),
    ];
    let json = suivi(&reglages, &["début", "build"]);
    assert_eq!(json["messages"][0]["date"], "2026-01-01T10:00:00Z");
    assert_eq!(json["messages"][0]["source"], "commit-\"tache\"");
    assert_eq!(fichier(&projet, ".sessions"), "s2\n");
    assert!(fichier(&projet, ".usage.tsv").contains("\tailleurs\t"));
    assert_eq!(fichier(&projet, ".usage-offsets"), position(&autre_part));

    // Vides : l'heure courante, l'orchestrateur, aucune session de plus.
    let vides = [
        ("SUIVI_MAINTENANT", ""),
        ("SUIVI_SOURCE", ""),
        ("CLAUDE_CODE_SESSION_ID", ""),
    ];
    let json = suivi(&vides, &["message", "info", "a"]);
    let date = json["messages"][1]["date"].as_str().expect("date");
    assert!(
        date.len() == 20 && date.ends_with('Z') && date > "2026-10",
        "{date}"
    );
    assert_eq!(json["messages"][1]["source"], "orchestrateur");
    assert_eq!(fichier(&projet, ".sessions"), "s2\n");

    // Vide, le dossier de Claude Code est celui de la maison.
    let maison = maison.display().to_string();
    let reglages = [
        ("HOME", maison.as_str()),
        ("CLAUDE_CODE_SESSION_ID", "s1"),
        ("CLAUDE_CONFIG_DIR", ""),
    ];
    suivi(&reglages, &["message", "info", "b"]);
    assert_eq!(fichier(&projet, ".sessions"), "s2\ns1\n");
    assert_eq!(fichier(&projet, ".usage-offsets"), position(&habituelle));
}

#[test]
fn REQ030_AC1_AC2_depuis_un_sous_dossier_la_racine_du_projet_est_retrouvee() {
    let projet = projet();
    let sous_dossier = projet.dossier.join("src/fond");
    fs::create_dir_all(&sous_dossier).expect("sous-dossier");
    let depuis = |dossier: &Path, args: &[&str]| {
        let mut lancement = commande(&projet, &[], args);
        let sortie = lancement.current_dir(dossier).output();
        resultat(&sortie.expect("lancement du suivi"))
    };
    let (code, sortie, erreur) = depuis(&sous_dossier, &["début", "build"]);
    assert_eq!(
        (code, sortie.as_str(), erreur.as_str()),
        (Some(0), "SUIVI: en-cours · 0 %\n", "")
    );
    assert!(!sous_dossier.join(".kabiri").exists());
    assert_eq!(json_du_suivi(&projet)["commande"], "build");
    // Un autre projet, dans celui-ci : son `.git` arrête la remontée.
    let voisin = projet.dossier.join("voisin");
    fs::create_dir_all(voisin.join(".git")).expect("voisin");
    let refus = "ERREUR: pas de suivi en cours (.kabiri/factory/suivis/suivi.json) : lance d'abord suivi.sh début <commande>\n";
    assert_eq!(
        depuis(&voisin, &["message", "info", "x"]),
        (Some(2), String::new(), refus.to_string())
    );
    assert!(!voisin.join(".kabiri").exists(), "un refus ne crée rien");
}

#[test]
fn REQ031_AC4_sans_programme_git_la_commande_est_rangee_sans_commit_ni_version() {
    let projet = projet();
    git(&projet, &["init", "--quiet"]);
    let message = "feat(T-002): x";
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", message],
    );
    git(&projet, &["tag", "v0.1.0"]);
    // Seul `timeout`, qui lance Kabiri, est trouvé.
    let programmes = projet.cache.join("programmes");
    fs::create_dir_all(&programmes).expect("programmes");
    std::os::unix::fs::symlink("/usr/bin/timeout", programmes.join("timeout")).expect("timeout");
    let programmes = programmes.display().to_string();
    let sans_git = [("PATH", programmes.as_str())];
    for args in [
        &["début", "build"][..],
        &["tâche", "T-002", "développement"],
        &["fin", "terminé"],
    ] {
        let sortie = lancer(&projet, &sans_git, args);
        assert!(sortie.status.success(), "{}", texte(&sortie.stderr));
    }
    let demandes = demandes(&projet);
    assert_eq!(demandes.len(), 1);
    assert_eq!(demandes[0]["statut"], "terminé");
    assert_eq!(demandes[0]["version"], Value::Null);
    assert_eq!(demandes[0]["taches"][0]["id"], "T-002");
    assert_eq!(demandes[0]["taches"][0]["commit"], Value::Null);
}

/// Le nom sous lequel Claude Code range les transcriptions d'un dossier.
fn range_sous(dossier: &Path) -> String {
    // Sans le « / » final que le dossier d'un projet de test peut porter.
    let chemin: PathBuf = dossier.components().collect();
    let octets = chemin.as_os_str().as_encoded_bytes().iter();
    octets
        .map(|&o| {
            if o.is_ascii_alphanumeric() {
                char::from(o)
            } else {
                '-'
            }
        })
        .collect()
}

#[test]
fn REQ031_AC6_le_chemin_tel_quel_et_le_chemin_reel_sont_essayes() {
    let projet = projet();
    fs::remove_file(projet.dossier.join(HISTORIQUE)).expect("historique");
    fs::create_dir_all(&projet.cache).expect("dossier");
    let claude = projet.cache.join("claude");
    let lien = projet.cache.join("lien");
    std::os::unix::fs::symlink(&projet.dossier, &lien).expect("lien");
    for (session, dossier, heure) in [("l", &lien, "09:00"), ("r", &projet.dossier, "09:30")] {
        let tapee = format!(
            r#"{{"type":"user","message":{{"role":"user","content":"<command-name>/factory:improve</command-name>\n<command-args>{session}</command-args>"}},"timestamp":"2026-01-01T{heure}:00.000Z"}}"#
        );
        let lignes = format!("{tapee}\n{}", entree(&format!("{heure}:30"), session));
        let nom = format!("{}/{session}.jsonl", range_sous(dossier));
        transcrire(&claude, &nom, &lignes);
    }
    let sortie = commande(&projet, &[], &["début", "review"])
        .current_dir(&lien)
        .env("PWD", &lien)
        .output()
        .expect("suivi");
    let attendu = "HISTORIQUE: 2 commandes passées reprises des transcriptions de ce poste\nSUIVI: en-cours · 0 %\n";
    assert_eq!(
        resultat(&sortie),
        (Some(0), attendu.to_string(), String::new())
    );
    let demandes = demandes(&projet);
    let champs: Vec<Value> = demandes
        .iter()
        .map(|d| json!([d["arguments"], d["commande"], d["statut"], d["fin"]]))
        .collect();
    assert_eq!(
        champs,
        [
            json!(["l", "improve", "arrêté", "2026-01-01T09:00:31Z"]),
            json!(["r", "improve", "arrêté", "2026-01-01T09:30:31Z"]),
        ]
    );
}
