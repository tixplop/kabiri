//! Les sessions Claude Code : leur lancement, leur arrêt, leurs questions et les titres.
#![allow(non_snake_case)]

mod commun;

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use kabiri::claude::{Claude, Fin, Session, Travail};
use kabiri::cli::{self, Demande};
use kabiri::factory;
use kabiri::memoire::Memoire;
use kabiri::tickets::Genre;
use serde_json::{Value, json};
use tokio::task::JoinHandle;

use commun::{Projet, attendre_que, kanban, lire_lignes, page, reussie, ticket};

const KABIRI: &str = env!("CARGO_BIN_EXE_kabiri");
const FAUX_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/faux-claude/claude");
const SESSION: &str = "0b9c6f1e-52d4-4c3a-9d55-2f7a1d9e8c10";
const TICKET_7: Travail = Travail::Ticket {
    id: 7,
    genre: Genre::Demande,
    repris: false,
};
const REUSSIE: &str = r#"{"is_error": false, "result": "fini"}"#;

/// Le lanceur de sessions de ce projet, avec les arguments donnés à `kabiri`.
fn lanceur(projet: &Projet, arguments: &[&str]) -> Arc<Claude> {
    let demande = cli::lire(arguments.iter().map(OsString::from));
    let Ok(Demande::Lancer { mode, .. }) = demande else {
        panic!("arguments de lancement : {demande:?}");
    };
    let memoire = Memoire::ouvrir(&projet.dossier).expect("mémoire");
    fs::create_dir_all(projet.memoire("faux")).expect("faux claude");
    Arc::new(Claude::new(
        FAUX_CLAUDE.into(),
        KABIRI.into(),
        factory::installer(&projet.cache).expect("factory"),
        Arc::new(memoire),
        mode,
    ))
}

fn demarrer(claude: &Arc<Claude>, travail: Travail, reprise: bool) -> JoinHandle<Fin> {
    let claude = claude.clone();
    tokio::spawn(async move {
        let session = Session {
            travail,
            id: SESSION,
            reprise,
            texte: "/factory:improve -- exporter en CSV",
        };
        claude.session(session).await
    })
}

/// Ce qu'a noté le faux claude, une fois la session en cours.
struct Appel(PathBuf);

impl Appel {
    fn attendre(dossier: PathBuf) -> Self {
        attendre_que("claude en cours", || dossier.join("pid").exists());
        Self(dossier)
    }

    fn session(projet: &Projet) -> Self {
        Self::attendre(projet.memoire("faux"))
    }

    fn lire(&self, nom: &str) -> String {
        fs::read_to_string(self.0.join(nom)).expect("noté par le faux claude")
    }

    fn arguments(&self) -> Vec<String> {
        let texte = self.lire("arguments");
        texte.split_terminator('\0').map(String::from).collect()
    }

    /// La valeur qui suit cette option.
    fn option(&self, nom: &str) -> String {
        let arguments = self.arguments();
        let position = arguments.iter().position(|a| a == nom);
        arguments[position.unwrap_or_else(|| panic!("{nom} absent")) + 1].clone()
    }

    fn variable(&self, nom: &str) -> Option<String> {
        self.lire("environnement")
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{nom}=")).map(String::from))
    }

    /// Laisse la session finir avec cette sortie.
    fn finir(&self, sortie: &str) {
        fs::write(self.0.join("fin.tmp"), sortie).expect("fin");
        fs::rename(self.0.join("fin.tmp"), self.0.join("fin")).expect("fin");
    }

    /// Le faux claude et son processus enfant.
    fn processus(&self) -> [String; 2] {
        ["pid", "enfant"].map(|nom| self.lire(nom).trim().to_string())
    }
}

fn vit(pid: &str) -> bool {
    // Un processus mort pas encore recueilli est à l'état Z.
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|etat| !etat.rsplit(')').next().unwrap_or("").starts_with(" Z"))
}

/// `kabiri mcp`, lancé et interrogé comme Claude Code le fait.
struct Relais {
    processus: Child,
    entree: ChildStdin,
    lignes: Receiver<String>,
}

impl Relais {
    fn lancer(dossier: &Path, programme: &str, arguments: &[&str]) -> Self {
        let mut processus = Command::new(programme)
            .args(arguments)
            .current_dir(dossier)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("lancement du relais");
        Self {
            entree: processus.stdin.take().expect("entrée du relais"),
            lignes: lire_lignes(&mut processus),
            processus,
        }
    }

    /// Celui que la session en cours a reçu dans `--mcp-config`.
    fn de_la_session(projet: &Projet, appel: &Appel) -> Self {
        let conf: Value = serde_json::from_str(&appel.option("--mcp-config")).expect("JSON");
        let serveur = &conf["mcpServers"]["kabiri"];
        let arguments = serveur["args"].as_array().expect("arguments");
        let arguments: Vec<&str> = arguments.iter().filter_map(Value::as_str).collect();
        let programme = serveur["command"].as_str().expect("programme");
        Self::lancer(&projet.dossier, programme, &arguments)
    }

    fn envoyer(&mut self, message: Value) {
        writeln!(self.entree, "{message}").expect("écriture au relais");
    }

    fn recevoir(&mut self) -> Value {
        let ligne = self.lignes.recv_timeout(Duration::from_secs(10));
        serde_json::from_str(&ligne.expect("réponse du relais")).expect("JSON")
    }

    fn appeler(&mut self, id: u64, outil: &str, entree: Value) {
        self.envoyer(
            json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {
            "name": "demander", "arguments": {"tool_name": outil, "input": entree}}}),
        );
    }

    /// La décision rendue à l'appel `id`.
    fn decision(&mut self, id: u64) -> Value {
        let reponse = self.recevoir();
        assert_eq!(reponse["id"], id, "{reponse}");
        let texte = reponse["result"]["content"][0]["text"].as_str();
        serde_json::from_str(texte.expect("texte")).expect("décision")
    }
}

impl Drop for Relais {
    fn drop(&mut self) {
        let _ = self.processus.kill();
        let _ = self.processus.wait();
    }
}

fn questions(projet: &Projet) -> Vec<Value> {
    let kanban = kanban(projet);
    kanban["questions"].as_array().cloned().unwrap_or_default()
}

/// Attend ce nombre de questions sur la page.
fn attendre_questions(projet: &Projet, nombre: usize) -> Vec<Value> {
    attendre_que("questions posées", || {
        projet.memoire(commun::FICHIER_KANBAN).exists() && questions(projet).len() == nombre
    });
    questions(projet)
}

fn repondre(projet: &Projet, question: &Value, mut reponse: Value) -> (u16, Value) {
    reponse["action"] = json!("repondre");
    reponse["question"] = question["id"].clone();
    page(projet, &reponse.to_string())
}

fn une_question() -> Value {
    json!({"questions": [{
        "question": "Quelle base ?",
        "header": "Stack",
        "multiSelect": false,
        "options": [
            {"label": "SQLite", "description": "Un fichier."},
            {"label": "Aucune", "description": "Des fichiers JSON."},
        ],
    }]})
}

#[tokio::test(flavor = "multi_thread")]
async fn REQ001_AC4_l_arret_tue_la_session_en_cours_et_ses_processus() {
    let projet = Projet::nouveau();
    let claude = lanceur(&projet, &[]);
    let session = demarrer(&claude, TICKET_7, false);
    let appel = Appel::session(&projet);
    let processus = appel.processus();
    assert!(processus.iter().all(|p| vit(p)), "{processus:?}");

    claude.arreter().await;
    assert!(!session.await.expect("session").reussie);
    attendre_que("processus arrêtés", || !processus.iter().any(|p| vit(p)));

    let apres = demarrer(&claude, TICKET_7, false).await.expect("session");
    assert_eq!(apres.cause, "Kabiri s'arrête");
}

#[test]
fn REQ001_AC4_kabiri_tourne_jusqu_au_signal_puis_arrete_claude() {
    for signal in ["INT", "TERM", "HUP"] {
        let projet = Projet::nouveau();
        let titre = projet.cache.join("titre");
        fs::create_dir_all(&titre).expect("dossier");
        fs::write(titre.join("attendre"), "").expect("attendre");
        // Le ticket est déjà là au lancement : son titre est demandé sans attendre.
        fs::create_dir(projet.dossier.join(".kabiri")).expect(".kabiri");
        reussie(projet.kanban(&["ajouter", DEMANDE_LONGUE], ""));
        let mut kabiri = projet.lancer_avec(&[("FAUX_CLAUDE_TITRE", titre.to_str().unwrap())]);
        let processus = Appel::attendre(titre).processus();
        assert!(kabiri.tourne(), "{signal}");

        assert_eq!(kabiri.arreter_par(signal), Some(0), "{signal}");
        attendre_que("processus arrêtés", || !processus.iter().any(|p| vit(p)));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn REQ005_AC1_la_session_est_lancee_dans_le_mode_demande() {
    for (arguments, mode) in [
        (&[][..], "auto"),
        (&["--mode", "acceptEdits"], "acceptEdits"),
        (&["--mode", "manual"], "manual"),
    ] {
        let projet = Projet::nouveau();
        let session = demarrer(&lanceur(&projet, arguments), TICKET_7, false);
        let appel = Appel::session(&projet);
        assert_eq!(appel.option("--permission-mode"), mode);
        appel.finir(REUSSIE);
        session.await.expect("session");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn REQ006_AC5_la_session_recoit_la_factory_jointe_et_sa_consigne() {
    let projet = Projet::nouveau();
    let claude = lanceur(&projet, &[]);
    let session = demarrer(&claude, TICKET_7, false);
    let appel = Appel::session(&projet);

    let factory = PathBuf::from(appel.option("--plugin-dir"));
    assert!(factory.starts_with(&projet.cache), "{factory:?}");
    for fichier in [".claude-plugin/plugin.json", "skills/improve/SKILL.md"] {
        assert!(factory.join(fichier).is_file(), "{fichier}");
    }
    assert_eq!(appel.arguments()[0], "-p");
    assert_eq!(appel.option("--session-id"), SESSION);
    assert_eq!(appel.option("--output-format"), "json");
    assert_eq!(
        appel.option("--permission-prompt-tool"),
        "mcp__kabiri__demander"
    );
    assert_eq!(appel.lire("entree"), "/factory:improve -- exporter en CSV");
    assert_eq!(
        Path::new(appel.lire("courant").trim()),
        projet.dossier.canonicalize().expect("projet")
    );
    assert_eq!(appel.variable("KANBAN_TICKET").as_deref(), Some("7"));

    // Une session sans terminal ne montre à l'humain que ses questions.
    let consigne = appel.option("--append-system-prompt");
    let kanban = format!("bash {}/scripts/kanban.sh", factory.display());
    for attendu in [
        "ticket #7",
        "seulement tes questions (AskUserQuestion)",
        "Tout ce qu'il doit savoir pour répondre va dans la question elle-même",
        "même si un skill dit de le lui donner avant la question",
        "cite dans la question le chemin de chaque image (.kabiri/factory/maquettes/",
        "ne réponds jamais à sa place",
        &format!("{kanban} fait 7"),
        &format!("{kanban} bloqué 7"),
    ] {
        assert!(consigne.contains(attendu), "{attendu} : {consigne}");
    }

    appel.finir(r#"{"is_error": true, "result": "quota\n atteint"}"#);
    let fin = session.await.expect("session");
    assert!(!fin.reussie);
    assert_eq!(fin.cause, "quota atteint");

    fs::remove_dir_all(projet.memoire("faux")).expect("faux");
    fs::create_dir(projet.memoire("faux")).expect("faux");
    let session = demarrer(&claude, Travail::Atelier, true);
    let appel = Appel::session(&projet);
    assert_eq!(appel.option("--resume"), SESSION);
    assert!(appel.option("--plugin-dir") == factory.to_str().unwrap());
    assert_eq!(appel.variable("KANBAN_TICKET"), None);
    let consigne = appel.option("--append-system-prompt");
    assert!(
        consigne.contains("dans la question elle-même"),
        "{consigne}"
    );
    appel.finir(REUSSIE);
    assert!(session.await.expect("session").reussie);
}

#[tokio::test(flavor = "multi_thread")]
async fn REQ007_AC1_AC5_la_question_s_affiche_attend_et_sa_reponse_arrive_a_la_session() {
    let projet = Projet::nouveau();
    let claude = lanceur(&projet, &[]);
    let _kabiri = projet.lancer(&[]);
    let session = demarrer(&claude, TICKET_7, false);
    let appel = Appel::session(&projet);
    // Aucune limite de temps ne coupe l'attente d'une réponse.
    for (variable, valeur) in [
        ("CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT", "0"),
        ("MCP_TOOL_TIMEOUT", "604800000"),
    ] {
        assert_eq!(appel.variable(variable).as_deref(), Some(valeur));
    }

    let mut relais = Relais::de_la_session(&projet, &appel);
    relais.envoyer(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2025-06-18"}}));
    let initialise = relais.recevoir();
    assert_eq!(initialise["result"]["protocolVersion"], "2025-06-18");
    relais.envoyer(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    relais.envoyer(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
    assert_eq!(relais.recevoir()["result"]["tools"][0]["name"], "demander");
    relais.envoyer(json!({"jsonrpc": "2.0", "id": 3, "method": "inconnue"}));
    assert_eq!(relais.recevoir()["error"]["code"], -32601);

    relais.appeler(4, "AskUserQuestion", une_question());
    let posees = attendre_questions(&projet, 1);
    assert_eq!(posees[0]["ticket"], 7);
    assert_eq!(posees[0]["outil"], "AskUserQuestion");
    assert_eq!(posees[0]["entree"], une_question());
    // Sans réponse, la question reste et le relais continue de répondre.
    relais.envoyer(json!({"jsonrpc": "2.0", "id": 5, "method": "ping"}));
    assert_eq!(relais.recevoir()["id"], 5);
    assert_eq!(questions(&projet), posees);

    let libre = json!({"reponses": {"Quelle base ?": "  Plutôt des fichiers TOML "}});
    let (statut, reponse) = repondre(&projet, &posees[0], libre);
    assert_eq!((statut, &reponse["ticket"]), (200, &json!(7)), "{reponse}");
    let mut attendue = une_question();
    attendue["answers"] = json!({"Quelle base ?": "Plutôt des fichiers TOML"});
    assert_eq!(
        relais.decision(4),
        json!({"behavior": "allow", "updatedInput": attendue})
    );
    assert_eq!(questions(&projet), Vec::<Value>::new());
    appel.finir(REUSSIE);
    session.await.expect("session");
}

#[test]
fn REQ007_AC2_l_autorisation_montre_la_demande_et_transmet_l_accord_ou_le_refus() {
    let projet = Projet::nouveau();
    let _kabiri = projet.lancer(&[]);
    let mut relais = Relais::lancer(&projet.dossier, KABIRI, &["mcp", "construction"]);
    let commande = json!({"command": "rm -rf build", "description": "Vide le dossier build"});

    for (id, reponse, decision) in [
        (
            1,
            json!({"accord": true}),
            json!({"behavior": "allow", "updatedInput": commande}),
        ),
        (
            2,
            json!({"accord": false, "message": " garde le cache "}),
            json!({"behavior": "deny", "message": "Refusé par l'humain : garde le cache"}),
        ),
        (
            3,
            json!({"accord": false}),
            json!({"behavior": "deny", "message": "Refusé par l'humain."}),
        ),
    ] {
        relais.appeler(id, "Bash", commande.clone());
        let posees = attendre_questions(&projet, 1);
        assert_eq!(posees[0]["activite"], "construction");
        assert_eq!(posees[0]["outil"], "Bash");
        assert_eq!(posees[0]["entree"], commande);
        let (statut, corps) = repondre(&projet, &posees[0], reponse);
        assert_eq!((statut, &corps["ticket"]), (200, &Value::Null), "{corps}");
        assert_eq!(relais.decision(id), decision);
    }

    // Une entrée trop longue pour la page est abrégée, et rendue entière à la session.
    let longue = json!({"content": "é".repeat(5000)});
    relais.appeler(4, "Write", longue.clone());
    let posees = attendre_questions(&projet, 1);
    let apercu = posees[0]["entree"]["apercu"].as_str().expect("aperçu");
    assert_eq!(apercu.chars().count(), 4002);
    assert!(apercu.ends_with("\n…"));
    repondre(&projet, &posees[0], json!({"accord": true}));
    assert_eq!(relais.decision(4)["updatedInput"], longue);
}

#[test]
fn REQ007_AC3_reponse_incomplete_ou_seconde_reponse_refusee() {
    let projet = Projet::nouveau();
    let _kabiri = projet.lancer(&[]);
    let mut relais = Relais::lancer(&projet.dossier, KABIRI, &["mcp", "atelier"]);
    let refus = |question: &Value, reponse: Value, message: &str| {
        let (statut, corps) = repondre(&projet, question, reponse);
        assert_eq!((statut, &corps["erreur"]), (400, &json!(message)));
    };

    let deux = json!({"questions": [{"question": "Nom ?"}, {"question": "Langue ?"}]});
    relais.appeler(1, "AskUserQuestion", deux);
    let question = attendre_questions(&projet, 1).remove(0);
    for incomplete in [
        json!({}),
        json!({"reponses": {"Nom ?": "Kabiri"}}),
        json!({"reponses": {"Nom ?": "Kabiri", "Langue ?": "  "}}),
    ] {
        refus(&question, incomplete, "réponds à chaque question");
    }
    assert_eq!(questions(&projet).len(), 1, "toujours en attente");
    let entiere = json!({"reponses": {"Nom ?": "Kabiri", "Langue ?": "français"}});
    assert_eq!(repondre(&projet, &question, entiere.clone()).0, 200);
    relais.decision(1);
    refus(
        &question,
        entiere,
        "cette question n'attend plus de réponse",
    );

    relais.appeler(2, "Bash", json!({"command": "ls"}));
    let question = attendre_questions(&projet, 1).remove(0);
    let message = "choisis « Autoriser » ou « Refuser »";
    refus(&question, json!({"message": "non"}), message);
    assert_eq!(questions(&projet).len(), 1, "toujours en attente");

    relais.appeler(3, "AskUserQuestion", json!({"questions": []}));
    let decision = relais.decision(3);
    assert_eq!(decision["behavior"], "deny");
    assert_eq!(
        decision["message"],
        "Question non transmise : question sans texte"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn REQ007_AC5_les_questions_d_une_session_terminee_disparaissent() {
    let projet = Projet::nouveau();
    let claude = lanceur(&projet, &[]);
    // Restée d'un Kabiri précédent : retirée au lancement, avec les réponses jamais lues.
    let mut ancien = Relais::lancer(&projet.dossier, KABIRI, &["mcp", "3"]);
    ancien.appeler(1, "Bash", json!({"command": "ls"}));
    attendre_questions(&projet, 1);
    drop(ancien);
    let reponse = projet.memoire("factory/suivis/.reponse-perdue.json");
    fs::write(&reponse, "{}").expect("réponse");
    let mut kabiri = projet.lancer(&[]);
    assert_eq!(questions(&projet), Vec::<Value>::new());
    assert!(!reponse.exists());

    let mut autre = Relais::lancer(&projet.dossier, KABIRI, &["mcp", "atelier"]);
    autre.appeler(1, "Bash", json!({"command": "ls"}));
    attendre_questions(&projet, 1);
    let session = demarrer(&claude, TICKET_7, false);
    let appel = Appel::session(&projet);
    let mut relais = Relais::de_la_session(&projet, &appel);
    relais.appeler(1, "Bash", json!({"command": "ls"}));
    attendre_questions(&projet, 2);
    appel.finir(REUSSIE);
    session.await.expect("session");
    let restantes = questions(&projet);
    assert_eq!(restantes.len(), 1);
    assert_eq!(restantes[0]["activite"], "atelier");

    // L'arrêt de Kabiri met fin à toutes les sessions.
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));
    assert_eq!(questions(&projet), Vec::<Value>::new());
}

const DEMANDE_LONGUE: &str = "je voudrais pouvoir exporter toutes les recettes dans un fichier CSV";

#[test]
fn REQ012_AC3_une_demande_sans_titre_en_recoit_un_de_claude_code() {
    let projet = Projet::nouveau();
    let titre = projet.cache.join("titre");
    fs::create_dir_all(&titre).expect("dossier");
    fs::write(titre.join("titre"), "exporter les recettes en CSV.\n").expect("titre");
    let _kabiri = projet.lancer_avec(&[
        ("FAUX_CLAUDE_TITRE", titre.to_str().unwrap()),
        ("CLAUDECODE", "1"),
    ]);
    reussie(projet.kanban(&["ajouter", DEMANDE_LONGUE], ""));
    attendre_que("titre", || !ticket(&projet, 1)["titre"].is_null());
    assert_eq!(ticket(&projet, 1)["titre"], "Exporter les recettes en CSV");
    assert_eq!(ticket(&projet, 1)["titre_auto"], true);
    let appel = Appel(titre.clone());
    assert_eq!(appel.option("--model"), "haiku");
    assert_eq!(appel.option("--tools"), "");
    assert_eq!(
        appel.lire("entree"),
        format!("<demande>\n{DEMANDE_LONGUE}\n</demande>")
    );
    assert_eq!(appel.variable("CLAUDECODE"), None);

    // En échec, le ticket garde sa demande, sans titre, et n'est pas réessayé aussitôt.
    fs::remove_file(titre.join("titre")).expect("titre");
    reussie(projet.kanban(&["ajouter", DEMANDE_LONGUE], ""));
    attendre_que("second appel", || appel.lire("appels").lines().count() == 2);
    // La demande suivante n'est titrée qu'une fois l'échec traité.
    reussie(projet.kanban(&["ajouter", &format!("{DEMANDE_LONGUE} aussi")], ""));
    attendre_que("troisième appel", || {
        appel.lire("appels").lines().count() == 3
    });
    assert_eq!(ticket(&projet, 2)["titre"], Value::Null);
    assert_eq!(ticket(&projet, 2)["texte"], DEMANDE_LONGUE);
}
