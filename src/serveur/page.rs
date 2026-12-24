//! La page et ce qu'elle lit de `.kabiri/` : une liste fixe de fichiers, jamais l'accès, le
//! certificat ni le jeton.

use std::sync::Arc;

use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;

use crate::memoire::Memoire;
use crate::rapports;

const HTML: &str = "text/html; charset=utf-8";
pub(super) const JS: &str = "text/javascript; charset=utf-8";
pub(super) const CSS: &str = "text/css; charset=utf-8";
const JSON: &str = "application/json";

/// Chemin, type et contenu d'un fichier inclus dans le programme.
pub(super) type Fichier = (&'static str, &'static str, &'static str);

const PAGE: [Fichier; 12] = [
    ("/", HTML, include_str!("../../page/index.html")),
    ("/app.js", JS, include_str!("../../page/app.js")),
    ("/avis.js", JS, include_str!("../../page/avis.js")),
    ("/donnees.js", JS, include_str!("../../page/donnees.js")),
    ("/format.js", JS, include_str!("../../page/format.js")),
    ("/commandes.js", JS, include_str!("../../page/commandes.js")),
    (
        "/vues/en-cours.js",
        JS,
        include_str!("../../page/vues/en-cours.js"),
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
        "/vues/versions.js",
        JS,
        include_str!("../../page/vues/versions.js"),
    ),
];

/// Les seuls fichiers de `.kabiri/factory/suivis/` donnés à la page.
const SUIVIS: [(&str, &str); 5] = [
    ("kanban.json", JSON),
    ("suivi.json", JSON),
    ("tests.js", JS),
    ("historique.js", JS),
    ("revues.json", JSON),
];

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

/// La page, le nom du projet et s'il a un produit, et les suivis : 204 pour un fichier absent.
pub(super) fn routes(memoire: Arc<Memoire>) -> Router {
    let projet = memoire.clone();
    let mut routes = statiques(&PAGE).route(
        "/donnees/projet.json",
        get(move || async move {
            let nom = projet.projet().file_name().unwrap_or_default();
            Json(json!({
                "nom": nom.to_string_lossy(),
                // Le plan de la factory nomme le produit dès sa construction.
                "produit": projet.chemin("factory/plan.md").is_file(),
            }))
        }),
    );
    for (nom, genre) in SUIVIS {
        let memoire = memoire.clone();
        routes = routes.route(
            &format!("/donnees/{nom}"),
            get(move || async move {
                // Un rapport écrit hors de Kabiri paraît à la lecture suivante.
                let publie = match nom {
                    "revues.json" => rapports::publier(&memoire),
                    _ => Ok(()),
                };
                match publie.and_then(|()| memoire.lire(&format!("factory/suivis/{nom}"))) {
                    Ok(Some(texte)) => ([(CONTENT_TYPE, genre)], texte).into_response(),
                    Ok(None) => StatusCode::NO_CONTENT.into_response(),
                    Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                }
            }),
        );
    }
    routes
}
