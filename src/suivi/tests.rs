//! Les tests unitaires du suivi : `tenir` sur un projet temporaire à chacun, sous `TMPDIR`.
#![allow(non_snake_case)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{Value, json};

use super::*;

/// Le plan du projet temporaire : une tâche faite, une à faire.
const PLAN_DU_PROJET: &str = "Produit: demo

## Tâches
### T-001 — socle
Statut: fait

### T-002 — ajouter la recherche
Statut: à-faire
";

/// Le dossier de Claude Code des tests, relatif : il part de la racine du projet.
const CLAUDE: &str = "claude";

struct Projet {
    dossier: PathBuf,
    memoire: Memoire,
}

impl Projet {
    fn nouveau() -> Self {
        static SUIVANT: AtomicU32 = AtomicU32::new(0);
        let numero = SUIVANT.fetch_add(1, Ordering::Relaxed);
        let dossier =
            std::env::temp_dir().join(format!("suivi-unitaire-{}-{numero}", std::process::id()));
        let _ = fs::remove_dir_all(&dossier);
        let projet = Self {
            memoire: Memoire::de(&dossier),
            dossier,
        };
        fs::create_dir_all(projet.memoire.chemin(tickets::DOSSIER)).expect("dossier du suivi");
        projet.ecrire(PLAN, PLAN_DU_PROJET);
        // Posé d'avance : aucune reprise de commandes passées.
        projet.ecrire(&nom(historique::FICHIER), "");
        // Git s'arrête là, sans remonter au dépôt de Kabiri.
        fs::write(projet.dossier.join(".git"), "gitdir: absent\n").expect(".git");
        projet
    }

    fn ecrire(&self, fichier: &str, contenu: &str) {
        fs::write(self.memoire.chemin(fichier), contenu).expect(fichier);
    }

    /// Cette demande, à cette heure du 1er janvier 2026, au nom de la session.
    fn demander(&self, heure: &str, session: &str, args: &[&str]) -> Result<String, Erreur> {
        let contexte = Contexte {
            date: format!("2026-01-01T{heure}:00Z"),
            source: "orchestrateur".to_string(),
            session: session.to_string(),
            claude: CLAUDE.to_string(),
        };
        let arguments: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        tenir(&self.memoire, &contexte, &arguments)
    }

    fn a(&self, heure: &str, args: &[&str]) -> String {
        self.demander(heure, "s1", args)
            .unwrap_or_else(|e| panic!("{args:?} : {e}"))
    }

    fn pas(&self, args: &[&str]) -> String {
        self.a("10:00", args)
    }

    /// Le message du refus de cette demande.
    fn refus(&self, args: &[&str]) -> String {
        match self.demander("10:00", "s1", args) {
            Err(Erreur::Refus(message)) => message,
            autre => panic!("{args:?} : {:?}", autre.map_err(|e| e.to_string())),
        }
    }

    /// Un fichier du dossier du suivi.
    fn lu(&self, fichier: &str) -> String {
        fs::read_to_string(self.memoire.chemin(&nom(fichier))).expect(fichier)
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.lu(FICHIER)).expect("suivi en JSON")
    }

    /// Ajoute à une transcription, comme Claude Code au fil de la session ; rend son chemin
    /// depuis la racine du projet.
    fn transcrire(&self, fichier: &str, suite: &str) -> String {
        let relatif = format!("{CLAUDE}/projects/-p/{fichier}");
        let chemin = self.dossier.join(&relatif);
        fs::create_dir_all(chemin.parent().expect("dossier")).expect("transcriptions");
        fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(chemin)
            .and_then(|mut f| f.write_all(suite.as_bytes()))
            .expect("transcription");
        relatif
    }

    fn taille(&self, relatif: &str) -> u64 {
        fs::metadata(self.dossier.join(relatif))
            .expect(relatif)
            .len()
    }
}

impl Drop for Projet {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dossier);
    }
}

/// Une ligne de transcription d'un appel qui n'a que des jetons d'entrée.
fn appel(heure: &str, id: &str, modele: &str, jetons: u64) -> String {
    format!(
        r#"{{"message":{{"model":"{modele}","id":"{id}","usage":{{"input_tokens":{jetons}}}}},"timestamp":"2026-01-01T{heure}Z"}}
"#
    )
}

/// Un appel d'Opus 5.5 : 4 $ le million.
fn entree(heure: &str, id: &str, jetons: u64) -> String {
    appel(heure, id, "claude-opus-5-5", jetons)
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

#[test]
fn REQ030_AC1_les_refus_gardent_leur_texte_exact() {
    let projet = Projet::nouveau();
    let refus = |args: &[&str], message: &str| assert_eq!(projet.refus(args), message, "{args:?}");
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
        refus(args, absent);
    }
    let commandes = "(build, improve, release, review, security, ideate, adopt)";
    refus(&["début"], &format!("commande inconnue : rien {commandes}"));
    refus(
        &["début", "danser"],
        &format!("commande inconnue : danser {commandes}"),
    );
    let actions = "(début, étape, tâche, avancement, message, attente, activité, fin)";
    refus(&["suivi"], &format!("action inconnue : suivi {actions}"));

    projet.pas(&["début", "build"]);
    refus(
        &["étape"],
        "usage : suivi.sh étape <id> <statut> [\"<détail>\"]",
    );
    let statuts = "(en-cours, fait, ignorée, bloquée, échec)";
    refus(
        &["étape", "specifier"],
        &format!("statut d'étape inconnu : rien {statuts}"),
    );
    refus(
        &["étape", "specifier", "fini"],
        &format!("statut d'étape inconnu : fini {statuts}"),
    );
    let etapes = "(étapes : specifier, stack, design, plan, boucle, suite, livraison)";
    refus(
        &["étape", "inconnue", "fait"],
        &format!("étape inconnue : inconnue {etapes}"),
    );
    refus(
        &["avancement", "inconnue", "1", "2"],
        &format!("étape inconnue : inconnue {etapes}"),
    );
    refus(&["avancement"], "nombre attendu : ");
    refus(&["avancement", "plan", "-1", "2"], "nombre attendu : -1");
    refus(&["avancement", "plan", "1", "+2"], "nombre attendu : +2");
    let usage = "usage : suivi.sh tâche T-nnn <phase> [\"<détail>\"]";
    refus(&["tâche"], usage);
    refus(&["tâche", "T-x", "relecture"], usage);
    let phases = "(développement, contrôles, relecture, correction)";
    refus(
        &["tâche", "T-002", "sieste"],
        &format!("phase inconnue : sieste {phases}"),
    );
    refus(
        &["tâche", "T-002"],
        &format!("phase inconnue : rien {phases}"),
    );
    refus(
        &["tâche", "T-999", "relecture"],
        "tâche T-999 absente de plan.md",
    );
    let niveaux = "(info, alerte, erreur)";
    refus(
        &["message", "grave", "x"],
        &format!("niveau inconnu : grave {niveaux}"),
    );
    refus(&["message"], &format!("niveau inconnu : rien {niveaux}"));
    refus(&["message", "info", ""], "texte du message manquant");
    refus(&["attente"], "question manquante");
    let fins = "(terminé, échec, arrêté)";
    refus(&["fin"], &format!("statut de fin inconnu : rien {fins}"));
    refus(
        &["fin", "fini"],
        &format!("statut de fin inconnu : fini {fins}"),
    );
}

#[test]
fn REQ030_AC1_actions_sans_accents_ou_decomposees_et_reprise_apres_une_fin() {
    let projet = Projet::nouveau();
    projet.pas(&["debut", "improve", "ajouter un export"]);
    projet.pas(&["etape", "specifier", "en-cours"]);
    assert_eq!(projet.json()["etape_courante"], "specifier");
    projet.pas(&["attente", "laquelle ?"]);
    projet.a("10:01", &["debut", "improve", "la suite"]);
    let json = projet.json();
    assert_eq!(json["statut"], "en-cours");
    assert_eq!(json["debut"], "2026-01-01T10:00:00Z");
    assert_eq!(
        json["messages"][2]["texte"],
        "Reprise de improve : la suite"
    );
    projet.pas(&["activite", "y"]);
    assert_eq!(projet.json()["activite"]["texte"], "y");
    projet.pas(&["tache", "T-002", "relecture"]);
    assert_eq!(
        ligne(&projet.json(), "taches", "T-002")["phase"],
        "relecture"
    );

    projet.pas(&["fin", "échec", "rouge"]);
    projet.pas(&["message", "info", "après la fin"]);
    assert_eq!(projet.json()["statut"], "échec");
    projet.pas(&["avancement", "boucle", "0", "0"]);
    let json = projet.json();
    assert_eq!(json["statut"], "en-cours");
    assert_eq!(json["fin"], Value::Null);

    // Un terminal peut décomposer les accents.
    projet.pas(&["de\u{301}but", "build"]);
    assert_eq!(projet.json()["commande"], "build");
    projet.pas(&["e\u{301}tape", "stack", "ignore\u{301}e"]);
    assert_eq!(
        ligne(&projet.json(), "etapes", "stack")["statut"],
        "ignorée"
    );
    projet.pas(&["ta\u{302}che", "T-002", "de\u{301}veloppement"]);
    assert_eq!(
        ligne(&projet.json(), "taches", "T-002")["phase"],
        "développement"
    );
    projet.pas(&["activite\u{301}", "x"]);
    assert_eq!(projet.json()["activite"]["texte"], "x");
    projet.pas(&["fin", "termine\u{301}"]);
    assert_eq!(projet.json()["statut"], "terminé");
    assert!(projet.pas(&[]).starts_with("SUIVI: build · terminé · "));
}

#[test]
fn REQ030_AC1_blocages_echecs_fins_et_resume_d_une_tache_corrigee() {
    let projet = Projet::nouveau();
    let corrigee = format!("{PLAN_DU_PROJET}Corrections: 1/2\nRelances: 2\n");
    projet.ecrire(PLAN, &corrigee);
    projet.pas(&["début", "build"]);
    projet.pas(&["tâche", "T-002", "correction", "correction 1/2"]);
    let resume = projet.pas(&[]);
    assert!(
        resume.contains("TÂCHE: T-002 correction 40 % · corrections 1 · correction 1/2\n"),
        "{resume}"
    );
    assert_eq!(ligne(&projet.json(), "taches", "T-002")["relances"], 2);

    let dernier = || {
        let json = projet.json();
        let message = json["messages"].as_array().and_then(|m| m.last());
        let message = message.expect("message");
        (message["niveau"].clone(), message["texte"].clone())
    };
    let attendu = |niveau: &str, texte: &str| (json!(niveau), json!(texte));
    projet.pas(&["étape", "specifier", "bloquée", "le tri"]);
    let texte = "Spécifier et proposer la stack : bloquée : le tri";
    assert_eq!(dernier(), attendu("alerte", texte));
    projet.pas(&["étape", "stack", "échec"]);
    let texte = "Validation de la stack : échec";
    assert_eq!(dernier(), attendu("erreur", texte));

    projet.a("10:01", &["avancement", "plan", "1", "3", "en route"]);
    assert_eq!(
        ligne(&projet.json(), "etapes", "plan")["detail"],
        "en route"
    );
    projet.a("10:02", &["étape", "plan", "fait"]);
    projet.a("10:03", &["étape", "plan", "ignorée"]);
    let json = projet.json();
    let plan = ligne(&json, "etapes", "plan");
    assert_eq!(plan["debut"], "2026-01-01T10:01:00Z");
    assert_eq!(plan["fin"], "2026-01-01T10:02:00Z");

    for (fin, statut, niveau) in [
        ("échec", "échec", "erreur"),
        ("arrêté", "en-cours", "alerte"),
    ] {
        projet.pas(&["étape", "boucle", "en-cours"]);
        projet.pas(&["fin", fin]);
        assert_eq!(ligne(&projet.json(), "etapes", "boucle")["statut"], statut);
        assert_eq!(dernier(), attendu(niveau, &format!("Fin de build : {fin}")));
    }
}

#[test]
fn REQ030_AC1_une_panne_d_ecriture_ne_parle_pas_des_tickets() {
    let projet = Projet::nouveau();
    fs::create_dir(projet.memoire.chemin(&nom(VERROU))).expect("verrou impossible");
    let Err(Erreur::Panne(message)) = projet.demander("10:00", "s1", &["début", "build"]) else {
        panic!("une panne était attendue");
    };
    assert!(
        message.starts_with("Impossible de tenir le suivi : "),
        "{message}"
    );
}

#[test]
fn REQ030_AC2_seuls_les_mille_derniers_messages_restent() {
    let projet = Projet::nouveau();
    projet.pas(&["début", "build"]);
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
    let depart = projet.lu(FICHIER);
    let (tete, _) = depart.split_once("  \"messages\": [").expect("messages");
    projet.ecrire(
        &nom(FICHIER),
        &format!("{tete}  \"messages\": [{}\n  ]\n}}\n", messages.join(",")),
    );
    let resume = projet.pas(&[]);
    assert!(
        resume.contains("MESSAGES: 990 info · 10 alertes · 0 erreurs\n"),
        "{resume}"
    );
    projet.pas(&["message", "info", "dernier"]);
    let json = projet.json();
    let gardes = json["messages"].as_array().expect("messages");
    assert_eq!(gardes.len(), 1000);
    assert_eq!(gardes[0]["texte"], "m3");
    assert_eq!(gardes[999]["texte"], "dernier");
}

#[test]
fn REQ030_AC2_une_nouvelle_commande_ecarte_l_usage_anterieur() {
    let projet = Projet::nouveau();
    // Sans session : l'usage noté d'avance, à des dates choisies, reste seul.
    let demander = |args: &[&str]| projet.demander("10:00", "", args).expect("suivi");
    demander(&["début", "build"]);
    projet.ecrire(
        &nom(USAGE_LU),
        "2026-01-01T09:00:00Z\tm1\n2026-01-02T00:00:00Z\tm2\n",
    );
    demander(&["début", "improve"]);
    assert_eq!(projet.lu(USAGE_LU), "2026-01-02T00:00:00Z\tm2\n");
}

#[test]
fn REQ030_AC2_un_nombre_a_zeros_devant_est_note_sans_eux() {
    let projet = Projet::nouveau();
    projet.pas(&["début", "build"]);
    projet.pas(&["avancement", "plan", "007", "010"]);
    let json = projet.json();
    assert_eq!(ligne(&json, "etapes", "plan")["faits"], 7);
    assert_eq!(ligne(&json, "etapes", "plan")["total"], 10);
}

/// Les fichiers d'une commande en cours, écrits par `suivi.sh` de la version 0.3.4
/// (`CLAUDE_CONFIG_DIR=claude`, session `s1`).
const SUIVI_0_3_4: &str = r#"{
  "$schema": "https://raw.githubusercontent.com/tixplop/simple-factory/master/schemas/suivi.schema.json",
  "format": 1,
  "commande": "build",
  "arguments": "des specs",
  "produit": "demo",
  "factory": ["0.3.4"],
  "statut": "en-attente",
  "debut": "2026-01-01T10:00:00Z",
  "mise_a_jour": "2026-01-01T10:06:00Z",
  "fin": null,
  "progression": 37,
  "etape_courante": "boucle",
  "activite": {"date": "2026-01-01T10:05:00Z", "texte": "ACTIF : 1 fichier"},
  "compteurs": {"info": 2, "alerte": 0, "erreur": 0},
  "cout": {"appels": 1, "entree": 1000000, "cache_ecriture": 0, "cache_lecture": 0, "sortie": 0, "usd": 4.0000, "sans_tarif": 0},
  "tarifs": "2026-12-22",
  "modeles": [{"modele": "claude-opus-5-5", "cout": {"appels": 1, "entree": 1000000, "cache_ecriture": 0, "cache_lecture": 0, "sortie": 0, "usd": 4.0000, "sans_tarif": 0}}],
  "etapes": [
    {"id": "specifier", "titre": "Spécifier et proposer la stack", "poids": 15, "statut": "fait", "progression": 100, "faits": null, "total": null, "detail": "architect", "debut": "2026-01-01T10:01:00Z", "fin": "2026-01-01T10:02:00Z", "cout": {"appels": 1, "entree": 1000000, "cache_ecriture": 0, "cache_lecture": 0, "sortie": 0, "usd": 4.0000, "sans_tarif": 0}},
    {"id": "stack", "titre": "Validation de la stack", "poids": 5, "statut": "à-faire", "progression": 0, "faits": null, "total": null, "detail": "", "debut": null, "fin": null, "cout": {"appels": 0, "entree": 0, "cache_ecriture": 0, "cache_lecture": 0, "sortie": 0, "usd": 0.0000, "sans_tarif": 0}},
    {"id": "design", "titre": "Design UX/UI", "poids": 10, "statut": "à-faire", "progression": 0, "faits": null, "total": null, "detail": "", "debut": null, "fin": null, "cout": {"appels": 0, "entree": 0, "cache_ecriture": 0, "cache_lecture": 0, "sortie": 0, "usd": 0.0000, "sans_tarif": 0}},
    {"id": "plan", "titre": "Plan des tâches", "poids": 10, "statut": "à-faire", "progression": 0, "faits": null, "total": null, "detail": "", "debut": null, "fin": null, "cout": {"appels": 0, "entree": 0, "cache_ecriture": 0, "cache_lecture": 0, "sortie": 0, "usd": 0.0000, "sans_tarif": 0}},
    {"id": "boucle", "titre": "Réalisation des tâches", "poids": 45, "statut": "en-cours", "progression": 50, "faits": 1, "total": 2, "detail": "", "debut": "2026-01-01T10:03:00Z", "fin": null, "cout": {"appels": 0, "entree": 0, "cache_ecriture": 0, "cache_lecture": 0, "sortie": 0, "usd": 0.0000, "sans_tarif": 0}},
    {"id": "suite", "titre": "Suite complète", "poids": 10, "statut": "à-faire", "progression": 0, "faits": null, "total": null, "detail": "", "debut": null, "fin": null, "cout": {"appels": 0, "entree": 0, "cache_ecriture": 0, "cache_lecture": 0, "sortie": 0, "usd": 0.0000, "sans_tarif": 0}},
    {"id": "livraison", "titre": "Livraison", "poids": 5, "statut": "à-faire", "progression": 0, "faits": null, "total": null, "detail": "", "debut": null, "fin": null, "cout": {"appels": 0, "entree": 0, "cache_ecriture": 0, "cache_lecture": 0, "sortie": 0, "usd": 0.0000, "sans_tarif": 0}}
  ],
  "taches": [
    {"id": "T-001", "titre": "socle", "statut": "fait", "phase": null, "progression": 100, "corrections": 0, "relances": 0, "detail": "", "debut": null, "fin": null, "cout": {"appels": 0, "entree": 0, "cache_ecriture": 0, "cache_lecture": 0, "sortie": 0, "usd": 0.0000, "sans_tarif": 0}},
    {"id": "T-002", "titre": "ajouter la recherche", "statut": "en-cours", "phase": "développement", "progression": 25, "corrections": 0, "relances": 0, "detail": "developer", "debut": "2026-01-01T10:04:00Z", "fin": null, "cout": {"appels": 0, "entree": 0, "cache_ecriture": 0, "cache_lecture": 0, "sortie": 0, "usd": 0.0000, "sans_tarif": 0}}
  ],
  "messages": [
    {"date": "2026-01-01T10:00:00Z", "niveau": "info", "etape": null, "source": "orchestrateur", "texte": "Début de build des specs"},
    {"date": "2026-01-01T10:06:00Z", "niveau": "info", "etape": "boucle", "source": "orchestrateur", "texte": "En attente de ta réponse : quelle stack ?"}
  ]
}
"#;
const USAGE_0_3_4: &str =
    "2026-01-01T10:01:30Z\tm1\tclaude-opus-5-5\tstandard\t1000000\t0\t0\t0\t0\torchestrateur\n";
const PHASES_0_3_4: &str = "2026-01-01T10:04:00Z\tT-002\tdéveloppement\n";

/// Les noms des fichiers du dossier du suivi.
fn noms(projet: &Projet) -> Vec<String> {
    let mut noms: Vec<String> = fs::read_dir(projet.memoire.chemin(tickets::DOSSIER))
        .expect("dossier du suivi")
        .map(|e| e.expect("fichier").file_name().into_string().expect("nom"))
        .collect();
    noms.sort();
    noms
}

#[test]
fn REQ030_AC2_AC3_une_commande_de_la_0_3_4_se_poursuit_jusqu_a_sa_fin() {
    let projet = Projet::nouveau();
    // La transcription que le script avait lue en entier : sa position est notée.
    let session = projet.transcrire("s1.jsonl", &entree("10:01:30", "m1", 1_000_000));
    let lue = projet.taille(&session);
    for (fichier, contenu) in [
        (FICHIER, SUIVI_0_3_4),
        (USAGE_LU, USAGE_0_3_4),
        (POSITIONS, &format!("{session}\t{lue}\n")),
        (SESSIONS, "s1\n"),
        (PHASES, PHASES_0_3_4),
    ] {
        projet.ecrire(&nom(fichier), contenu);
    }

    projet.transcrire("s1.jsonl", &entree("10:07:30", "m2", 1_000_000));
    projet.a("10:08", &["tâche", "T-002", "relecture"]);
    let fin = projet.a("10:10", &["fin", "terminé", "v0.1.0"]);
    assert_eq!(fin, "SUIVI: terminé · 100 %\n");

    let ecrit = projet.lu(FICHIER);
    // Les lignes que la suite ne concerne pas restent au même octet.
    for gardee in SUIVI_0_3_4.lines().filter(|l| {
        l.contains("\"id\": \"specifier\"")
            || l.contains("\"date\": ")
            || l.contains("\"id\": \"T-001\"")
    }) {
        assert!(ecrit.contains(gardee.trim_end_matches(',')), "{gardee}");
    }
    let json = projet.json();
    assert_eq!(json["commande"], "build");
    assert_eq!(json["arguments"], "des specs");
    assert_eq!(json["debut"], "2026-01-01T10:00:00Z");
    assert_eq!(json["statut"], "terminé");
    assert_eq!(json["fin"], "2026-01-01T10:10:00Z");
    assert_eq!(montant(&json["cout"]), (2, 8.0));
    let boucle = ligne(&json, "etapes", "boucle");
    assert_eq!(boucle["debut"], "2026-01-01T10:03:00Z");
    assert_eq!(montant(&boucle["cout"]), (1, 4.0));
    let tache = ligne(&json, "taches", "T-002");
    assert_eq!(tache["phase"], "relecture");
    assert_eq!(tache["debut"], "2026-01-01T10:04:00Z");
    let messages = json["messages"].as_array().expect("messages");
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[2]["texte"], "Fin de build : terminé : v0.1.0");
    let mut versions = vec!["0.3.4", VERSION];
    versions.dedup();
    assert_eq!(json["factory"], json!(versions));

    // Mêmes noms et mêmes formats, sans fichier provisoire.
    assert_eq!(
        noms(&projet),
        [
            VERROU,
            PHASES,
            SESSIONS,
            POSITIONS,
            USAGE_LU,
            historique::FICHIER,
            DOUBLE,
            FICHIER
        ]
    );
    assert_eq!(projet.lu(DOUBLE), format!("suiviRecu({ecrit});\n"));
    let suite = USAGE_0_3_4
        .replace("10:01:30", "10:07:30")
        .replace("m1", "m2");
    assert_eq!(projet.lu(USAGE_LU), format!("{USAGE_0_3_4}{suite}"));
    let taille = projet.taille(&session);
    assert_eq!(projet.lu(POSITIONS), format!("{session}\t{taille}\n"));
    assert_eq!(projet.lu(SESSIONS), "s1\n");
    assert_eq!(
        projet.lu(PHASES),
        format!("{PHASES_0_3_4}2026-01-01T10:08:00Z\tT-002\trelecture\n")
    );

    projet.a("10:11", &["début", "review"]);
    assert_eq!(projet.lu(PRECEDENT), ecrit);
}

#[test]
fn REQ030_AC5_sous_agents_reecriture_et_refus() {
    let projet = Projet::nouveau();
    projet.pas(&["début", "build"]);
    let session = projet.transcrire("s1.jsonl", &entree("10:00:10", "m1", 1_000_000));
    // Le type de l'agent, avec ou sans « factory: », et les deux cas où il manque.
    for (agent, meta) in [
        ("d", Some(r#"{"model":"m"}"#)),
        ("b", Some(r#"{"agentType": "relecteur"}"#)),
        (
            "a",
            Some(r#"{"agentType":"factory:developer","model":"m"}"#),
        ),
        ("c", None),
    ] {
        projet.transcrire(
            &format!("s1/subagents/agent-{agent}.jsonl"),
            &entree("10:00:20", &format!("m-{agent}"), 1),
        );
        if let Some(meta) = meta {
            projet.transcrire(&format!("s1/subagents/agent-{agent}.meta.json"), meta);
        }
    }
    projet.a("10:01", &["message", "info", "x"]);
    let agents: Vec<(String, String)> = projet
        .lu(USAGE_LU)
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
    // Un dossier de Claude Code relatif part de la racine, et reste relatif dans les positions.
    let debut = format!("{session}\t{}\n", projet.taille(&session));
    assert!(projet.lu(POSITIONS).starts_with(&debut));

    // Réécrite plus courte, la transcription est relue depuis le début.
    let court = entree("10:01:30", "m2", 1);
    let court = court.replace("claude-opus-5-5", "x");
    assert!((court.len() as u64) < projet.taille(&session));
    fs::write(projet.dossier.join(&session), &court).expect("réécriture");
    projet.a("10:02", &["message", "info", "y"]);
    assert_eq!(montant(&projet.json()["cout"]).0, 6);
    let notee = format!("{session}\t{}\n", court.len());
    assert!(projet.lu(POSITIONS).starts_with(&notee));

    // Une action refusée a quand même noté la session et lu les transcriptions.
    for (autre, id, refus) in [
        ("s2", "r1", &["étape", "inconnue", "fait"][..]),
        ("s3", "r2", &["tâche", "T-999", "relecture"]),
    ] {
        let lue = projet.transcrire(&format!("{autre}.jsonl"), &entree("10:02:30", id, 1));
        let recu = projet.demander("10:03", autre, refus);
        assert!(matches!(recu, Err(Erreur::Refus(_))), "{refus:?}");
        assert!(projet.lu(SESSIONS).ends_with(&format!("{autre}\n")));
        assert!(projet.lu(USAGE_LU).contains(&format!("\t{id}\t")));
        let notee = format!("{lue}\t{}\n", projet.taille(&lue));
        assert!(projet.lu(POSITIONS).contains(&notee));
    }

    // La reprise d'une commande garde ses coûts.
    projet.a("10:04", &["début", "build", "encore"]);
    assert_eq!(montant(&projet.json()["cout"]).0, 8);
}

/// Un suivi d'avant les champs `cout`, `modeles`, `taches` et `factory`.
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
    let projet = Projet::nouveau();
    projet.ecrire(&nom(FICHIER), ANCIEN);
    projet.ecrire(&nom(USAGE_LU), &USAGE_0_3_4.replace("10:01:30", "09:10:00"));
    let resume = projet.pas(&[]);
    assert!(resume.starts_with("SUIVI: build · en-cours · "), "{resume}");
    assert_eq!(projet.lu(FICHIER), ANCIEN);
    projet.pas(&["étape", "boucle", "en-cours"]);
    let json = projet.json();
    assert_eq!(montant(&json["cout"]), (1, 4.0));
    assert_eq!(json["modeles"][0]["modele"], "claude-opus-5-5");
    assert_eq!(
        montant(&ligne(&json, "etapes", "specifier")["cout"]),
        (1, 4.0)
    );
    assert_eq!(json["taches"].as_array().map(Vec::len), Some(2));
    assert_eq!(json["factory"], json!([VERSION]));
    assert_eq!(json["messages"].as_array().map(Vec::len), Some(1));
}

#[test]
fn REQ095_AC1_une_demande_a_l_etape_fusion_apres_la_suite_complete() {
    let projet = Projet::nouveau();
    projet.pas(&["début", "improve"]);
    let json = projet.json();
    let etapes = json["etapes"].as_array().expect("étapes");
    let fin: Vec<Value> = etapes[etapes.len() - 2..]
        .iter()
        .map(|e| json!([e["id"], e["titre"], e["poids"]]))
        .collect();
    assert_eq!(
        fin,
        [
            json!(["validation", "Version et suite complète", 10]),
            json!(["fusion", "Fusion", 5]),
        ]
    );
    assert_eq!(
        etapes
            .iter()
            .filter_map(|e| e["poids"].as_u64())
            .sum::<u64>(),
        100
    );

    // La session ferme son suivi sans fusionner ; la fusion le rouvre.
    projet.pas(&["fin", "terminé"]);
    assert_eq!(
        ligne(&projet.json(), "etapes", "fusion")["statut"],
        "ignorée"
    );
    projet.pas(&["étape", "fusion", "en-cours"]);
    let json = projet.json();
    assert_eq!(json["statut"], "en-cours");
    assert_eq!(ligne(&json, "etapes", "fusion")["statut"], "en-cours");

    // Le projet n'a pas changé : l'étape ignorée ne compte pas.
    projet.pas(&["étape", "fusion", "ignorée", "Le projet n'a pas changé"]);
    projet.pas(&["fin", "terminé"]);
    let json = projet.json();
    let fusion = ligne(&json, "etapes", "fusion");
    assert_eq!(fusion["statut"], "ignorée");
    assert_eq!(fusion["detail"], "Le projet n'a pas changé");
    assert_eq!(json["progression"], 100);
}

#[test]
fn REQ095_AC4_un_suivi_sans_l_etape_fusion_se_poursuit_et_se_termine() {
    let projet = Projet::nouveau();
    let ancien = ANCIEN
        .replace(r#""commande": "build""#, r#""commande": "improve""#)
        .replace(r#""id": "boucle""#, r#""id": "validation""#);
    projet.ecrire(&nom(FICHIER), &ancien);
    assert_eq!(
        projet.refus(&["étape", "fusion", "en-cours"]),
        "étape inconnue : fusion (étapes : specifier, validation)"
    );
    projet.pas(&["début", "improve"]);
    projet.pas(&["étape", "validation", "en-cours"]);
    projet.pas(&["fin", "terminé"]);
    let json = projet.json();
    assert_eq!(json["statut"], "terminé");
    assert_eq!(json["progression"], 100);
    let ids: Vec<&Value> = json["etapes"]
        .as_array()
        .expect("étapes")
        .iter()
        .map(|e| &e["id"])
        .collect();
    assert_eq!(ids, ["specifier", "validation"]);
}

#[test]
fn REQ030_AC8_la_version_est_celle_de_kabiri_et_les_tarifs_sont_inclus() {
    // Le projet n'a aucun script de la factory.
    let projet = Projet::nouveau();
    projet.pas(&["début", "build"]);
    projet.transcrire("s1.jsonl", &entree("10:00:30", "m1", 1_000_000));
    projet.a("10:01", &["message", "info", "x"]);
    let json = projet.json();
    assert_eq!(montant(&json["cout"]), (1, 4.0));
    assert_eq!(json["factory"], json!([env!("CARGO_PKG_VERSION")]));
    let prix = include_str!("../../factory/plugin/scripts/prix.tsv");
    let releve = prix.lines().find_map(|l| l.strip_prefix("Relevé: "));
    assert!(releve.is_some());
    assert_eq!(json["tarifs"].as_str(), releve);
}

#[test]
fn REQ030_AC9_un_suivi_illisible_n_est_pas_modifie_et_debut_le_garde() {
    let projet = Projet::nouveau();
    projet.pas(&["début", "build"]);
    let fichier = projet.memoire.chemin(&nom(FICHIER));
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
            assert_eq!(
                projet.refus(args),
                "suivi illisible (.kabiri/factory/suivis/suivi.json) : répare-le, ou repars de zéro avec suivi.sh début <commande>"
            );
            assert_eq!(fs::read(&fichier).expect("suivi"), coupe, "{args:?}");
        }
        projet.pas(&["début", "build"]);
        let precedent = projet.memoire.chemin(&nom(PRECEDENT));
        assert_eq!(fs::read(precedent).expect("précédent"), coupe);
        let json = projet.json();
        assert_eq!(json["messages"].as_array().map(Vec::len), Some(1));
        assert_eq!(json["messages"][0]["texte"], "Début de build");
    }
}

#[test]
fn REQ030_AC12_tout_appel_de_l_aide_de_suivi_sh_reste_accepte() {
    // L'aide d'usage de `suivi.sh` 0.3.4 : ces formes ne changent ni ne disparaissent.
    let mut formes: Vec<Vec<&str>> = vec![
        vec![],
        vec!["étape", "boucle", "fait"],
        vec!["avancement", "boucle", "1", "2"],
        vec!["avancement", "boucle", "1", "2", "détail"],
        vec!["attente", "question ?"],
        vec!["activité", "relevé"],
    ];
    for commande in [
        "build", "improve", "release", "review", "security", "ideate", "adopt",
    ] {
        formes.push(vec!["début", commande]);
        formes.push(vec!["début", commande, "des", "arguments"]);
    }
    for statut in ["en-cours", "fait", "ignorée", "bloquée", "échec"] {
        formes.push(vec!["étape", "boucle", statut]);
        formes.push(vec!["étape", "boucle", statut, "détail"]);
    }
    for phase in ["développement", "contrôles", "relecture", "correction"] {
        formes.push(vec!["tâche", "T-001", phase]);
        formes.push(vec!["tâche", "T-001", phase, "détail"]);
    }
    for niveau in ["info", "alerte", "erreur"] {
        formes.push(vec!["message", niveau, "texte"]);
    }
    for statut in ["terminé", "échec", "arrêté"] {
        formes.push(vec!["fin", statut]);
        formes.push(vec!["fin", statut, "résumé"]);
    }
    for forme in formes {
        let arguments: Vec<String> = forme.iter().map(|a| a.to_string()).collect();
        assert!(lire_action(&arguments, true).is_ok(), "{forme:?}");
    }
}

#[test]
fn REQ036_AC7_la_prise_en_charge_suit_ses_etapes() {
    let projet = Projet::nouveau();
    projet.pas(&["début", "adopt"]);
    let json = projet.json();
    assert_eq!(json["commande"], "adopt");
    let etapes: Vec<(&str, &str)> = json["etapes"]
        .as_array()
        .expect("étapes")
        .iter()
        .map(|e| (e["id"].as_str().unwrap(), e["titre"].as_str().unwrap()))
        .collect();
    assert_eq!(
        etapes,
        [
            ("reperage", "Repérage"),
            ("tests", "Tests"),
            ("exigences", "Exigences"),
            ("version", "Version"),
            ("cloture", "Clôture"),
        ]
    );
    // Les poids : 20, 30, 40, 5 et 5.
    for ((id, _), progression) in etapes.iter().zip([20, 50, 90, 95, 100]) {
        projet.pas(&["étape", id, "fait"]);
        assert_eq!(projet.json()["progression"], progression, "{id}");
    }
    projet.a("10:05", &["fin", "terminé"]);
    assert_eq!(champs(&projet.demandes(), "commande"), ["adopt"]);
    historique_valide(&projet);
}

// L'historique : `historique.js` et la reprise des commandes passées.

/// Le plan des tests de l'historique : une tâche faite, deux à faire.
const PLAN_A_TROIS_TACHES: &str = "Produit: demo

## Tâches
### T-001 — socle
Statut: fait

### T-002 — ajouter la recherche
Statut: à-faire

### T-003 — corriger le tri
Statut: à-faire
";

/// La sortie d'un `début` qui n'a rien repris.
const DEMARREE: &str = "SUIVI: en-cours · 0 %\n";

/// Le dossier des transcriptions du projet, sous son chemin réel.
fn range_sous(dossier: &Path) -> String {
    reprise::range_sous(&fs::canonicalize(dossier).expect("chemin réel"))
}

impl Projet {
    /// Comme `nouveau`, avec trois tâches au plan.
    fn a_trois_taches() -> Self {
        let projet = Self::nouveau();
        projet.ecrire(PLAN, PLAN_A_TROIS_TACHES);
        projet
    }

    /// Des commandes passées restent à reprendre.
    fn sans_historique() -> Self {
        let projet = Self::nouveau();
        let historique = projet.memoire.chemin(&nom(historique::FICHIER));
        fs::remove_file(historique).expect("historique");
        projet
    }

    /// Ajoute à une transcription rangée sous le chemin du projet.
    fn passe(&self, fichier: &str, suite: &str) {
        let range = range_sous(&self.dossier);
        self.transcrire(&format!("../{range}/{fichier}"), suite);
    }

    /// Fait du projet un dépôt git.
    fn depot(&self) {
        fs::remove_file(self.dossier.join(".git")).expect(".git");
        self.git("09:00", &["init", "--quiet"]);
    }

    /// `git`, à cette heure du 1er janvier 2026 ; sa sortie sans fin de ligne.
    fn git(&self, heure: &str, args: &[&str]) -> String {
        let date = format!("2026-01-01T{heure}:00Z");
        let sortie = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .current_dir(&self.dossier)
            .output()
            .expect("git");
        assert!(sortie.status.success(), "git {args:?}");
        String::from_utf8_lossy(&sortie.stdout).trim().to_string()
    }

    /// Un commit de ce message ; son nom court.
    fn commiter(&self, heure: &str, message: &str) -> String {
        self.git(
            heure,
            &["commit", "--quiet", "--allow-empty", "-m", message],
        );
        self.git(heure, &["log", "-1", "--format=%h"])
    }

    fn historique(&self) -> String {
        self.lu(historique::FICHIER)
    }

    /// Les objets des lignes `demande(…)`, chacun avec les champs attendus.
    fn demandes(&self) -> Vec<Value> {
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
        self.historique()
            .lines()
            .filter_map(|l| l.strip_prefix("demande(")?.strip_suffix(");"))
            .map(|l| {
                let demande: Value = serde_json::from_str(l).expect("JSON");
                let mut champs: Vec<&String> = demande.as_object().expect("objet").keys().collect();
                // Absent des lignes d'une version précédente.
                champs.retain(|c| *c != "commits");
                assert_eq!(champs, attendus);
                demande
            })
            .collect()
    }

    /// Modifie l'historique.
    fn retoucher(&self, retouche: impl Fn(&str) -> String) {
        let avant = self.historique();
        let apres = retouche(&avant);
        assert_ne!(apres, avant);
        self.ecrire(&nom(historique::FICHIER), &apres);
    }
}

/// Les valeurs de ce champ, une par commande de l'historique.
fn champs(demandes: &[Value], nom: &str) -> Vec<Value> {
    demandes.iter().map(|d| d[nom].clone()).collect()
}

/// Chaque commande de l'historique suit le schéma, vérifié si `jsonschema` est là.
fn historique_valide(projet: &Projet) {
    use std::process::{Command, Stdio};

    let lignes: String = projet.demandes().iter().map(|d| format!("{d}\n")).collect();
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
    let projet = Projet::a_trois_taches();
    projet.depot();
    projet.commiter("09:00", "feat(T-002): avant la commande");
    projet.a("10:00", &["début", "improve", "un \"export\""]);
    projet.a("10:00", &["étape", "boucle", "en-cours"]);
    projet.a("10:00", &["tâche", "T-002", "développement"]);
    projet.transcrire(
        "s1/subagents/agent-a.meta.json",
        r#"{"agentType":"factory:developer","model":"m"}"#,
    );
    projet.transcrire(
        "s1/subagents/agent-a.jsonl",
        &appel("10:04:00", "h2", "claude-sonnet-5-6", 1_000_000),
    );
    projet.a("10:05", &["tâche", "T-002", "relecture"]);
    for (date, id) in [("10:06:00", "h1"), ("10:36:00", "h3")] {
        projet.transcrire("s1.jsonl", &appel(date, id, "claude-opus-5-6", 1_000_000));
    }
    let premier = projet.commiter("10:30", "feat(T-002): le premier");
    projet.commiter("10:35", "fix(T-002): le second");
    let fait = PLAN_A_TROIS_TACHES.replace("recherche\nStatut: à-faire", "recherche\nStatut: fait");
    projet.ecrire(PLAN, &fait);
    projet.a("10:40", &["fin", "terminé"]);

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
    assert_eq!(
        projet.historique(),
        format!(
            concat!(
                r#"projet({{"$schema": "https://raw.githubusercontent.com/tixplop/simple-factory/master/schemas/historique.schema.json", "format": 1, "produit": "demo"}});"#,
                "\n",
                r#"demande({{"debut": "2026-01-01T10:00:00Z", "fin": "2026-01-01T10:40:00Z", "commande": "improve", "arguments": "un \"export\"", "statut": "terminé", "factory": ["{version}"], "version": null, "actif": 600, "commits": 2, "agents": {agents}, "etapes": [{{"id": "boucle", "actif": 600, "usd": 10.0000, "tokens": 3000000}}], "#,
                r#""taches": [{{"id": "T-002", "titre": "ajouter la recherche", "statut": "fait", "corrections": 0, "relances": 0, "commit": "{premier}", "debut": "2026-01-01T10:00:00Z", "fin": "2026-01-01T10:40:00Z", "actif": 600, "agents": {agents}, "#,
                r#""phases": [{{"phase": "développement", "duree": 300, "usd": 2.0000, "tokens": 1000000}}, {{"phase": "relecture", "duree": 2100, "usd": 8.0000, "tokens": 2000000}}]}}]}});"#,
                "\n",
            ),
            version = VERSION,
            agents = agents,
            premier = premier,
        )
    );
    assert!(
        !noms(&projet).iter().any(|n| n.contains("tmp")),
        "{:?}",
        noms(&projet)
    );
    historique_valide(&projet);
}

#[test]
fn REQ031_AC3_pauses_tache_sans_fin_etape_ignoree_et_modele_sans_tarif() {
    let projet = Projet::a_trois_taches();
    projet.pas(&["début", "build"]);
    projet.pas(&["étape", "specifier", "en-cours"]);
    projet.pas(&["étape", "design", "ignorée"]);
    projet.pas(&["tâche", "T-003", "développement"]);
    // 900 secondes après le début : comptées ; 901 après le dernier appel : non.
    projet.transcrire("s1.jsonl", &entree("10:15:00", "m1", 1_000_000));
    projet.transcrire("s1.jsonl", &entree("10:30:01", "m2", 1_000_000));
    // Lu après la session, mais premier dans l'usage trié.
    projet.transcrire(
        "s1/subagents/agent-a.jsonl",
        &appel("10:15:00", "a0", "modele-inconnu", 5),
    );
    projet.a("10:32", &["fin", "échec"]);

    let demande = projet.demandes().remove(0);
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
        json!([{"id": "specifier", "actif": 1019, "usd": 8.0, "tokens": 2000005}])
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
        json!([{"phase": "développement", "duree": 1920, "usd": 8.0, "tokens": 2000005}])
    );
    historique_valide(&projet);
}

#[test]
fn REQ031_AC2_AC3_une_commande_remplacee_est_rangee_comme_arretee() {
    let projet = Projet::a_trois_taches();
    let ancienne = r#"demande({"debut": "2025-12-01T00:00:00Z", "fin": "2025-12-01T01:00:00Z", "commande": "review"});"#;
    projet.ecrire(
        &nom(historique::FICHIER),
        &format!("// à moi\nprojet({{\"produit\": \"vieux\"}});\n{ancienne}\n"),
    );
    projet.a("10:00", &["début", "improve", "un export"]);
    projet.a("10:00", &["étape", "boucle", "en-cours"]);
    projet.a("10:00", &["tâche", "T-002", "développement"]);
    projet.transcrire("s1.jsonl", &entree("10:02:00", "m1", 1_000_000));
    // Daté d'après la dernière écriture : hors de la commande.
    projet.transcrire("s1.jsonl", &entree("10:07:00", "m2", 1_000_000));
    projet.a("10:05", &["message", "info", "x"]);
    // Le plan a changé depuis : la tâche reste telle que le suivi l'a laissée.
    let plan = PLAN_A_TROIS_TACHES
        .replace("Produit: demo", "Produit: autre")
        .replace("recherche\nStatut: à-faire", "recherche\nStatut: fait");
    projet.ecrire(PLAN, &plan);
    projet.a("10:10", &["début", "review"]);

    let historique = projet.historique();
    let lignes: Vec<&str> = historique.lines().collect();
    assert_eq!(lignes.len(), 3, "{historique}");
    assert!(lignes[0].starts_with("projet({") && lignes[0].ends_with(r#""produit": "autre"});"#));
    assert_eq!(lignes[1], ancienne);
    let rangee: Value = serde_json::from_str(&lignes[2][8..lignes[2].len() - 2]).expect("JSON");
    assert_eq!(rangee["commande"], "improve");
    assert_eq!(rangee["arguments"], "un export");
    assert_eq!(rangee["statut"], "arrêté");
    assert_eq!(rangee["fin"], "2026-01-01T10:05:00Z");
    assert_eq!(rangee["actif"], 300);
    assert_eq!(
        rangee["etapes"],
        json!([{"id": "boucle", "actif": 300, "usd": 4.0, "tokens": 1000000}])
    );
    let tache = &rangee["taches"][0];
    assert_eq!(tache["statut"], "en-cours");
    assert_eq!(tache["fin"], "2026-01-01T10:05:00Z");
    assert_eq!(
        tache["phases"],
        json!([{"phase": "développement", "duree": 300, "usd": 4.0, "tokens": 1000000}])
    );

    // Une reprise ne range rien.
    projet.a("10:11", &["début", "review"]);
    assert_eq!(projet.historique(), historique);
}

#[test]
fn REQ031_AC2_une_commande_n_est_rangee_qu_une_fois() {
    let projet = Projet::nouveau();
    projet.a("10:00", &["début", "improve"]);
    projet.a("10:40", &["fin", "terminé"]);
    projet.a("10:41", &["message", "info", "après la fin"]);
    projet.a("10:42", &["fin", "terminé"]);
    assert_eq!(champs(&projet.demandes(), "fin"), ["2026-01-01T10:42:00Z"]);

    // Déjà rangée : la remplacer ne touche pas à sa ligne.
    projet.retoucher(|h| h.replace(r#""arguments": """#, r#""arguments": "retouchée""#));
    projet.a("11:00", &["début", "release"]);
    assert_eq!(champs(&projet.demandes(), "arguments"), ["retouchée"]);
    projet.a("11:10", &["début", "review"]);
    let demandes = projet.demandes();
    assert_eq!(champs(&demandes, "commande"), ["improve", "release"]);
    assert_eq!(champs(&demandes, "statut"), ["terminé", "arrêté"]);

    // Importée : même fin, autre début.
    projet.retoucher(|h| {
        h.replace(
            r#""debut": "2026-01-01T10:00:00Z", "fin": "2026-01-01T10:42:00Z""#,
            r#""debut": "2026-01-01T09:59:00Z", "fin": "2026-01-01T11:20:00Z""#,
        )
    });
    projet.a("11:20", &["fin", "terminé"]);
    assert_eq!(projet.demandes().len(), 3);
    projet.retoucher(|h| {
        h.lines()
            .filter(|l| !l.contains("T11:10:00Z"))
            .map(|l| format!("{l}\n"))
            .collect()
    });
    let avant = projet.historique();
    projet.a("11:30", &["début", "improve"]);
    assert_eq!(projet.historique(), avant);
}

#[test]
fn REQ031_AC4_la_version_livree_est_celle_du_dernier_tag_pas_encore_note() {
    let projet = Projet::nouveau();
    projet.depot();
    projet.commiter("09:00", "x");
    for tag in ["v0.9.0", "v0.10.0", "v9"] {
        projet.git("09:00", &["tag", tag]);
    }
    let derniere = || projet.demandes().pop().expect("demande")["version"].clone();
    projet.a("10:00", &["début", "build"]);
    projet.a("10:01", &["fin", "terminé"]);
    assert_eq!(derniere(), "v0.10.0");
    // Close de nouveau, elle garde la sienne.
    projet.a("10:02", &["fin", "terminé"]);
    assert_eq!(derniere(), "v0.10.0");
    projet.a("10:03", &["début", "release"]);
    projet.a("10:04", &["fin", "terminé"]);
    assert_eq!(derniere(), Value::Null);

    projet.git("10:04", &["tag", "v0.11.0"]);
    for (heure, commande, statut) in [
        ("10:05", "improve", "terminé"),
        ("10:06", "build", "échec"),
        ("10:07", "release", "arrêté"),
    ] {
        projet.a(heure, &["début", commande]);
        projet.a(heure, &["fin", statut]);
        assert_eq!(derniere(), Value::Null, "{commande} {statut}");
    }
    projet.a("10:08", &["début", "release"]);
    projet.a("10:09", &["attente", "?"]);
    projet.a("10:10", &["fin", "terminé"]);
    assert_eq!(derniere(), "v0.11.0");
}

#[test]
fn REQ069_AC1_le_nombre_de_commits_depuis_le_debut_avec_ou_sans_tache() {
    let projet = Projet::nouveau();
    let dernier = || projet.demandes().pop().expect("demande")["commits"].clone();
    projet.a("08:00", &["début", "improve", "sans dépôt"]);
    projet.a("08:01", &["fin", "terminé"]);
    assert_eq!(projet.demandes()[0].get("commits"), Some(&Value::Null));

    projet.depot();
    projet.commiter("09:00", "feat(T-001): avant la commande");
    projet.a("10:00", &["début", "improve", "le plan seul"]);
    projet.a("10:10", &["fin", "terminé"]);
    assert_eq!(dernier(), 0);
    projet.a("11:00", &["début", "improve", "une régression"]);
    projet.commiter("11:05", "fix: corriger la régression");
    projet.a("11:10", &["fin", "terminé"]);
    assert_eq!(dernier(), 1);
    historique_valide(&projet);
}

#[test]
fn REQ069_AC1_les_commits_recus_du_projet_et_la_fusion_ne_comptent_pas() {
    let projet = Projet::a_trois_taches();
    projet.depot();
    projet.git("09:00", &["checkout", "--quiet", "-b", "master"]);
    projet.commiter("09:00", "socle");
    projet.a("10:00", &["début", "improve", "une fusion"]);
    projet.git("10:01", &["checkout", "--quiet", "-b", "ticket"]);
    projet.a("10:02", &["tâche", "T-002", "développement"]);
    let sienne = projet.commiter("10:03", "feat(T-002): du ticket");
    projet.git("10:04", &["checkout", "--quiet", "master"]);
    // Reçus du projet, dont un au même numéro de tâche.
    projet.commiter("10:05", "feat(T-002): reçu du projet");
    projet.commiter("10:06", "fix: reçu aussi");
    projet.git("10:07", &["checkout", "--quiet", "ticket"]);
    projet.git(
        "10:08",
        &["merge", "--quiet", "--no-ff", "-m", "fusion", "master"],
    );
    projet.a("10:10", &["fin", "terminé"]);

    let demande = projet.demandes().pop().expect("demande");
    assert_eq!(demande["commits"], 1);
    assert_eq!(demande["taches"][0]["commit"], sienne.as_str());
}

/// Un `historique.js` écrit par `suivi.sh` de la version 0.3.4 (factory 0.38.0).
const HISTORIQUE_0_3_4: &str = r#"projet({"$schema": "https://raw.githubusercontent.com/tixplop/simple-factory/master/schemas/historique.schema.json", "format": 1, "produit": "demo"});
demande({"debut": "2026-01-01T10:00:00Z", "fin": "2026-01-01T10:10:00Z", "commande": "improve", "arguments": "un \"export\" \\ é", "statut": "terminé", "factory": ["0.38.0"], "version": null, "actif": 600, "agents": [{"agent": "orchestrateur", "modele": "claude-opus-5-5", "appels": 1, "entree": 1000000, "cache_ecriture": 0, "cache_lecture": 0, "sortie": 0, "usd": 4.0000, "sans_tarif": 0}], "etapes": [{"id": "boucle", "actif": 600, "usd": 4.0000}], "taches": [{"id": "T-002", "titre": "ajouter la recherche", "statut": "en-cours", "corrections": 0, "relances": 0, "commit": "93dbc12", "debut": "2026-01-01T10:00:00Z", "fin": "2026-01-01T10:10:00Z", "actif": 600, "agents": [{"agent": "orchestrateur", "modele": "claude-opus-5-5", "appels": 1, "entree": 1000000, "cache_ecriture": 0, "cache_lecture": 0, "sortie": 0, "usd": 4.0000, "sans_tarif": 0}], "phases": [{"phase": "développement", "duree": 300, "usd": 4.0000}, {"phase": "relecture", "duree": 300, "usd": 0.0000}]}]});
demande({"debut": "2026-01-01T11:00:00Z", "fin": "2026-01-01T11:01:00Z", "commande": "release", "arguments": "", "statut": "terminé", "factory": ["0.38.0"], "version": "v0.1.0", "actif": 60, "agents": [], "etapes": [], "taches": []});
"#;

#[test]
fn REQ031_AC5_un_historique_de_la_0_3_4_garde_ses_lignes() {
    let projet = Projet::nouveau();
    projet.ecrire(&nom(historique::FICHIER), HISTORIQUE_0_3_4);
    for (heure, args) in [
        ("12:00", &["début", "review"][..]),
        ("12:01", &["fin", "terminé"]),
        ("13:00", &["début", "security"]),
        ("13:01", &["fin", "échec"]),
    ] {
        projet.a(heure, args);
    }
    let historique = projet.historique();
    let ajoutees = historique
        .strip_prefix(HISTORIQUE_0_3_4)
        .expect("lignes gardées au même octet");
    assert_eq!(ajoutees.lines().count(), 2, "{ajoutees}");
    let demandes = projet.demandes();
    assert_eq!(
        champs(&demandes, "commande"),
        ["improve", "release", "review", "security"]
    );
    assert_eq!(
        champs(&demandes, "statut"),
        ["terminé", "terminé", "terminé", "échec"]
    );
}

#[test]
fn REQ031_AC10_chaque_etape_et_chaque_phase_garde_ses_tokens() {
    let projet = Projet::a_trois_taches();
    projet.ecrire(&nom(historique::FICHIER), HISTORIQUE_0_3_4);
    projet.a("12:00", &["début", "build"]);
    projet.a("12:00", &["étape", "boucle", "en-cours"]);
    projet.a("12:00", &["tâche", "T-002", "développement"]);
    // Entrée, écriture du cache, lecture du cache et sortie : 1 234 en tout.
    projet.transcrire(
        "s1.jsonl",
        r#"{"message":{"model":"claude-opus-5-5","id":"m1","usage":{"input_tokens":1000,"cache_creation_input_tokens":200,"cache_read_input_tokens":30,"output_tokens":4}},"timestamp":"2026-01-01T12:02:00Z"}
"#,
    );
    projet.a("12:05", &["tâche", "T-002", "relecture"]);
    projet.transcrire("s1.jsonl", &entree("12:06:00", "m2", 500));
    projet.a("12:10", &["fin", "terminé"]);

    let historique = projet.historique();
    let ajoutee = historique
        .strip_prefix(HISTORIQUE_0_3_4)
        .expect("lignes d'avant gardées au même octet");
    assert_eq!(ajoutee.lines().count(), 1, "{ajoutee}");
    let demande = projet.demandes().pop().expect("demande");
    assert_eq!(demande["etapes"][0]["tokens"], 1734);
    let phases = &demande["taches"][0]["phases"];
    assert_eq!(phases[0]["tokens"], 1234);
    assert_eq!(phases[1]["tokens"], 500);
    assert!(phases[0]["usd"].as_f64().is_some_and(|usd| usd > 0.0));

    // Les lignes d'avant n'en ont pas : le schéma le permet.
    let schema: Value =
        serde_json::from_str(include_str!("../../factory/schemas/historique.schema.json"))
            .expect("schéma");
    let taches = &schema["properties"]["taches"]["items"]["properties"];
    for liste in [&schema["properties"]["etapes"], &taches["phases"]] {
        let element = &liste["items"];
        assert_eq!(element["properties"]["tokens"]["type"], "integer");
        let requis = element["required"].as_array().expect("required");
        assert!(!requis.contains(&json!("tokens")), "{element}");
    }
    historique_valide(&projet);
}

/// Une heure du 1er janvier 2026.
fn le(heure: &str) -> String {
    format!("2026-01-01T{heure}")
}

/// Une commande tapée ; `arguments` est écrit tel qu'en JSON.
fn tapee(date: &str, commande: &str, arguments: &str) -> String {
    format!(
        r#"{{"type":"user","message":{{"role":"user","content":"<command-message>x</command-message>\n<command-name>/factory:{commande}</command-name>\n<command-args>{arguments}</command-args>"}},"timestamp":"{date}.000Z"}}
"#
    )
}

/// Un appel d'Opus 5.6 qui lance un outil, avec ce nombre de jetons d'entrée.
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

/// La sortie d'un `début` qui a repris `n` commandes.
fn reprises(n: usize) -> String {
    format!("HISTORIQUE: {n} commandes passées reprises des transcriptions de ce poste\n{DEMARREE}")
}

/// Le `début` qui provoque la reprise, à la session donnée.
fn demarrer(projet: &Projet, session: &str) -> String {
    let sortie = projet.demander("12:00", session, &["début", "improve", "z"]);
    sortie.unwrap_or_else(|e| panic!("début : {e}"))
}

#[test]
fn REQ031_AC6_AC7_REQ069_AC1_les_commandes_passees_sont_reprises_des_transcriptions() {
    let projet = Projet::sans_historique();
    projet.depot();
    let commit = projet.commiter("09:10", r#"feat(T-001): Le "titre""#);
    projet.git("09:12", &["tag", "-a", "v0.7.0", "-m", "v0.7.0"]);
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
    projet.passe("a1.jsonl", &a1.concat());
    projet.passe(
        "a1/subagents/agent-z.meta.json",
        r#"{"agentType":"factory:developer"}"#,
    );
    projet.passe(
        "a1/subagents/agent-z.jsonl",
        &appel("09:06:00", "d1", "claude-sonnet-5-6", 1_000_000),
    );
    let b2 = [
        tapee(&le("10:00:00"), "improve", "abandonnée"),
        bash(&le("10:00:30"), "r6", &format!("{b} début improve y")),
        tapee(&le("10:00:40"), "improve", "celle qui démarre"),
        bash(&le("10:00:45"), "r7", &format!("{b} début improve z")),
    ];
    projet.passe("b2.jsonl", &b2.concat());

    assert_eq!(demarrer(&projet, "b2"), reprises(3));

    let demandes = projet.demandes();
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
    assert_eq!(
        champs(&demandes, "fin"),
        [
            "2026-01-01T09:12:01Z",
            "2026-01-01T09:13:01Z",
            "2026-01-01T10:00:31Z"
        ]
    );
    assert_eq!(
        champs(&demandes, "version"),
        [Value::Null, json!("v0.7.0"), Value::Null]
    );
    let etapes: Vec<&Value> = demandes[0]["etapes"]
        .as_array()
        .expect("étapes")
        .iter()
        .map(|e| &e["id"])
        .collect();
    assert_eq!(etapes, ["specifier", "boucle"]);
    let tache = &demandes[0]["taches"][0];
    assert_eq!(tache["id"], "T-001");
    assert_eq!(tache["titre"], r#"Le "titre""#);
    assert_eq!(tache["statut"], "fait");
    assert_eq!(tache["commit"], commit.as_str());
    assert_eq!(demandes[0].get("commits"), Some(&Value::Null));
    assert_eq!(tache["debut"], "2026-01-01T09:05:00Z");
    assert_eq!(tache["fin"], "2026-01-01T09:10:00Z");
    let agents = tache["agents"].as_array().expect("agents");
    let agents: Vec<&Value> = agents.iter().map(|a| &a["agent"]).collect();
    assert_eq!(agents, ["orchestrateur", "developer"]);
    assert_eq!(
        tache["phases"],
        json!([{"phase": "développement", "duree": 180, "usd": 2.004, "tokens": 1001000}, {"phase": "relecture", "duree": 120, "usd": 0.004, "tokens": 1000}])
    );
    historique_valide(&projet);
}

#[test]
fn REQ031_AC7_skills_arguments_anciennes_versions_et_etapes_sans_git() {
    let projet = Projet::sans_historique();
    // Lancée par l'agent, puis une commande tapée et son skill, puis une autre 20 minutes après.
    let arguments = r#"\"x\" c:\\tmp a\/b \u001b\r\n\tfin "#;
    let c1 = [
        skill(&le("06:00:00"), "s1a", "review", "tout"),
        tapee(&le("07:00:00"), "build", arguments),
        skill(&le("07:05:00"), "s1b", "build", arguments),
        skill(&le("07:09:00"), "s1c", "build", ""),
        skill(&le("07:20:00"), "s1d", "build", ""),
    ];
    projet.passe("c1.jsonl", &c1.concat());
    let version = "ls /x/simple-factory/factory/0.18.2/scripts";
    let c2 = [
        skill(&le("07:30:00"), "s2a", "improve", "vieux"),
        bash(&le("07:31:00"), "s2b", version),
    ];
    projet.passe("c2.jsonl", &c2.concat());
    let c3 = [
        tapee(&le("07:40:00"), "release", ""),
        bash(&le("07:41:00"), "s3", "ls"),
    ];
    projet.passe("c3.jsonl", &c3.concat());
    let s = "bash $S/suivi.sh";
    let c4 = [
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
        // Après la fin : cette version de la factory n'est pas celle de la commande.
        bash(
            &le("07:55:00"),
            "s4e",
            "ls /x/simple-factory/factory/0.40.0/scripts",
        ),
    ];
    projet.passe("c4.jsonl", &c4.concat());

    assert_eq!(demarrer(&projet, "s1"), reprises(6));

    let demandes = projet.demandes();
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
    assert!(projet.historique().contains(r#"a/b \u001b fin""#));
    assert_eq!(
        champs(&demandes, "statut"),
        ["arrêté", "arrêté", "arrêté", "terminé", "terminé", "échec"]
    );
    assert_eq!(champs(&demandes, "factory")[3], json!(["0.18.2"]));
    assert_eq!(champs(&demandes, "factory")[5], json!([]));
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
    historique_valide(&projet);
}

#[test]
fn REQ031_AC7_sessions_simultanees_commits_suivis_presents_et_versions_livrees() {
    let projet = Projet::sans_historique();
    projet.depot();
    projet.commiter("09:05", "feat(T-001): ancien");
    let recent = projet.commiter("09:06", "fix(T-001): récent");
    let cite = projet.commiter("09:07", "feat(T-002): cité ailleurs");
    projet.commiter("09:08", "feat(T-003): jamais cité");
    projet.git("09:41", &["tag", "v0.9.0"]);
    projet.commiter("09:41", "x");
    projet.git("09:41", &["tag", "-a", "v0.10.0", "-m", "v"]);
    let tache = |id: &str, corrections: u64| {
        format!("### {id} — t\nStatut: fait\nCorrections: {corrections}\nRelances: 1\n")
    };
    projet.ecrire(
        "factory/plan-archive.md",
        &[tache("T-001", 5), tache("T-002", 3)].concat(),
    );
    projet.ecrire(PLAN, &format!("Produit: demo\n{}", tache("T-001", 2)));
    let s = "bash $S/suivi.sh";
    let d1 = [
        tapee(&le("09:00:00"), "improve", "un"),
        bash(
            &le("09:02:00"),
            "a",
            &format!("{s} tâche T-001 développement"),
        ),
        // Le même message écrit deux fois : compté une fois, dans son dernier état.
        outil(&le("09:20:00"), "b", "Bash", r#""command":"ls""#, 5),
        bash(&le("09:20:00"), "b", "ls"),
    ];
    projet.passe("d1.jsonl", &d1.concat());
    let d2 = [
        tapee(&le("09:01:00"), "improve", "deux"),
        bash(&le("09:03:00"), "c", "git log T-002"),
        bash(&le("09:19:00"), "d", "ls"),
    ];
    projet.passe("d2.jsonl", &d2.concat());
    // Sans fin dans la transcription : les suivis encore là donnent fin et statut.
    let suivi = |commande: &str, statut: &str, fin: &str| {
        format!(
            "{{\n  \"commande\": \"{commande}\",\n  \"statut\": \"{statut}\",\n  \"debut\": \"2026-01-01T09:00:00Z\",\n  \"fin\": \"2026-01-01T{fin}Z\",\n  \"progression\": 0\n}}\n"
        )
    };
    projet.ecrire(&nom(FICHIER), &suivi("release", "échec", "09:25:00"));
    projet.ecrire(&nom(PRECEDENT), &suivi("review", "terminé", "09:35:00"));
    for (session, heure, commande) in [("d3", "09:22", "release"), ("d4", "09:30", "review")] {
        let lignes = [
            tapee(&le(&format!("{heure}:00")), commande, ""),
            bash(&le(&format!("{heure}:30")), session, "ls"),
        ];
        projet.passe(&format!("{session}.jsonl"), &lignes.concat());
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
        projet.passe(&format!("{session}.jsonl"), &lignes.concat());
    }

    assert_eq!(demarrer(&projet, "s1"), reprises(6));

    let demandes = projet.demandes();
    for (rang, id, commit, corrections) in [(0, "T-001", &recent, 2), (1, "T-002", &cite, 3)] {
        let taches = demandes[rang]["taches"].as_array().expect("tâches");
        assert_eq!(taches.len(), 1, "{taches:?}");
        assert_eq!(taches[0]["id"], id);
        assert_eq!(taches[0]["commit"], commit.as_str());
        assert_eq!(taches[0]["corrections"], corrections);
        assert_eq!(taches[0]["relances"], 1);
    }
    assert_eq!(demandes[0]["taches"][0]["titre"], "récent");
    assert_eq!(demandes[0]["taches"][0]["fin"], "2026-01-01T09:06:00Z");
    assert_eq!(
        champs(&demandes, "commande"),
        ["improve", "improve", "release", "review", "build", "build"]
    );
    assert_eq!(
        champs(&demandes, "debut"),
        ["09:00", "09:01", "09:22", "09:30", "09:40", "09:44"]
            .map(|heure| format!("2026-01-01T{heure}:00Z"))
    );
    // Deux sessions à la fois : chacune n'a que ses appels, 120 s puis 1 s après la pause.
    let orchestrateur = usage("orchestrateur", "claude-opus-5-6", 2, 2000, "0.0080", 0);
    let agents: Value = serde_json::from_str(&format!("[{orchestrateur}]")).expect("agents");
    for demande in &demandes[..2] {
        assert_eq!(demande["actif"], 121);
        assert_eq!(demande["agents"], agents);
    }
    // Début d'une tâche reprise : sa première phase, sans phase celui de la commande.
    assert_eq!(demandes[0]["taches"][0]["debut"], "2026-01-01T09:02:00Z");
    assert_eq!(demandes[1]["taches"][0]["debut"], "2026-01-01T09:01:00Z");
    assert_eq!(demandes[2]["fin"], "2026-01-01T09:25:00Z");
    assert_eq!(demandes[2]["statut"], "échec");
    assert_eq!(demandes[3]["fin"], "2026-01-01T09:35:00Z");
    assert_eq!(demandes[3]["statut"], "terminé");
    assert_eq!(demandes[4]["version"], "v0.10.0");
    assert_eq!(demandes[5]["version"], Value::Null);
    historique_valide(&projet);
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
    let projet = Projet::sans_historique();
    let commande = |age: i64, arguments: &str| {
        [
            tapee(&il_y_a(age), "improve", arguments),
            bash(&il_y_a(age - 10), arguments, "ls"),
        ]
        .concat()
    };
    projet.passe("active.jsonl", &commande(100, "active ailleurs"));
    projet.passe("finie.jsonl", &commande(2000, "inactive ailleurs"));
    projet.passe(
        "s1.jsonl",
        &[commande(3000, "avant"), commande(2500, "celle qui démarre")].concat(),
    );
    assert_eq!(
        projet.refus(&["début", "inconnue"]),
        "commande inconnue : inconnue (build, improve, release, review, security, ideate, adopt)"
    );
    assert!(!projet.memoire.chemin(&nom(historique::FICHIER)).exists());

    assert_eq!(demarrer(&projet, "s1"), reprises(2));
    assert_eq!(
        champs(&projet.demandes(), "arguments"),
        ["avant", "inactive ailleurs"]
    );

    let avant = projet.historique();
    projet.passe("autre.jsonl", &commande(4000, "arrivée après"));
    assert_eq!(demarrer(&projet, "s1"), DEMARREE);
    assert_eq!(projet.historique(), avant);
}

#[test]
fn REQ031_AC8_un_historique_vide_reste_et_sans_transcription_il_n_a_que_le_projet() {
    let vide = Projet::nouveau();
    let passee = [
        tapee(&le("09:00:00"), "improve", ""),
        bash(&le("09:01:00"), "a", "ls"),
    ];
    vide.passe("a.jsonl", &passee.concat());
    assert_eq!(demarrer(&vide, "s1"), DEMARREE);
    assert_eq!(vide.historique(), "");

    let sans = Projet::sans_historique();
    assert_eq!(demarrer(&sans, "s1"), DEMARREE);
    assert_eq!(
        sans.historique(),
        "projet({\"$schema\": \"https://raw.githubusercontent.com/tixplop/simple-factory/master/schemas/historique.schema.json\", \"format\": 1, \"produit\": \"demo\"});\n"
    );
    assert_eq!(sans.json()["statut"], "en-cours");
}

#[test]
fn REQ031_AC9_lignes_et_fichier_illisibles_sont_passes() {
    use std::os::unix::fs::PermissionsExt;

    let projet = Projet::sans_historique();
    let claude = projet.dossier.join(CLAUDE).join("projects");
    let dossier = claude.join(range_sous(&projet.dossier));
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

    assert_eq!(demarrer(&projet, "s1"), reprises(1));
    let demandes = projet.demandes();
    assert_eq!(champs(&demandes, "arguments"), ["saine"]);
    assert_eq!(demandes[0]["fin"], "2026-01-01T09:20:01Z");
}
