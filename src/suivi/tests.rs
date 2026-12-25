//! Les tests unitaires du suivi : `tenir` sur un projet temporaire à chacun, sous `TMPDIR`.
#![allow(non_snake_case)]

use std::fs;
use std::io::Write;
use std::path::PathBuf;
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

/// Une ligne de transcription d'un appel d'Opus 5.5 qui n'a que des jetons d'entrée :
/// 4 $ le million.
fn entree(heure: &str, id: &str, jetons: u64) -> String {
    format!(
        r#"{{"message":{{"model":"claude-opus-5-5","id":"{id}","usage":{{"input_tokens":{jetons}}}}},"timestamp":"2026-01-01T{heure}Z"}}
"#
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
    let commandes = "(build, improve, release, review, security, ideate)";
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
        "build", "improve", "release", "review", "security", "ideate",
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
