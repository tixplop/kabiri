//! `kabiri suivi`, comparé à `suivi.sh` de la factory sur des copies d'un même projet.
#![allow(non_snake_case)]

mod commun;

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use commun::{KABIRI, Projet, SUIVI_SH, ecrire, git, git_date, suivi as json_du_suivi};
use serde_json::{Value, json};

const PLAN: &str = ".kabiri/factory/plan.md";
const SUIVIS: &str = "factory/suivis";
const HISTORIQUE: &str = ".kabiri/factory/suivis/historique.js";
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

fn transcrire(claude: &Path, nom: &str, suite: &str) -> PathBuf {
    let chemin = claude.join("projects/-p").join(nom);
    fs::create_dir_all(chemin.parent().expect("dossier")).expect("dossier des transcriptions");
    let mut fichier = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&chemin)
        .expect("transcription");
    fichier.write_all(suite.as_bytes()).expect("transcription");
    chemin
}

/// Une ligne de transcription. `jetons` : entrée, cache 5 min, cache 1 h, lecture, sortie.
fn appel(date: &str, id: &str, modele: &str, vitesse: &str, jetons: [u64; 5]) -> String {
    let [entree, court, long, lecture, sortie] = jetons;
    let ecriture = court + long;
    format!(
        r#"{{"parentUuid":"p","type":"assistant","message":{{"model":"{modele}","id":"{id}","type":"message","role":"assistant","content":[{{"type":"tool_use","id":"toolu_1","name":"Bash","input":{{"command":"echo \"usage\""}}}}],"usage":{{"input_tokens":{entree},"cache_creation_input_tokens":{ecriture},"cache_read_input_tokens":{lecture},"output_tokens":{sortie},"cache_creation":{{"ephemeral_1h_input_tokens":{long},"ephemeral_5m_input_tokens":{court}}},"iterations":[{{"input_tokens":9,"output_tokens":9}}],"speed":"{vitesse}"}}}},"timestamp":"2026-01-01T{date}Z","uuid":"u"}}
"#
    )
}

/// Un appel d'Opus 5.5 qui n'a que des jetons d'entrée : 4 $ le million.
fn entree(date: &str, id: &str, jetons: u64) -> String {
    appel(
        date,
        id,
        "claude-opus-5-5",
        "standard",
        [jetons, 0, 0, 0, 0],
    )
}

/// L'étape ou la tâche de cet identifiant.
fn ligne<'a>(json: &'a Value, liste: &str, id: &str) -> &'a Value {
    let elements = json[liste].as_array().expect(liste);
    elements.iter().find(|e| e["id"] == id).expect(id)
}

/// Les appels et le montant d'un coût.
fn montant(cout: &Value) -> (u64, f64) {
    (
        cout["appels"].as_u64().expect("appels"),
        cout["usd"].as_f64().expect("usd"),
    )
}

fn fichier(projet: &Projet, nom: &str) -> String {
    fs::read_to_string(projet.memoire(SUIVIS).join(nom)).expect(nom)
}

/// Une ligne d'historique sans les versions de la factory.
fn sans_version(ligne: &str) -> String {
    let Some((avant, suite)) = ligne.split_once("\"factory\": [") else {
        return ligne.to_string();
    };
    let (_, apres) = suite.split_once(']').expect("factory");
    format!("{avant}\"factory\": []{apres}")
}

/// Tous les fichiers du suivi, sans la version de la factory.
fn fichiers(projet: &Projet) -> BTreeMap<String, String> {
    let Ok(entrees) = fs::read_dir(projet.memoire(SUIVIS)) else {
        return BTreeMap::new();
    };
    entrees
        .map(|e| e.expect("fichier").file_name().into_string().expect("nom"))
        .map(|nom| {
            let contenu = fichier(projet, &nom)
                .split_inclusive('\n')
                .filter(|l| !l.starts_with("  \"factory\": ["))
                .map(sans_version)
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
        // Les mêmes transcriptions pour les trois copies : mêmes chemins dans `.usage-offsets`.
        let claude = self.claude().display().to_string();
        tous.push(("CLAUDE_CONFIG_DIR", claude.as_str()));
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

    /// Comme `pas`, à cette heure du 1er janvier 2026.
    fn a(&mut self, heure: &str, args: &[&str]) -> String {
        let date = format!("2026-01-01T{heure}:00Z");
        let (code, sortie, erreur) = self.avec(&[("SUIVI_MAINTENANT", &date)], args);
        assert_eq!((code, erreur.as_str()), (Some(0), ""), "{args:?}");
        sortie
    }

    /// Les mêmes commandes git dans les trois copies, à la même date : mêmes commits.
    fn git(&self, heure: &str, args: &[&str]) {
        for projet in &self.projets {
            git_date(projet, &format!("2026-01-01T{heure}:00Z"), args);
        }
    }

    /// Modifie l'historique de chaque copie, qui garde sa version de la factory.
    fn retoucher(&self, retouche: impl Fn(&str) -> String) {
        for projet in &self.projets {
            let avant = fichier(projet, "historique.js");
            let apres = retouche(&avant);
            assert_ne!(apres, avant);
            ecrire(projet, HISTORIQUE, &apres);
        }
    }

    /// Les commandes de l'historique que Kabiri seul tient.
    fn demandes(&self) -> Vec<Value> {
        demandes(&self.projets[1])
    }

    /// Le dossier de Claude Code des trois copies.
    fn claude(&self) -> PathBuf {
        self.projets[0].cache.join("claude")
    }

    /// Ajoute à une transcription de `projects/-p`, comme Claude Code au fil de la session.
    fn transcrire(&self, nom: &str, suite: &str) -> PathBuf {
        transcrire(&self.claude(), nom, suite)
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
    let suivi = |args: &[&str]| {
        let sortie = kabiri(projet, args);
        assert_eq!(
            sortie.status.code(),
            Some(0),
            "{args:?} {}",
            texte(&sortie.stderr)
        );
        json_du_suivi(projet)
    };
    let json = suivi(&["de\u{301}but", "build"]);
    assert_eq!(json["commande"], "build");
    assert_eq!(json["statut"], "en-cours");
    let json = suivi(&["e\u{301}tape", "stack", "ignore\u{301}e"]);
    assert_eq!(ligne(&json, "etapes", "stack")["statut"], "ignorée");
    let json = suivi(&["ta\u{302}che", "T-002", "de\u{301}veloppement"]);
    assert_eq!(ligne(&json, "taches", "T-002")["phase"], "développement");
    let json = suivi(&["activite\u{301}", "x"]);
    assert_eq!(json["activite"]["texte"], "x");
    let json = suivi(&["fin", "termine\u{301}"]);
    assert_eq!(json["statut"], "terminé");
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
    // La même session a des transcriptions dans le dossier habituel et dans un autre.
    let maison = c.projets[0].cache.join("maison");
    let dossier = c.projets[0].cache.join("ailleurs");
    let habituelle = transcrire(
        &maison.join(".claude"),
        "s1.jsonl",
        &entree("09:00:00", "maison", 1),
    );
    let autre_part = transcrire(&dossier, "s2.jsonl", &entree("10:00:30", "ailleurs", 1));
    c.pas(&["début", "build"]);
    let ailleurs = dossier.display().to_string();
    let reglages = [
        ("SUIVI_SOURCE", "commit-\"tache\""),
        ("CLAUDE_CODE_SESSION_ID", "s2"),
        ("CLAUDE_CONFIG_DIR", ailleurs.as_str()),
    ];
    assert_eq!(c.avec(&reglages, &["message", "info", "a"]).0, Some(0));
    assert_eq!(c.avec(&reglages, &["message", "info", "b"]).0, Some(0));
    assert_eq!(c.json()["messages"][1]["source"], "commit-\"tache\"");
    assert_eq!(fichier(&c.projets[1], ".sessions"), "s1\ns2\n");
    let lus = fichier(&c.projets[1], ".usage.tsv");
    assert!(lus.contains("\tailleurs\t"), "{lus}");
    let position = |chemin: &Path| {
        let taille = fs::metadata(chemin).expect("transcription").len();
        format!("{}\t{taille}\n", chemin.display())
    };
    assert_eq!(
        fichier(&c.projets[1], ".usage-offsets"),
        position(&autre_part)
    );

    // Vide, le dossier de Claude Code est celui de la maison.
    let maison = maison.display().to_string();
    let vides = [
        ("HOME", maison.as_str()),
        ("SUIVI_SOURCE", ""),
        ("CLAUDE_CODE_SESSION_ID", ""),
        ("CLAUDE_CONFIG_DIR", ""),
    ];
    assert_eq!(c.avec(&vides, &["message", "info", "c"]).0, Some(0));
    assert_eq!(c.json()["messages"][3]["source"], "orchestrateur");
    assert_eq!(fichier(&c.projets[1], ".sessions"), "s1\ns2\n");
    assert_eq!(
        fichier(&c.projets[1], ".usage-offsets"),
        position(&habituelle)
    );

    // Un dossier relatif part de la racine du projet.
    for projet in &c.projets {
        transcrire(
            &projet.dossier.join("conf"),
            "s2.jsonl",
            &entree("10:00:40", "relatif", 1),
        );
    }
    let relatif = [("CLAUDE_CONFIG_DIR", "conf")];
    assert_eq!(c.avec(&relatif, &["message", "info", "d"]).0, Some(0));
    let positions = fichier(&c.projets[1], ".usage-offsets");
    assert!(
        positions.starts_with("conf/projects/-p/s2.jsonl\t"),
        "{positions}"
    );
    let lus = fichier(&c.projets[1], ".usage.tsv");
    assert!(lus.contains("\trelatif\t"), "{lus}");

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
    // Sans session : l'usage noté d'avance, à des dates choisies, reste seul.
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

const ANCIEN: &str = r#"{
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

#[test]
fn REQ030_AC7_un_ancien_suivi_se_lit_se_poursuit_et_se_complete() {
    let mut c = Copies::nouvelles(Kabiri);
    c.ecrire(".kabiri/factory/suivis/suivi.json", ANCIEN);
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
    let session = [
        ("CLAUDE_CODE_SESSION_ID", "s1"),
        ("SUIVI_MAINTENANT", "2026-01-01T10:00:00Z"),
    ];
    let suivi = |args: &[&str]| {
        let sortie = lancer(&projet, Kabiri, &session, args);
        assert!(sortie.status.success(), "{}", texte(&sortie.stderr));
    };
    suivi(&["début", "build"]);
    transcrire(
        &projet.cache.join("claude"),
        "s1.jsonl",
        &entree("10:00:30", "m1", 1_000_000),
    );
    suivi(&["message", "info", "x"]);
    let json = json_du_suivi(&projet);
    assert_eq!(montant(&json["cout"]), (1, 4.0));
    assert_eq!(json["factory"], json!([env!("CARGO_PKG_VERSION")]));
    let prix = include_str!("../factory/plugin/scripts/prix.tsv");
    let releve = prix.lines().find_map(|l| l.strip_prefix("Relevé: "));
    assert_eq!(json["tarifs"].as_str(), releve);
    // La factory n'est pas extraite dans le cache : la commande s'en passe.
    assert!(!projet.cache.join("kabiri").exists());
}

#[test]
fn REQ030_AC2_AC3_AC5_les_couts_sont_ceux_du_script() {
    let mut c = Copies::nouvelles(Script);
    let session = |suite: &str| c.transcrire("s1.jsonl", suite);
    let agent = |suite: &str| c.transcrire("s1/subagents/agent-a.jsonl", suite);
    // Avant la commande : ignoré.
    let t1 = session(&entree("09:59:00.100", "m0", 1_000_000));
    let t2 = agent("");
    c.a("10:00", &["début", "build"]);
    assert_eq!(montant(&c.json()["cout"]), (0, 0.0));
    c.a("10:00", &["étape", "specifier", "en-cours"]);
    // Le même message, dans son dernier état : 4 + 2 $.
    c.transcrire("s1.jsonl", &entree("10:00:30.500", "m1", 1_000_000));
    let dernier = [1_000_000, 0, 0, 0, 100_000];
    c.transcrire(
        "s1.jsonl",
        &appel("10:00:31.000", "m1", "claude-opus-5-5", "standard", dernier),
    );
    c.a("10:01", &["étape", "specifier", "fait"]);
    let json = c.json();
    assert_eq!(montant(&json["cout"]), (1, 6.0));
    assert_eq!(json["cout"]["sortie"], 100_000);
    assert_eq!(
        montant(&ligne(&json, "etapes", "specifier")["cout"]),
        (1, 6.0)
    );

    c.a("10:01", &["étape", "stack", "en-cours"]);
    // Mode rapide, seuil de prompt, caches 5 min et 1 h, modèle sans tarif.
    for (date, id, modele, vitesse, jetons) in [
        (
            "10:01:10.000",
            "m2",
            "claude-opus-5-5",
            "fast",
            [0, 0, 0, 0, 1_000_000],
        ),
        (
            "10:01:20.000",
            "m3",
            "claude-haiku-5-5",
            "standard",
            [200_000, 0, 0, 0, 0],
        ),
        (
            "10:01:30.000",
            "m4",
            "claude-sonnet-5-5",
            "standard",
            [0, 1_000_000, 1_000_000, 1_000_000, 0],
        ),
        (
            "10:01:40.000",
            "m5",
            "modele-inconnu",
            "standard",
            [5, 0, 0, 0, 5],
        ),
    ] {
        c.transcrire(
            "s1/subagents/agent-a.jsonl",
            &appel(date, id, modele, vitesse, jetons),
        );
    }
    // Une ligne en cours d'écriture attend sa fin.
    c.transcrire(
        "s1/subagents/agent-a.jsonl",
        r#"{"type":"assistant","message":{"model":"claude-opus-5-5","id":"m6""#,
    );
    let lue = fs::metadata(&t2).expect("sous-agent").len();
    c.a("10:02", &["étape", "stack", "fait"]);
    assert_eq!(
        ligne(&c.json(), "etapes", "stack")["cout"],
        json!({"appels": 4, "entree": 200_005, "cache_ecriture": 2_000_000, "cache_lecture": 1_000_000, "sortie": 1_000_005, "usd": 46.7, "sans_tarif": 1})
    );
    // Les positions : la session puis son sous-agent, sans la ligne incomplète.
    let complete =
        lue - r#"{"type":"assistant","message":{"model":"claude-opus-5-5","id":"m6""#.len() as u64;
    assert_eq!(
        fichier(&c.projets[1], ".usage-offsets"),
        format!(
            "{}\t{}\n{}\t{complete}\n",
            t1.display(),
            fs::metadata(&t1).expect("session").len(),
            t2.display()
        )
    );

    c.transcrire(
        "s1/subagents/agent-a.jsonl",
        concat!(
            r#","type":"message","usage":{"input_tokens":0,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":50000},"speed":"standard"},"timestamp":"2026-01-01T10:02:30.000Z"}"#,
            "\n"
        ),
    );
    c.a(
        "10:02",
        &["étape", "boucle", "en-cours", "developer · T-002"],
    );
    c.a("10:02", &["tâche", "T-002", "développement", "developer"]);
    c.a("10:03", &["message", "info", "tâche finie"]);
    let json = c.json();
    assert_eq!(montant(&ligne(&json, "etapes", "boucle")["cout"]), (1, 1.0));
    assert_eq!(ligne(&json, "etapes", "boucle")["cout"]["sortie"], 50_000);
    assert_eq!(montant(&ligne(&json, "taches", "T-002")["cout"]), (1, 1.0));
    assert_eq!(montant(&ligne(&json, "taches", "T-003")["cout"]), (0, 0.0));
    let usage = fichier(&c.projets[1], ".usage.tsv");
    assert_eq!(usage.matches("\tm6\t").count(), 1, "{usage}");
    assert_eq!(montant(&json["cout"]), (6, 53.7));
    assert_eq!(json["cout"]["sans_tarif"], 1);
    let resume = c.a("10:04", &[]);
    assert!(
        resume.contains("\nCOÛT: 53.70 $ estimés · 5350010 tokens · 6 appels · 1 sans tarif\n"),
        "{resume}"
    );

    // Une nouvelle commande repart de zéro et écarte l'usage antérieur.
    c.a("10:05", &["début", "improve", "export"]);
    assert_eq!(montant(&c.json()["cout"]), (0, 0.0));
    assert_eq!(fichier(&c.projets[1], ".usage.tsv"), "");
    let vide = c.projets[0].cache.join("vide").display().to_string();
    let sans_session = [("CLAUDE_CODE_SESSION_ID", ""), ("CLAUDE_CONFIG_DIR", &vide)];
    assert_eq!(
        c.avec(&sans_session, &["message", "info", "sans session"])
            .0,
        Some(0)
    );
    assert_eq!(montant(&c.json()["cout"]), (0, 0.0));

    // Design s'ouvre pendant specifier, qui reprend après lui : aucun appel compté deux fois.
    c.a("10:05", &["étape", "specifier", "en-cours"]);
    c.transcrire("s1.jsonl", &entree("10:05:30.000", "m7", 1_000_000));
    c.a("10:06", &["étape", "design", "en-cours"]);
    c.transcrire("s1.jsonl", &entree("10:06:30.000", "m8", 500_000));
    c.a("10:07", &["étape", "design", "fait"]);
    c.transcrire("s1.jsonl", &entree("10:07:30.000", "m9", 250_000));
    c.a("10:08", &["étape", "specifier", "fait"]);
    let json = c.json();
    assert_eq!(
        montant(&ligne(&json, "etapes", "specifier")["cout"]),
        (2, 5.0)
    );
    assert_eq!(montant(&ligne(&json, "etapes", "design")["cout"]), (1, 2.0));
    assert_eq!(montant(&json["cout"]), (3, 7.0));
    assert_eq!(json["modeles"][0]["modele"], "claude-opus-5-5");
    assert_eq!(montant(&json["modeles"][0]["cout"]), (3, 7.0));

    // Deux modèles tarifés ; le message local de Claude Code n'est pas un appel.
    c.a("10:10", &["début", "improve", "modèles"]);
    c.a("10:10", &["début", "release"]);
    let un_million = [1_000_000; 5];
    c.transcrire(
        "s1.jsonl",
        &appel("10:10:10.000", "n1", "claude-opus-5-6", "fast", un_million),
    );
    c.transcrire(
        "s1/subagents/agent-a.jsonl",
        &appel(
            "10:10:11.000",
            "n2",
            "claude-sonnet-5-6",
            "standard",
            un_million,
        ),
    );
    c.transcrire(
        "s1.jsonl",
        &appel("10:10:12.000", "n3", "<synthetic>", "standard", [0; 5]),
    );
    c.a("10:11", &["message", "info", "x"]);
    let json = c.json();
    assert_eq!(montant(&json["cout"]), (2, 93.0));
    assert_eq!(json["cout"]["sans_tarif"], 0);
    let modeles: Vec<_> = json["modeles"]
        .as_array()
        .expect("modèles")
        .iter()
        .map(|m| (m["modele"].as_str().expect("nom"), montant(&m["cout"])))
        .collect();
    assert_eq!(
        modeles,
        [
            ("claude-opus-5-6", (1, 74.4)),
            ("claude-sonnet-5-6", (1, 18.6))
        ]
    );
    let resume = c.a("10:11", &[]);
    assert!(
        resume.contains(
            "\nMODÈLES: claude-opus-5-6 74.40 $ (1 appels) · claude-sonnet-5-6 18.60 $ (1 appels)\n"
        ),
        "{resume}"
    );
    c.a("10:12", &["fin", "terminé", "ok"]);
    let incomplet = |json: &Value| {
        let messages = json["messages"].as_array().expect("messages");
        messages
            .iter()
            .filter(|m| {
                m["texte"]
                    .as_str()
                    .expect("texte")
                    .starts_with("Coût incomplet")
            })
            .map(|m| (m["niveau"].clone(), m["texte"].clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(incomplet(&c.json()), []);

    // Modèle sans tarif : alerte à la fin.
    c.a("10:13", &["début", "improve", "y"]);
    for (date, id) in [("10:13:10.000", "n4"), ("10:13:11.000", "n5")] {
        c.transcrire(
            "s1.jsonl",
            &appel(date, id, "claude-opus-9", "standard", [5, 0, 0, 0, 5]),
        );
    }
    c.a("10:14", &["fin", "terminé", "ok"]);
    assert_eq!(
        incomplet(&c.json()),
        [(
            json!("alerte"),
            json!("Coût incomplet : modèle sans tarif dans prix.tsv : claude-opus-9 (2 appels)")
        )]
    );
    let resume = c.a("10:15", &[]);
    assert!(
        resume.contains("\nMODÈLES: claude-opus-9 sans tarif (2 appels)\n"),
        "{resume}"
    );
}

#[test]
fn REQ030_AC2_AC3_AC5_sous_agents_reecriture_refus_et_reprises() {
    let mut c = Copies::nouvelles(Kabiri);
    c.a("10:00", &["début", "build"]);
    let session = c.transcrire("s1.jsonl", &entree("10:00:10", "m1", 1_000_000));
    // Le type de l'agent, avec ou sans « factory: », et les deux cas où il manque.
    for (nom, meta) in [
        ("d", Some(r#"{"model":"m"}"#)),
        ("b", Some(r#"{"agentType": "relecteur"}"#)),
        (
            "a",
            Some(r#"{"agentType":"factory:developer","model":"m"}"#),
        ),
        ("c", None),
    ] {
        c.transcrire(
            &format!("s1/subagents/agent-{nom}.jsonl"),
            &entree("10:00:20", &format!("m-{nom}"), 1),
        );
        if let Some(meta) = meta {
            c.transcrire(&format!("s1/subagents/agent-{nom}.meta.json"), meta);
        }
    }
    c.a("10:01", &["message", "info", "x"]);
    let agents: Vec<(String, String)> = fichier(&c.projets[1], ".usage.tsv")
        .lines()
        .map(|l| {
            let champs: Vec<&str> = l.split('\t').collect();
            (champs[1].to_string(), champs[9].to_string())
        })
        .collect();
    let attendus = [
        ("m1", "orchestrateur"),
        ("m-a", "developer"),
        ("m-b", "relecteur"),
        ("m-c", "sous-agent"),
        ("m-d", "sous-agent"),
    ]
    .map(|(id, agent)| (id.to_string(), agent.to_string()));
    assert_eq!(agents, attendus);

    // Réécrite plus courte, la transcription est relue depuis le début.
    let avant = fs::metadata(&session).expect("session").len();
    let court = r#"{"message":{"model":"claude-opus-5-5","id":"m2","usage":{"input_tokens":1000000}},"timestamp":"2026-01-01T10:01:30Z"}
"#;
    assert!((court.len() as u64) < avant);
    fs::write(&session, court).expect("réécriture");
    c.a("10:02", &["message", "info", "y"]);
    assert_eq!(montant(&c.json()["cout"]).0, 6);
    let positions = fichier(&c.projets[1], ".usage-offsets");
    let notee = format!("{}\t{}\n", session.display(), court.len());
    assert!(positions.starts_with(&notee), "{positions}");

    // Une action refusée a quand même lu les transcriptions.
    for (id, refus) in [
        ("r1", &["étape", "inconnue", "fait"][..]),
        ("r2", &["tâche", "T-999", "relecture"]),
    ] {
        c.transcrire("s1.jsonl", &entree("10:02:30", id, 1));
        assert_eq!(c.avec(&[], refus).0, Some(2));
        let usage = fichier(&c.projets[1], ".usage.tsv");
        assert!(usage.contains(&format!("\t{id}\t")), "{usage}");
        let lue = fs::metadata(&session).expect("session").len();
        let positions = fichier(&c.projets[1], ".usage-offsets");
        let notee = format!("{}\t{lue}\n", session.display());
        assert!(positions.starts_with(&notee), "{positions}");
    }

    // La reprise d'une commande garde ses coûts.
    c.a("10:03", &["début", "build", "encore"]);
    let json = c.json();
    assert_eq!(json["debut"], "2026-01-01T10:00:00Z");
    assert_eq!(montant(&json["cout"]).0, 8);

    // Un ancien suivi se poursuit avec l'usage déjà noté.
    c.ecrire(".kabiri/factory/suivis/suivi.json", ANCIEN);
    c.ecrire(
        ".kabiri/factory/suivis/.usage.tsv",
        "2026-01-01T09:10:00Z\tv1\tclaude-opus-5-5\tstandard\t1000000\t0\t0\t0\t0\torchestrateur\n",
    );
    c.a("10:04", &["message", "info", "z"]);
    let json = c.json();
    assert_eq!(
        montant(&ligne(&json, "etapes", "specifier")["cout"]),
        (1, 4.0)
    );
    assert_eq!(montant(&json["cout"]).0, 1);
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

/// Les objets des lignes `demande(…)` de l'historique, chacun avec les champs attendus.
fn demandes(projet: &Projet) -> Vec<Value> {
    fichier(projet, "historique.js")
        .lines()
        .filter_map(|l| l.strip_prefix("demande(")?.strip_suffix(");"))
        .map(|l| {
            let demande: Value = serde_json::from_str(l).expect("JSON");
            let champs: Vec<&String> = demande.as_object().expect("objet").keys().collect();
            let mut attendus = [
                "debut",
                "fin",
                "commande",
                "arguments",
                "statut",
                "factory",
                "version",
                "actif",
                "agents",
                "etapes",
                "taches",
            ];
            attendus.sort_unstable();
            assert_eq!(champs, attendus);
            demande
        })
        .collect()
}

/// Chaque commande de l'historique suit le schéma, vérifié si `jsonschema` est là.
fn historique_valide(projet: &Projet) {
    let lignes: String = demandes(projet).iter().map(|d| format!("{d}\n")).collect();
    let python = |script: &str| {
        let mut processus = Command::new("python3")
            .args(["-I", "-c", script])
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/factory/schemas/historique.schema.json"
            ))
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut entree = processus.stdin.take().expect("entrée de python");
        let _ = entree.write_all(lignes.as_bytes());
        drop(entree);
        processus.wait()
    };
    if !python("import jsonschema").is_ok_and(|statut| statut.success()) {
        return;
    }
    let valide = python(
        "import json, jsonschema, sys
v = jsonschema.Draft202012Validator(json.load(open(sys.argv[1])))
for l in sys.stdin: v.validate(json.loads(l))",
    );
    assert!(valide.expect("python3").success(), "{lignes}");
}

/// L'usage d'un agent sur un modèle qui n'a que des jetons d'entrée, comme l'historique le note.
fn usage(
    agent: &str,
    modele: &str,
    appels: u64,
    jetons: u64,
    usd: &str,
    sans_tarif: u64,
) -> String {
    format!(
        r#"{{"agent": "{agent}", "modele": "{modele}", "appels": {appels}, "entree": {jetons}, "cache_ecriture": 0, "cache_lecture": 0, "sortie": 0, "usd": {usd}, "sans_tarif": {sans_tarif}}}"#
    )
}

#[test]
fn REQ031_AC1_AC3_REQ030_AC2_une_commande_finie_est_rangee() {
    let mut c = Copies::nouvelles(Script);
    for projet in &c.projets {
        git(projet, &["init", "--quiet"]);
    }
    let commit = ["commit", "--quiet", "--allow-empty", "-m"];
    let commiter = |c: &Copies, heure, message| c.git(heure, &[&commit[..], &[message]].concat());
    commiter(&c, "09:00", "feat(T-002): avant la commande");
    c.a("10:00", &["début", "improve", "un \"export\""]);
    c.a("10:00", &["étape", "boucle", "en-cours"]);
    c.a("10:00", &["tâche", "T-002", "développement"]);
    c.transcrire(
        "s1/subagents/agent-a.meta.json",
        r#"{"agentType":"factory:developer","model":"m"}"#,
    );
    let million = [1_000_000, 0, 0, 0, 0];
    c.transcrire(
        "s1/subagents/agent-a.jsonl",
        &appel("10:04:00", "h2", "claude-sonnet-5-6", "standard", million),
    );
    c.a("10:05", &["tâche", "T-002", "relecture"]);
    for (date, id) in [("10:06:00", "h1"), ("10:36:00", "h3")] {
        c.transcrire(
            "s1.jsonl",
            &appel(date, id, "claude-opus-5-6", "standard", million),
        );
    }
    commiter(&c, "10:30", "feat(T-002): le premier");
    commiter(&c, "10:35", "fix(T-002): le second");
    c.ecrire(
        PLAN,
        &PLAN_INITIAL.replace("recherche\nStatut: à-faire", "recherche\nStatut: fait"),
    );
    c.a("10:40", &["fin", "terminé"]);

    let seul = &c.projets[1];
    let premier = Command::new("git")
        .args(["log", "--format=%h", "--grep=le premier"])
        .current_dir(&seul.dossier)
        .output()
        .expect("git log");
    let premier = texte(&premier.stdout).trim().to_string();
    let developer = usage("developer", "claude-sonnet-5-6", 1, 1_000_000, "2.0000", 0);
    let orchestrateur = usage(
        "orchestrateur",
        "claude-opus-5-6",
        2,
        2_000_000,
        "8.0000",
        0,
    );
    let agents = format!("[{developer}, {orchestrateur}]");
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        fichier(seul, "historique.js"),
        format!(
            concat!(
                r#"projet({{"$schema": "https://raw.githubusercontent.com/tixplop/simple-factory/master/schemas/historique.schema.json", "format": 1, "produit": "demo"}});"#,
                "\n",
                r#"demande({{"debut": "2026-01-01T10:00:00Z", "fin": "2026-01-01T10:40:00Z", "commande": "improve", "arguments": "un \"export\"", "statut": "terminé", "factory": ["{version}"], "version": null, "actif": 600, "agents": {agents}, "etapes": [{{"id": "boucle", "actif": 600, "usd": 10.0000}}], "#,
                r#""taches": [{{"id": "T-002", "titre": "ajouter la recherche", "statut": "fait", "corrections": 0, "relances": 0, "commit": "{premier}", "debut": "2026-01-01T10:00:00Z", "fin": "2026-01-01T10:40:00Z", "actif": 600, "agents": {agents}, "#,
                r#""phases": [{{"phase": "développement", "duree": 300, "usd": 2.0000}}, {{"phase": "relecture", "duree": 2100, "usd": 8.0000}}]}}]}});"#,
                "\n",
            ),
            version = version,
            agents = agents,
            premier = premier,
        )
    );
    historique_valide(seul);
}

#[test]
fn REQ031_AC3_pauses_tache_sans_fin_etape_ignoree_et_modele_sans_tarif() {
    let mut c = Copies::nouvelles(Kabiri);
    c.a("10:00", &["début", "build"]);
    c.a("10:00", &["étape", "specifier", "en-cours"]);
    c.a("10:00", &["étape", "design", "ignorée"]);
    c.a("10:00", &["tâche", "T-003", "développement"]);
    // 900 secondes après le début : comptées ; 901 après le dernier appel : non.
    c.transcrire("s1.jsonl", &entree("10:15:00", "m1", 1_000_000));
    c.transcrire("s1.jsonl", &entree("10:30:01", "m2", 1_000_000));
    // Lu après la session, mais premier dans l'usage trié.
    c.transcrire(
        "s1/subagents/agent-a.jsonl",
        &appel(
            "10:15:00",
            "a0",
            "modele-inconnu",
            "standard",
            [5, 0, 0, 0, 0],
        ),
    );
    c.a("10:32", &["fin", "échec"]);

    let demande = c.demandes().remove(0);
    assert_eq!(demande["statut"], "échec");
    assert_eq!(demande["actif"], 900 + 119);
    let agents: Value = serde_json::from_str(&format!(
        "[{}, {}]",
        usage("sous-agent", "modele-inconnu", 1, 5, "0.0000", 1),
        usage(
            "orchestrateur",
            "claude-opus-5-5",
            2,
            2_000_000,
            "8.0000",
            0
        )
    ))
    .expect("agents");
    assert_eq!(demande["agents"], agents);
    assert_eq!(
        demande["etapes"],
        json!([{"id": "specifier", "actif": 1019, "usd": 8.0}])
    );
    assert_eq!(demande["taches"].as_array().map(Vec::len), Some(1));
    let tache = &demande["taches"][0];
    assert_eq!(tache["id"], "T-003");
    assert_eq!(tache["statut"], "en-cours");
    assert_eq!(tache["commit"], Value::Null);
    assert_eq!(tache["fin"], "2026-01-01T10:32:00Z");
    assert_eq!(tache["actif"], 1019);
    assert_eq!(
        tache["phases"],
        json!([{"phase": "développement", "duree": 1920, "usd": 8.0}])
    );
    historique_valide(&c.projets[1]);
}

#[test]
fn REQ031_AC2_AC3_une_commande_remplacee_est_rangee_comme_arretee() {
    let mut c = Copies::nouvelles(Script);
    let ancienne = r#"demande({"debut": "2025-12-01T00:00:00Z", "fin": "2025-12-01T01:00:00Z", "commande": "review"});"#;
    c.ecrire(
        HISTORIQUE,
        &format!("// à moi\nprojet({{\"produit\": \"vieux\"}});\n{ancienne}\n"),
    );
    c.a("10:00", &["début", "improve", "un export"]);
    c.a("10:00", &["étape", "boucle", "en-cours"]);
    c.a("10:00", &["tâche", "T-002", "développement"]);
    c.transcrire("s1.jsonl", &entree("10:02:00", "m1", 1_000_000));
    // Daté d'après la dernière écriture : hors de la commande.
    c.transcrire("s1.jsonl", &entree("10:07:00", "m2", 1_000_000));
    c.a("10:05", &["message", "info", "x"]);
    // Le plan a changé depuis : la tâche reste telle que le suivi l'a laissée.
    let plan = PLAN_INITIAL
        .replace("Produit: demo", "Produit: autre")
        .replace("recherche\nStatut: à-faire", "recherche\nStatut: fait");
    c.ecrire(PLAN, &plan);
    c.a("10:10", &["début", "review"]);

    let historique = fichier(&c.projets[1], "historique.js");
    let lignes: Vec<&str> = historique.lines().collect();
    assert_eq!(lignes.len(), 3, "{historique}");
    assert!(lignes[0].starts_with("projet({") && lignes[0].ends_with(r#""produit": "autre"});"#));
    assert_eq!(lignes[1], ancienne);
    let rangee: Value = serde_json::from_str(&lignes[2][8..lignes[2].len() - 2]).expect("JSON");
    assert_eq!(rangee["commande"], "improve");
    assert_eq!(rangee["statut"], "arrêté");
    assert_eq!(rangee["fin"], "2026-01-01T10:05:00Z");
    assert_eq!(rangee["actif"], 300);
    assert_eq!(
        rangee["etapes"],
        json!([{"id": "boucle", "actif": 300, "usd": 4.0}])
    );
    let tache = &rangee["taches"][0];
    assert_eq!(tache["statut"], "en-cours");
    assert_eq!(tache["fin"], "2026-01-01T10:05:00Z");
    assert_eq!(
        tache["phases"],
        json!([{"phase": "développement", "duree": 300, "usd": 4.0}])
    );

    // Une reprise ne range rien.
    c.a("10:11", &["début", "review"]);
    assert_eq!(fichier(&c.projets[1], "historique.js"), historique);
}

#[test]
fn REQ031_AC2_une_commande_n_est_rangee_qu_une_fois() {
    let mut c = Copies::nouvelles(Kabiri);
    c.a("10:00", &["début", "improve"]);
    c.a("10:40", &["fin", "terminé"]);
    c.a("10:41", &["message", "info", "après la fin"]);
    c.a("10:42", &["fin", "terminé"]);
    let fins = |c: &Copies| -> Vec<Value> {
        let demandes = c.demandes();
        demandes.iter().map(|d| d["fin"].clone()).collect()
    };
    assert_eq!(fins(&c), [json!("2026-01-01T10:42:00Z")]);

    // Déjà rangée : la remplacer ne touche pas à sa ligne.
    c.retoucher(|h| h.replace(r#""arguments": """#, r#""arguments": "retouchée""#));
    c.a("11:00", &["début", "release"]);
    assert_eq!(c.demandes()[0]["arguments"], "retouchée");
    c.a("11:10", &["début", "review"]);
    assert_eq!(c.demandes().len(), 2);
    assert_eq!(c.demandes()[1]["statut"], "arrêté");

    // Importée : même fin, autre début.
    c.retoucher(|h| {
        h.replace(
            r#""debut": "2026-01-01T10:00:00Z", "fin": "2026-01-01T10:42:00Z""#,
            r#""debut": "2026-01-01T09:59:00Z", "fin": "2026-01-01T11:20:00Z""#,
        )
    });
    c.a("11:20", &["fin", "terminé"]);
    assert_eq!(c.demandes().len(), 3);
    c.retoucher(|h| {
        h.lines()
            .filter(|l| !l.contains("T11:10:00Z"))
            .map(|l| format!("{l}\n"))
            .collect()
    });
    c.a("11:30", &["début", "improve"]);
    assert_eq!(c.demandes().len(), 2);
}

#[test]
fn REQ031_AC4_la_version_livree_est_celle_du_dernier_tag_pas_encore_note() {
    let mut c = Copies::nouvelles(Script);
    for projet in &c.projets {
        git(projet, &["init", "--quiet"]);
    }
    c.git("09:00", &["commit", "--quiet", "--allow-empty", "-m", "x"]);
    for tag in ["v0.9.0", "v0.10.0", "v9"] {
        c.git("09:00", &["tag", tag]);
    }
    let derniere = |c: &Copies| c.demandes().last().expect("demande")["version"].clone();
    c.a("10:00", &["début", "build"]);
    c.a("10:01", &["fin", "terminé"]);
    assert_eq!(derniere(&c), "v0.10.0");
    // Close de nouveau, elle garde la sienne.
    c.a("10:02", &["fin", "terminé"]);
    assert_eq!(derniere(&c), "v0.10.0");
    c.a("10:03", &["début", "release"]);
    c.a("10:04", &["fin", "terminé"]);
    assert_eq!(derniere(&c), Value::Null);

    c.git("10:04", &["tag", "v0.11.0"]);
    for (heure, commande, statut) in [
        ("10:05", "improve", "terminé"),
        ("10:06", "build", "échec"),
        ("10:07", "release", "arrêté"),
    ] {
        c.a(heure, &["début", commande]);
        c.a(heure, &["fin", statut]);
        assert_eq!(derniere(&c), Value::Null, "{commande} {statut}");
    }
    c.a("10:08", &["début", "release"]);
    c.a("10:09", &["attente", "?"]);
    c.a("10:10", &["fin", "terminé"]);
    assert_eq!(derniere(&c), "v0.11.0");
}

#[test]
fn REQ031_AC4_sans_programme_git_la_commande_est_rangee_sans_commit_ni_version() {
    let projet = projet();
    git(&projet, &["init", "--quiet"]);
    git(&projet, &["commit", "--quiet", "--allow-empty", "-m", "x"]);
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
        let sortie = lancer(&projet, Kabiri, &sans_git, args);
        assert!(sortie.status.success(), "{}", texte(&sortie.stderr));
    }
    let demande = demandes(&projet).remove(0);
    assert_eq!(demande["version"], Value::Null);
    assert_eq!(demande["taches"][0]["commit"], Value::Null);
}

#[test]
fn REQ031_AC5_le_script_et_kabiri_tiennent_le_meme_historique() {
    let historiques = [
        [Script, Script],
        [Kabiri, Kabiri],
        [Script, Kabiri],
        [Kabiri, Script],
    ]
    .map(|outils| {
        let projet = projet();
        for (outil, (heure, commande)) in
            outils.into_iter().zip([("10", "build"), ("11", "review")])
        {
            for (minute, args) in [
                ("00", &["début", commande][..]),
                ("30", &["fin", "terminé"]),
            ] {
                let date = format!("2026-01-01T{heure}:{minute}:00Z");
                let reglages = [("SUIVI_MAINTENANT", date.as_str())];
                assert!(lancer(&projet, outil, &reglages, args).status.success());
            }
        }
        sans_version_partout(&fichier(&projet, "historique.js"))
    });
    assert_eq!(historiques[0].matches("demande(").count(), 2);
    for historique in &historiques[1..] {
        assert_eq!(historique, &historiques[0]);
    }
}

fn sans_version_partout(historique: &str) -> String {
    historique.split_inclusive('\n').map(sans_version).collect()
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

/// Un projet dont les commandes passées restent à reprendre.
fn projet_sans_historique() -> Projet {
    let projet = projet();
    fs::remove_file(projet.dossier.join(HISTORIQUE)).expect("historique");
    projet
}

/// Comme `transcrire`, rangée sous le chemin de ce dossier.
fn transcrire_sous(claude: &Path, dossier: &Path, nom: &str, suite: &str) {
    let chemin = claude.join("projects").join(range_sous(dossier));
    // Un chemin absolu remplace le `projects/-p` de `transcrire`.
    transcrire(claude, &format!("{}/{nom}", chemin.display()), suite);
}

/// Une commande tapée ; `arguments` est écrit tel qu'en JSON.
fn tapee(date: &str, commande: &str, arguments: &str) -> String {
    format!(
        r#"{{"type":"user","message":{{"role":"user","content":"<command-message>x</command-message>\n<command-name>/factory:{commande}</command-name>\n<command-args>{arguments}</command-args>"}},"timestamp":"{date}.000Z"}}
"#
    )
}

/// Un appel d'Opus qui lance un outil, avec ce nombre de jetons d'entrée.
fn outil(date: &str, id: &str, nom: &str, entree: &str, jetons: u64) -> String {
    format!(
        r#"{{"type":"assistant","message":{{"model":"claude-opus-5-6","id":"{id}","content":[{{"type":"tool_use","id":"t","name":"{nom}","input":{{{entree}}}}}],"usage":{{"input_tokens":{jetons},"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":0}}}},"timestamp":"{date}.000Z"}}
"#
    )
}

fn bash(date: &str, id: &str, commande: &str) -> String {
    let entree = format!(r#""command":"{commande}""#);
    outil(date, id, "Bash", &entree, 1000)
}

fn skill(date: &str, id: &str, commande: &str, arguments: &str) -> String {
    let entree = format!(r#""skill":"factory:{commande}","args":"{arguments}""#);
    outil(date, id, "Skill", &entree, 1000)
}

/// Une heure du 1er janvier 2026.
fn le(heure: &str) -> String {
    format!("2026-01-01T{heure}")
}

fn reprises(n: usize) -> String {
    format!(
        "HISTORIQUE: {n} commandes passées reprises des transcriptions de ce poste\nSUIVI: en-cours · 0 %\n"
    )
}

impl Copies {
    /// Des projets sans historique.
    fn sans_historique(premier: Outil) -> Self {
        let mut copies = Self::nouvelles(premier);
        copies.projets = [(); 3].map(|()| projet_sans_historique());
        copies
    }

    /// Ajoute à une transcription de chaque copie, rangée sous son chemin.
    fn passe(&self, nom: &str, suite: &str) {
        for projet in &self.projets {
            transcrire_sous(&self.claude(), &projet.dossier, nom, suite);
        }
    }

    /// Démarre une commande : même sortie, même code et même historique, sans rien masquer.
    fn demarrer(&mut self, session: &str) -> String {
        let reglages = [("CLAUDE_CODE_SESSION_ID", session)];
        let (code, sortie, erreur) = self.avec(&reglages, &["début", "improve", "z"]);
        assert_eq!((code, erreur.as_str()), (Some(0), ""));
        let [script, seul, mele] = &self.projets;
        let attendu = fichier(script, "historique.js");
        assert_eq!(fichier(seul, "historique.js"), attendu);
        assert_eq!(fichier(mele, "historique.js"), attendu);
        sortie
    }
}

/// Les valeurs de ce champ, une par commande de l'historique.
fn champs(demandes: &[Value], nom: &str) -> Vec<Value> {
    demandes.iter().map(|d| d[nom].clone()).collect()
}

#[test]
fn REQ031_AC6_AC7_les_commandes_passees_sont_reprises_des_transcriptions() {
    let mut c = Copies::sans_historique(Kabiri);
    for projet in &c.projets {
        git(projet, &["init", "--quiet"]);
    }
    c.git(
        "09:10",
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            r#"feat(T-001): Le "titre""#,
        ],
    );
    c.git("09:12", &["tag", "-a", "v0.7.0", "-m", "v0.7.0"]);
    let b = "S=/x/simple-factory/factory/0.30.0/scripts; bash $S/suivi.sh";
    let a1 = [
        tapee(&le("09:00:00"), "improve", r#"export \"csv\"\nen é"#),
        outil(
            &le("09:00:10"),
            "r1",
            "Bash",
            &format!(
                r#""command":"{b} début improve x; bash $S/suivi.sh étape specifier en-cours""#
            ),
            1_000_000,
        ),
        bash(
            &le("09:05:00"),
            "r2",
            &format!(
                "{b} étape specifier fait; bash $S/suivi.sh étape boucle en-cours; bash $S/suivi.sh tâche T-001 développement"
            ),
        ),
        bash(&le("09:08:00"), "r3", &format!("{b} tâche T-001 relecture")),
        bash(
            &le("09:12:00"),
            "r4",
            &format!(r#"{b} fin terminé \"ok\"; bash $S/suivi.sh début release"#),
        ),
        bash(&le("09:13:00"), "r5", &format!("{b} fin terminé")),
    ];
    c.passe("a1.jsonl", &a1.concat());
    c.passe(
        "a1/subagents/agent-z.meta.json",
        r#"{"agentType":"factory:developer"}"#,
    );
    c.passe(
        "a1/subagents/agent-z.jsonl",
        &appel(
            "09:06:00",
            "d1",
            "claude-sonnet-5-6",
            "standard",
            [1_000_000, 0, 0, 0, 0],
        ),
    );
    let b2 = [
        tapee(&le("10:00:00"), "improve", "abandonnée"),
        bash(&le("10:00:30"), "r6", &format!("{b} début improve y")),
        tapee(&le("10:00:40"), "improve", "celle qui démarre"),
        bash(&le("10:00:45"), "r7", &format!("{b} début improve z")),
    ];
    c.passe("b2.jsonl", &b2.concat());

    assert_eq!(c.demarrer("b2"), reprises(3));

    let demandes = c.demandes();
    assert_eq!(
        champs(&demandes, "commande"),
        ["improve", "release", "improve"]
    );
    assert_eq!(
        champs(&demandes, "arguments"),
        [r#"export "csv" en é"#, "", "abandonnée"]
    );
    assert_eq!(
        champs(&demandes, "statut"),
        ["terminé", "terminé", "arrêté"]
    );
    assert_eq!(champs(&demandes, "factory")[0], json!(["0.30.0"]));
    assert_eq!(champs(&demandes, "fin")[0], "2026-01-01T09:12:01Z");
    assert_eq!(
        champs(&demandes, "version"),
        [Value::Null, json!("v0.7.0"), Value::Null]
    );
    let etapes: Vec<&str> = demandes[0]["etapes"]
        .as_array()
        .expect("étapes")
        .iter()
        .map(|e| e["id"].as_str().expect("id"))
        .collect();
    assert_eq!(etapes, ["specifier", "boucle"]);
    let tache = &demandes[0]["taches"][0];
    assert_eq!(tache["titre"], r#"Le "titre""#);
    assert!(tache["commit"].is_string(), "{tache}");
    assert_eq!(tache["debut"], "2026-01-01T09:05:00Z");
    assert_eq!(tache["fin"], "2026-01-01T09:10:00Z");
    let agents = tache["agents"].as_array().expect("agents");
    let agents: Vec<&Value> = agents.iter().map(|a| &a["agent"]).collect();
    assert_eq!(agents, ["orchestrateur", "developer"]);
    assert_eq!(
        tache["phases"],
        json!([{"phase": "développement", "duree": 180, "usd": 2.004}, {"phase": "relecture", "duree": 120, "usd": 0.004}])
    );
    historique_valide(&c.projets[1]);
}

#[test]
fn REQ031_AC7_skills_arguments_anciennes_versions_et_etapes_sans_git() {
    let mut c = Copies::sans_historique(Script);
    // Lancée par l'agent, puis une commande tapée et son skill, puis une autre 20 minutes après.
    let arguments = r#"\"x\" c:\\tmp a\/b \u001b\r\n\tfin "#;
    let c1 = [
        skill(&le("06:00:00"), "s1a", "review", "tout"),
        tapee(&le("07:00:00"), "build", arguments),
        skill(&le("07:05:00"), "s1b", "build", arguments),
        skill(&le("07:09:00"), "s1c", "build", ""),
        skill(&le("07:20:00"), "s1d", "build", ""),
    ];
    c.passe("c1.jsonl", &c1.concat());
    let version = "ls /x/simple-factory/factory/0.18.2/scripts";
    c.passe(
        "c2.jsonl",
        &[
            skill(&le("07:30:00"), "s2a", "improve", "vieux"),
            bash(&le("07:31:00"), "s2b", version),
        ]
        .concat(),
    );
    c.passe(
        "c3.jsonl",
        &[
            tapee(&le("07:40:00"), "release", ""),
            bash(&le("07:41:00"), "s3", "ls"),
        ]
        .concat(),
    );
    let s = "bash $S/suivi.sh";
    c.passe(
        "c4.jsonl",
        &[
            tapee(&le("07:50:00"), "improve", "étapes"),
            bash(
                &le("07:51:00"),
                "s4a",
                &format!("{s} etape verifications en-cours"),
            ),
            bash(
                &le("07:52:00"),
                "s4b",
                &format!("{s} étape specifier en-cours && {s} étape design ignorée"),
            ),
            bash(
                &le("07:53:00"),
                "s4c",
                &format!("{s} étape specifier fait; {s} étape boucle en-cours"),
            ),
            bash(&le("07:54:00"), "s4d", &format!("{s} fin échec")),
        ]
        .concat(),
    );

    assert_eq!(c.demarrer("s1"), reprises(6));

    let demandes = c.demandes();
    assert_eq!(
        champs(&demandes, "commande"),
        ["review", "build", "build", "improve", "release", "improve"]
    );
    // `\u001b` reste tel quel dans le fichier : il se lit comme le caractère lui-même.
    let saisis = "\"x\" c:\\tmp a/b \u{1b} fin";
    assert_eq!(
        champs(&demandes, "arguments"),
        ["tout", saisis, "", "vieux", "", "étapes"]
    );
    assert!(fichier(&c.projets[1], "historique.js").contains(r#"a/b \u001b fin""#));
    assert_eq!(
        champs(&demandes, "statut"),
        ["arrêté", "arrêté", "arrêté", "terminé", "terminé", "échec"]
    );
    assert_eq!(champs(&demandes, "factory")[3], json!(["0.18.2"]));
    let etapes: Vec<(&Value, &Value)> = demandes[5]["etapes"]
        .as_array()
        .expect("étapes")
        .iter()
        .map(|e| (&e["id"], &e["actif"]))
        .collect();
    assert_eq!(
        etapes,
        [
            (&json!("verifications"), &json!(60)),
            (&json!("specifier"), &json!(60)),
            (&json!("boucle"), &json!(61)),
        ]
    );
    historique_valide(&c.projets[1]);
}

#[test]
fn REQ031_AC7_sessions_simultanees_commits_suivis_presents_et_versions_livrees() {
    let mut c = Copies::sans_historique(Kabiri);
    for projet in &c.projets {
        git(projet, &["init", "--quiet"]);
    }
    for (heure, message) in [
        ("09:05", "feat(T-001): ancien"),
        ("09:06", "fix(T-001): récent"),
        ("09:07", "feat(T-002): cité ailleurs"),
        ("09:08", "feat(T-003): jamais cité"),
    ] {
        c.git(heure, &["commit", "-q", "--allow-empty", "-m", message]);
    }
    c.git("09:41", &["tag", "v0.9.0"]);
    c.git("09:41", &["commit", "-q", "--allow-empty", "-m", "x"]);
    c.git("09:41", &["tag", "-a", "v0.10.0", "-m", "v"]);
    let tache = |id: &str, corrections: u64| {
        format!("### {id} — t\nStatut: fait\nCorrections: {corrections}\nRelances: 1\n")
    };
    c.ecrire(
        ".kabiri/factory/plan-archive.md",
        &[tache("T-001", 5), tache("T-002", 3)].concat(),
    );
    c.ecrire(PLAN, &format!("Produit: demo\n{}", tache("T-001", 2)));
    let s = "bash $S/suivi.sh";
    let d1 = [
        tapee(&le("09:00:00"), "improve", "un"),
        bash(
            &le("09:02:00"),
            "a",
            &format!("{s} tâche T-001 développement"),
        ),
        bash(&le("09:20:00"), "b", "ls"),
    ];
    c.passe("d1.jsonl", &d1.concat());
    let d2 = [
        tapee(&le("09:01:00"), "improve", "deux"),
        bash(&le("09:03:00"), "c", "git log T-002"),
        bash(&le("09:19:00"), "d", "ls"),
    ];
    c.passe("d2.jsonl", &d2.concat());
    // Sans fin dans la transcription : les suivis encore là donnent fin et statut.
    let suivi = |commande: &str, statut: &str, fin: &str| {
        format!(
            "{{\n  \"commande\": \"{commande}\",\n  \"statut\": \"{statut}\",\n  \"debut\": \"2026-01-01T09:00:00Z\",\n  \"fin\": \"2026-01-01T{fin}Z\",\n  \"progression\": 0\n}}\n"
        )
    };
    c.ecrire(
        ".kabiri/factory/suivis/suivi.json",
        &suivi("release", "échec", "09:25:00"),
    );
    c.ecrire(
        ".kabiri/factory/suivis/suivi-precedent.json",
        &suivi("review", "terminé", "09:35:00"),
    );
    for (session, heure, commande) in [("d3", "09:22", "release"), ("d4", "09:30", "review")] {
        let lignes = [
            tapee(&le(&format!("{heure}:00")), commande, ""),
            bash(&le(&format!("{heure}:30")), session, "ls"),
        ];
        c.passe(&format!("{session}.jsonl"), &lignes.concat());
    }
    for (session, heure) in [("d5", "09:40"), ("d6", "09:44")] {
        let lignes = [
            tapee(&le(&format!("{heure}:00")), "build", ""),
            bash(
                &le(&format!("{heure}:59")),
                session,
                &format!("{s} fin terminé"),
            ),
        ];
        c.passe(&format!("{session}.jsonl"), &lignes.concat());
    }

    assert_eq!(c.demarrer("s1"), reprises(6));

    let demandes = c.demandes();
    for (rang, id, corrections) in [(0, "T-001", 2), (1, "T-002", 3)] {
        let taches = demandes[rang]["taches"].as_array().expect("tâches");
        assert_eq!(taches.len(), 1, "{taches:?}");
        assert_eq!(taches[0]["id"], id);
        assert_eq!(taches[0]["corrections"], corrections);
        assert_eq!(taches[0]["relances"], 1);
    }
    assert_eq!(demandes[0]["taches"][0]["titre"], "récent");
    assert_eq!(demandes[0]["taches"][0]["fin"], "2026-01-01T09:06:00Z");
    assert_eq!(demandes[2]["fin"], "2026-01-01T09:25:00Z");
    assert_eq!(demandes[2]["statut"], "échec");
    assert_eq!(demandes[3]["fin"], "2026-01-01T09:35:00Z");
    assert_eq!(demandes[3]["statut"], "terminé");
    assert_eq!(demandes[4]["version"], "v0.10.0");
    assert_eq!(demandes[5]["version"], Value::Null);
    historique_valide(&c.projets[1]);
}

/// La date d'il y a ce nombre de secondes, à la vraie heure.
fn il_y_a(secondes: i64) -> String {
    let t = time::OffsetDateTime::now_utc() - time::Duration::seconds(secondes);
    format!(
        "{}T{:02}:{:02}:{:02}",
        t.date(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

#[test]
fn REQ031_AC6_AC8_ni_la_commande_qui_demarre_ni_une_active_et_une_seule_fois() {
    let mut c = Copies::sans_historique(Script);
    let commande = |age: i64, arguments: &str| {
        [
            tapee(&il_y_a(age), "improve", arguments),
            bash(&il_y_a(age - 10), arguments, "ls"),
        ]
        .concat()
    };
    c.passe("active.jsonl", &commande(100, "active ailleurs"));
    c.passe("finie.jsonl", &commande(2000, "inactive ailleurs"));
    c.passe(
        "s1.jsonl",
        &[commande(3000, "avant"), commande(2500, "celle qui démarre")].concat(),
    );
    c.refus(
        &["début", "inconnue"],
        "commande inconnue : inconnue (build, improve, release, review, security, ideate)",
    );
    for projet in &c.projets {
        assert!(!projet.dossier.join(HISTORIQUE).exists());
    }

    assert_eq!(c.demarrer("s1"), reprises(2));
    assert_eq!(
        champs(&c.demandes(), "arguments"),
        ["avant", "inactive ailleurs"]
    );

    let avant = fichier(&c.projets[1], "historique.js");
    c.passe("autre.jsonl", &commande(4000, "arrivée après"));
    assert_eq!(c.demarrer("s1"), "SUIVI: en-cours · 0 %\n");
    assert_eq!(fichier(&c.projets[1], "historique.js"), avant);
}

#[test]
fn REQ031_AC8_un_historique_vide_reste_et_sans_transcription_il_n_a_que_le_projet() {
    let mut vide = Copies::nouvelles(Script);
    vide.passe(
        "a.jsonl",
        &[
            tapee(&le("09:00:00"), "improve", ""),
            bash(&le("09:01:00"), "a", "ls"),
        ]
        .concat(),
    );
    assert_eq!(vide.demarrer("s1"), "SUIVI: en-cours · 0 %\n");
    assert_eq!(fichier(&vide.projets[1], "historique.js"), "");

    let mut sans = Copies::sans_historique(Kabiri);
    assert_eq!(sans.demarrer("s1"), "SUIVI: en-cours · 0 %\n");
    let historique = fichier(&sans.projets[1], "historique.js");
    assert_eq!(historique.lines().count(), 1, "{historique}");
    assert!(historique.starts_with("projet({"), "{historique}");
    assert_eq!(sans.json()["statut"], "en-cours");
}

#[test]
fn REQ031_AC6_le_chemin_tel_quel_et_le_chemin_reel_sont_essayes() {
    let historiques = [Script, Kabiri].map(|choisi| {
        let projet = projet_sans_historique();
        fs::create_dir_all(&projet.cache).expect("dossier");
        let claude = projet.cache.join("claude");
        let lien = projet.cache.join("lien");
        std::os::unix::fs::symlink(&projet.dossier, &lien).expect("lien");
        for (session, dossier, heure) in [("l", &lien, "09:00"), ("r", &projet.dossier, "09:30")] {
            let lignes = [
                tapee(&le(&format!("{heure}:00")), "improve", session),
                bash(&le(&format!("{heure}:30")), session, "ls"),
            ];
            let nom = format!("{session}.jsonl");
            transcrire_sous(&claude, dossier, &nom, &lignes.concat());
        }
        let sortie = commande(&projet, choisi, &[], &["début", "review"])
            .current_dir(&lien)
            .env("PWD", &lien)
            .output()
            .expect("suivi");
        assert_eq!(texte(&sortie.stderr), "");
        assert!(texte(&sortie.stdout).starts_with("HISTORIQUE: 2 "));
        fichier(&projet, "historique.js")
    });
    assert_eq!(historiques[1], historiques[0]);
}

#[test]
fn REQ031_AC9_lignes_et_fichier_illisibles_sont_passes() {
    use std::os::unix::fs::PermissionsExt;

    let projet = projet_sans_historique();
    let claude = projet.cache.join("claude");
    let dossier = claude.join("projects").join(range_sous(&projet.dossier));
    fs::create_dir_all(&dossier).expect("dossier");
    let saine = tapee(&le("09:00:00"), "improve", "saine");
    let abimee = tapee(&le("09:10:00"), "review", "abîmée");
    let mut lignes = saine.into_bytes();
    lignes.extend_from_slice(&abimee.as_bytes()[..abimee.len() - 5]);
    lignes.extend_from_slice(b"\n\n");
    lignes.extend_from_slice(abimee.replace("2026-01-01", "2026-99-99").as_bytes());
    lignes.extend_from_slice(abimee.replace("abîmée", "a\0").as_bytes());
    let mut mal_encodee = abimee.clone().into_bytes();
    mal_encodee.insert(mal_encodee.len() - 3, 0xff);
    lignes.extend(mal_encodee);
    lignes.extend(bash(&le("09:20:00"), "a", "ls").into_bytes());
    fs::write(dossier.join("a.jsonl"), lignes).expect("transcription");
    let interdite = dossier.join("b.jsonl");
    let contenu = [
        tapee(&le("08:00:00"), "build", "interdite"),
        bash(&le("08:01:00"), "b", "ls"),
    ];
    fs::write(&interdite, contenu.concat()).expect("transcription");
    fs::set_permissions(&interdite, fs::Permissions::from_mode(0o000)).expect("droits");

    let (code, sortie, erreur) = resultat(&kabiri(&projet, &["début", "review"]));
    assert_eq!((code, erreur.as_str()), (Some(0), ""));
    assert!(sortie.starts_with("HISTORIQUE: 1 "), "{sortie}");
    let demandes = demandes(&projet);
    assert_eq!(champs(&demandes, "arguments"), ["saine"]);
    assert_eq!(demandes[0]["fin"], "2026-01-01T09:20:01Z");
}
