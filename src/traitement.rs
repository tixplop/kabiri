//! Le traitement de « Prêt » : de haut en bas, un ou deux développements à la fois (le réglage),
//! chaque ticket mené dans sa propre tâche et dans une session neuve.
//! Pendant un développement, les demandes suivantes sont analysées une à une. Sans rien en
//! développement ni dans « Analyse », la demande part sans analyse.
//! Un ticket qui n'aboutit pas met en pause, levée par « Continuer » ou par un ticket mis dans
//! « Prêt » ; celle d'une limite d'usage dont l'heure de retour est connue se lève à cette heure,
//! et pas par « Prêt ». La pause ne survit pas à l'arrêt de Kabiri.
//! Une commande hors du kanban, une évolution inachevée ou des fichiers non commités font attendre
//! les tickets. Un ticket en cours s'arrête à la demande de l'humain : il revient dans « À trier »,
//! et le traitement se met en pause.
//! Quand le projet s'y prête, une demande se développe dans la copie de travail, d'où son travail
//! fini est amené dans le projet.

mod amener;

use std::collections::HashSet;
use std::fs::File;
use std::future::Future;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use time::OffsetDateTime;
use tokio::sync::{Notify, RwLock, RwLockReadGuard};
use tokio::task::JoinSet;
use tokio::time::sleep;

use crate::activites::{self, Activites, Menee, Occupation, Reservation, construction_interrompue};
use crate::analyse;
use crate::budget::duree_reglee;
use crate::claude::{Claude, Fin, Replique, Session, Travail, au_terminal};
use crate::commandes;
use crate::copie::{self, Copie};
use crate::fusion;
use crate::import;
use crate::mcp;
use crate::memoire::{self, Memoire, PRISE_EN_CHARGE};
use crate::numeros;
use crate::prise_en_charge;
use crate::questions::{self, Activite, DEMANDER, Sujet};
use crate::reglages;
use crate::retour::{self, Reprise};
use crate::tickets::{self, Analyse, Erreur, EtatAnalyse, EtatTravail, Genre, Statut, Ticket};
use crate::veille::{Interruption, Limite};

/// Intervalle entre deux lectures du kanban.
const PAS: Duration = Duration::from_millis(200);
/// Entre deux contrôles de ce qui retient les tickets : ils lancent `git`.
const PAS_ATTENTE: Duration = Duration::from_secs(1);
/// Secondes laissées à un ticket mis dans « Prêt », le temps de corriger un geste ou de ranger
/// la colonne ; la variable d'environnement les remplace dans les tests.
const DELAI: u64 = 15;
const REGLAGE_DELAI: &str = "KABIRI_DELAI";
/// Demandé à une session relancée faute de verdict.
const RELANCE: &str = "Cette session s'est terminée sans verdict sur le ticket. Reprends là où tu en étais, finis, puis donne le verdict avec kanban.sh, comme demandé.";
/// L'avis de la page, sans son début en gras.
const KANBAN_ILLISIBLE: &str = "Le fichier .kabiri/factory/suivis/kanban.json est illisible. Corrige-le ou restaure-le\u{a0}: la page se mettra à jour seule.";
const SANS_VERDICT: &str = "session terminée sans verdict";
const ERREUR_INTERNE: &str = "Kabiri a rencontré une erreur interne";
const LIVRER: &str = "Livrer quand même";
/// Après l'heure de retour d'une limite, avant de reprendre : plus tôt, Claude redirait la même
/// heure, déjà passée. La variable d'environnement la remplace dans les tests.
const MARGE: Duration = Duration::from_secs(30);
const REGLAGE_MARGE: &str = "KABIRI_MARGE_DE_REPRISE";

/// La réponse à la confirmation d'une livraison.
enum Accord {
    Donne,
    Refuse,
    /// Le ticket a quitté « Prêt », ou Kabiri s'arrête.
    SansObjet,
}

/// Là où se développe un ticket.
struct Chantier {
    /// La copie et son verrou, tenu jusqu'à la fin du ticket ; aucune dans le dossier principal.
    copie: Option<(Copie, File)>,
    /// Une session précédente l'a commencé.
    repris: bool,
    /// Son travail est fini : il ne reste qu'à le ramener.
    fini: bool,
}

/// Pourquoi le traitement s'est mis en pause.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
enum Arret {
    /// Le ticket est revenu dans « À trier ».
    Echec,
    /// La session s'est coupée : le ticket reste dans « Développement ».
    Coupure,
    /// L'humain a refusé la livraison, qui reste dans « Prêt ».
    Refus,
    /// L'humain a arrêté le ticket, revenu dans « À trier ».
    Demande,
    /// Le travail fini n'a pas pu entrer dans le projet : le ticket est revenu dans « À trier ».
    Retour,
    /// Une limite d'usage a coupé la session : le ticket repart seul à son heure de retour.
    Limite,
    /// La session est restée bloquée malgré sa relance : le ticket reste dans « Développement ».
    Blocage,
}

#[derive(Serialize)]
struct Cause {
    ticket: u64,
    genre: Arret,
    cause: String,
    /// L'heure de retour d'une limite, pour ce seul genre.
    #[serde(skip_serializing_if = "Option::is_none")]
    fin: Option<String>,
}

#[derive(Default)]
struct Pause {
    /// Une par ticket, le premier arrêté en tête.
    causes: Vec<Cause>,
    /// « Prêt » au moment de la dernière cause : un ticket mis depuis la lève.
    avant: HashSet<(u64, Option<String>)>,
}

/// Ce qui retient les tickets de « Prêt ».
#[derive(Serialize)]
#[serde(tag = "genre", rename_all = "lowercase")]
enum Attente {
    /// Les choix de MCP sont illisibles : aucune session ne démarre.
    Mcp {
        cause: String,
    },
    Atelier,
    Construction,
    /// La prise en charge est proposée : sans produit, un ticket n'aboutirait pas.
    #[serde(rename = "a-prendre-en-charge")]
    APrendreEnCharge,
    #[serde(rename = "prise-en-charge")]
    PriseEnCharge,
    #[serde(rename = "prise-en-charge-interrompue")]
    PriseEnChargeInterrompue(Interruption),
    /// La construction interrompue, à reprendre.
    Interrompue(Interruption),
    /// Une autre commande lancée hors du kanban.
    Commande {
        commande: String,
        debut: String,
    },
    Evolution {
        demande: String,
        /// Sa commande est encore ouverte : elle tourne peut-être dans un terminal.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        ouverte: bool,
        /// La limite d'usage qui a coupé le dernier « Terminer ».
        #[serde(skip_serializing_if = "Option::is_none")]
        limite: Option<Limite>,
    },
    Fichiers {
        fichiers: Vec<String>,
    },
}

/// L'analyse en cours : sa place est unique.
struct AnalyseEnCours {
    ticket: u64,
    /// L'identifiant de sa session.
    session: String,
    /// De quoi demander son arrêt.
    arret: Arc<Notify>,
}

#[derive(Default)]
struct Interne {
    pause: Option<Pause>,
    /// « Terminer » demandé ; vrai jusqu'à la fin de sa session.
    terminer: bool,
    /// La limite d'usage qui a coupé le dernier « Terminer » : oubliée au suivant, et quand un
    /// ticket démarre.
    limite_de_l_evolution: Option<Limite>,
    /// Chaque ticket mené et l'identifiant de sa session, dont le journal se lit.
    sessions: Vec<(u64, String)>,
    analyse: Option<AnalyseEnCours>,
}

impl Interne {
    /// Lève la pause si un ticket a été mis dans « Prêt » depuis qu'elle est là. Tant qu'une
    /// limite attend son heure, il ne lève rien, ni alors ni plus tard.
    fn lever_si_mis_dans_pret(&mut self, prets: &HashSet<(u64, Option<String>)>) {
        let limite = |c: &Cause| matches!(c.genre, Arret::Limite);
        if let Some(pause) = &mut self.pause
            && pause.causes.iter().any(limite)
        {
            pause.avant.extend(prets.iter().cloned());
        }
        self.pause.take_if(|pause| !prets.is_subset(&pause.avant));
    }

    /// Retire les limites dont l'heure de retour n'est pas après `seuil`, et la pause avec la
    /// dernière cause.
    fn lever_les_limites(&mut self, seuil: &str) {
        if let Some(pause) = &mut self.pause {
            let passee = |c: &Cause| c.fin.as_deref().is_some_and(|fin| fin <= seuil);
            pause.causes.retain(|c| !passee(c));
        }
        self.pause.take_if(|pause| pause.causes.is_empty());
    }
}

/// L'état du traitement, partagé avec la page.
#[derive(Default)]
pub(crate) struct Etat {
    interne: Mutex<Interne>,
    /// Une seule fusion à la fois (DEC-069) : tenu de `integrer` au rangement du ticket. Toujours
    /// pris avant `projet`.
    fusion: tokio::sync::Mutex<()>,
    /// Le ticket qui tient `fusion`.
    en_fusion: AtomicU64,
    /// Le dossier principal : en écriture pendant un retour ou un nettoyage, en lecture pendant
    /// un départ.
    projet: RwLock<()>,
}

impl Etat {
    fn interne(&self) -> MutexGuard<'_, Interne> {
        self.interne.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Arrête ce ticket en cours, sa session comprise, et met en pause. Attend la fin de l'arrêt :
    /// bloque.
    pub fn arreter_le_ticket(
        &self,
        memoire: &Memoire,
        activites: &Arc<Activites>,
        id: u64,
    ) -> Result<(), Erreur> {
        let en_cours = || -> Result<bool, Erreur> {
            let kanban = tickets::lire(memoire)?;
            Ok(kanban
                .trouver(id)
                .is_ok_and(|t| t.statut == Statut::EnCours))
        };
        let refus = || {
            Erreur::refus(format!(
                "Le ticket #{id} n'est plus en cours : rien n'a changé. Ferme ce panneau pour voir où il en est."
            ))
        };
        if !en_cours()? {
            return Err(refus());
        }
        // Menée, sa session est arrêtée par le traitement, qui renvoie le ticket lui-même.
        let reservation = activites.arreter_et_reserver(id)?;
        if en_cours()? {
            self.arreter(memoire, id)?;
        }
        drop(reservation);
        // Un verdict donné entre-temps a gagné : la pause dit qui a renvoyé le ticket.
        let interne = self.interne();
        let mut causes = interne.pause.iter().flat_map(|pause| &pause.causes);
        if causes.any(|c| c.ticket == id && matches!(c.genre, Arret::Demande)) {
            Ok(())
        } else {
            Err(refus())
        }
    }

    /// Renvoie ce ticket de « Analyse » dans « À trier », puis arrête sa session, sans pause.
    /// Attend la fin de la session : bloque.
    pub fn arreter_l_analyse(
        &self,
        memoire: &Memoire,
        activites: &Activites,
        id: u64,
    ) -> Result<(), Erreur> {
        // La session est lue sous le verrou du kanban, comme sa place est prise.
        let session = tickets::modifier(memoire, |kanban| {
            if !kanban
                .trouver(id)
                .is_ok_and(|t| t.statut == Statut::Analyse)
            {
                return Err(Erreur::refus(format!(
                    "Le ticket #{id} n'est plus dans « Analyse » : rien n'a changé."
                )));
            }
            kanban.renvoyer(id, tickets::ARRETE)?;
            let interne = self.interne();
            let analyse = interne.analyse.as_ref().filter(|a| a.ticket == id);
            Ok(analyse.map(|a| {
                a.arret.notify_one();
                a.session.clone()
            }))
        })?;
        while session.is_some() && self.session_de_l_analyse(id) == session {
            activites.attendre_un_arret()?;
        }
        Ok(())
    }

    /// Renvoie le ticket arrêté dans « À trier », puis met en pause.
    fn arreter(&self, memoire: &Memoire, id: u64) -> Result<(), Erreur> {
        let copie = tickets::lire(memoire)?
            .trouver(id)?
            .travail
            .and_then(|_| copie::du_projet(memoire.projet()))
            .map(|copie| copie.celle_de(id));
        // Son suivi est là où il se développe.
        let du_ticket = copie.as_ref().and_then(|copie| copie.memoire_de(id));
        let du_ticket = du_ticket.unwrap_or_else(|| Memoire::de(memoire.projet()));
        tickets::arreter(memoire, &du_ticket, id)?;
        if let Some(copie) = copie {
            // Coupée ou menée, sa fusion ne reste pas dans la copie, qu'un autre ticket peut prendre.
            if let Err(e) = fusion::abandonner(&copie, id) {
                eprintln!("Impossible d'annuler la fusion du ticket #{id} : {e}");
            }
            reporter(memoire, &copie, id);
        }
        self.suspendre(memoire, id, Arret::Demande, tickets::ARRETE);
        Ok(())
    }

    /// Met en pause jusqu'à « Continuer », ou un ticket mis dans « Prêt » à partir de maintenant.
    /// La cause s'ajoute à celles des autres tickets, ou remplace celle de ce ticket.
    fn suspendre(&self, memoire: &Memoire, ticket: u64, genre: Arret, cause: &str) {
        let cause = Cause {
            ticket,
            genre,
            cause: cause.to_string(),
            fin: None,
        };
        self.ajouter(memoire, cause);
    }

    /// Met en pause pour une limite d'usage : jusqu'à son heure de retour si elle est connue,
    /// sinon comme pour une session coupée.
    fn suspendre_a_la_limite(&self, memoire: &Memoire, ticket: u64, limite: Limite) {
        let (genre, cause) = match limite.fin {
            Some(_) => (Arret::Limite, limite.nom),
            None => (Arret::Coupure, limite.nom.to_lowercase()),
        };
        let cause = Cause {
            ticket,
            genre,
            cause,
            fin: limite.fin,
        };
        self.ajouter(memoire, cause);
    }

    fn ajouter(&self, memoire: &Memoire, cause: Cause) {
        let avant = prets(memoire);
        let mut interne = self.interne();
        // D'abord : un ticket mis depuis la cause précédente l'a levée, pas celle-ci.
        interne.lever_si_mis_dans_pret(&avant);
        let pause = interne.pause.get_or_insert_default();
        // `avant` est lu hors du verrou : il n'efface pas une liste plus récente.
        pause.avant.extend(avant);
        match pause.causes.iter_mut().find(|c| c.ticket == cause.ticket) {
            Some(ancienne) => *ancienne = cause,
            None => pause.causes.push(cause),
        }
    }

    /// Les tickets qui ont mis en pause : aucun ne repart avant qu'elle soit levée.
    fn retenus(&self) -> Vec<u64> {
        let interne = self.interne();
        let causes = interne.pause.iter().flat_map(|pause| &pause.causes);
        causes.map(|c| c.ticket).collect()
    }

    /// Lève la pause si un ticket a été mis dans « Prêt », et les limites dont l'heure est venue,
    /// puis dit s'il reste une pause.
    pub fn en_pause(&self, memoire: &Memoire) -> bool {
        let prets = prets(memoire);
        let marge = duree_reglee(REGLAGE_MARGE, MARGE);
        let seuil = tickets::dater(OffsetDateTime::now_utc() - marge);
        let mut interne = self.interne();
        // D'abord : un ticket mis dans « Prêt » pendant l'attente ne lève pas les autres causes.
        interne.lever_si_mis_dans_pret(&prets);
        interne.lever_les_limites(&seuil);
        interne.pause.is_some()
    }

    /// Lève la pause.
    pub fn continuer(&self) -> Result<(), Erreur> {
        match self.interne().pause.take() {
            Some(_) => Ok(()),
            None => Err(Erreur::refus("le kanban n'est pas en pause")),
        }
    }

    /// Demande à finir l'évolution inachevée ; les tickets repartent ensuite. Refusé tant qu'un
    /// développement ou une analyse est en cours.
    pub fn terminer(&self, memoire: &Memoire, activites: &Activites) -> Result<(), Erreur> {
        mcp::lire(memoire)?;
        let attente = self.attente(memoire, activites)?;
        // Sous le verrou des activités : aucune analyse ne commence entre-temps.
        activites.sous_verrou(|occupation| {
            let mut interne = self.interne();
            if interne.terminer || !matches!(attente, Some(Attente::Evolution { .. })) {
                return Err(Erreur::refus("aucune évolution à finir"));
            }
            if let Some(raison) = activites::raison_de_terminer(memoire, occupation)? {
                return Err(Erreur::refus(raison));
            }
            interne.terminer = true;
            interne.limite_de_l_evolution = None;
            interne.pause = None;
            Ok(())
        })
    }

    /// L'identifiant de la session qui mène ce ticket, s'il y en a une.
    pub fn session_de(&self, ticket: u64) -> Option<String> {
        let interne = self.interne();
        let menee = interne.sessions.iter().find(|(mene, _)| *mene == ticket);
        menee.map(|(_, session)| session.clone())
    }

    /// L'identifiant de la session qui analyse ce ticket, s'il y en a une.
    pub fn session_de_l_analyse(&self, ticket: u64) -> Option<String> {
        let interne = self.interne();
        let analyse = interne.analyse.as_ref().filter(|a| a.ticket == ticket);
        analyse.map(|a| a.session.clone())
    }

    /// La pause, l'attente et les tickets dont la session tourne, tels que la page les montre ; un
    /// kanban illisible est une erreur.
    pub fn vue(&self, memoire: &Memoire, activites: &Activites) -> Result<Value, Erreur> {
        // Lu d'abord : pendant un atelier, une construction ou un « Terminer », l'attente ne le
        // lit pas.
        tickets::lire(memoire).map_err(|_| Erreur::refus(KANBAN_ILLISIBLE))?;
        let attente = self.attente(memoire, activites)?;
        let interne = self.interne();
        let causes = interne
            .pause
            .as_ref()
            .map_or(&[][..], |pause| &pause.causes);
        let sessions: Vec<u64> = interne.sessions.iter().map(|(ticket, _)| *ticket).collect();
        Ok(json!({"pauses": causes, "attente": attente, "sessions": sessions}))
    }

    /// Des choix de MCP illisibles passent avant tout, dès qu'aucune activité n'est menée. Sinon,
    /// aucune attente pendant qu'une évolution se finit ; pendant un développement, les seuls
    /// fichiers non commités, et si une autre demande pourrait partir.
    fn attente(&self, memoire: &Memoire, activites: &Activites) -> Result<Option<Attente>, Erreur> {
        if activites.libre()
            && let Err(e) = mcp::lire(memoire)
        {
            let cause = e.to_string();
            return Ok(Some(Attente::Mcp { cause }));
        }
        // Sa session retient les tickets même son suivi clos, à la validation.
        if activites.mene_l_atelier() {
            return Ok(Some(Attente::Atelier));
        }
        if activites.construit() {
            return Ok(Some(Attente::Construction));
        }
        if activites.prend_en_charge() {
            return Ok(Some(Attente::PriseEnCharge));
        }
        if self.interne().terminer {
            return Ok(None);
        }
        let kanban = tickets::lire(memoire)?;
        let developpement = kanban.premier(Statut::EnCours).is_some();
        if developpement && !pourrait_partir_a_cote(memoire, &kanban)? {
            return Ok(None);
        }
        // Pendant un retour, les fichiers qu'il écrit passeraient pour ceux de l'humain.
        let lisible = self.projet.try_read();
        let mut attente = empechement(memoire)?;
        if let Some(Attente::Evolution { limite, .. }) = &mut attente {
            limite.clone_from(&self.interne().limite_de_l_evolution);
        }
        Ok(attente.filter(|a| match a {
            Attente::Fichiers { .. } => lisible.is_ok(),
            _ => !developpement,
        }))
    }
}

/// Pendant un développement : il reste une place, et une demande partirait dans sa copie.
fn pourrait_partir_a_cote(memoire: &Memoire, kanban: &tickets::Kanban) -> Result<bool, Erreur> {
    let developpes = kanban
        .tickets
        .iter()
        .filter(|t| t.statut == Statut::EnCours);
    let developpes: Vec<u64> = developpes.map(|t| t.id).collect();
    let places = reglages::developpements(memoire);
    Ok(kanban.a_developper(&developpes, places).is_some() && copie::possible(memoire.projet())?)
}

/// Les tickets de « Prêt », chacun avec la date où il y a été mis.
fn prets(memoire: &Memoire) -> HashSet<(u64, Option<String>)> {
    let kanban = tickets::lire(memoire).unwrap_or_default();
    kanban
        .tickets
        .into_iter()
        .filter(|t| t.statut == Statut::Pret)
        .map(|t| (t.id, t.pret))
        .collect()
}

/// Ce qui empêche de prendre un ticket, le plus pressant d'abord.
fn empechement(memoire: &Memoire) -> Result<Option<Attente>, Erreur> {
    if let Some((_, cause)) = memoire.lire_note(PRISE_EN_CHARGE)? {
        // Sa session en cours retient les tickets avant d'en arriver là.
        let interruption = prise_en_charge::interruption(cause);
        return Ok(Some(Attente::PriseEnChargeInterrompue(interruption)));
    }
    let libre = tickets::commande_libre(memoire)?;
    let champ = |nom: &str| libre.as_ref().and_then(|suivi| suivi[nom].as_str());
    match champ("commande") {
        Some("ideate") => return Ok(Some(Attente::Atelier)),
        Some("build") => return Ok(Some(Attente::Construction)),
        _ => {}
    }
    if prise_en_charge::proposee(memoire)? {
        return Ok(Some(Attente::APrendreEnCharge));
    }
    if let Some(interruption) = construction_interrompue(memoire)? {
        return Ok(Some(Attente::Interrompue(interruption)));
    }
    // Avant la commande hors du kanban : une évolution coupée laisse son suivi ouvert, parfois
    // après sa dernière tâche.
    let ouverte = champ("commande") == Some(Genre::Demande.commande());
    if let Some(demande) = evolution_inachevee(memoire, ouverte)? {
        return Ok(Some(Attente::Evolution {
            demande,
            ouverte,
            limite: None,
        }));
    }
    if let Some(commande) = champ("commande") {
        return Ok(Some(Attente::Commande {
            commande: commande.to_string(),
            debut: champ("debut").unwrap_or_default().to_string(),
        }));
    }
    // Sans produit, l'humain n'a pas encore accepté le projet.
    let fichiers = if memoire.a_un_produit() {
        tickets::non_commites(memoire.projet())?
    } else {
        tickets::non_commites_sans_programmes(memoire.projet())?
    };
    Ok((!fichiers.is_empty()).then_some(Attente::Fichiers { fichiers }))
}

/// Ce que demandait l'évolution dont le suivi est resté ouvert, ou dont le plan a encore une
/// tâche à faire.
fn evolution_inachevee(memoire: &Memoire, ouverte: bool) -> io::Result<Option<String>> {
    let a_faire = tickets::tache_a_faire(memoire)?;
    if a_faire.is_none() && !ouverte {
        return Ok(None);
    }
    let demande = tickets::derniere_demande(memoire)?;
    Ok(Some(demande.unwrap_or_else(|| {
        a_faire.unwrap_or_else(|| "évolution commencée".to_string())
    })))
}

#[derive(Clone)]
pub(crate) struct Traitement {
    memoire: Arc<Memoire>,
    claude: Arc<Claude>,
    etat: Arc<Etat>,
    activites: Arc<Activites>,
    delai: u64,
}

fn delai(reglage: Option<&str>) -> u64 {
    reglage
        .and_then(|secondes| secondes.parse().ok())
        .unwrap_or(DELAI)
}

impl Traitement {
    pub fn new(
        memoire: Arc<Memoire>,
        claude: Arc<Claude>,
        etat: Arc<Etat>,
        activites: Arc<Activites>,
    ) -> Self {
        Self {
            memoire,
            claude,
            etat,
            activites,
            delai: delai(std::env::var(REGLAGE_DELAI).ok().as_deref()),
        }
    }

    /// Avant toute session : relève les numéros des tickets restés dans les copies, finit ou
    /// annule le retour coupé, puis efface le travail abandonné.
    pub fn reprendre_au_lancement(&self) {
        let projet = self.memoire.projet();
        let Some(copie) = copie::du_projet(projet) else {
            return;
        };
        let reprise = retour::reprendre_le_retour(&copie, projet);
        for emplacement in copie.toutes() {
            if let Ok(Some(id)) = emplacement.occupant() {
                relever(&self.memoire, &emplacement, id);
            }
        }
        match reprise {
            Ok(Some(Reprise::Ramene(id))) => return self.ranger(&copie, id),
            Ok(Some(Reprise::Bloque(id, blocage))) => {
                self.retour_bloque(id, &blocage.to_string());
            }
            // Son travail n'est plus là : le ticket le dira en reprenant.
            Ok(Some(Reprise::Annule(_) | Reprise::AFusionner(_)) | None) => {}
            Err(e) => eprintln!("Impossible de reprendre le retour interrompu : {e}"),
        }
        nettoyer(&copie);
    }

    /// Traite « Prêt » jusqu'à l'arrêt de Kabiri, puis attend la fin des tickets menés.
    pub async fn traiter(&self) {
        let mut menes = JoinSet::new();
        while !self.claude.arrete() {
            while menes.try_join_next().is_some() {}
            self.avancer(&mut menes).await;
            sleep(PAS).await;
        }
        while menes.join_next().await.is_some() {}
    }

    /// Analyse les demandes, une à la fois, jusqu'à l'arrêt de Kabiri.
    pub async fn analyser_les_demandes(&self) {
        while !self.claude.arrete() {
            self.analyser_la_suivante().await;
            sleep(PAS).await;
        }
    }

    /// Hors pause, analyse la demande qui attend, si rien ne la retient.
    async fn analyser_la_suivante(&self) {
        // Un kanban illisible retient tout : la page le dit.
        let Ok(kanban) = tickets::lire(&self.memoire) else {
            return;
        };
        // Aucune session ne tourne ici : un résultat n'a pas pu être écrit.
        if let Err(e) = tickets::interrompre_les_analyses(&self.memoire) {
            eprintln!("Impossible de signaler l'analyse interrompue : {e}");
        }
        if import::possible(&self.memoire) || mcp::lire(&self.memoire).is_err() || self.en_pause() {
            return;
        }
        let seuil = tickets::il_y_a(self.delai);
        let Some(ticket) = kanban.a_analyser(&seuil) else {
            return;
        };
        // Un ticket en développement laisse son plan inachevé et ses fichiers non commités.
        if kanban.premier(Statut::EnCours).is_none() {
            let memoire = self.memoire.clone();
            let empeche = hors_des_requetes(move || empechement(&memoire)).await;
            if !matches!(empeche, Ok(None)) {
                return sleep(PAS_ATTENTE).await;
            }
        }
        self.mener_l_analyse(ticket.id, &seuil).await;
    }

    /// Confie la demande à une session neuve, et garde son résultat si le ticket l'attend encore.
    async fn mener_l_analyse(&self, id: u64, seuil: &str) {
        let session = match memoire::uuid() {
            Ok(session) => session,
            Err(e) => return eprintln!("Impossible d'analyser le ticket #{id} : {e}"),
        };
        let arret = Arc::new(Notify::new());
        let place = AnalyseEnCours {
            ticket: id,
            session: session.clone(),
            arret: arret.clone(),
        };
        let Some((texte, precedentes, efface)) = self.commencer_l_analyse(place, seuil) else {
            return sleep(PAS_ATTENTE).await;
        };
        let depart = efface.and_then(|()| analyse::commit_du_projet(self.memoire.projet()));
        let (replique, arretee, commit) = match depart {
            Ok(commit) => {
                let lancee = self.claude.analyser(id, &session, &precedentes, &texte);
                let sujet = Sujet::Analyse(id);
                let (replique, arretee) =
                    activites::mener(&self.claude, sujet, &arret, lancee).await;
                (replique, arretee, commit)
            }
            Err(e) => (Replique::sans_session(non_enregistre(&e)), false, None),
        };
        // Avant de publier l'issue : la page ne propose plus de lire le journal.
        self.etat.interne().analyse = None;
        // Kabiri arrêté : l'analyse recommencera au lancement suivant.
        if !arretee && !self.claude.arrete() {
            let recue: Vec<u64> = precedentes.iter().map(|t| t.id).collect();
            self.finir_l_analyse(id, commit.as_deref(), &recue, replique);
        }
    }

    /// Si rien ne s'y oppose encore, efface l'ancien fichier, note l'analyse en cours et prend sa
    /// place : la demande telle que le ticket la dit alors, les demandes dont elle peut
    /// dépendre, et ce qu'a donné l'effacement.
    fn commencer_l_analyse(
        &self,
        place: AnalyseEnCours,
        seuil: &str,
    ) -> Option<(String, Vec<Ticket>, Result<(), Erreur>)> {
        let id = place.ticket;
        self.activites.sous_verrou(|occupation| {
            // À côté de demandes en développement seulement, jamais d'une autre activité.
            let developpe = |menee: &Menee| {
                matches!(menee.sujet, Sujet::Ticket(mene)
                    if self.statut(mene) == Some(Statut::EnCours))
            };
            let libre = match occupation {
                Occupation::Rien => true,
                Occupation::Seule(_) => false,
                Occupation::Demandes(menees) => menees.iter().all(developpe),
            };
            if !libre || self.en_pause() {
                return None;
            }
            let note = tickets::modifier(&self.memoire, |kanban| {
                let texte = match kanban.a_analyser(seuil) {
                    Some(ticket) if ticket.id == id => ticket.texte.clone(),
                    _ => return Err(Erreur::refus(format!("le ticket #{id} a bougé"))),
                };
                let efface = analyse::effacer(&self.memoire, id);
                // Avant de déplacer le ticket : sa place dit ce qui le précède.
                let precedentes = kanban.precedentes(id).into_iter().cloned().collect();
                kanban.commencer_l_analyse(id)?;
                // Sous le verrou du kanban : un arrêt voit le ticket et sa place ensemble.
                self.etat.interne().analyse = Some(place);
                Ok((texte, precedentes, efface))
            });
            // Kanban non écrit : la place est rendue, sinon rien ne le ferait.
            note.inspect_err(|e| {
                self.etat.interne().analyse = None;
                eprintln!("Analyse non commencée : {e}");
            })
            .ok()
        })
    }

    /// Écrit le fichier puis l'état et les dépendances, si le ticket est toujours en cours
    /// d'analyse.
    fn finir_l_analyse(&self, id: u64, commit: Option<&str>, recue: &[u64], replique: Replique) {
        let note = tickets::modifier(&self.memoire, |kanban| {
            let ticket = kanban.trouver_mut(id)?;
            if !ticket.en_analyse(EtatAnalyse::EnCours) {
                return Ok(());
            }
            let confirmee = ticket.analyse.as_ref().is_some_and(|a| a.rien_a_developper);
            let mut close = false;
            // Sans analyse lisible, la demande dépend de toute la liste reçue.
            let mut liste = recue.to_vec();
            let (etat, cause, cout, tokens) = match replique {
                Replique::Reponse {
                    texte,
                    cout,
                    tokens,
                    ..
                } => match analyse::ecrire(&self.memoire, id, commit, &texte) {
                    Ok(()) => {
                        close = confirmee && analyse::conclut_a_rien(&texte);
                        liste = analyse::dependances(&texte, recue);
                        (EtatAnalyse::Terminee, None, cout, tokens)
                    }
                    Err(e) => (EtatAnalyse::Echouee, Some(non_enregistre(&e)), cout, tokens),
                },
                Replique::Erreur {
                    cause,
                    cout,
                    tokens,
                    ..
                } => (EtatAnalyse::Echouee, Some(cause), cout, tokens),
                // Une session neuve n'en reprend aucune.
                Replique::SessionInconnue => (EtatAnalyse::Echouee, None, None, None),
            };
            // Pendant l'analyse, une demande a pu être supprimée, ou venir à dépendre de
            // celle-ci : ni l'une ni l'autre n'est gardée.
            liste.retain(|&autre| {
                kanban.trouver(autre).is_ok() && kanban.chaine(autre, id).is_none()
            });
            let ticket = kanban.trouver_mut(id)?;
            if !ticket.depend_corrige {
                ticket.depend_de = Some(liste);
            }
            ticket.analyse = Some(Analyse {
                etat,
                cause,
                cout,
                tokens,
                debut: None,
                rien_a_developper: close,
            });
            // Dans la même écriture : le développement ne le voit jamais à prendre.
            if close {
                ticket.statut = Statut::Fait;
                ticket.fini = Some(tickets::maintenant());
                ticket.pris = None;
                ticket.commande = None;
            }
            Ok(())
        });
        if let Err(e) = note {
            eprintln!("Impossible de noter l'analyse du ticket #{id} : {e}");
        }
    }

    /// Finit l'évolution si « Terminer » l'a demandé. Sinon, s'il reste une place, confie à une
    /// tâche de `menes` un ticket en cours que rien ne mène, ou le suivant de « Analyse » ou de
    /// « Prêt » si rien ne le retient. En pause, seul repart un ticket en cours qui n'en est pas la
    /// cause.
    async fn avancer(&self, menes: &mut JoinSet<()>) {
        // Tant que l'import est proposé, aucun ticket n'est traité.
        if import::possible(&self.memoire) {
            return;
        }
        // Des choix de MCP illisibles retiennent tout, sans pause : la page le dit.
        if mcp::lire(&self.memoire).is_err() {
            return;
        }
        if self.etat.interne().terminer {
            let evolution = Sujet::Activite(Activite::Evolution);
            let Some(reservation) = self.activites.reserver(evolution) else {
                return;
            };
            self.finir_l_evolution(&reservation).await;
            self.etat.interne().terminer = false;
            return;
        }
        let pause = self.en_pause();
        // Jusqu'à la prise du ticket, aucun retour ne change le projet : il part d'avant ou
        // d'après.
        let depart = self.etat.projet.read().await;
        // Lus avant le kanban : un ticket rendu entre les deux lectures y a déjà son issue.
        let occupes = self.activites.tickets_menes();
        // Un kanban illisible retient tout : la page le dit, d'après `Etat::vue`.
        let Ok(kanban) = tickets::lire(&self.memoire) else {
            return;
        };
        let places = reglages::developpements(&self.memoire);
        let choisi = if pause {
            kanban.a_reprendre(&occupes, &self.etat.retenus(), places)
        } else {
            kanban.a_developper(&occupes, places)
        };
        let Some(ticket) = choisi else {
            return;
        };
        // L'historique et la page retrouvent une commande par son heure (DEC-068) : celle d'un
        // autre ticket fait attendre la seconde suivante.
        let maintenant = Some(tickets::maintenant());
        let autre = |t: &Ticket| t.id != ticket.id && t.commande == maintenant;
        if kanban.tickets.iter().any(autre) {
            return;
        }
        let repris = ticket.statut == Statut::EnCours;
        // Une livraison, une revue, un audit et l'atelier ne tournent à côté de rien. La pause
        // est relue une fois la réservation obtenue : un arrêt a pu se glisser entre les deux.
        // Seul un ticket en cours qui n'en est pas la cause repart malgré elle.
        let reserver = || {
            let reservation = match ticket.genre {
                Genre::Demande => self.activites.reserver_une_demande(ticket.id, places),
                _ => self.activites.reserver(Sujet::Ticket(ticket.id)),
            };
            reservation
                .filter(|_| !self.en_pause() || repris && !self.etat.retenus().contains(&ticket.id))
        };
        let reservation = if repris {
            let Some(reservation) = reserver() else {
                return;
            };
            reservation
        } else {
            // Venu de « Analyse », il a déjà passé son délai.
            let de_pret = ticket.statut == Statut::Pret;
            let seuil = tickets::il_y_a(self.delai);
            if de_pret && ticket.pret.as_ref().is_some_and(|pret| *pret > seuil) {
                return;
            }
            let memoire = self.memoire.clone();
            let a_cote = !occupes.is_empty();
            // À côté d'un autre, chacun a sa copie.
            let retenu = hors_des_requetes(move || {
                Ok(empechement(&memoire)?.is_some()
                    || a_cote && !copie::possible(memoire.projet())?)
            });
            match retenu.await {
                Ok(false) => {}
                Ok(true) => {
                    drop(depart);
                    return sleep(PAS_ATTENTE).await;
                }
                Err(e) => return self.interrompre(ticket.id, &e.to_string()).await,
            }
            let Some(reservation) = reserver() else {
                drop(depart);
                return sleep(PAS_ATTENTE).await;
            };
            // Relu sous la réservation : plus aucune analyse ne commence à partir d'ici, « Prêt »
            // a pu changer d'ordre et une liste de dépendances être corrigée.
            if !self.toujours_a_developper(ticket.id) {
                return;
            }
            let manquants = match ticket.genre {
                Genre::Livraison => kanban.manquants(ticket),
                _ => Vec::new(),
            };
            if !manquants.is_empty() {
                match self.confirmer(ticket.id, &manquants).await {
                    Ok(Accord::Donne) if self.analyse_vide() => {}
                    Ok(Accord::Donne) => return,
                    Ok(Accord::Refuse) => return self.suspendre(ticket.id, Arret::Refus, ""),
                    Ok(Accord::SansObjet) => return,
                    Err(e) => return self.interrompre(ticket.id, &e.to_string()).await,
                }
            }
            reservation
        };
        self.demarrer(menes, reservation, ticket.id, depart).await;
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

    /// Prépare et prend le ticket, puis le confie à une tâche de `menes`. `depart` est rendu dès
    /// le ticket pris.
    async fn demarrer(
        &self,
        menes: &mut JoinSet<()>,
        reservation: Reservation,
        id: u64,
        depart: RwLockReadGuard<'_, ()>,
    ) {
        let memoire = self.memoire.clone();
        let chantier = match hors_des_requetes(move || preparer_le_chantier(&memoire, id)).await {
            Ok(chantier) => chantier,
            Err(e) => return self.non_prepare(id, &e).await,
        };
        let code = chantier.copie.as_ref().map(|(copie, _)| copie.code());
        let pris = self.prendre(id, chantier.repris, code).await;
        drop(depart);
        let pris = match pris {
            Ok(pris) => pris,
            Err(e) => return self.non_pris(id, &e).await,
        };
        self.etat.interne().limite_de_l_evolution = None;
        let reservation = Arc::new(reservation);
        let (traitement, sienne) = (self.clone(), reservation.clone());
        let suite = async move { traitement.mener(&sienne, id, chantier, pris).await };
        menes.spawn(self.clone().garder(reservation, id, suite));
    }

    /// Mène `suite`, la suite du ticket. Si elle panique, sa session est arrêtée et le ticket mis
    /// en pause ; sa place est rendue dans les deux cas, après la pause.
    async fn garder(
        self,
        reservation: Arc<Reservation>,
        id: u64,
        suite: impl Future<Output = ()> + Send + 'static,
    ) {
        if tokio::spawn(suite).await.is_err() {
            self.claude.arreter_session(Sujet::Ticket(id)).await;
            self.etat.interne().sessions.retain(|(mene, _)| *mene != id);
            self.interrompre(id, ERREUR_INTERNE).await;
        }
        drop(reservation);
    }

    /// Confie le ticket pris à sa session, jusqu'à son issue ou son arrêt ; un travail fini dans
    /// la copie est ensuite amené dans le projet.
    async fn mener(
        &self,
        reservation: &Reservation,
        id: u64,
        chantier: Chantier,
        (session, travail, texte): (String, Travail, String),
    ) {
        let (fin, arretee) = if chantier.fini {
            let fin = Fin {
                reussie: true,
                cause: String::new(),
                limite: None,
                blocage: None,
                introuvable: false,
            };
            (fin, false)
        } else {
            let copie = chantier.copie.as_ref().map(|(copie, _)| copie);
            let du_ticket = (travail, session.as_str(), texte.as_str());
            let (fin, arretee) = self
                .mener_la_session(reservation, id, copie, du_ticket, || self.fini(id))
                .await;
            if let Some(copie) = copie {
                reporter(&self.memoire, copie, id);
            }
            (fin, arretee)
        };
        // Arrêté pendant le ticket : il reste dans « Développement » et sera repris au lancement suivant.
        if self.claude.arrete() {
            return;
        }
        match self.statut(id) {
            Some(Statut::Fait) => {}
            Some(Statut::EnCours) if arretee => {
                if let Err(e) = self.etat.arreter(&self.memoire, id) {
                    self.interrompre(id, &e.to_string()).await;
                }
            }
            Some(Statut::EnCours) if self.fini(id) => {
                if let Some((copie, verrou)) = chantier.copie {
                    return self.amener(reservation, copie, verrou, id).await;
                }
            }
            Some(Statut::EnCours) => {
                let cause = if fin.reussie {
                    SANS_VERDICT
                } else {
                    &fin.cause
                };
                self.couper(id, cause, fin.limite, fin.blocage.is_some())
                    .await;
            }
            _ => {
                let kanban = tickets::lire(&self.memoire).unwrap_or_default();
                let cause = kanban.trouver(id).ok().and_then(|t| t.cause.as_deref());
                self.suspendre(id, Arret::Echec, cause.unwrap_or_default());
            }
        }
        if let Some((copie, verrou)) = chantier.copie {
            // Le nettoyage passe la copie tenue.
            drop(verrou);
            let _seul = self.etat.projet.write().await;
            nettoyer(&copie);
        }
    }

    /// Mène la session de ce ticket, relancée une fois si elle se bloque, ou si elle réussit
    /// sans que `fini` dise le travail fait ; son journal se lit tant qu'elle tourne. `copie` est
    /// celle où elle travaille. Rend sa fin, et vrai si elle a été arrêtée.
    async fn mener_la_session(
        &self,
        reservation: &Reservation,
        id: u64,
        copie: Option<&Copie>,
        (travail, session, texte): (Travail, &str, &str),
        fini: impl Fn() -> bool,
    ) -> (Fin, bool) {
        let memoire = copie.and_then(|copie| copie.memoire_de(id)).map(Arc::new);
        let memoire = memoire.unwrap_or_else(|| self.memoire.clone());
        let menee = (id, session.to_string());
        self.etat.interne().sessions.push(menee);
        let lancee = Session {
            travail,
            id: session,
            reprise: false,
            texte,
            dire: &au_terminal,
        };
        // Sorti de « Développement », fait ou bloqué, le ticket n'attend plus rien d'elle.
        let termine = || fini() || self.statut(id) != Some(Statut::EnCours);
        let demande = |cause: Option<&str>| match cause {
            None => RELANCE.to_string(),
            Some(cause) => activites::apres_blocage(
                cause,
                ", finis, puis donne le verdict avec kanban.sh, comme demandé.",
            ),
        };
        let (fin, arretee) = reservation
            .mener_et_relancer(lancee, termine, true, demande, &memoire)
            .await;
        // Avant de publier l'issue : la page ne propose plus de lire le journal.
        self.etat.interne().sessions.retain(|(mene, _)| *mene != id);
        (fin, arretee)
    }

    /// Le ticket n'a pas pu commencer : noté sur lui, sauf si l'humain vient de le retirer de
    /// « Prêt ».
    async fn non_pris(&self, id: u64, erreur: &Erreur) {
        if matches!(
            self.statut(id),
            Some(Statut::Pret | Statut::Analyse | Statut::EnCours)
        ) {
            self.interrompre(id, &erreur.to_string()).await;
        }
    }

    /// La copie n'a pas pu lui être donnée. Repris, il revient quand même dans « À trier », son
    /// suivi fermé.
    async fn non_prepare(&self, id: u64, erreur: &Erreur) {
        let commence = tickets::lire(&self.memoire).is_ok_and(|kanban| {
            kanban
                .trouver(id)
                .is_ok_and(|t| t.statut == Statut::EnCours && t.travail.is_some())
        });
        if !commence {
            return self.non_pris(id, erreur).await;
        }
        let cause = erreur.to_string();
        if let Err(e) = tickets::bloquer(&self.memoire, &self.memoire, id, &cause) {
            eprintln!("Impossible de noter pourquoi le ticket #{id} s'est arrêté : {e}");
        }
        self.suspendre(id, Arret::Echec, &cause);
    }

    /// Le travail du ticket est dans le projet : le ticket passe dans « Fait », la copie s'en
    /// défait, puis la note du retour est oubliée.
    fn ranger(&self, copie: &Copie, id: u64) {
        let range = tickets::modifier(&self.memoire, |kanban| {
            // Rangé avant une coupure, il n'y a plus rien à faire.
            let a_ranger = kanban
                .trouver(id)
                .is_ok_and(|t| t.statut == Statut::EnCours && t.travail == Some(EtatTravail::Fini));
            if a_ranger {
                // Une note illisible ne retient pas un travail déjà arrivé.
                let fusion = fusion::resultat(copie, id).unwrap_or_default();
                kanban.ranger_le_ramene(id, fusion)?;
            }
            Ok(())
        });
        // La note reste : le lancement suivant rangera le ticket.
        if let Err(e) = range {
            return eprintln!("Impossible de ranger le ticket #{id} : {e}");
        }
        nettoyer(copie);
        if let Err(e) = retour::oublier(copie) {
            eprintln!("Impossible d'oublier le retour du ticket #{id} : {e}");
        }
    }

    /// Le ticket revient dans « À trier », son travail toujours fini, et le traitement se met en
    /// pause.
    fn retour_bloque(&self, id: u64, cause: &str) {
        let note = tickets::modifier(&self.memoire, |kanban| {
            if kanban.trouver(id)?.statut == Statut::EnCours {
                kanban.renvoyer(id, cause)?;
            }
            Ok(())
        });
        if let Err(e) = note {
            eprintln!("Impossible de noter pourquoi le ticket #{id} n'est pas ramené : {e}");
        }
        self.suspendre(id, Arret::Retour, cause);
    }

    /// La session `improve` sans demande, qui reprend l'évolution inachevée.
    async fn finir_l_evolution(&self, reservation: &Reservation) {
        let session = match memoire::uuid() {
            Ok(session) => session,
            Err(e) => return eprintln!("Impossible de finir l'évolution : {e}"),
        };
        let texte = format!("/factory:{}", Genre::Demande.commande());
        let lancee = Session {
            travail: Travail::Evolution,
            id: &session,
            reprise: false,
            texte: &texte,
            dire: &au_terminal,
        };
        // Ni tâche à faire ni suivi resté ouvert.
        let finie = || {
            tickets::tache_a_faire(&self.memoire).is_ok_and(|tache| tache.is_none())
                && tickets::commande_libre(&self.memoire).is_ok_and(|suivi| suivi.is_none())
        };
        let (fin, _) = reservation.mener_seule(lancee, finie, &self.memoire).await;
        // Arrêté pendant la session : « Terminer » sera proposé au lancement suivant.
        if self.claude.arrete() {
            return;
        }
        let statut = if fin.reussie {
            "terminé"
        } else {
            eprintln!("L'évolution n'est pas finie : {}", fin.cause);
            self.etat.interne().limite_de_l_evolution = fin.limite;
            "échec"
        };
        // Resté ouvert, le suivi de la session retiendrait les tickets.
        let memoire = self.memoire.clone();
        let commande = Genre::Demande.commande();
        let ferme =
            hors_des_requetes(move || tickets::fermer_commande_libre(&memoire, commande, statut));
        if let Err(e) = ferme.await {
            eprintln!("Impossible de fermer le suivi de l'évolution : {e}");
        }
    }

    /// Passe le ticket dans « Développement » : l'identifiant de sa session, son travail et sa
    /// demande. `code` est la copie où il se développe.
    async fn prendre(
        &self,
        id: u64,
        repris: bool,
        code: Option<PathBuf>,
    ) -> Result<(String, Travail, String), Erreur> {
        let session = memoire::uuid().map_err(|e| Erreur::Panne(e.to_string()))?;
        let memoire = self.memoire.clone();
        let scripts = self.claude.scripts();
        let kabiri = self.claude.kabiri().to_path_buf();
        hors_des_requetes(move || {
            let du_ticket = Memoire::de(code.as_deref().unwrap_or(memoire.projet()));
            let (kanban, _) =
                tickets::prendre(&memoire, &du_ticket, &scripts, &kabiri, id, Some(&session))?;
            let ticket = kanban.trouver(id)?;
            let texte = tickets::demande_de_session(ticket, &scripts, &kabiri, memoire.projet())?;
            // Un fichier absent ou illisible : le ticket est développé sans analyse.
            let terminee = |a: &Analyse| a.etat == EtatAnalyse::Terminee;
            let analyse = ticket.analyse.as_ref().is_some_and(terminee)
                && matches!(analyse::lire(&memoire, id), Ok(Some(_)));
            let travail = Travail::Ticket {
                id,
                genre: ticket.genre,
                repris,
                analyse,
                copie: code.is_some(),
            };
            Ok((session, travail, texte))
        })
        .await
    }

    /// Note sur le ticket pourquoi il s'est arrêté, puis met en pause. Encore dans « Prêt » ou
    /// « Analyse », il revient dans « À trier » : resté en tête, il bloquerait la file.
    async fn interrompre(&self, id: u64, cause: &str) {
        self.couper(id, cause, None, false).await;
    }

    /// Comme `interrompre`, avec la limite d'usage qui a coupé sa session, ou `bloquee` si
    /// elle l'a été par un blocage.
    async fn couper(&self, id: u64, cause: &str, limite: Option<Limite>, bloquee: bool) {
        let note = tickets::modifier(&self.memoire, |kanban| {
            if matches!(kanban.trouver(id)?.statut, Statut::Pret | Statut::Analyse) {
                return kanban.renvoyer(id, cause);
            }
            kanban.trouver_mut(id)?.cause = Some(cause.to_string());
            Ok(())
        });
        if let Err(e) = note {
            eprintln!("Impossible de noter pourquoi le ticket #{id} s'est arrêté : {e}");
        }
        match (self.statut(id), limite) {
            (Some(Statut::EnCours), Some(limite)) => {
                self.etat.suspendre_a_la_limite(&self.memoire, id, limite);
            }
            (Some(Statut::EnCours), None) if bloquee => self.suspendre(id, Arret::Blocage, cause),
            (Some(Statut::EnCours), None) => self.suspendre(id, Arret::Coupure, cause),
            _ => self.suspendre(id, Arret::Echec, cause),
        }
    }

    fn suspendre(&self, ticket: u64, genre: Arret, cause: &str) {
        self.etat.suspendre(&self.memoire, ticket, genre, cause);
    }

    fn en_pause(&self) -> bool {
        self.etat.en_pause(&self.memoire)
    }

    /// `id`, réservé, est toujours le ticket à prendre.
    fn toujours_a_developper(&self, id: u64) -> bool {
        let mut autres = self.activites.tickets_menes();
        autres.retain(|&mene| mene != id);
        let places = reglages::developpements(&self.memoire);
        let choisi =
            |k: tickets::Kanban| k.a_developper(&autres, places).is_some_and(|t| t.id == id);
        tickets::lire(&self.memoire).is_ok_and(choisi)
    }

    fn analyse_vide(&self) -> bool {
        tickets::lire(&self.memoire).is_ok_and(|k| k.premier(Statut::Analyse).is_none())
    }

    fn statut(&self, id: u64) -> Option<Statut> {
        let kanban = tickets::lire(&self.memoire).ok()?;
        kanban.trouver(id).ok().map(|t| t.statut)
    }

    /// La session a dit fini un travail qui reste à ramener.
    fn fini(&self, id: u64) -> bool {
        tickets::lire(&self.memoire).is_ok_and(|kanban| {
            kanban
                .trouver(id)
                .is_ok_and(|t| t.travail == Some(EtatTravail::Fini))
        })
    }
}

/// Une demande se développe dans la copie, si le projet s'y prête : neuve, la copie est préparée,
/// sinon son travail gardé lui est rendu. Un ticket commencé dans le projet y finit.
fn preparer_le_chantier(memoire: &Memoire, id: u64) -> Result<Chantier, Erreur> {
    // Avant la copie, qui reçoit l'analyse du ticket.
    oublier_l_ancienne_analyse(memoire, id)?;
    let kanban = tickets::lire(memoire)?;
    let ticket = kanban.trouver(id)?;
    let commence = ticket.statut == Statut::EnCours;
    let neuf = ticket.travail.is_none();
    let projet = memoire.projet();
    let dans_la_copie =
        !neuf || (!commence && ticket.genre == Genre::Demande && copie::possible(projet)?);
    let copie = if dans_la_copie {
        let copie = copie::du_projet(projet)
            .ok_or_else(|| Erreur::Panne(copie::SANS_DOSSIER_D_ETAT.to_string()))?;
        Some(copie.reserver(id, neuf, ticket.discussion.as_deref())?)
    } else {
        None
    };
    Ok(Chantier {
        copie,
        repris: commence || !neuf,
        fini: ticket.travail == Some(EtatTravail::Fini),
    })
}

/// Porte le compteur du projet aux numéros écrits dans la mémoire du ticket.
fn relever(memoire: &Memoire, copie: &Copie, id: u64) {
    if let Some(du_ticket) = copie.memoire_de(id)
        && let Err(e) = numeros::relever(memoire, &du_ticket)
    {
        eprintln!("Impossible de relever les numéros du ticket #{id} : {e}");
    }
}

/// À chaque fin d'un ticket de la copie : ses numéros, son suivi et son historique.
fn reporter(memoire: &Memoire, copie: &Copie, id: u64) {
    relever(memoire, copie, id);
    if let Err(e) = retour::reporter_le_suivi(copie, memoire.projet(), id) {
        eprintln!("Impossible de reporter le suivi du ticket #{id} : {e}");
    }
}

fn nettoyer(copie: &Copie) {
    if let Err(e) = copie.nettoyer_les_abandonnes() {
        eprintln!("Impossible d'effacer le travail abandonné : {e}");
    }
}

/// Un ticket de « Prêt » part sans analyse : celle d'un passage précédent est effacée. Un ticket
/// venu de « Analyse », repris, ou dont le travail est gardé, garde la sienne.
fn oublier_l_ancienne_analyse(memoire: &Memoire, id: u64) -> Result<(), Erreur> {
    tickets::modifier(memoire, |kanban| {
        let ticket = kanban.trouver_mut(id)?;
        let neuf = ticket.statut == Statut::Pret && ticket.travail.is_none();
        if neuf && ticket.analyse.take().is_some() {
            // Un fichier resté là ne retient pas le ticket : sa session ne le reçoit pas.
            if let Err(e) = analyse::effacer(memoire, id) {
                eprintln!("Impossible d'effacer l'ancienne analyse du ticket #{id} : {e}");
            }
        }
        Ok(())
    })
}

/// La cause d'une analyse dont le texte n'a pas de fichier.
fn non_enregistre(erreur: &Erreur) -> String {
    format!("Le texte n'a pas pu être enregistré : {erreur}")
}

/// Git et les scripts bloquent : hors des fils qui servent les requêtes.
pub(crate) async fn hors_des_requetes<T: Send + 'static>(
    travail: impl FnOnce() -> Result<T, Erreur> + Send + 'static,
) -> Result<T, Erreur> {
    tokio::task::spawn_blocking(travail)
        .await
        .unwrap_or_else(|e| Err(Erreur::Panne(e.to_string())))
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

    fn activites(memoire: &Memoire) -> Arc<Activites> {
        let partagee = Arc::new(Memoire::de(memoire.projet()));
        let claude = Claude::new(
            "claude".into(),
            "kabiri".into(),
            memoire.projet().to_path_buf(),
            partagee.clone(),
            None,
        );
        Arc::new(Activites::new(partagee, Arc::new(claude)))
    }

    fn causes(etat: &Etat, memoire: &Memoire) -> Value {
        etat.vue(memoire, &activites(memoire)).expect("vue")
    }

    fn mettre_dans_pret(memoire: &Memoire) {
        let saisie = tickets::Saisie {
            texte: Some("trier".to_string()),
            statut: Some(Statut::Pret.nom().to_string()),
            ..Default::default()
        };
        tickets::modifier(memoire, |kanban| kanban.creer(&saisie, memoire.projet()))
            .expect("ticket");
    }

    fn cause(ticket: u64, genre: &str, cause: &str) -> Value {
        json!({"ticket": ticket, "genre": genre, "cause": cause})
    }

    #[test]
    fn REQ097_AC5_les_deux_causes_sont_gardees_et_une_seule_levee_suffit() {
        let memoire = crate::memoire_de_test("pause-a-deux-causes");
        let etat = Etat::default();
        etat.suspendre(&memoire, 41, Arret::Echec, "test rouge");
        etat.suspendre(&memoire, 43, Arret::Coupure, "limite");
        let premiere = cause(41, "echec", "test rouge");
        let seconde = cause(43, "coupure", "limite");
        let vue = causes(&etat, &memoire);
        assert_eq!(vue["pauses"], json!([premiere, seconde]));
        // Le même ticket remplace sa cause, à sa place.
        etat.suspendre(&memoire, 41, Arret::Demande, "arrêté");
        let remplacee = cause(41, "demande", "arrêté");
        assert_eq!(
            causes(&etat, &memoire)["pauses"],
            json!([remplacee, seconde])
        );
        etat.continuer().expect("continuer");
        let vue = causes(&etat, &memoire);
        assert_eq!(vue["pauses"], json!([]));
        assert!(etat.continuer().is_err(), "levée en une fois");

        // Au même instant.
        let depart = std::sync::Barrier::new(2);
        std::thread::scope(|portee| {
            for id in [41, 43] {
                let (etat, memoire, depart) = (&etat, &memoire, &depart);
                portee.spawn(move || {
                    depart.wait();
                    etat.suspendre(memoire, id, Arret::Echec, "x");
                });
            }
        });
        let vue = causes(&etat, &memoire);
        let tickets = vue["pauses"].as_array().expect("causes").iter();
        let mut tickets: Vec<_> = tickets.filter_map(|c| c["ticket"].as_u64()).collect();
        tickets.sort_unstable();
        assert_eq!(tickets, [41, 43]);
    }

    #[test]
    fn REQ014_AC2_la_pause_a_deux_causes_se_leve_en_une_fois() {
        let memoire = crate::memoire_de_test("pause-levee");
        let etat = Etat::default();
        let deux_echecs = || {
            etat.suspendre(&memoire, 41, Arret::Echec, "a");
            etat.suspendre(&memoire, 43, Arret::Echec, "b");
            assert!(etat.en_pause(&memoire));
        };
        deux_echecs();
        etat.continuer().expect("continuer");
        assert!(!etat.en_pause(&memoire), "« Continuer »");
        deux_echecs();
        mettre_dans_pret(&memoire);
        assert!(!etat.en_pause(&memoire), "un ticket mis dans « Prêt »");
        assert_eq!(causes(&etat, &memoire)["pauses"], json!([]));

        // Mis entre deux échecs, il lève la première cause, pas la seconde.
        etat.suspendre(&memoire, 41, Arret::Echec, "a");
        mettre_dans_pret(&memoire);
        etat.suspendre(&memoire, 43, Arret::Echec, "b");
        assert!(etat.en_pause(&memoire));
        assert_eq!(
            causes(&etat, &memoire)["pauses"],
            json!([cause(43, "echec", "b")])
        );
    }

    fn limiter(etat: &Etat, memoire: &Memoire, ticket: u64, fin: Option<&str>) {
        let limite = Limite {
            nom: "Limite de 5 h atteinte".to_string(),
            fin: fin.map(str::to_string),
        };
        etat.suspendre_a_la_limite(memoire, ticket, limite);
    }

    fn cause_de_limite(ticket: u64, fin: &str) -> Value {
        json!({"ticket": ticket, "genre": "limite", "cause": "Limite de 5 h atteinte", "fin": fin})
    }

    const LOIN: &str = "2100-01-01T00:00:00Z";

    #[test]
    fn REQ014_AC2_AC25_un_ticket_mis_dans_pret_ne_leve_rien_tant_qu_une_limite_attend() {
        let memoire = crate::memoire_de_test("pause-limite");
        let etat = Etat::default();
        etat.suspendre(&memoire, 41, Arret::Echec, "a");
        limiter(&etat, &memoire, 43, Some(LOIN));
        mettre_dans_pret(&memoire);
        assert!(etat.en_pause(&memoire));
        let toutes = json!([cause(41, "echec", "a"), cause_de_limite(43, LOIN)]);
        assert_eq!(causes(&etat, &memoire)["pauses"], toutes);
        // Mis avant une autre cause, il ne lève rien non plus.
        mettre_dans_pret(&memoire);
        etat.suspendre(&memoire, 44, Arret::Echec, "b");
        assert_eq!(etat.retenus(), [41, 43, 44]);
        etat.continuer().expect("« Continuer » lève la limite");
        assert!(!etat.en_pause(&memoire));

        // Ni après la reprise : l'heure venue, l'autre cause reste.
        etat.suspendre(&memoire, 41, Arret::Echec, "a");
        limiter(&etat, &memoire, 43, Some(&tickets::il_y_a(60)));
        mettre_dans_pret(&memoire);
        assert!(etat.en_pause(&memoire));
        assert_eq!(etat.retenus(), [41]);
        assert!(etat.en_pause(&memoire));
        // Un ticket mis depuis la lève, comme d'habitude.
        mettre_dans_pret(&memoire);
        assert!(!etat.en_pause(&memoire));
    }

    #[test]
    fn REQ014_AC26_chaque_limite_part_seule_a_son_heure_apres_30_secondes() {
        let memoire = crate::memoire_de_test("pause-limite-heure");
        let etat = Etat::default();
        let (passee, trop_tot) = (tickets::il_y_a(31), tickets::il_y_a(10));
        limiter(&etat, &memoire, 41, Some(&trop_tot));
        assert!(etat.en_pause(&memoire), "30 secondes après l'heure");
        assert_eq!(etat.retenus(), [41]);

        // L'autre cause garde la pause ; le ticket de la limite n'est plus retenu.
        etat.suspendre(&memoire, 43, Arret::Echec, "b");
        limiter(&etat, &memoire, 41, Some(&passee));
        assert!(etat.en_pause(&memoire));
        assert_eq!(
            causes(&etat, &memoire)["pauses"],
            json!([cause(43, "echec", "b")])
        );
        etat.continuer().expect("continuer");

        // Deux limites : seule l'échue part, puis la pause avec la dernière cause.
        limiter(&etat, &memoire, 41, Some(&passee));
        limiter(&etat, &memoire, 43, Some(LOIN));
        assert!(etat.en_pause(&memoire));
        assert_eq!(etat.retenus(), [43]);
        limiter(&etat, &memoire, 43, Some(&passee));
        assert!(!etat.en_pause(&memoire), "plus aucune cause");
    }

    #[test]
    fn REQ097_AC5_une_limite_garde_sa_cause_a_cote_de_l_autre() {
        let memoire = crate::memoire_de_test("pause-limite-deux-causes");
        let etat = Etat::default();
        limiter(&etat, &memoire, 41, Some(LOIN));
        limiter(&etat, &memoire, 43, None);
        // Sans heure : la pause d'une session coupée, qui ne porte pas de fin.
        let coupure = cause(43, "coupure", "limite de 5 h atteinte");
        assert_eq!(
            causes(&etat, &memoire)["pauses"],
            json!([cause_de_limite(41, LOIN), coupure])
        );
        etat.continuer().expect("continuer");
        assert_eq!(causes(&etat, &memoire)["pauses"], json!([]));
        // Sans heure seule, un ticket mis dans « Prêt » la lève.
        limiter(&etat, &memoire, 43, None);
        mettre_dans_pret(&memoire);
        assert!(!etat.en_pause(&memoire));
    }

    #[test]
    fn REQ014_AC6_REQ097_AC3_l_arret_trouve_sa_cause_derriere_une_autre() {
        let memoire = crate::memoire_de_test("pause-arret");
        mettre_dans_pret(&memoire);
        tickets::modifier(&memoire, |kanban| {
            kanban.trouver_mut(1)?.statut = Statut::EnCours;
            Ok(())
        })
        .expect("en cours");
        let etat = Etat::default();
        etat.suspendre(&memoire, 43, Arret::Echec, "b");
        etat.arreter_le_ticket(&memoire, &activites(&memoire), 1)
            .expect("arrêt");
        assert_eq!(
            causes(&etat, &memoire)["pauses"],
            json!([
                cause(43, "echec", "b"),
                cause(1, "demande", tickets::ARRETE)
            ])
        );
    }

    #[test]
    fn REQ096_AC7_les_fichiers_d_un_retour_ne_passent_pas_pour_ceux_de_l_humain() {
        let memoire = crate::memoire_de_test("fichiers-d-un-retour");
        let projet = memoire.projet().to_path_buf();
        tickets::git_reussi(&projet, &["init", "--quiet"]).expect("dépôt");
        std::fs::create_dir_all(memoire.chemin("factory")).expect("dossier");
        memoire
            .ecrire("factory/plan.md", "Produit: demo\n", 0o644)
            .expect("plan");
        std::fs::write(projet.join("tri.rs"), "tri").expect("fichier");
        let etat = Etat::default();
        let retour = etat.projet.try_write().expect("libre");
        assert_eq!(causes(&etat, &memoire)["attente"], Value::Null);
        drop(retour);
        // Un départ, lui, ne change rien au dossier principal : l'attente se dit.
        let _depart = etat.projet.try_read().expect("libre");
        let attente = &causes(&etat, &memoire)["attente"];
        assert_eq!(attente["genre"], "fichiers");
        assert_eq!(attente["fichiers"], json!(["tri.rs"]));
    }

    #[test]
    fn REQ097_AC1_chaque_ticket_mene_a_sa_session() {
        let memoire = crate::memoire_de_test("sessions-menees");
        let etat = Etat::default();
        etat.interne().sessions = vec![(41, "a".to_string()), (43, "b".to_string())];
        assert_eq!(etat.session_de(41).as_deref(), Some("a"));
        assert_eq!(etat.session_de(43).as_deref(), Some("b"));
        assert_eq!(etat.session_de(42), None);
        let vue = causes(&etat, &memoire);
        assert_eq!(vue["sessions"], json!([41, 43]));
    }
}
