//! La configuration des MCP du projet : la liste lue de Claude Code et les choix gardés.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::thread;

use serde_json::{Value, json};

use commun::{
    Appel, MCP_ILLISIBLE, Projet, attendre_que, donnees, ecrire, exiger_la_connexion, poster,
    poster_gros, refuser_sans_type, vit,
};

const FICHIER: &str = ".kabiri/mcp.json";

/// La liste, ses MCP rangés par nom : leur ordre est laissé à la page.
fn liste(projet: &Projet) -> Value {
    let mut liste = donnees(projet, "mcp");
    if let Some(mcp) = liste.get_mut("mcp").and_then(Value::as_array_mut) {
        mcp.sort_by(|a, b| a["nom"].as_str().cmp(&b["nom"].as_str()));
    }
    liste
}

fn choisir(projet: &Projet, corps: &str) -> (u16, Value) {
    poster(projet, "/api/mcp", corps)
}

fn choix(nom: &str, sessions: bool, agents: bool, discussion: bool) -> Value {
    json!({"nom": nom, "sessions": sessions, "agents": agents, "discussion": discussion})
}

/// Le choix, accepté et rendu tel qu'enregistré.
fn accepte(projet: &Projet, nom: &str, sessions: bool, agents: bool, discussion: bool) {
    let voulu = choix(nom, sessions, agents, discussion);
    assert_eq!(choisir(projet, &voulu.to_string()), (200, voulu));
}

/// Une ligne de la liste lue ; sans `etat`, le MCP n'en a pas.
fn ligne<'a>(
    nom: &str,
    etat: impl Into<Option<&'a str>>,
    sessions: bool,
    agents: bool,
    discussion: bool,
) -> Value {
    let mut ligne = choix(nom, sessions, agents, discussion);
    ligne["etat"] = json!(etat.into());
    ligne
}

/// Les MCP que le dernier appel de la liste refuse, par ses réglages.
fn refuses(faux: &Path) -> Value {
    Appel(faux.to_path_buf()).reglages()["deniedMcpServers"].clone()
}

fn denies(noms: &[&str]) -> Value {
    noms.iter().map(|nom| json!({"serverName": nom})).collect()
}

fn enregistre(projet: &Projet) -> Value {
    let texte = fs::read_to_string(projet.dossier.join(FICHIER)).expect("mcp.json");
    serde_json::from_str(&texte).expect("JSON")
}

#[test]
fn REQ046_AC1_AC2_AC5_AC6_AC7_AC9_AC21_AC24_AC25_REQ047_AC1_REQ073_AC1_AC2_AC8_la_liste_et_les_choix()
 {
    let projet = Projet::nouveau();
    let faux = projet.memoire("faux-mcp");
    fs::create_dir_all(&faux).expect("faux claude");
    let kabiri = projet.lancer_avec(&[("KABIRI_DELAI_MCP", "1000")]);

    // Une liste vide est annoncée comme telle.
    assert_eq!(liste(&projet), json!({"etat": "lu", "mcp": []}));

    // Toutes les origines, avec leur état, sans le MCP de Kabiri ni rien d'autre que nom et état.
    let serveurs = json!([
        {"name": "notion", "status": "needs-auth", "source": "user", "url": "https://adresse-cachee"},
        {"name": "context7", "status": "connected", "source": "project",
         "command": "commande-cachee", "args": ["jeton-secret"], "env": {"CLE": "jeton-secret"}},
        {"name": "plugin:outils:base", "status": "failed", "source": "plugin"},
        {"name": "claude.ai Claude Docs", "status": "pending", "source": "claudeai"},
        {"name": "kabiri", "status": "connected"},
    ]);
    fs::write(faux.join("liste"), serveurs.to_string()).expect("liste");
    // `discute` : notion, coché en discussion ; `disparu` : désactivé, absent de Claude Code.
    // Désactivé, un MCP n'a pas d'état.
    let attendue = |notion: bool, context7: bool, discute: bool, disparu: bool| {
        let mut mcp = vec![
            ligne("claude.ai Claude Docs", "pending", true, false, false),
            ligne("context7", "connected", true, context7, false),
        ];
        if disparu {
            mcp.push(ligne("disparu", None, false, false, false));
        }
        let etat = notion.then_some("needs-auth");
        mcp.push(ligne("notion", etat, notion, false, discute));
        mcp.push(ligne("plugin:outils:base", "failed", true, false, false));
        json!({"etat": "lu", "mcp": mcp})
    };
    assert_eq!(liste(&projet), attendue(true, false, false, false));
    // Lue dans le projet, avec ses réglages et ses MCP, sans session de travail.
    let appel = Appel(faux.clone());
    assert_eq!(
        appel.arguments(),
        [
            "-p",
            "/usage",
            "--output-format",
            "stream-json",
            "--verbose",
            "--no-session-persistence",
        ]
    );
    let reel = projet.dossier.canonicalize().expect("chemin réel");
    assert_eq!(appel.lire("courant").trim(), reel.to_str().expect("chemin"));
    assert!(!projet.memoire("session").exists());

    // Désactivé, donné aux agents : le MCP désactivé reste dans la liste, et se réactive.
    accepte(&projet, "notion", false, false, false);
    accepte(&projet, "context7", true, true, false);
    assert_eq!(liste(&projet), attendue(false, true, false, false));
    // La lecture ne démarre pas le MCP désactivé : elle le refuse.
    assert_eq!(
        appel.option("--settings"),
        json!({"deniedMcpServers": denies(&["notion"])}).to_string()
    );
    // Désactivé dans les sessions, il se coche en discussion, sans rien changer d'autre.
    accepte(&projet, "notion", false, false, true);
    assert_eq!(liste(&projet), attendue(false, true, true, false));
    // Réactivé, il retrouve son état à la lecture suivante, qui ne refuse plus rien.
    accepte(&projet, "notion", true, false, true);
    assert_eq!(liste(&projet), attendue(true, true, true, false));
    assert!(!appel.arguments().contains(&"--settings".into()));
    accepte(&projet, "notion", false, false, true);
    // Le choix d'un MCP absent de la liste est gardé.
    accepte(&projet, "disparu", false, false, false);
    let gardes = json!({
        "desactives": ["disparu", "notion"],
        "agents": ["context7"],
        "discussion": ["notion"],
    });
    assert_eq!(enregistre(&projet), gardes);
    let droits = fs::metadata(projet.dossier.join(FICHIER)).expect("droits");
    assert_eq!(droits.permissions().mode() & 0o777, 0o600);

    // Choix invalides : un message, rien d'enregistré.
    let invalides = [
        (
            choix("", false, false, false).to_string(),
            "nom de MCP invalide",
        ),
        (
            choix("a\nb", false, false, false).to_string(),
            "nom de MCP invalide",
        ),
        (
            choix("kabiri", false, false, false).to_string(),
            "ce MCP est réservé à Kabiri",
        ),
        (
            choix("context7", false, true, false).to_string(),
            "un MCP désactivé dans les sessions ne peut pas être donné aux agents",
        ),
        (
            r#"{"nom": "context7", "sessions": false}"#.to_string(),
            "requête illisible",
        ),
        (
            r#"{"nom": "context7", "sessions": "non", "agents": false}"#.to_string(),
            "requête illisible",
        ),
        (
            r#"["context7", false, false, false]"#.to_string(),
            "requête illisible",
        ),
        (
            r#"{"nom": "context7", "sessions": true, "agents": false}"#.to_string(),
            "requête illisible",
        ),
        ("context7".to_string(), "requête illisible"),
    ];
    for (corps, message) in invalides {
        assert_eq!(
            choisir(&projet, &corps),
            (400, json!({"erreur": message})),
            "{corps}"
        );
    }
    // Un choix valable sans le type JSON n'est pas lu ; au-delà de 64 Ko, le corps n'est pas reçu.
    let valable = choix("context7", false, false, false).to_string();
    refuser_sans_type(&projet, "/api/mcp", &valable);
    let gros = choix(&"n".repeat(64 * 1024), false, false, false);
    let recu = poster_gros(&projet, "/api/mcp", &gros.to_string());
    assert_eq!(recu.statut, 413);
    assert_eq!(enregistre(&projet), gardes);

    // Échec puis délai dépassé : la cause, rien de ce que Claude Code a écrit, les choix restent ;
    // la demande suivante réessaie.
    fs::write(faux.join("erreur"), "").expect("erreur");
    assert_eq!(
        liste(&projet),
        json!({"etat": "echec", "cause": "Claude Code a rendu une erreur"})
    );
    fs::remove_file(faux.join("erreur")).expect("erreur");
    fs::write(faux.join("attendre"), "").expect("attendre");
    assert_eq!(
        liste(&projet),
        json!({"etat": "echec", "cause": "Claude Code n'a pas répondu à temps"})
    );
    let processus = Appel(faux.clone()).processus();
    attendre_que("claude arrêté", || !processus.iter().any(|p| vit(p)));
    fs::remove_file(faux.join("attendre")).expect("attendre");
    assert_eq!(enregistre(&projet), gardes);
    assert_eq!(liste(&projet), attendue(false, true, true, true));
    assert_eq!(refuses(&faux), denies(&["disparu", "notion"]));

    // Fichier illisible : dit sans lancer Claude Code, tout choix refusé, fichier intact.
    ecrire(&projet, FICHIER, "{abîmé");
    let appels = Appel(faux.clone()).lire("appels");
    assert_eq!(
        liste(&projet),
        json!({"etat": "illisible", "cause": MCP_ILLISIBLE})
    );
    assert_eq!(Appel(faux.clone()).lire("appels"), appels);
    assert_eq!(
        choisir(&projet, &choix("notion", true, false, true).to_string()),
        (400, json!({"erreur": MCP_ILLISIBLE}))
    );
    let abime = fs::read_to_string(projet.dossier.join(FICHIER)).expect("mcp.json");
    assert_eq!(abime, "{abîmé");
    ecrire(&projet, FICHIER, &gardes.to_string());

    // Les choix restent après un redémarrage.
    drop(kabiri);
    let _kabiri = projet.lancer(&[]);
    assert_eq!(liste(&projet), attendue(false, true, true, true));

    // Avec un mot de passe, il faut être connecté pour lire comme pour changer.
    let voulu = choix("notion", true, false, true).to_string();
    let lus = "/donnees/mcp.json";
    exiger_la_connexion(&projet, lus, "/api/mcp", &voulu, "context7", || {
        assert_eq!(enregistre(&projet), gardes);
    });
    assert_eq!(
        enregistre(&projet),
        json!({"desactives": ["disparu"], "agents": ["context7"], "discussion": ["notion"]})
    );
}

#[test]
fn REQ046_AC5_AC24_un_choix_fait_pendant_la_lecture_garde_le_mcp_sans_etat() {
    let projet = Projet::nouveau();
    let faux = projet.memoire("faux-mcp");
    fs::create_dir_all(&faux).expect("faux claude");
    let serveurs = ["notion", "context7"].map(|nom| json!({"name": nom, "status": "connected"}));
    fs::write(faux.join("liste"), json!(serveurs).to_string()).expect("liste");
    fs::write(faux.join("attendre"), "").expect("attendre");
    let _kabiri = projet.lancer(&[]);
    accepte(&projet, "notion", false, false, false);

    // Pendant la lecture, notion, refusé à son lancement, est réactivé, et context7 désactivé.
    let lue = thread::scope(|portee| {
        let lecture = portee.spawn(|| liste(&projet));
        let appel = Appel::attendre(faux.clone());
        accepte(&projet, "notion", true, false, false);
        accepte(&projet, "context7", false, false, false);
        appel.finir("");
        lecture.join().expect("lecture")
    });
    let attendue = json!({"etat": "lu", "mcp": [
        ligne("context7", None, false, false, false),
        ligne("notion", None, true, false, false),
    ]});
    assert_eq!(lue, attendue);
}
