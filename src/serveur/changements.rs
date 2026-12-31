//! Les pages ouvertes prévenues des changements : Kabiri compare ce qu'elles liraient, et le leur
//! dit par un flux d'événements, sans aucune donnée du projet.

use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::Router;
use axum::extract::{Extension, State};
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures_util::stream;
use serde_json::{Value, json};
use tokio::sync::{Notify, watch};
use tokio::time::{Instant, Interval, MissedTickBehavior, interval_at, sleep};

use super::connexion::Reglage;
use super::page;
use crate::acces;
use crate::activites::Activites;
use crate::budget::{Budget, duree_reglee};
use crate::copie;
use crate::discussion::{self, Discussion};
use crate::mcp;
use crate::memoire::{Memoire, Signature};
use crate::modeles;
use crate::reglages;
use crate::tickets;
use crate::traitement::{Etat, hors_des_requetes};

/// Entre deux comparaisons ; la variable d'environnement, en millisecondes, la remplace dans les
/// tests.
const PERIODE: Duration = Duration::from_secs(1);
const REGLAGE_PERIODE: &str = "KABIRI_SURVEILLANCE";
/// Entre deux signes de vie d'un flux.
const VIE: Duration = Duration::from_secs(2);

/// Ce que la page lirait, et le réglage d'accès ; les suivis, les choix et les fils par date et
/// taille. Un choix changé puis remis entre deux comparaisons garde sa valeur, pas sa date : la
/// page, qui a pu lire celle du milieu, doit relire.
#[derive(PartialEq)]
struct Apercu {
    donnees: Value,
    fichiers: Vec<Option<Signature>>,
    fils: Vec<(String, Signature)>,
    /// Le texte que l'agent écrit, qui n'est dans aucun fichier.
    ecriture: Option<String>,
}

/// Ce que la surveillance lit.
#[derive(Clone)]
pub(super) struct Sources {
    pub memoire: Arc<Memoire>,
    pub remis: Arc<AtomicBool>,
    pub etat: Arc<Etat>,
    pub activites: Arc<Activites>,
    pub budget: Arc<Budget>,
    pub discussion: Arc<Discussion>,
}

impl Sources {
    fn apercu(&self) -> Apercu {
        let memoire = &self.memoire;
        // Un échec laisse l'ancien `revues.json` : la lecture de la page le signale.
        let _ = page::publier_les_rapports(memoire);
        let lue =
            |vue: Result<Value, tickets::Erreur>| vue.unwrap_or_else(|e| json!(e.to_string()));
        // Les tickets en développement : où chacun écrit, ce qui compte à dates égales, et s'il
        // attend les tests de l'autre.
        let lus = copie::en_developpement(memoire).unwrap_or_default();
        let marques: Vec<_> = lus
            .iter()
            .map(|(id, sienne)| {
                let attend = copie::attend_son_tour(sienne);
                (id, sienne.projet().to_string_lossy(), attend)
            })
            .collect();
        Apercu {
            donnees: json!([
                acces::reglage(memoire),
                page::projet(memoire, self.remis.load(Ordering::Relaxed)),
                lue(self.etat.vue(memoire, &self.activites)),
                lue(self.activites.vue(self.etat.en_pause(memoire))),
                self.budget.vue(),
                modeles::vue(memoire),
                reglages::vue(memoire),
                lue(self.discussion.liste()),
                marques,
            ]),
            fichiers: page::SUIVIS
                .iter()
                .map(|(nom, _)| memoire.signature(&format!("{}/{nom}", tickets::DOSSIER)))
                .chain(lus.iter().flat_map(|(_, sienne)| {
                    page::DE_LA_COPIE
                        .map(|nom| sienne.signature(&format!("{}/{nom}", tickets::DOSSIER)))
                }))
                .chain(
                    [modeles::FICHIER, reglages::FICHIER, mcp::FICHIER]
                        .map(|nom| memoire.signature(nom)),
                )
                .collect(),
            fils: discussion::signatures(memoire),
            ecriture: self.discussion.ecriture(),
        }
    }
}

/// La surveillance, partagée entre sa tâche et les flux.
pub(super) struct Changements {
    memoire: Arc<Memoire>,
    /// Le numéro du dernier changement ; 0 tant qu'il n'y a rien à quoi comparer.
    numero: watch::Sender<u64>,
    reveil: Notify,
}

impl Changements {
    pub(super) fn new(memoire: Arc<Memoire>) -> Self {
        Self {
            memoire,
            numero: watch::Sender::new(0),
            reveil: Notify::new(),
        }
    }

    /// Fait comparer tout de suite, sans attendre la période.
    pub(super) fn reveiller(&self) {
        self.reveil.notify_one();
    }

    /// Compare tant qu'une page est ouverte, au repos sinon.
    pub(super) async fn surveiller(&self, sources: Sources) {
        let periode = duree_reglee(REGLAGE_PERIODE, PERIODE);
        let mut dernier = None;
        loop {
            if self.numero.receiver_count() == 0 {
                dernier = None;
                self.numero.send_replace(0);
                self.reveil.notified().await;
                continue;
            }
            let lues = sources.clone();
            if let Ok(apercu) = hors_des_requetes(move || Ok(lues.apercu())).await
                && dernier.as_ref() != Some(&apercu)
            {
                self.numero.send_modify(|numero| *numero += 1);
                dernier = Some(apercu);
            }
            tokio::select! {
                () = sleep(periode) => {}
                () = self.reveil.notified() => {}
            }
        }
    }
}

/// Un flux ouvert par une page.
struct Flux {
    changements: Arc<Changements>,
    numero: watch::Receiver<u64>,
    vie: Interval,
    /// Le réglage d'accès sous lequel la page a été admise.
    reglage: Reglage,
    ouvert: bool,
}

impl Flux {
    /// Le prochain envoi ; `None`, qui ferme le flux, dès que le réglage d'accès a changé.
    async fn suivant(&mut self) -> Option<Event> {
        let message = || Event::default().data("changement");
        let evenement = if self.ouvert {
            tokio::select! {
                change = self.numero.changed() => change.ok().map(|()| message())?,
                _ = self.vie.tick() => Event::default().event("vie").data("vie"),
            }
        } else {
            // Dès qu'il y a de quoi comparer : rien ne se perd entre la lecture de la page et la
            // première comparaison.
            self.numero.wait_for(|&numero| numero > 0).await.ok()?;
            self.ouvert = true;
            message()
        };
        (acces::reglage(&self.changements.memoire) == self.reglage.0).then_some(evenement)
    }
}

/// `GET /donnees/changements`.
pub(super) fn routes(changements: Arc<Changements>) -> Router {
    Router::new()
        .route("/donnees/changements", get(suivre))
        .with_state(changements)
}

async fn suivre(
    State(changements): State<Arc<Changements>>,
    Extension(reglage): Extension<Reglage>,
) -> Response {
    let mut vie = interval_at(Instant::now() + VIE, VIE);
    // Une page qui lit lentement ne reçoit pas ensuite une rafale de signes de vie.
    vie.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let flux = Flux {
        numero: changements.numero.subscribe(),
        vie,
        reglage,
        ouvert: false,
        changements,
    };
    flux.changements.reveiller();
    Sse::new(stream::unfold(flux, |mut flux| async move {
        let evenement = flux.suivant().await?;
        Some((Ok::<_, Infallible>(evenement), flux))
    }))
    .into_response()
}
