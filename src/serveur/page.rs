//! La page et ce qu'elle lit de `.kabiri/` : une liste fixe de fichiers et les images des
//! maquettes, jamais l'accès, le certificat ni le jeton.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path as Chemin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::http::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};

use crate::memoire::{self, Memoire};
use crate::traitement::hors_des_requetes;
use crate::{copie, import, rapports, tickets};

const HTML: &str = "text/html; charset=utf-8";
pub(super) const JS: &str = "text/javascript; charset=utf-8";
pub(super) const CSS: &str = "text/css; charset=utf-8";
const JSON: &str = "application/json";

/// Chemin, type et contenu d'un fichier inclus dans le programme.
pub(super) type Fichier = (&'static str, &'static str, &'static str);

/// La page, servie à `/` avec la version du programme.
const ACCUEIL: &str = include_str!("../../page/index.html");

const PAGE: [Fichier; 27] = [
    ("/app.js", JS, include_str!("../../page/app.js")),
    ("/avis.js", JS, include_str!("../../page/avis.js")),
    ("/toasts.js", JS, include_str!("../../page/toasts.js")),
    ("/son.js", JS, include_str!("../../page/son.js")),
    ("/donnees.js", JS, include_str!("../../page/donnees.js")),
    (
        "/notifications.js",
        JS,
        include_str!("../../page/notifications.js"),
    ),
    ("/commandes.js", JS, include_str!("../../page/commandes.js")),
    (
        "/dependances.js",
        JS,
        include_str!("../../page/dependances.js"),
    ),
    ("/modeles.js", JS, include_str!("../../page/modeles.js")),
    (
        "/vues/modele.js",
        JS,
        include_str!("../../page/vues/modele.js"),
    ),
    (
        "/vues/journal.js",
        JS,
        include_str!("../../page/vues/journal.js"),
    ),
    (
        "/vues/guide.js",
        JS,
        include_str!("../../page/vues/guide.js"),
    ),
    (
        "/vues/configuration.js",
        JS,
        include_str!("../../page/vues/configuration.js"),
    ),
    (
        "/vues/atelier.js",
        JS,
        include_str!("../../page/vues/atelier.js"),
    ),
    (
        "/vues/discussion.js",
        JS,
        include_str!("../../page/vues/discussion.js"),
    ),
    (
        "/vues/proposition.js",
        JS,
        include_str!("../../page/vues/proposition.js"),
    ),
    (
        "/vues/en-cours.js",
        JS,
        include_str!("../../page/vues/en-cours.js"),
    ),
    (
        "/vues/prise-en-charge.js",
        JS,
        include_str!("../../page/vues/prise-en-charge.js"),
    ),
    (
        "/vues/tests.js",
        JS,
        include_str!("../../page/vues/tests.js"),
    ),
    (
        "/vues/import.js",
        JS,
        include_str!("../../page/vues/import.js"),
    ),
    (
        "/vues/analyse.js",
        JS,
        include_str!("../../page/vues/analyse.js"),
    ),
    (
        "/vues/kanban.js",
        JS,
        include_str!("../../page/vues/kanban.js"),
    ),
    (
        "/vues/ticket.js",
        JS,
        include_str!("../../page/vues/ticket.js"),
    ),
    (
        "/vues/revues.js",
        JS,
        include_str!("../../page/vues/revues.js"),
    ),
    (
        "/vues/statistiques.js",
        JS,
        include_str!("../../page/vues/statistiques.js"),
    ),
    (
        "/vues/question.js",
        JS,
        include_str!("../../page/vues/question.js"),
    ),
    (
        "/vues/versions.js",
        JS,
        include_str!("../../page/vues/versions.js"),
    ),
];

/// L'icône des notifications du navigateur et les captures du guide.
const INCLUSES: [(&str, &[u8]); 5] = [
    (
        "/notification.png",
        include_bytes!("../../page/notification.png"),
    ),
    (
        "/captures/atelier.png",
        include_bytes!("../../docs/captures/atelier.png"),
    ),
    (
        "/captures/kanban.png",
        include_bytes!("../../docs/captures/kanban.png"),
    ),
    (
        "/captures/question.png",
        include_bytes!("../../docs/captures/question.png"),
    ),
    (
        "/captures/statistiques.png",
        include_bytes!("../../docs/captures/statistiques.png"),
    ),
];

/// Les seuls fichiers de `.kabiri/factory/suivis/` donnés à la page.
pub(super) const SUIVIS: [(&str, &str); 5] = [
    ("kanban.json", JSON),
    ("suivi.json", JSON),
    ("tests.js", JS),
    ("historique.js", JS),
    ("revues.json", JSON),
];

/// Les suivis que le développement d'un ticket écrit dans sa copie ; les autres sont toujours lus
/// du projet.
pub(super) const DE_LA_COPIE: [&str; 2] = ["suivi.json", "tests.js"];

/// Les seuls fichiers des maquettes donnés à la page : des images, par leur extension.
const IMAGES: [(&str, &str); 4] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("webp", "image/webp"),
];

/// L'image `chemin` des maquettes et son type ; rien qui en sorte, même au bout d'un lien.
fn maquette(projet: &Chemin, chemin: &str) -> Option<(&'static str, Vec<u8>)> {
    // Seul le projet est résolu : un dossier de maquettes qui serait un lien ne sert rien.
    let dossier = projet
        .canonicalize()
        .ok()?
        .join(memoire::DOSSIER)
        .join("factory/maquettes");
    let fichier = dossier.join(chemin).canonicalize().ok()?;
    if !fichier.starts_with(&dossier) || !fichier.is_file() {
        return None;
    }
    let extension = fichier.extension()?.to_str()?;
    let (_, genre) = IMAGES.iter().find(|(connue, _)| *connue == extension)?;
    Some((genre, fs::read(&fichier).ok()?))
}

/// Sert chacun de ces fichiers à son chemin.
pub(super) fn statiques(fichiers: &[Fichier]) -> Router {
    fichiers
        .iter()
        .fold(Router::new(), |routes, &(chemin, genre, contenu)| {
            routes.route(
                chemin,
                get(move || async move { ([(CONTENT_TYPE, genre)], contenu) }),
            )
        })
}

/// Le nom du projet, s'il a un produit, et l'import proposé ; `remis` : après « Pas maintenant ».
pub(super) fn projet(memoire: &Memoire, remis: bool) -> Value {
    let nom = memoire.projet().file_name().unwrap_or_default();
    let import = import::proposition(memoire).map(|proposition| {
        let mut import = json!(proposition);
        import["remis"] = json!(remis);
        import
    });
    json!({
        "nom": nom.to_string_lossy(),
        "produit": memoire.a_un_produit(),
        "import": import,
        "copies": copie::dossiers(memoire),
    })
}

/// Le suivi de chaque ticket de « Développement », lu dans sa mémoire, et le ticket dont il attend
/// la fin des tests.
fn suivis(memoire: &Memoire) -> Result<Value, tickets::Erreur> {
    let lus = copie::en_developpement(memoire)?;
    let suivis = lus.iter().map(|(id, sienne)| {
        let suivi = sienne.lire(&format!("{}/suivi.json", tickets::DOSSIER));
        let suivi = suivi.ok().flatten();
        let suivi = suivi.and_then(|texte| serde_json::from_str::<Value>(&texte).ok());
        let autre = lus
            .iter()
            .map(|(autre, _)| autre)
            .find(|&autre| autre != id);
        let attend_tests = autre.filter(|_| copie::attend_son_tour(sienne));
        let vue = json!({"suivi": suivi, "attend_tests": attend_tests});
        (id.to_string(), vue)
    });
    Ok(Value::Object(suivis.collect()))
}

/// L'image demandée pour le ticket `ticket` : celles de sa mémoire s'il est en développement,
/// sinon celles du projet. Le numéro n'est que cherché parmi les tickets.
fn memoire_des_maquettes(principale: &Memoire, ticket: Option<&str>) -> Memoire {
    let demande = ticket.and_then(|ticket| ticket.parse::<u64>().ok());
    let lus = demande.and_then(|demande| {
        let lus = copie::en_developpement(principale).ok()?;
        lus.into_iter().find(|(id, _)| *id == demande)
    });
    lus.map_or_else(|| Memoire::de(principale.projet()), |(_, sienne)| sienne)
}

/// Met `revues.json` à jour ; rien n'est écrit dans ce que l'import va remplacer.
pub(super) fn publier_les_rapports(memoire: &Memoire) -> io::Result<()> {
    if import::possible(memoire) {
        return Ok(());
    }
    rapports::publier(memoire)
}

/// La page, le projet, et les suivis : 204 pour un fichier absent.
pub(super) fn routes(memoire: Arc<Memoire>, remis: Arc<AtomicBool>) -> Router {
    let lue = memoire.clone();
    let accueil = ACCUEIL.replace("{{version}}", env!("CARGO_PKG_VERSION"));
    let mut routes = statiques(&PAGE)
        .route(
            "/",
            get(move || async move { ([(CONTENT_TYPE, HTML)], accueil) }),
        )
        .route(
            "/donnees/projet.json",
            get(move || async move { Json(projet(&lue, remis.load(Ordering::Relaxed))) }),
        );
    for (chemin, image) in INCLUSES {
        routes = routes.route(
            chemin,
            get(move || async move { ([(CONTENT_TYPE, "image/png")], image) }),
        );
    }
    let projet = memoire.clone();
    routes =
        routes.route(
            "/donnees/maquettes/{*chemin}",
            get(
                move |Path(chemin): Path<String>,
                      Query(demande): Query<HashMap<String, String>>| async move {
                    let ticket = demande.get("ticket").map(String::as_str);
                    match maquette(memoire_des_maquettes(&projet, ticket).projet(), &chemin) {
                        // Ouverte seule, elle ne peut rien faire sur Kabiri.
                        Some((genre, image)) => (
                            [(CONTENT_TYPE, genre), (CONTENT_SECURITY_POLICY, "sandbox")],
                            image,
                        )
                            .into_response(),
                        None => StatusCode::NOT_FOUND.into_response(),
                    }
                },
            ),
        );
    let principale = memoire.clone();
    routes = routes.route(
        "/donnees/suivis.json",
        get(move || async move {
            match hors_des_requetes(move || suivis(&principale)).await {
                Ok(suivis) => Json(suivis).into_response(),
                Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            }
        }),
    );
    for (nom, genre) in SUIVIS {
        let memoire = memoire.clone();
        routes = routes.route(
            &format!("/donnees/{nom}"),
            get(move || async move {
                // Un rapport écrit hors de Kabiri paraît à la lecture suivante.
                let publie = match nom {
                    "revues.json" => publier_les_rapports(&memoire),
                    // Un JSON qui n'est pas un kanban ne remplace pas les derniers tickets connus.
                    "kanban.json" => tickets::lire(&memoire)
                        .map(drop)
                        .map_err(|e| io::Error::other(e.to_string())),
                    _ => Ok(()),
                };
                let developpement = DE_LA_COPIE
                    .contains(&nom)
                    .then(|| copie::memoire_lue(&memoire));
                let lue = developpement.as_ref().unwrap_or(&memoire);
                let texte = publie.and_then(|()| lue.lire(&format!("factory/suivis/{nom}")));
                donner(texte, genre)
            }),
        );
    }
    // `suivi.json` du projet, où chaque fin est reportée : avec un autre ticket en développement,
    // `/donnees/suivi.json` sert la copie de celui-ci.
    let principale = memoire.clone();
    routes.route(
        "/donnees/suivi-projet.json",
        get(move || async move { donner(principale.lire("factory/suivis/suivi.json"), JSON) }),
    )
}

/// Un fichier de la mémoire tel quel : 204 s'il est absent.
fn donner(texte: io::Result<Option<String>>, genre: &'static str) -> Response {
    match texte {
        Ok(Some(texte)) => ([(CONTENT_TYPE, genre)], texte).into_response(),
        Ok(None) => StatusCode::NO_CONTENT.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
