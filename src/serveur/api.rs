//! Les actions de la page sur les tickets, dont ceux des constats d'un rapport, et ses
//! réponses aux questions des sessions, et la levée d'une pause.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use crate::memoire::Memoire;
use crate::questions::{self, Reponse};
use crate::tickets::{self, Erreur, Saisie};

/// Au-delà, une requête de la page est refusée sans être lue.
const CORPS_MAX: usize = 64 * 1024;

#[derive(Deserialize)]
struct Action {
    #[serde(default)]
    action: String,
    id: Option<u64>,
    /// Le rapport dont prendre les constats.
    #[serde(default)]
    rapport: String,
    #[serde(flatten)]
    reponse: Reponse,
    #[serde(flatten)]
    saisie: Saisie,
}

/// `pause` : levée par l'action « continuer ».
pub(super) fn routes(memoire: Arc<Memoire>, pause: Arc<AtomicBool>) -> Router {
    Router::new()
        .route("/api/kanban", post(kanban))
        .layer(DefaultBodyLimit::max(CORPS_MAX))
        .with_state((memoire, pause))
}

/// Le ticket touché et le kanban à jour ; sinon `erreur`, avec 400 pour un refus.
async fn kanban(
    State((memoire, pause)): State<(Arc<Memoire>, Arc<AtomicBool>)>,
    corps: String,
) -> Response {
    // Attendre le verrou des tickets bloque : hors des fils qui servent les requêtes.
    let fait = tokio::task::spawn_blocking(move || agir(&memoire, &pause, &corps))
        .await
        .unwrap_or_else(|e| Err(Erreur::Panne(e.to_string())));
    match fait {
        Ok(reponse) => Json(reponse).into_response(),
        Err(erreur) => {
            let statut = match erreur {
                Erreur::Refus(_) => StatusCode::BAD_REQUEST,
                Erreur::Panne(_) => StatusCode::INTERNAL_SERVER_ERROR,
            };
            (statut, Json(json!({"erreur": erreur.to_string()}))).into_response()
        }
    }
}

fn agir(memoire: &Memoire, pause: &AtomicBool, corps: &str) -> Result<serde_json::Value, Erreur> {
    let demande: Action =
        serde_json::from_str(corps).map_err(|_| Erreur::refus("requête illisible"))?;
    if demande.action == "continuer" {
        if !pause.swap(false, Ordering::SeqCst) {
            return Err(Erreur::refus("le kanban n'est pas en pause"));
        }
        return Ok(json!({"ticket": null, "kanban": tickets::lire(memoire)?}));
    }
    tickets::modifier(memoire, |kanban| {
        if demande.action == "repondre" {
            let ticket = questions::repondre(memoire, kanban, &demande.reponse)?;
            return Ok(json!({"ticket": ticket, "kanban": kanban}));
        }
        let projet = memoire.projet();
        let id = demande.id.unwrap_or_default();
        let id = match demande.action.as_str() {
            "creer" => kanban.creer(&demande.saisie, projet)?,
            "constats" => kanban.creer_les_graves(&demande.rapport, projet)?,
            "modifier" => kanban.modifier(id, &demande.saisie, projet)?,
            "deplacer" => kanban.deplacer(id, &demande.saisie)?,
            "supprimer" => kanban.supprimer(id)?,
            _ => return Err(Erreur::refus("action inconnue")),
        };
        Ok(json!({"ticket": id, "kanban": kanban}))
    })
}
