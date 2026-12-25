//! `kabiri suivi`, comparé à `suivi.sh` de la factory sur des copies d'un même projet.
#![allow(non_snake_case)]

mod commun;

use std::collections::BTreeMap;
use std::fs;
use std::process::{Command, Output, Stdio};

use commun::{KABIRI, Projet, SUIVI_SH, ecrire, suivi as json_du_suivi};
use serde_json::{Value, json};

const PLAN: &str = ".kabiri/factory/plan.md";
const SUIVIS: &str = "factory/suivis";
/// Le plan du faux projet de `factory/tests/run.sh`.
const PLAN_INITIAL: &str = "Produit: demo

## Commandes
- lint: timeout -k 10 60 sh t.sh lint
- Limite données de test: 3 Go

## Tâches
### T-001 — socle
Statut: fait
REQ: aucune

### T-002 — ajouter la recherche
Statut: à-faire
REQ: REQ-001
Tests: AC-001-1 unitaire · AC-001-2 e2e

### T-003 — corriger le tri
Statut: à-faire
REQ: REQ-002
";

#[derive(Clone, Copy, PartialEq)]
enum Outil {
    Script,
    Kabiri,
}
use Outil::{Kabiri, Script};

fn projet() -> Projet {
    let projet = Projet::nouveau();
    ecrire(&projet, PLAN, PLAN_INITIAL);
    // Posé d'avance : le script n'importe rien des transcriptions.
    ecrire(&projet, ".kabiri/factory/suivis/historique.js", "");
    ecrire(&projet, ".kabiri/.gitignore", "*\n");
    projet
}

fn commande(projet: &Projet, outil: Outil, reglages: &[(&str, &str)], args: &[&str]) -> Command {
    let programme: &[&str] = match outil {
        Script => &["bash", SUIVI_SH],
        Kabiri => &[KABIRI, "suivi"],
    };
    projet.interne(programme, reglages, args)
}

fn lancer(projet: &Projet, outil: Outil, reglages: &[(&str, &str)], args: &[&str]) -> Output {
    commande(projet, outil, reglages, args)
        .output()
        .expect("lancement du suivi")
}

fn kabiri(projet: &Projet, args: &[&str]) -> Output {
    lancer(projet, Kabiri, &[], args)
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

fn fichier(projet: &Projet, nom: &str) -> String {
    fs::read_to_string(projet.memoire(SUIVIS).join(nom)).expect(nom)
}

/// Tous les fichiers du suivi, sans l'historique ni la version de la factory.
fn fichiers(projet: &Projet) -> BTreeMap<String, String> {
    let Ok(entrees) = fs::read_dir(projet.memoire(SUIVIS)) else {
        return BTreeMap::new();
    };
    entrees
        .map(|e| e.expect("fichier").file_name().into_string().expect("nom"))
        .filter(|nom| nom != "historique.js")
        .map(|nom| {
            let contenu = fichier(projet, &nom)
                .split_inclusive('\n')
                .filter(|l| !l.starts_with("  \"factory\": ["))
                .collect();
            (nom, contenu)
        })
        .collect()
}

/// Trois copies d'un même projet : le script seul, Kabiri seul, et les deux en alternance.
struct Copies {
    projets: [Projet; 3],
    pas: usize,
}

impl Copies {
    /// `premier` commence dans la copie en alternance.
    fn nouvelles(premier: Outil) -> Self {
        Self {
            projets: [projet(), projet(), projet()],
            pas: usize::from(premier == Kabiri),
        }
    }

    fn ecrire(&self, nom: &str, contenu: &str) {
        for projet in &self.projets {
            ecrire(projet, nom, contenu);
        }
    }

    /// La même demande dans les trois copies, à la même heure : même résultat, mêmes fichiers.
    fn avec(&mut self, reglages: &[(&str, &str)], args: &[&str]) -> (Option<i32>, String, String) {
        let heure = format!(
            "2026-01-01T{:02}:{:02}:00Z",
            10 + self.pas / 60,
            self.pas % 60
        );
        let alterne = if self.pas.is_multiple_of(2) {
            Script
        } else {
            Kabiri
        };
        self.pas += 1;
        let mut tous = vec![
            ("SUIVI_MAINTENANT", heure.as_str()),
            ("CLAUDE_CODE_SESSION_ID", "s1"),
        ];
        tous.extend(reglages);
        let [script, seul, mele] = &self.projets;
        let attendu = resultat(&lancer(script, Script, &tous, args));
        let fichiers_attendus = fichiers(script);
        for (projet, outil) in [(seul, Kabiri), (mele, alterne)] {
            let obtenu = resultat(&lancer(projet, outil, &tous, args));
            assert_eq!(obtenu, attendu, "{args:?}");
            let obtenus = fichiers(projet);
            assert_eq!(obtenus, fichiers_attendus, "{args:?}");
            assert!(
                !obtenus.keys().any(|nom| nom.contains("tmp")),
                "{obtenus:?}"
            );
        }
        attendu
    }

    fn pas(&mut self, args: &[&str]) -> String {
        let (code, sortie, erreur) = self.avec(&[], args);
        assert_eq!((code, erreur.as_str()), (Some(0), ""), "{args:?}");
        sortie
    }

    fn refus(&mut self, args: &[&str], message: &str) {
        let (code, sortie, erreur) = self.avec(&[], args);
        assert_eq!(
            (code, sortie.as_str(), erreur),
            (Some(2), "", format!("ERREUR: {message}\n")),
            "{args:?}"
        );
    }

    /// Le suivi, tel que Kabiri seul l'a écrit.
    fn json(&self) -> Value {
        json_du_suivi(&self.projets[1])
    }
}

#[test]
fn REQ030_AC1_AC2_AC3_une_construction_du_debut_a_la_fin() {
    let mut c = Copies::nouvelles(Script);
    c.pas(&["début", "build", "specs", "\"a\" \\ b\tc\nd"]);
    c.pas(&[
        "étape",
        "specifier",
        "en-cours",
        "architect · \"x\"\ty\r\n\\z",
    ]);
    c.pas(&["message", "info", "une \"page\" \\ 1\n2"]);
    c.pas(&["étape", "specifier", "fait"]);
    c.pas(&["étape", "design", "ignorée"]);
    c.pas(&["attente", "quelle \"stack\" ?"]);
    c.pas(&["étape", "boucle", "en-cours", "developer · T-002"]);
    c.pas(&["tâche", "T-002", "développement", "developer"]);
    c.pas(&["activité", "ACTIF : 3 \"fichiers\""]);
    c.pas(&["avancement", "plan", "1", "3", "en route"]);
    c.pas(&["tâche", "T-002", "contrôles"]);
    let resume = c.pas(&[]);
    assert!(resume.contains("TÂCHE: T-002 contrôles 60 %\n"), "{resume}");
    assert!(resume.contains("TÂCHES: 1 faites · 1 en cours · 0 bloquées · 1 à faire\n"));

    // L'orchestrateur change les statuts du plan entre deux pas.
    let plan = PLAN_INITIAL
        .replace("recherche\nStatut: à-faire", "recherche\nStatut: fait")
        .replace(
            "tri\nStatut: à-faire",
            "tri\nStatut: à-faire\nCorrections: 1/2\nRelances: 2",
        );
    c.ecrire(PLAN, &plan);
    c.pas(&["tâche", "T-003", "correction", "correction 1/2"]);
    let resume = c.pas(&[]);
    assert!(resume.contains("TÂCHE: T-003 correction 40 % · corrections 1 · correction 1/2\n"));
    c.ecrire(
        PLAN,
        &plan.replace("tri\nStatut: à-faire", "tri\nStatut: bloquée"),
    );
    c.pas(&["étape", "boucle", "bloquée", "le tri \\ ne passe pas"]);
    c.pas(&["étape", "suite", "échec"]);
    c.pas(&["message", "erreur", "rouge"]);
    c.pas(&["message", "alerte", "lent"]);
    let fin = c.pas(&["fin", "terminé", "v0.1.0"]);
    assert_eq!(fin, "SUIVI: terminé · 100 %\n");
    let resume = c.pas(&[]);
    assert!(resume.contains("\nERREUR: "), "{resume}");
    assert!(resume.contains("\nALERTE: "), "{resume}");
}

#[test]
fn REQ030_AC1_AC2_AC3_les_refus_sont_ceux_du_script() {
    let mut c = Copies::nouvelles(Kabiri);
    let absent = "pas de suivi en cours (.kabiri/factory/suivis/suivi.json) : lance d'abord suivi.sh début <commande>";
    for args in [
        &[][..],
        &["étape", "specifier", "fait"],
        &["avancement", "plan", "x", "1"],
        &["tâche", "T-002", "relecture"],
        &["message", "grave", "x"],
        &["attente", "?"],
        &["activité", "x"],
        &["fin", "terminé"],
    ] {
        c.refus(args, absent);
    }
    let commandes = "(build, improve, release, review, security, ideate)";
    c.refus(&["début"], &format!("commande inconnue : rien {commandes}"));
    c.refus(
        &["début", "danser"],
        &format!("commande inconnue : danser {commandes}"),
    );
    let actions = "(début, étape, tâche, avancement, message, attente, activité, fin)";
    c.refus(&["suivi"], &format!("action inconnue : suivi {actions}"));

    c.pas(&["début", "build"]);
    c.refus(
        &["étape"],
        "usage : suivi.sh étape <id> <statut> [\"<détail>\"]",
    );
    let statuts = "(en-cours, fait, ignorée, bloquée, échec)";
    c.refus(
        &["étape", "specifier"],
        &format!("statut d'étape inconnu : rien {statuts}"),
    );
    c.refus(
        &["étape", "specifier", "fini"],
        &format!("statut d'étape inconnu : fini {statuts}"),
    );
    let etapes = "(étapes : specifier, stack, design, plan, boucle, suite, livraison)";
    c.refus(
        &["étape", "inconnue", "fait"],
        &format!("étape inconnue : inconnue {etapes}"),
    );
    c.refus(
        &["avancement", "inconnue", "1", "2"],
        &format!("étape inconnue : inconnue {etapes}"),
    );
    c.refus(&["avancement"], "nombre attendu : ");
    c.refus(&["avancement", "plan", "-1", "2"], "nombre attendu : -1");
    c.refus(&["avancement", "plan", "1", "+2"], "nombre attendu : +2");
    let usage = "usage : suivi.sh tâche T-nnn <phase> [\"<détail>\"]";
    c.refus(&["tâche"], usage);
    c.refus(&["tâche", "T-x", "relecture"], usage);
    let phases = "(développement, contrôles, relecture, correction)";
    c.refus(
        &["tâche", "T-002", "sieste"],
        &format!("phase inconnue : sieste {phases}"),
    );
    c.refus(
        &["tâche", "T-002"],
        &format!("phase inconnue : rien {phases}"),
    );
    c.refus(
        &["tâche", "T-999", "relecture"],
        "tâche T-999 absente de plan.md",
    );
    let niveaux = "(info, alerte, erreur)";
    c.refus(
        &["message", "grave", "x"],
        &format!("niveau inconnu : grave {niveaux}"),
    );
    c.refus(&["message"], &format!("niveau inconnu : rien {niveaux}"));
    c.refus(&["message", "info", ""], "texte du message manquant");
    c.refus(&["attente"], "question manquante");
    let fins = "(terminé, échec, arrêté)";
    c.refus(&["fin"], &format!("statut de fin inconnu : rien {fins}"));
    c.refus(
        &["fin", "fini"],
        &format!("statut de fin inconnu : fini {fins}"),
    );
}

#[test]
fn REQ030_AC1_AC2_AC3_reprises_fins_et_actions_sans_accents() {
    let mut c = Copies::nouvelles(Script);
    c.pas(&["debut", "improve", "ajouter un export"]);
    c.pas(&["etape", "specifier", "en-cours"]);
    c.pas(&["attente", "laquelle ?"]);
    c.pas(&["debut", "improve", "la suite"]);
    assert_eq!(c.json()["statut"], "en-cours");
    c.pas(&["activite"]);
    c.pas(&["tache", "T-002", "relecture", "relecteur"]);
    c.pas(&["début", "improve"]);
    c.pas(&["fin", "échec", "rouge"]);
    c.pas(&["message", "info", "après la fin"]);
    c.pas(&["avancement", "boucle", "0", "0"]);
    assert_eq!(c.json()["statut"], "en-cours");
    c.pas(&["étape", "design", "fait"]);
    c.pas(&["étape", "design", "ignorée"]);
    c.pas(&["étape", "validation", "en-cours"]);
    c.pas(&["fin", "arrêté"]);
    c.pas(&[]);
    c.pas(&["début", "improve", "de nouveau"]);
    assert!(
        c.projets[1]
            .memoire(SUIVIS)
            .join("suivi-precedent.json")
            .is_file()
    );
    for commande in ["release", "review", "security", "ideate"] {
        c.pas(&["début", commande]);
        c.pas(&["fin", "terminé"]);
    }

    // Un terminal peut décomposer les accents.
    let projet = &c.projets[1];
    for args in [
        &["de\u{301}but", "build"][..],
        &["e\u{301}tape", "stack", "ignore\u{301}e"],
        &["ta\u{302}che", "T-002", "de\u{301}veloppement"],
        &["activite\u{301}", "x"],
        &["fin", "termine\u{301}"],
    ] {
        let sortie = kabiri(projet, args);
        assert_eq!(
            sortie.status.code(),
            Some(0),
            "{args:?} {}",
            texte(&sortie.stderr)
        );
    }
}

#[test]
fn REQ030_AC1_AC2_AC3_seuls_les_mille_derniers_messages_restent() {
    let mut c = Copies::nouvelles(Kabiri);
    c.pas(&["début", "build"]);
    let message = |n: usize| {
        let niveau = if n.is_multiple_of(100) {
            "alerte"
        } else {
            "info"
        };
        format!(
            "\n    {{\"date\": \"2026-01-01T09:00:00Z\", \"niveau\": \"{niveau}\", \"etape\": null, \"source\": \"test\", \"texte\": \"m{n}\"}}"
        )
    };
    let messages: Vec<String> = (0..1002).map(message).collect();
    let depart = fichier(&c.projets[0], "suivi.json");
    let (tete, _) = depart.split_once("  \"messages\": [").expect("messages");
    c.ecrire(
        ".kabiri/factory/suivis/suivi.json",
        &format!("{tete}  \"messages\": [{}\n  ]\n}}\n", messages.join(",")),
    );
    let resume = c.pas(&[]);
    assert!(
        resume.contains("MESSAGES: 990 info · 10 alertes · 0 erreurs\n"),
        "{resume}"
    );
    c.pas(&["message", "info", "dernier"]);
    let gardes = c.json()["messages"].as_array().expect("messages").clone();
    assert_eq!(gardes.len(), 1000);
    assert_eq!(gardes[0]["texte"], "m3");
    assert_eq!(gardes[999]["texte"], "dernier");
}

#[test]
fn REQ030_AC4_les_ecritures_simultanees_sont_toutes_gardees() {
    let projet = projet();
    assert!(kabiri(&projet, &["début", "build"]).status.success());
    let lances: Vec<_> = (0..16_u32)
        .map(|n| {
            let outil = if n.is_multiple_of(2) { Script } else { Kabiri };
            let nom = format!("m{n}");
            commande(&projet, outil, &[], &["message", "info", &nom])
                .stdout(Stdio::null())
                .spawn()
                .expect("lancement du suivi")
        })
        .collect();
    for mut processus in lances {
        assert!(processus.wait().expect("fin du suivi").success());
    }
    let json = json_du_suivi(&projet);
    let messages = json["messages"].as_array().expect("messages");
    for n in 0..16 {
        let nom = format!("m{n}");
        assert!(messages.iter().any(|m| m["texte"] == nom.as_str()), "{nom}");
    }
    assert_eq!(messages.len(), 17);
}

#[test]
fn REQ030_AC6_les_variables_ont_le_meme_effet_que_pour_le_script() {
    let mut c = Copies::nouvelles(Script);
    c.pas(&["début", "build"]);
    let ailleurs = c.projets[0].cache.join("ailleurs").display().to_string();
    let reglages = [
        ("SUIVI_SOURCE", "commit-\"tache\""),
        ("CLAUDE_CODE_SESSION_ID", "s2"),
        ("CLAUDE_CONFIG_DIR", ailleurs.as_str()),
    ];
    assert_eq!(c.avec(&reglages, &["message", "info", "a"]).0, Some(0));
    assert_eq!(c.avec(&reglages, &["message", "info", "b"]).0, Some(0));
    assert_eq!(c.json()["messages"][1]["source"], "commit-\"tache\"");
    assert_eq!(fichier(&c.projets[1], ".sessions"), "s1\ns2\n");

    let vides = [
        ("SUIVI_SOURCE", ""),
        ("CLAUDE_CODE_SESSION_ID", ""),
        ("CLAUDE_CONFIG_DIR", ""),
    ];
    assert_eq!(c.avec(&vides, &["message", "info", "c"]).0, Some(0));
    assert_eq!(c.json()["messages"][3]["source"], "orchestrateur");
    assert_eq!(fichier(&c.projets[1], ".sessions"), "s1\ns2\n");

    // La session est notée même quand l'action est refusée.
    let autre = [("CLAUDE_CODE_SESSION_ID", "s3")];
    assert_eq!(c.avec(&autre, &["étape", "inconnue", "fait"]).0, Some(2));
    assert_eq!(
        c.avec(
            &[("CLAUDE_CODE_SESSION_ID", "s4")],
            &["tâche", "T-9", "relecture"]
        )
        .0,
        Some(2)
    );
    assert_eq!(fichier(&c.projets[1], ".sessions"), "s1\ns2\ns3\ns4\n");

    // Une heure vide vaut l'heure courante.
    let projet = &c.projets[1];
    let sortie = lancer(
        projet,
        Kabiri,
        &[("SUIVI_MAINTENANT", "")],
        &["activité", "x"],
    );
    assert!(sortie.status.success());
    let date = json_du_suivi(projet)["mise_a_jour"]
        .as_str()
        .expect("date")
        .to_string();
    assert!(
        date.len() == 20 && date.ends_with('Z') && date.as_str() > "2026-10",
        "{date}"
    );
}

#[test]
fn REQ030_AC1_AC2_depuis_un_sous_dossier_la_racine_du_projet_est_retrouvee() {
    let projets = [projet(), projet()];
    let mut obtenus = Vec::new();
    for (projet, outil) in projets.iter().zip([Script, Kabiri]) {
        let heure = [("SUIVI_MAINTENANT", "2026-01-01T10:00:00Z")];
        let sous_dossier = projet.dossier.join("src/fond");
        fs::create_dir_all(&sous_dossier).expect("sous-dossier");
        let depuis = |dossier: &std::path::Path, args: &[&str]| {
            let mut lancement = commande(projet, outil, &heure, args);
            resultat(
                &lancement
                    .current_dir(dossier)
                    .output()
                    .expect("lancement du suivi"),
            )
        };
        assert_eq!(depuis(&sous_dossier, &["début", "build"]).0, Some(0));
        assert!(!sous_dossier.join(".kabiri").exists());
        // Un autre projet, dans celui-ci : son `.git` arrête la remontée.
        let voisin = projet.dossier.join("voisin");
        fs::create_dir_all(voisin.join(".git")).expect("voisin");
        let refus = depuis(&voisin, &["message", "info", "x"]);
        assert_eq!(refus.0, Some(2), "{refus:?}");
        assert!(!voisin.join(".kabiri").exists(), "un refus ne crée rien");
        obtenus.push((fichiers(projet), refus));
    }
    assert_eq!(obtenus[0], obtenus[1]);
}

#[test]
fn REQ030_AC2_une_nouvelle_commande_ecarte_l_usage_anterieur() {
    // Kabiri ne compte pas encore les coûts : seul le fichier d'usage se compare au script.
    let restes = [Script, Kabiri].map(|outil| {
        let projet = projet();
        let heure = [("SUIVI_MAINTENANT", "2026-01-01T10:00:00Z")];
        assert!(
            lancer(&projet, outil, &heure, &["début", "build"])
                .status
                .success()
        );
        ecrire(
            &projet,
            ".kabiri/factory/suivis/.usage.tsv",
            "2026-01-01T09:00:00Z\tm1\n2026-01-02T00:00:00Z\tm2\n",
        );
        assert!(
            lancer(&projet, outil, &heure, &["début", "improve"])
                .status
                .success()
        );
        fichier(&projet, ".usage.tsv")
    });
    assert_eq!(restes[1], "2026-01-02T00:00:00Z\tm2\n");
    assert_eq!(restes[0], restes[1]);
}

#[test]
fn REQ030_AC2_un_nombre_a_zeros_devant_reste_un_json_valide() {
    let projet = projet();
    assert!(kabiri(&projet, &["début", "build"]).status.success());
    assert!(
        kabiri(&projet, &["avancement", "plan", "007", "010"])
            .status
            .success()
    );
    assert_eq!(json_du_suivi(&projet)["etapes"][3]["faits"], 7);
    assert_eq!(json_du_suivi(&projet)["etapes"][3]["total"], 10);
}

#[test]
fn REQ030_AC7_un_ancien_suivi_se_lit_se_poursuit_et_se_complete() {
    let ancien = r#"{
  "$schema": "https://raw.githubusercontent.com/tixplop/simple-factory/master/schemas/suivi.schema.json",
  "format": 1,
  "commande": "build",
  "arguments": "specs",
  "produit": "demo",
  "statut": "en-cours",
  "debut": "2026-01-01T09:00:00Z",
  "mise_a_jour": "2026-01-01T09:30:00Z",
  "fin": null,
  "progression": 15,
  "etape_courante": "specifier",
  "activite": null,
  "compteurs": {"info": 1, "alerte": 0, "erreur": 0},
  "etapes": [
    {"id": "specifier", "titre": "Spécifier", "poids": 15, "statut": "fait", "progression": 100, "faits": null, "total": null, "detail": "", "debut": "2026-01-01T09:00:00Z", "fin": "2026-01-01T09:30:00Z"},
    {"id": "boucle", "titre": "Réalisation", "poids": 45, "statut": "à-faire", "progression": 0, "faits": null, "total": null, "detail": "", "debut": null, "fin": null}
  ],
  "messages": [
    {"date": "2026-01-01T09:00:00Z", "niveau": "info", "etape": null, "source": "orchestrateur", "texte": "Début de build specs"}
  ]
}
"#;
    let mut c = Copies::nouvelles(Kabiri);
    c.ecrire(".kabiri/factory/suivis/suivi.json", ancien);
    c.pas(&[]);
    c.pas(&["étape", "boucle", "en-cours"]);
    let json = c.json();
    assert_eq!(json["cout"]["appels"], 0);
    assert_eq!(json["modeles"], json!([]));
    assert_eq!(json["etapes"][0]["cout"]["appels"], 0);
    assert_eq!(json["taches"].as_array().map(Vec::len), Some(3));
    assert_eq!(json["factory"], json!([env!("CARGO_PKG_VERSION")]));
    assert_eq!(json["messages"].as_array().map(Vec::len), Some(1));
}

#[test]
fn REQ030_AC8_la_version_est_celle_de_kabiri_et_les_tarifs_sont_inclus() {
    let projet = projet();
    assert!(kabiri(&projet, &["début", "build"]).status.success());
    assert!(kabiri(&projet, &["message", "info", "x"]).status.success());
    let json = json_du_suivi(&projet);
    assert_eq!(json["factory"], json!([env!("CARGO_PKG_VERSION")]));
    let prix = include_str!("../factory/plugin/scripts/prix.tsv");
    let releve = prix.lines().find_map(|l| l.strip_prefix("Relevé: "));
    assert_eq!(json["tarifs"].as_str(), releve);
    // La factory n'est pas extraite dans le cache : la commande s'en passe.
    assert!(!projet.cache.join("kabiri").exists());
}

#[test]
fn REQ030_AC9_un_suivi_illisible_n_est_pas_modifie_et_debut_le_garde() {
    let projet = projet();
    assert!(kabiri(&projet, &["début", "build"]).status.success());
    let fichier = projet.memoire(SUIVIS).join("suivi.json");
    let entier = fs::read(&fichier).expect("suivi");
    // Coupé au milieu du texte, puis au milieu d'un caractère accentué.
    let accent = entier.iter().position(|&o| o == 0xc3).expect("accent");
    for longueur in [entier.len() / 2, accent + 1] {
        let coupe = &entier[..longueur];
        fs::write(&fichier, coupe).expect("suivi coupé");
        for args in [
            &[][..],
            &["étape", "specifier", "fait"],
            &["avancement", "plan", "1", "2"],
            &["tâche", "T-002", "relecture"],
            &["message", "info", "x"],
            &["attente", "?"],
            &["activité", "x"],
            &["fin", "terminé"],
        ] {
            let sortie = kabiri(&projet, args);
            assert_eq!(sortie.status.code(), Some(2), "{args:?}");
            assert_eq!(
                texte(&sortie.stderr),
                "ERREUR: suivi illisible (.kabiri/factory/suivis/suivi.json) : répare-le, ou repars de zéro avec suivi.sh début <commande>\n"
            );
            assert_eq!(fs::read(&fichier).expect("suivi"), coupe, "{args:?}");
        }
        assert!(kabiri(&projet, &["début", "build"]).status.success());
        let precedent = projet.memoire(SUIVIS).join("suivi-precedent.json");
        assert_eq!(fs::read(precedent).expect("précédent"), coupe);
        let json = json_du_suivi(&projet);
        assert_eq!(json["messages"].as_array().map(Vec::len), Some(1));
        assert_eq!(json["messages"][0]["texte"], "Début de build");
    }
}

#[test]
fn REQ030_AC1_une_panne_d_ecriture_ne_parle_pas_des_tickets() {
    let projet = projet();
    fs::create_dir(projet.memoire(SUIVIS).join(".lock")).expect("verrou impossible");
    let sortie = kabiri(&projet, &["début", "build"]);
    assert_eq!(sortie.status.code(), Some(2));
    let erreur = texte(&sortie.stderr);
    assert!(
        erreur.starts_with("ERREUR: Impossible de tenir le suivi : "),
        "{erreur}"
    );
}
