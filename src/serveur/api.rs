//! Les actions de la page sur les tickets, dont ceux des constats d'un rapport, ses réponses aux
//! questions des sessions, la levée d'une pause et « Terminer » ; l'état du traitement qu'elle lit.

use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use crate::memoire::Memoire;
use crate::questions::{self, Reponse};
use crate::tickets::{self, Erreur, Saisie};
use crate::traitement::{Etat, hors_des_requetes};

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

pub(super) fn routes(memoire: Arc<Memoire>, etat: Arc<Etat>) -> Router {
    Router::new()
        .route("/api/kanban", post(kanban))
        .route("/donnees/traitement.json", get(traitement))
        .layer(DefaultBodyLimit::max(CORPS_MAX))
        .with_state((memoire, etat))
}

/// La pause et ce qui retient les tickets.
async fn traitement(State((memoire, etat)): State<(Arc<Memoire>, Arc<Etat>)>) -> Response {
    repondre(hors_des_requetes(move || etat.vue(&memoire)).await)
}

/// Le ticket touché et le kanban à jour.
async fn kanban(
    State((memoire, etat)): State<(Arc<Memoire>, Arc<Etat>)>,
    corps: String,
) -> Response {
    // Attendre le verrou des tickets bloque.
    repondre(hors_des_requetes(move || agir(&memoire, &etat, &corps)).await)
}

/// Sinon `erreur`, avec 400 pour un refus.
fn repondre(fait: Result<serde_json::Value, Erreur>) -> Response {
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

fn agir(memoire: &Memoire, etat: &Etat, corps: &str) -> Result<serde_json::Value, Erreur> {
    let demande: Action =
        serde_json::from_str(corps).map_err(|_| Erreur::refus("requête illisible"))?;
    let traitement = match demande.action.as_str() {
        "continuer" => Some(etat.continuer()),
        "terminer" => Some(etat.terminer(memoire)),
        _ => None,
    };
    if let Some(fait) = traitement {
        fait?;
        let kanban = tickets::lire(memoire)?;
        return Ok(json!({"ticket": null, "kanban": kanban, "traitement": etat.vue(memoire)?}));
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
