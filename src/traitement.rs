//! Le traitement de « Prêt » : un ticket à la fois, de haut en bas, chacun dans une session neuve.
//! Un ticket qui n'aboutit pas met en pause, levée par « Continuer » ou par un ticket mis dans
//! « Prêt ». La pause ne survit pas à l'arrêt de Kabiri.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::json;
use tokio::time::sleep;

use crate::claude::{Claude, Session, Travail};
use crate::commandes;
use crate::memoire::{self, Memoire};
use crate::questions::{self, DEMANDER, Sujet};
use crate::tickets::{self, Erreur, Genre, Statut, Ticket};

/// Intervalle entre deux lectures du kanban.
const PAS: Duration = Duration::from_millis(200);
/// Secondes laissées à un ticket mis dans « Prêt », le temps de corriger un geste ou de ranger
/// la colonne ; la variable d'environnement les remplace dans les tests.
const DELAI: u64 = 15;
const REGLAGE_DELAI: &str = "KABIRI_DELAI";
/// Demandé à une session relancée faute de verdict.
const RELANCE: &str = "Cette session s'est terminée sans verdict sur le ticket. Reprends là où tu en étais, finis, puis donne le verdict avec kanban.sh, comme demandé.";
const SANS_VERDICT: &str = "session terminée sans verdict";
const LIVRER: &str = "Livrer quand même";

/// La réponse à la confirmation d'une livraison.
enum Accord {
    Donne,
    Refuse,
    /// Le ticket a quitté « Prêt », ou Kabiri s'arrête.
    SansObjet,
}

pub(crate) struct Traitement {
    memoire: Arc<Memoire>,
    claude: Arc<Claude>,
    /// Vrai tant que le traitement attend l'humain.
    pause: Arc<AtomicBool>,
    delai: u64,
}

fn delai(reglage: Option<&str>) -> u64 {
    reglage
        .and_then(|secondes| secondes.parse().ok())
        .unwrap_or(DELAI)
}

impl Traitement {
    pub fn new(memoire: Arc<Memoire>, claude: Arc<Claude>, pause: Arc<AtomicBool>) -> Self {
        Self {
            memoire,
            claude,
            pause,
            delai: delai(std::env::var(REGLAGE_DELAI).ok().as_deref()),
        }
    }

    /// Traite « Prêt » jusqu'à l'arrêt de Kabiri.
    pub async fn traiter(self) {
        while !self.claude.arrete() {
            self.avancer().await;
            sleep(PAS).await;
        }
    }

    /// Mène le ticket en cours, sinon le premier de « Prêt » une fois son délai passé.
    async fn avancer(&self) {
        // Un kanban illisible est signalé à qui le modifie.
        let Ok(kanban) = tickets::lire(&self.memoire) else {
            return;
        };
        let premier = kanban
            .premier(Statut::EnCours)
            .or_else(|| kanban.premier(Statut::Pret));
        let Some(ticket) = premier else {
            return;
        };
        let repris = ticket.statut == Statut::EnCours;
        if !repris {
            let seuil = tickets::il_y_a(self.delai);
            if ticket.pret.as_ref().is_some_and(|pret| *pret > seuil) {
                return;
            }
            let manquants = match ticket.genre {
                Genre::Livraison => kanban.manquants(ticket),
                _ => Vec::new(),
            };
            if !manquants.is_empty() {
                match self.confirmer(ticket.id, &manquants).await {
                    Ok(Accord::Donne) => {}
                    Ok(Accord::Refuse) => return self.suspendre().await,
                    Ok(Accord::SansObjet) => return,
                    Err(e) => return self.interrompre(ticket.id, &e.to_string()).await,
                }
            }
        }
        self.mener(ticket.id, repris).await;
    }

    /// Demande sur la page s'il faut livrer sans ces tickets, et attend la réponse.
    async fn confirmer(&self, id: u64, manquants: &[&Ticket]) -> Result<Accord, Erreur> {
        let absents: Vec<String> = manquants
            .iter()
            .map(|t| {
                let raison = match &t.cause {
                    Some(cause) => format!("bloqué : {cause}"),
                    None => "constat à corriger avant livraison".to_string(),
                };
                format!("#{} ({}, {raison})", t.id, commandes::nom(t, 80))
            })
            .collect();
        let texte = format!("Livrer sans {} ?", absents.join(", "));
        let entree = json!({"questions": [{
            "question": texte,
            "header": "Livraison",
            "multiSelect": false,
            "options": [
                {"label": "Ne pas livrer", "description": "Le ticket reste dans « Prêt » et Kabiri se met en pause."},
                {"label": LIVRER, "description": "La version part sans ces tickets."},
            ],
        }]});
        let question = questions::poser(&self.memoire, Sujet::Ticket(id), DEMANDER, entree)?;
        while !self.claude.arrete() {
            if let Some(reponse) = questions::recevoir(&self.memoire, &question)? {
                let donnee = reponse.reponses.get(&texte);
                return Ok(if donnee.is_some_and(|r| r.starts_with(LIVRER)) {
                    Accord::Donne
                } else {
                    Accord::Refuse
                });
            }
            if self.statut(id) != Some(Statut::Pret) {
                questions::oublier(&self.memoire, Some(Sujet::Ticket(id)))?;
                break;
            }
            sleep(PAS).await;
        }
        Ok(Accord::SansObjet)
    }

    /// Prend le ticket et le confie à une session neuve, jusqu'à son issue.
    async fn mener(&self, id: u64, repris: bool) {
        let (session, genre, texte) = match self.prendre(id).await {
            Ok(pris) => pris,
            // L'humain vient de le retirer de « Prêt ».
            Err(_) if !matches!(self.statut(id), Some(Statut::Pret | Statut::EnCours)) => return,
            Err(e) => return self.interrompre(id, &e.to_string()).await,
        };
        let lancer = |texte, reprise| {
            self.claude.session(Session {
                travail: Travail::Ticket { id, genre, repris },
                id: &session,
                reprise,
                texte,
            })
        };
        let mut fin = lancer(&texte, false).await;
        if fin.reussie && !self.claude.arrete() && self.statut(id) == Some(Statut::EnCours) {
            fin = lancer(RELANCE, true).await;
        }
        // Arrêté pendant le ticket : il reste « En cours » et sera repris au lancement suivant.
        if self.claude.arrete() {
            return;
        }
        match self.statut(id) {
            Some(Statut::Fait) => {}
            Some(Statut::EnCours) => {
                let cause = if fin.reussie {
                    SANS_VERDICT
                } else {
                    &fin.cause
                };
                self.interrompre(id, cause).await;
            }
            _ => self.suspendre().await,
        }
    }

    /// Passe le ticket « En cours » : l'identifiant de sa session, son genre et sa demande.
    async fn prendre(&self, id: u64) -> Result<(String, Genre, String), Erreur> {
        let session = memoire::uuid().map_err(|e| Erreur::Panne(e.to_string()))?;
        let memoire = self.memoire.clone();
        let scripts = self.claude.scripts();
        // Des scripts sont lancés : hors des fils qui servent les requêtes.
        tokio::task::spawn_blocking(move || {
            let (kanban, _) = tickets::prendre(&memoire, &scripts, id, Some(&session))?;
            let ticket = kanban.trouver(id)?;
            let texte = tickets::demande_de_session(ticket, &scripts, memoire.projet())?;
            Ok((session, ticket.genre, texte))
        })
        .await
        .unwrap_or_else(|e| Err(Erreur::Panne(e.to_string())))
    }

    /// Note sur le ticket pourquoi il s'est arrêté, puis met en pause. Encore dans « Prêt », il
    /// revient dans « À trier » : resté en tête, il bloquerait la file.
    async fn interrompre(&self, id: u64, cause: &str) {
        let note = tickets::modifier(&self.memoire, |kanban| {
            if kanban.trouver(id)?.statut == Statut::Pret {
                return kanban.renvoyer(id, cause);
            }
            kanban.trouver_mut(id)?.cause = Some(cause.to_string());
            Ok(())
        });
        if let Err(e) = note {
            eprintln!("Impossible de noter pourquoi le ticket #{id} s'est arrêté : {e}");
        }
        self.suspendre().await;
    }

    /// Attend « Continuer », ou un ticket mis dans « Prêt » à partir de maintenant.
    async fn suspendre(&self) {
        let avant = self.prets();
        self.pause.store(true, Ordering::SeqCst);
        while self.pause.load(Ordering::SeqCst)
            && !self.claude.arrete()
            && self.prets().is_subset(&avant)
        {
            sleep(PAS).await;
        }
        self.pause.store(false, Ordering::SeqCst);
    }

    /// Les tickets de « Prêt », chacun avec la date où il y a été mis.
    fn prets(&self) -> HashSet<(u64, Option<String>)> {
        let kanban = tickets::lire(&self.memoire).unwrap_or_default();
        kanban
            .tickets
            .into_iter()
            .filter(|t| t.statut == Statut::Pret)
            .map(|t| (t.id, t.pret))
            .collect()
    }

    fn statut(&self, id: u64) -> Option<Statut> {
        let kanban = tickets::lire(&self.memoire).ok()?;
        kanban.trouver(id).ok().map(|t| t.statut)
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[test]
    fn REQ013_AC1_un_ticket_attend_15_secondes_dans_pret() {
        assert_eq!(delai(None), 15);
        assert_eq!(delai(Some("2")), 2);
        assert_eq!(delai(Some("bientôt")), 15);
    }
}
