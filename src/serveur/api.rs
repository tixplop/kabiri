//! Les actions de la page sur les tickets, dont ceux des constats d'un rapport et d'une
//! évolution, ses réponses aux questions des sessions, la levée d'une pause, « Terminer » et
//! l'arrêt d'un ticket en cours ;
//! l'import d'un projet simple-factory ; commencer, arrêter et reprendre l'atelier ; construire ;
//! lancer ou reprendre la prise en charge ;
//! l'état du traitement, de l'atelier et du budget qu'elle lit, et le journal d'un ticket en cours ;
//! l'analyse d'un ticket, son journal et son arrêt ;
//! la liste des MCP du projet et les choix faits pour chacun ; les modèles de tickets.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use super::{oublier_les_questions, page};
use crate::activites::Activites;
use crate::analyse;
use crate::budget::Budget;
use crate::claude::Claude;
use crate::copie;
use crate::discussion::{self, Discussion};
use crate::import;
use crate::journal;
use crate::mcp::{self, Objet};
use crate::memoire::{self, Memoire};
use crate::modeles;
use crate::proposition::Demande;
use crate::questions::{self, Reponse};
use crate::reglages;
use crate::tickets::{self, Erreur, REQUETE_ILLISIBLE, Saisie};
use crate::traitement::{Etat, hors_des_requetes};

/// Au-delà, une requête de la page est refusée sans être lue.
const CORPS_MAX: usize = 64 * 1024;
/// Pour la seule discussion : dix textes retouchés à la longueur maximale dépassent `CORPS_MAX`.
const CORPS_MAX_DE_LA_DISCUSSION: usize = 256 * 1024;

#[derive(Deserialize)]
struct Action {
    #[serde(default)]
    action: String,
    id: Option<u64>,
    /// Le rapport dont prendre les constats.
    #[serde(default)]
    rapport: String,
    /// L'idée d'un atelier.
    #[serde(default)]
    idee: String,
    #[serde(flatten)]
    reponse: Reponse,
    #[serde(flatten)]
    saisie: Saisie,
}

/// La mémoire, l'état du traitement, « Pas maintenant » répondu à l'import, et les activités.
type Contexte = (Arc<Memoire>, Arc<Etat>, Arc<AtomicBool>, Arc<Activites>);

pub(super) fn routes(
    memoire: Arc<Memoire>,
    etat: Arc<Etat>,
    remis: Arc<AtomicBool>,
    activites: Arc<Activites>,
    budget: Arc<Budget>,
    claude: Arc<Claude>,
    fil: Arc<Discussion>,
) -> Router {
    let discussion = Router::new()
        .route("/donnees/discussion.json", get(lire_la_discussion))
        .route("/donnees/discussions.json", get(lister_les_discussions))
        .route("/api/discussion", post(discuter))
        .layer(DefaultBodyLimit::max(CORPS_MAX_DE_LA_DISCUSSION))
        .with_state((memoire.clone(), fil));
    let configuration = Router::new()
        .route("/donnees/mcp.json", get(lire_les_mcp))
        .route("/api/mcp", post(choisir_un_mcp))
        .layer(DefaultBodyLimit::max(CORPS_MAX))
        .with_state((memoire.clone(), claude));
    let de_la_memoire = Router::new()
        .route("/donnees/modeles.json", get(lire_les_modeles))
        .route("/api/modeles", post(enregistrer_un_modele))
        .route("/api/modeles/supprimer", post(supprimer_un_modele))
        .route("/donnees/reglages.json", get(lire_les_reglages))
        .route("/api/reglages", post(enregistrer_les_reglages))
        .layer(DefaultBodyLimit::max(CORPS_MAX))
        .with_state(memoire.clone());
    let lecture = Router::new()
        .route("/donnees/budget.json", get(budget_restant))
        .with_state(budget);
    Router::new()
        .route("/api/kanban", post(kanban))
        .route("/donnees/traitement.json", get(traitement))
        .route("/donnees/atelier.json", get(atelier))
        .route("/donnees/journal.json", get(lire_le_journal))
        .route("/donnees/analyse.json", get(lire_l_analyse))
        .layer(DefaultBodyLimit::max(CORPS_MAX))
        .with_state((memoire, etat, remis, activites))
        .merge(lecture)
        .merge(configuration)
        .merge(de_la_memoire)
        .merge(discussion)
}

/// Le fil de la discussion et la mémoire où il est.
type Fil = (Arc<Memoire>, Arc<Discussion>);

/// Ce que la page demande à la discussion.
#[derive(Deserialize)]
struct Echange {
    #[serde(default)]
    action: String,
    /// La discussion visée.
    #[serde(default)]
    discussion: String,
    #[serde(default)]
    texte: String,
    /// L'identifiant du message à renvoyer.
    #[serde(default)]
    message: String,
    /// L'identifiant de la proposition dont créer les tickets, et ses demandes retouchées.
    #[serde(default)]
    proposition: String,
    #[serde(default)]
    demandes: Vec<Demande>,
    #[serde(flatten)]
    reponse: Reponse,
}

async fn lister_les_discussions(State((_, fil)): State<Fil>) -> Response {
    repondre(hors_des_requetes(move || fil.liste()).await)
}

async fn lire_la_discussion(
    State((memoire, fil)): State<Fil>,
    Query(mut demande): Query<HashMap<String, String>>,
) -> Response {
    let demandee = demande.remove("id");
    let lue = hors_des_requetes(move || {
        let visee = demandee.filter(|id| discussion::enregistree(&memoire, id));
        visee.map(|id| fil.vue(&id)).transpose()
    });
    trouvee(lue.await, discussion::INTROUVABLE)
}

/// 404, avec ce qui manque.
fn introuvable(erreur: &str) -> Response {
    (StatusCode::NOT_FOUND, Json(json!({"erreur": erreur}))).into_response()
}

/// Comme `repondre` ; sans rien à rendre, 404 avec cette erreur.
fn trouvee(fait: Result<Option<serde_json::Value>, Erreur>, absent: &str) -> Response {
    match fait.transpose() {
        Some(fait) => repondre(fait),
        None => introuvable(absent),
    }
}

/// Fait l'action demandée et rend la même vue que la lecture.
async fn discuter(
    State((memoire, fil)): State<Fil>,
    corps: Result<Json<Echange>, JsonRejection>,
) -> Response {
    let demande = match lire_le_corps(corps) {
        Ok(demande) => demande,
        Err(refus) => return refus,
    };
    let visee = {
        let memoire = memoire.clone();
        let demandee = demande.discussion.clone();
        let envoi = demande.action == "envoyer";
        hors_des_requetes(move || match demandee.as_str() {
            discussion::NOUVELLE if envoi => memoire::alea()
                .map(Some)
                .map_err(|e| Erreur::Panne(e.to_string())),
            id => Ok(discussion::enregistree(&memoire, id).then(|| demandee.clone())),
        })
    };
    let id = match visee.await {
        Ok(Some(id)) => id,
        autre => return trouvee(autre.map(|_| None), discussion::INTROUVABLE),
    };
    // L'arrêt attend la fin de la session ; le reste bloque.
    let arret = match demande.action.as_str() {
        "arreter" => fil.arreter(&id).await,
        _ => Ok(()),
    };
    let fait = hors_des_requetes(move || {
        arret?;
        let mut deja = false;
        match demande.action.as_str() {
            "envoyer" => fil.envoyer(&id, &demande.texte)?,
            "renvoyer" => fil.renvoyer(&id, &demande.message)?,
            "repondre" => discussion::repondre(&memoire, &id, &demande.reponse)?,
            "arreter" => {}
            "creer" => {
                let proposition = &demande.proposition;
                deja = discussion::creer(&memoire, &id, proposition, demande.demandes)?;
            }
            _ => return Err(Erreur::refus("action inconnue")),
        }
        let mut vue = fil.vue(&id)?;
        if deja {
            vue["deja"] = json!(true);
        }
        Ok(vue)
    });
    repondre(fait.await)
}

/// Les MCP que Claude Code voit dans le projet, lus à chaque demande, avec les choix faits.
async fn lire_les_mcp(State((memoire, claude)): State<(Arc<Memoire>, Arc<Claude>)>) -> Response {
    Json(mcp::vue(&memoire, &claude).await).into_response()
}

/// Enregistre le choix d'un MCP et le rend.
async fn choisir_un_mcp(
    State((memoire, _)): State<(Arc<Memoire>, Arc<Claude>)>,
    corps: Result<Json<Objet<mcp::Ligne>>, JsonRejection>,
) -> Response {
    let ligne = match lire_le_corps(corps) {
        Ok(Objet(ligne)) => ligne,
        Err(refus) => return refus,
    };
    let fait = hors_des_requetes(move || mcp::choisir(&memoire, ligne)).await;
    repondre(fait.map(|ligne| json!(ligne)))
}

/// Les modèles de tickets du projet.
async fn lire_les_modeles(State(memoire): State<Arc<Memoire>>) -> Response {
    let lue = hors_des_requetes(move || Ok(modeles::vue(&memoire))).await;
    repondre(lue.map(|vue| json!(vue)))
}

/// Enregistre un modèle et rend les modèles.
async fn enregistrer_un_modele(
    State(memoire): State<Arc<Memoire>>,
    corps: Result<Json<Objet<modeles::Envoi>>, JsonRejection>,
) -> Response {
    let envoi = match lire_le_corps(corps) {
        Ok(Objet(envoi)) => envoi,
        Err(refus) => return refus,
    };
    let fait = hors_des_requetes(move || modeles::enregistrer(&memoire, envoi)).await;
    repondre(fait.map(|vue| json!(vue)))
}

/// Supprime un modèle et rend les modèles.
async fn supprimer_un_modele(
    State(memoire): State<Arc<Memoire>>,
    corps: Result<Json<Objet<modeles::Suppression>>, JsonRejection>,
) -> Response {
    let suppression = match lire_le_corps(corps) {
        Ok(Objet(suppression)) => suppression,
        Err(refus) => return refus,
    };
    let fait = hors_des_requetes(move || modeles::supprimer(&memoire, suppression)).await;
    repondre(fait.map(|vue| json!(vue)))
}

/// Les réglages du projet.
async fn lire_les_reglages(State(memoire): State<Arc<Memoire>>) -> Response {
    let lue = hors_des_requetes(move || Ok(reglages::vue(&memoire))).await;
    repondre(lue.map(|vue| json!(vue)))
}

/// Enregistre les réglages et les rend.
async fn enregistrer_les_reglages(
    State(memoire): State<Arc<Memoire>>,
    corps: Result<Json<Objet<reglages::Envoi>>, JsonRejection>,
) -> Response {
    let envoi = match lire_le_corps(corps) {
        Ok(Objet(envoi)) => envoi,
        Err(refus) => return refus,
    };
    let fait = hors_des_requetes(move || reglages::enregistrer(&memoire, envoi)).await;
    repondre(fait.map(|vue| json!(vue)))
}

/// La dernière lecture du budget de Claude Code.
async fn budget_restant(State(budget): State<Arc<Budget>>) -> Response {
    Json(budget.vue()).into_response()
}

/// La pause et ce qui retient les tickets.
async fn traitement(State((memoire, etat, _, activites)): State<Contexte>) -> Response {
    repondre(hors_des_requetes(move || etat.vue(&memoire, &activites)).await)
}

/// L'atelier : son état, sa phase et son coût.
async fn atelier(State((memoire, etat, _, activites)): State<Contexte>) -> Response {
    repondre(hors_des_requetes(move || activites.vue(etat.en_pause(&memoire))).await)
}

/// Ce que la page demande du journal d'un ticket.
#[derive(Deserialize)]
struct Lecture {
    ticket: u64,
    /// Le sous-agent ; absent, la session principale.
    agent: Option<String>,
    /// La position rendue par la lecture précédente ; 0, l'ouverture.
    #[serde(default)]
    depuis: u64,
    /// La session d'analyse, à la place de celle du développement.
    #[serde(default)]
    analyse: bool,
}

/// Le journal d'une session d'un ticket, lu sans y toucher.
async fn lire_le_journal(
    State((memoire, etat, ..)): State<Contexte>,
    lecture: Result<Query<Lecture>, QueryRejection>,
) -> Response {
    let Ok(Query(Lecture {
        ticket,
        agent,
        depuis,
        analyse,
    })) = lecture
    else {
        return repondre(Err(Erreur::refus(REQUETE_ILLISIBLE)));
    };
    let session = if analyse {
        etat.session_de_l_analyse(ticket)
    } else {
        etat.session_de(ticket)
    };
    let Some(session) = session else {
        return introuvable("Ce ticket n'a pas de session qui tourne.");
    };
    repondre(
        hors_des_requetes(move || {
            // Une analyse se mène toujours dans le dossier principal.
            let developpement = (!analyse)
                .then(|| copie::du_ticket(memoire.projet(), ticket))
                .flatten()
                .map(|copie| Memoire::de(&copie.code()));
            let racine = developpement.as_ref().unwrap_or(&memoire).projet();
            journal::du_ticket(&memoire, racine, ticket, &session, agent.as_deref(), depuis)
        })
        .await,
    )
}

/// Le ticket dont la page lit l'analyse : un numéro, jamais un chemin.
#[derive(Deserialize)]
struct Analysee {
    ticket: u64,
}

/// L'analyse terminée d'un ticket existant : son commit de départ et son texte.
async fn lire_l_analyse(
    State((memoire, ..)): State<Contexte>,
    demande: Result<Query<Analysee>, QueryRejection>,
) -> Response {
    let Ok(Query(Analysee { ticket })) = demande else {
        return repondre(Err(Erreur::refus(REQUETE_ILLISIBLE)));
    };
    let lue = hors_des_requetes(move || {
        if tickets::lire(&memoire)?.trouver(ticket).is_err() {
            return Ok(None);
        }
        let lue = analyse::lire(&memoire, ticket)?;
        Ok(lue.map(|(commit, texte)| json!({"commit": commit, "texte": texte})))
    });
    let fichier = analyse::chemin_dans_le_projet(ticket);
    trouvee(lue.await, &format!("le fichier {fichier} est introuvable"))
}

/// Le ticket touché et le kanban à jour.
async fn kanban(
    State(contexte): State<Contexte>,
    corps: Result<Json<Action>, JsonRejection>,
) -> Response {
    let demande = match lire_le_corps(corps) {
        Ok(demande) => demande,
        Err(refus) => return refus,
    };
    // Attendre le verrou des tickets bloque.
    repondre(hors_des_requetes(move || agir(&contexte, &demande)).await)
}

/// Le corps JSON d'un envoi de la page, sinon la réponse qui le refuse.
fn lire_le_corps<T>(corps: Result<Json<T>, JsonRejection>) -> Result<T, Response> {
    match corps {
        Ok(Json(demande)) => Ok(demande),
        // Corps non reçu : la réponse d'axum garde le 413 au-delà de la limite.
        Err(JsonRejection::BytesRejection(refus)) => Err(refus.into_response()),
        Err(_) => Err(repondre(Err(Erreur::refus(REQUETE_ILLISIBLE)))),
    }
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

fn agir(
    (memoire, etat, remis, activites): &Contexte,
    demande: &Action,
) -> Result<serde_json::Value, Erreur> {
    match demande.action.as_str() {
        "importer" => {
            import::importer(memoire)?;
            // Celles de l'ancienne mémoire n'ont plus personne au bout.
            oublier_les_questions(memoire);
            let kanban = tickets::lire(memoire)?;
            return Ok(json!({"projet": page::projet(memoire, false), "kanban": kanban}));
        }
        "plus-tard" => {
            remis.store(true, Ordering::Relaxed);
            return Ok(json!({"projet": page::projet(memoire, true)}));
        }
        _ if import::possible(memoire) => {
            return Err(Erreur::refus(
                "importe d'abord le projet : aucun ticket avant",
            ));
        }
        _ => {}
    }
    let vue_de_l_atelier = || activites.vue(etat.en_pause(memoire));
    let atelier = match demande.action.as_str() {
        "commencer-atelier" => Some(activites.commencer(&demande.idee, etat.en_pause(memoire))),
        "reprendre-atelier" => Some(activites.reprendre(etat.en_pause(memoire))),
        "arreter-atelier" => Some(activites.arreter()),
        _ => None,
    };
    if let Some(fait) = atelier {
        fait?;
        return Ok(json!({"atelier": vue_de_l_atelier()?}));
    }
    if demande.action == "construire" {
        activites.construire(etat.en_pause(memoire))?;
        return Ok(
            json!({"atelier": vue_de_l_atelier()?, "traitement": etat.vue(memoire, activites)?}),
        );
    }
    let prise_en_charge = match demande.action.as_str() {
        "prendre-en-charge" => Some(false),
        "reprendre-la-prise-en-charge" => Some(true),
        _ => None,
    };
    if let Some(reprise) = prise_en_charge {
        activites.prendre_en_charge(reprise)?;
        return Ok(json!({
            "atelier": vue_de_l_atelier()?,
            "traitement": etat.vue(memoire, activites)?,
            "projet": page::projet(memoire, remis.load(Ordering::Relaxed)),
            "kanban": tickets::lire(memoire)?,
        }));
    }
    let traitement = match demande.action.as_str() {
        "continuer" => Some(etat.continuer().map(|()| None)),
        "terminer" => Some(etat.terminer(memoire, activites).map(|()| None)),
        "arreter-le-ticket" => {
            let id = demande.id.unwrap_or_default();
            let arret = etat.arreter_le_ticket(memoire, activites, id);
            Some(arret.map(|()| Some(id)))
        }
        "arreter-l-analyse" => {
            let id = demande.id.unwrap_or_default();
            let arret = etat.arreter_l_analyse(memoire, activites, id);
            Some(arret.map(|()| Some(id)))
        }
        _ => None,
    };
    if let Some(fait) = traitement {
        let ticket = fait?;
        let kanban = tickets::lire(memoire)?;
        return Ok(
            json!({"ticket": ticket, "kanban": kanban, "traitement": etat.vue(memoire, activites)?}),
        );
    }
    let fait = tickets::modifier(memoire, |kanban| {
        if demande.action == "repondre" {
            let ticket = questions::repondre(memoire, kanban, &demande.reponse)?;
            return Ok(json!({"ticket": ticket, "kanban": kanban}));
        }
        let projet = memoire.projet();
        let id = demande.id.unwrap_or_default();
        let id = match demande.action.as_str() {
            "creer" => kanban.creer(&demande.saisie, projet)?,
            "creer-le-ticket" => {
                let (spec, texte) = activites.evolution_validee()?;
                kanban.creer_pour_la_spec(&spec, &texte, projet)?
            }
            "constats" => kanban.creer_les_graves(&demande.rapport, projet)?,
            "modifier" => kanban.modifier(id, &demande.saisie, projet)?,
            "repartir" => kanban.repartir(id, &demande.saisie, projet)?,
            "deplacer" => kanban.deplacer(id, &demande.saisie)?,
            "supprimer" => kanban.supprimer(id)?,
            _ => return Err(Erreur::refus("action inconnue")),
        };
        Ok(json!({"ticket": id, "kanban": kanban}))
    })?;
    // Le kanban d'abord : le travail abandonné s'efface d'après lui.
    if matches!(demande.action.as_str(), "repartir" | "supprimer")
        && let Some(copie) = copie::du_projet(memoire.projet())
        && let Err(e) = copie.nettoyer_les_abandonnes()
    {
        eprintln!("Impossible d'effacer le travail abandonné : {e}");
    }
    Ok(fait)
}
