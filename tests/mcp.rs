//! La configuration des MCP du projet : la liste lue de Claude Code et les choix gardés.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::os::unix::fs::PermissionsExt;

use serde_json::{Value, json};

use commun::{
    Appel, Projet, attendre_que, changer_le_reseau, connecter, donnees, ecrire, origine, poster,
    vit,
};

const FICHIER: &str = ".kabiri/mcp.json";
const ILLISIBLE: &str = "Le fichier .kabiri/mcp.json est illisible. Corrige-le ou supprime-le : sans lui, tous les MCP sont actifs dans les sessions et aucun n'est donné aux agents.";

fn liste(projet: &Projet) -> Value {
    donnees(projet, "mcp")
}

fn choisir(projet: &Projet, corps: &str) -> (u16, Value) {
    poster(projet, "/api/mcp", corps)
}

fn choix(nom: &str, sessions: bool, agents: bool) -> Value {
    json!({"nom": nom, "sessions": sessions, "agents": agents})
}

/// Le choix, accepté et rendu tel qu'enregistré.
fn accepte(projet: &Projet, nom: &str, sessions: bool, agents: bool) {
    let voulu = choix(nom, sessions, agents);
    assert_eq!(choisir(projet, &voulu.to_string()), (200, voulu));
}

fn ligne(nom: &str, etat: &str, sessions: bool, agents: bool) -> Value {
    json!({"nom": nom, "etat": etat, "sessions": sessions, "agents": agents})
}

fn enregistre(projet: &Projet) -> Value {
    let texte = fs::read_to_string(projet.dossier.join(FICHIER)).expect("mcp.json");
    serde_json::from_str(&texte).expect("JSON")
}

#[test]
fn REQ046_AC1_AC2_AC5_AC6_AC7_AC9_AC21_REQ047_AC1_la_liste_et_les_choix() {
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
    let attendue = |notion: bool, context7: bool| {
        json!({"etat": "lu", "mcp": [
            ligne("notion", "needs-auth", notion, false),
            ligne("context7", "connected", true, context7),
            ligne("plugin:outils:base", "failed", true, false),
            ligne("claude.ai Claude Docs", "pending", true, false),
        ]})
    };
    assert_eq!(liste(&projet), attendue(true, false));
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
    accepte(&projet, "notion", false, false);
    accepte(&projet, "context7", true, true);
    assert_eq!(liste(&projet), attendue(false, true));
    accepte(&projet, "notion", true, false);
    assert_eq!(liste(&projet), attendue(true, true));
    accepte(&projet, "notion", false, false);
    // Le choix d'un MCP absent de la liste est gardé.
    accepte(&projet, "disparu", false, false);
    let gardes = json!({"desactives": ["disparu", "notion"], "agents": ["context7"]});
    assert_eq!(enregistre(&projet), gardes);
    let droits = fs::metadata(projet.dossier.join(FICHIER)).expect("droits");
    assert_eq!(droits.permissions().mode() & 0o777, 0o600);

    // Choix invalides : un message, rien d'enregistré.
    let invalides = [
        (choix("", false, false).to_string(), "nom de MCP invalide"),
        (
            choix("a\nb", false, false).to_string(),
            "nom de MCP invalide",
        ),
        (
            choix("kabiri", false, false).to_string(),
            "ce MCP est réservé à Kabiri",
        ),
        (
            choix("context7", false, true).to_string(),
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
            r#"["context7", false, false]"#.to_string(),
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
    assert_eq!(liste(&projet), attendue(false, true));

    // Fichier illisible : dit sans lancer Claude Code, tout choix refusé, fichier intact.
    ecrire(&projet, FICHIER, "{abîmé");
    let appels = Appel(faux.clone()).lire("appels");
    assert_eq!(
        liste(&projet),
        json!({"etat": "illisible", "cause": ILLISIBLE})
    );
    assert_eq!(Appel(faux.clone()).lire("appels"), appels);
    assert_eq!(
        choisir(&projet, &choix("notion", true, false).to_string()),
        (400, json!({"erreur": ILLISIBLE}))
    );
    let abime = fs::read_to_string(projet.dossier.join(FICHIER)).expect("mcp.json");
    assert_eq!(abime, "{abîmé");
    ecrire(&projet, FICHIER, &gardes.to_string());

    // Les choix restent après un redémarrage.
    drop(kabiri);
    let _kabiri = projet.lancer(&[]);
    assert_eq!(liste(&projet), attendue(false, true));

    // Avec un mot de passe, il faut être connecté pour lire comme pour changer.
    changer_le_reseau(&projet, "courgette farcie");
    let origine = origine(&projet);
    let voulu = choix("notion", true, false).to_string();
    let envoi = ["-H", origine.as_str(), "--data-raw", voulu.as_str()];
    let lecture = projet.requete("localhost", "/donnees/mcp.json", &[]);
    assert_eq!(lecture.statut, 401);
    assert!(!lecture.corps.contains("context7"), "{}", lecture.corps);
    assert_eq!(projet.requete("localhost", "/api/mcp", &envoi).statut, 401);
    assert_eq!(enregistre(&projet), gardes);
    let cookie = format!("Cookie: {}", connecter(&projet, "courgette farcie"));
    let connecte = projet.requete("localhost", "/donnees/mcp.json", &["-H", &cookie]);
    assert_eq!(connecte.statut, 200);
    let envoi = [envoi.as_slice(), &["-H", &cookie]].concat();
    assert_eq!(projet.requete("localhost", "/api/mcp", &envoi).statut, 200);
    assert_eq!(
        enregistre(&projet),
        json!({"desactives": ["disparu"], "agents": ["context7"]})
    );
}
