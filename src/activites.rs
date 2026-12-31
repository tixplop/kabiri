//! Ce qui est mené, une activité seule ou des demandes en développement, et ce que la page mène :
//! l'atelier, qu'elle commence, arrête et reprend, la construction et la prise en
//! charge. L'état de l'atelier est dans `factory/suivis/atelier.json` jusqu'à l'atelier suivant ;
//! sa phase vient de la spec qu'il écrit. `factory/suivis/construction` dit qu'une construction
//! n'est pas livrée, `factory/suivis/prise-en-charge` qu'une prise en charge n'est pas finie.

use std::fs;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::claude::{Claude, Fin, Session, Travail, au_terminal};
use crate::mcp;
use crate::memoire::{self, Memoire, PRISE_EN_CHARGE};
use crate::prise_en_charge;
use crate::questions::{Activite, Sujet};
use crate::retour;
use crate::suivi::{self, Contexte};
use crate::tickets::{self, Erreur, EtatAnalyse, Statut, Ticket};
use crate::traitement::hors_des_requetes;
use crate::veille::{Interruption, Limite};

const ATELIER: Sujet = Sujet::Activite(Activite::Atelier);
const CONSTRUIRE: Sujet = Sujet::Activite(Activite::Construction);
const PRENDRE: Sujet = Sujet::Activite(Activite::PriseEnCharge);
/// La commande de la factory qui prend en charge un projet existant.
const ADOPT: &str = "adopt";
const PAS_FINIE: &str = "La prise en charge n'est pas finie. Reprends-la d'abord.";
const UNE_PRISE: &str = "Une prise en charge est en cours.";
/// La commande de la factory qui mène l'atelier.
const IDEATE: &str = "ideate";
const ETAT: &str = "factory/suivis/atelier.json";
/// Les phases de `factory:ideate`, dans l'ordre.
const PHASES: [&str; 7] = [
    "Problème",
    "Périmètre",
    "Comportements",
    "Contraintes",
    "Interface",
    "Relecture",
    "Validation",
];
/// La ligne d'une spec dont l'atelier n'est pas validé, et celle d'une spec validée.
const EN_COURS: &str = "Atelier: en cours";
const TERMINE: &str = "Atelier: terminé";
/// La commande de la factory qui construit le produit.
const BUILD: &str = "build";
/// Présent tant que la construction lancée par Kabiri n'a rien livré : sur sa première ligne, les
/// versions que le projet avait avant elle ; puis la cause de son interruption, vide pendant sa
/// session. `etat.sh` de la factory lit la première ligne.
const CONSTRUCTION: &str = "factory/suivis/construction";
const KABIRI_ARRETE: &str = "Kabiri s'est arrêté";
const UNE_CONSTRUCTION: &str = "Une construction est en cours.";
/// Entre deux contrôles d'une réservation qui doit être rendue.
const PAS_ARRET: Duration = Duration::from_millis(20);

/// L'atelier commencé depuis la page.
#[derive(Default, Serialize, Deserialize)]
struct Atelier {
    idee: String,
    /// Le début du suivi de sa session, tant qu'elle n'est pas close.
    debut: Option<String>,
    /// Le coût estimé de ses sessions closes, en dollars.
    cout: f64,
    /// Les tokens de ces sessions ; absents s'ils sont inconnus, et alors pour toujours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tokens: Option<u64>,
    /// Pourquoi sa dernière session s'est coupée ; vide sinon.
    cause: String,
    /// La limite d'usage qui a coupé sa dernière session ; `cause` est alors son nom.
    #[serde(skip_serializing_if = "Option::is_none")]
    limite: Option<Limite>,
    /// Sa dernière session s'est bloquée ; `cause` est alors celle du blocage.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    bloquee: bool,
    /// Les specs validées avant lui : elles ne le valident pas.
    validees: Vec<PathBuf>,
    /// Sa spec, une fois validé : la page la montre jusqu'à l'atelier suivant.
    validee: Option<PathBuf>,
}

/// Une activité menée, et de quoi lui demander de s'arrêter.
pub(crate) struct Menee {
    pub(crate) sujet: Sujet,
    arret: Arc<Notify>,
}

/// Ce que Kabiri mène.
#[derive(Default)]
pub(crate) enum Occupation {
    #[default]
    Rien,
    /// Une activité qui ne tourne à côté d'aucune autre : une livraison, une revue et un audit en
    /// sont.
    Seule(Menee),
    /// Les demandes en développement, jamais vide.
    Demandes(Vec<Menee>),
}

impl Occupation {
    fn menees(&self) -> &[Menee] {
        match self {
            Self::Rien => &[],
            Self::Seule(menee) => std::slice::from_ref(menee),
            Self::Demandes(menees) => menees,
        }
    }

    fn sujets(&self) -> Vec<Sujet> {
        self.menees().iter().map(|m| m.sujet).collect()
    }

    fn menee(&self, sujet: Sujet) -> Option<&Menee> {
        self.menees().iter().find(|m| m.sujet == sujet)
    }
}

pub(crate) struct Activites {
    memoire: Arc<Memoire>,
    claude: Arc<Claude>,
    occupation: Mutex<Occupation>,
}

/// L'activité réservée, jusqu'à l'abandon de cette valeur.
pub(crate) struct Reservation {
    activites: Arc<Activites>,
    sujet: Sujet,
    arret: Arc<Notify>,
}

impl Reservation {
    /// Mène la session ou la commande de cette activité jusqu'à sa fin, ou l'arrêt demandé : sa
    /// fin, et vrai si elle a été arrêtée.
    pub(crate) async fn mener<T>(&self, session: impl Future<Output = T>) -> (T, bool) {
        mener(&self.activites.claude, self.sujet, &self.arret, session).await
    }

    /// Mène cette session de travail, relancée une fois dans la même conversation si elle se
    /// bloque, ou, avec `sans_verdict`, si elle réussit sans que le travail soit fini : sa fin, et
    /// vrai si elle a été arrêtée. `demande` donne ce que reçoit la relance, avec la cause du
    /// blocage s'il y en a un. Les messages vont dans le suivi ouvert de `memoire`. Un travail
    /// fini malgré un blocage rend une fin réussie.
    pub(crate) async fn mener_et_relancer(
        &self,
        session: Session<'_>,
        fini: impl Fn() -> bool,
        sans_verdict: bool,
        demande: impl Fn(Option<&str>) -> String,
        memoire: &Arc<Memoire>,
    ) -> (Fin, bool) {
        let claude = &self.activites.claude;
        // Une surveillance impossible est dite une fois, relance comprise.
        let dite = AtomicBool::new(false);
        let dire = |message: &str| {
            if !dite.swap(true, Ordering::Relaxed) {
                let (memoire, message) = (memoire.clone(), message.to_string());
                tokio::task::spawn_blocking(move || alerter(&memoire, &message));
            }
        };
        let session = Session {
            dire: &dire,
            ..session
        };
        let (mut fin, arretee) = self.mener(claude.session(session)).await;
        let a_relancer = fin.blocage.is_some() || (sans_verdict && fin.reussie);
        if arretee || !a_relancer || claude.arrete() {
            return (fin, arretee);
        }
        if fini() {
            return (finie(fin), false);
        }
        // Un arrêt demandé depuis la fin de la session.
        if self.attendre(std::future::ready(())).await.is_none() {
            return (fin, true);
        }
        let bloquee = fin.blocage.is_some().then(|| fin.cause.clone());
        if let Some(cause) = &bloquee {
            let message = format!("Session bloquée : {cause}. Kabiri la relance.");
            dire_au_suivi(memoire, message).await;
        }
        let texte = demande(bloquee.as_deref());
        let relancee = Session {
            reprise: true,
            texte: &texte,
            ..session
        };
        let (mut relance, arretee) = self.mener(claude.session(relancee)).await;
        if arretee || claude.arrete() {
            return (relance, arretee);
        }
        if relance.blocage.is_some() {
            if fini() {
                return (finie(relance), false);
            }
            relance.cause.push_str(", même après une relance");
            let cause = &relance.cause;
            let message = format!("Session bloquée : {cause}. Kabiri l'a arrêtée.");
            dire_au_suivi(memoire, message).await;
        } else if relance.introuvable && bloquee.is_some() {
            fin.cause
                .push_str(", et la session n'a pas pu être reprise");
            let message = format!("Session bloquée : {}.", fin.cause);
            dire_au_suivi(memoire, message).await;
            return (fin, false);
        }
        (relance, false)
    }

    /// Comme `mener_et_relancer`, pour une session que seul un blocage relance, et sans verdict à
    /// donner : atelier, construction, prise en charge et évolution.
    pub(crate) async fn mener_seule(
        &self,
        session: Session<'_>,
        fini: impl Fn() -> bool,
        memoire: &Arc<Memoire>,
    ) -> (Fin, bool) {
        let demande = |cause: Option<&str>| apres_blocage(cause.unwrap_or_default(), " et finis.");
        self.mener_et_relancer(session, fini, false, demande, memoire)
            .await
    }

    /// Attend sans rien mener, à la différence de `mener` : l'arrêt demandé, l'attente est
    /// abandonnée et rien n'est rendu.
    pub(crate) async fn attendre<T>(&self, attente: impl Future<Output = T>) -> Option<T> {
        tokio::select! {
            biased;
            () = self.arret.notified() => None,
            fait = attente => Some(fait),
        }
    }
}

/// Mène la session de ce sujet jusqu'à sa fin, ou jusqu'à ce que `arret` le demande : sa fin, et
/// vrai si elle a été arrêtée. Un arrêt demandé avant son lancement n'est pas perdu.
pub(crate) async fn mener<T>(
    claude: &Claude,
    sujet: Sujet,
    arret: &Notify,
    session: impl Future<Output = T>,
) -> (T, bool) {
    tokio::pin!(session);
    tokio::select! {
        // La session d'abord : lancée, elle peut être arrêtée.
        biased;
        fin = &mut session => (fin, false),
        () = arret.notified() => {
            let (_, fin) = tokio::join!(claude.arreter_session(sujet), session);
            (fin, true)
        }
    }
}

/// Ce que reçoit la relance d'une session arrêtée pour ce blocage ; `suite` finit la demande de
/// reprendre.
pub(crate) fn apres_blocage(cause: &str, suite: &str) -> String {
    format!(
        "Kabiri a arrêté cette session, bloquée : {cause}. Les commandes et les sous-agents en cours ont été arrêtés. Reprends là où tu en étais{suite}"
    )
}

/// La fin d'une session dont le travail est fini : bloquée, elle suit l'issue d'une réussite.
fn finie(mut fin: Fin) -> Fin {
    if fin.blocage.take().is_some() {
        fin.reussie = true;
    }
    fin
}

/// Écrit une alerte dans le suivi ouvert de `memoire` ; sans lui, ou s'il refuse, dans le
/// terminal. Bloque.
fn alerter(memoire: &Memoire, message: &str) {
    if tickets::suivi_ouvert(memoire).is_some() {
        let mut contexte = Contexte::de_l_environnement();
        // Kabiri n'est pas une session de la commande.
        contexte.session.clear();
        let demande = ["message", "alerte", message].map(String::from);
        match suivi::tenir(memoire, &contexte, &demande) {
            Ok(_) => return,
            Err(e) => eprintln!("Impossible d'écrire dans le suivi : {e}"),
        }
    }
    au_terminal(message);
}

/// Comme `alerter`, hors des requêtes ; un échec n'empêche rien.
async fn dire_au_suivi(memoire: &Arc<Memoire>, message: String) {
    let memoire = memoire.clone();
    let _ = hors_des_requetes(move || {
        alerter(&memoire, &message);
        Ok(())
    })
    .await;
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let mut occupation = self.activites.occupation();
        match &mut *occupation {
            Occupation::Demandes(menees) => {
                menees.retain(|m| m.sujet != self.sujet);
                if menees.is_empty() {
                    *occupation = Occupation::Rien;
                }
            }
            _ => *occupation = Occupation::Rien,
        }
    }
}

impl Activites {
    pub fn new(memoire: Arc<Memoire>, claude: Arc<Claude>) -> Self {
        Self {
            memoire,
            claude,
            occupation: Mutex::default(),
        }
    }

    fn occupation(&self) -> MutexGuard<'_, Occupation> {
        self.occupation
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn occupee(&self) -> Option<Sujet> {
        self.occupation().menees().first().map(|m| m.sujet)
    }

    /// Fait `action` d'après ce qui est mené : rien ne commence ni ne finit pendant ce temps.
    pub(crate) fn sous_verrou<T>(&self, action: impl FnOnce(&Occupation) -> T) -> T {
        action(&self.occupation())
    }

    /// Les tickets menés ou réservés.
    pub(crate) fn tickets_menes(&self) -> Vec<u64> {
        let sujets = self.occupation().sujets().into_iter();
        sujets
            .filter_map(|sujet| match sujet {
                Sujet::Ticket(id) => Some(id),
                _ => None,
            })
            .collect()
    }

    /// Aucune activité n'est menée.
    pub fn libre(&self) -> bool {
        self.occupee().is_none()
    }

    /// Une session d'atelier lancée par Kabiri est en cours.
    pub fn mene_l_atelier(&self) -> bool {
        self.occupee() == Some(ATELIER)
    }

    /// Une session de construction lancée par Kabiri est en cours.
    pub fn construit(&self) -> bool {
        self.occupee() == Some(CONSTRUIRE)
    }

    /// Une session de prise en charge lancée par Kabiri est en cours.
    pub fn prend_en_charge(&self) -> bool {
        self.occupee() == Some(PRENDRE)
    }

    /// Un atelier mené hors de Kabiri, dans un terminal, a son suivi ouvert.
    fn suivi_d_atelier_ouvert(&self) -> Result<bool, Erreur> {
        let suivi = tickets::commande_libre(&self.memoire)?;
        Ok(suivi.is_some_and(|suivi| suivi["commande"] == IDEATE))
    }

    /// Un atelier neuf : les specs déjà validées ne sont pas les siennes.
    fn neuf(&self, idee: String) -> Result<Atelier, Erreur> {
        Ok(Atelier {
            idee,
            tokens: Some(0),
            validees: specs_validees(&self.memoire)?,
            ..Atelier::default()
        })
    }

    /// Une activité de ce sujet et sa réservation, à inscrire dans l'occupation.
    fn menee(self: &Arc<Self>, sujet: Sujet) -> (Menee, Reservation) {
        let arret = Arc::new(Notify::new());
        let reservation = Reservation {
            activites: self.clone(),
            sujet,
            arret: arret.clone(),
        };
        (Menee { sujet, arret }, reservation)
    }

    /// Prend tout pour ce sujet : rien ne doit être mené.
    fn prise(self: &Arc<Self>, occupation: &mut Occupation, sujet: Sujet) -> Reservation {
        let (menee, reservation) = self.menee(sujet);
        *occupation = Occupation::Seule(menee);
        reservation
    }

    /// Ajoute ce ticket aux demandes en développement : rien de seul ne doit être mené.
    fn ajoutee(self: &Arc<Self>, occupation: &mut Occupation, id: u64) -> Reservation {
        let (menee, reservation) = self.menee(Sujet::Ticket(id));
        match occupation {
            Occupation::Demandes(menees) => menees.push(menee),
            _ => *occupation = Occupation::Demandes(vec![menee]),
        }
        reservation
    }

    /// Demande à l'activité menée sur ce sujet de s'arrêter ; faux s'il n'y en a pas.
    fn signaler_l_arret(&self, occupation: &Occupation, sujet: Sujet) -> bool {
        let menee = occupation.menee(sujet);
        menee.inspect(|m| m.arret.notify_one()).is_some()
    }

    /// Demande l'arrêt sans attendre la fin : un test sait alors que la demande est là.
    #[cfg(test)]
    pub(crate) fn demander_l_arret(&self, sujet: Sujet) -> bool {
        self.signaler_l_arret(&self.occupation(), sujet)
    }

    /// Réserve ce ticket, après avoir arrêté l'activité qui le mène et attendu qu'elle rende sa
    /// réservation ; les autres demandes en développement continuent. Bloque : à appeler hors des
    /// fils qui servent les requêtes.
    pub(crate) fn arreter_et_reserver(self: &Arc<Self>, id: u64) -> Result<Reservation, Erreur> {
        loop {
            {
                let mut occupation = self.occupation();
                if !self.signaler_l_arret(&occupation, Sujet::Ticket(id)) {
                    if matches!(*occupation, Occupation::Seule(_)) {
                        return Err(Erreur::refus(
                            "Une autre activité est en cours : réessaie quand elle sera finie.",
                        ));
                    }
                    return Ok(self.ajoutee(&mut occupation, id));
                }
            }
            self.attendre_un_arret()?;
        }
    }

    /// Une pause avant de regarder à nouveau si une session à arrêter est finie. Bloque ; une
    /// erreur quand Kabiri s'arrête : elle peut ne plus jamais le dire.
    pub(crate) fn attendre_un_arret(&self) -> Result<(), Erreur> {
        if self.claude.arrete() {
            return Err(Erreur::Panne("Kabiri s'arrête".to_string()));
        }
        thread::sleep(PAS_ARRET);
        Ok(())
    }

    /// Réserve une activité seule, si rien n'est mené.
    pub fn reserver(self: &Arc<Self>, sujet: Sujet) -> Option<Reservation> {
        let mut occupation = self.occupation();
        match *occupation {
            Occupation::Rien => Some(self.prise(&mut occupation, sujet)),
            _ => None,
        }
    }

    /// Réserve le développement de la demande `id`, à côté d'autres : refusée si une activité
    /// seule est menée, si ce ticket l'est déjà, ou si `places` demandes le sont.
    pub fn reserver_une_demande(self: &Arc<Self>, id: u64, places: usize) -> Option<Reservation> {
        let mut occupation = self.occupation();
        let refusee = matches!(*occupation, Occupation::Seule(_))
            || occupation.menee(Sujet::Ticket(id)).is_some()
            || occupation.menees().len() >= places;
        (!refusee).then(|| self.ajoutee(&mut occupation, id))
    }

    /// Réserve pour ce sujet, sauf si les choix de MCP sont illisibles ou si `raison` dit, de
    /// ce qui est mené, pourquoi il ne peut pas.
    fn reserver_sauf(
        self: &Arc<Self>,
        sujet: Sujet,
        raison: impl FnOnce(&Memoire, &[Sujet]) -> Result<Option<String>, Erreur>,
    ) -> Result<Reservation, Erreur> {
        mcp::lire(&self.memoire)?;
        let mut occupation = self.occupation();
        match raison(&self.memoire, &occupation.sujets())? {
            Some(raison) => Err(Erreur::refus(raison)),
            None => Ok(self.prise(&mut occupation, sujet)),
        }
    }

    /// Réserve pour l'atelier, ou dit pourquoi il ne peut pas `verbe`.
    fn reserver_l_atelier(
        self: &Arc<Self>,
        verbe: &str,
        en_pause: bool,
    ) -> Result<Reservation, Erreur> {
        self.reserver_sauf(ATELIER, |memoire, menees| {
            raison(memoire, menees, verbe, en_pause)
        })
    }

    /// Construit le produit, ou reprend sa construction, depuis les spécifications de
    /// `.kabiri/specs/` ; le dépôt du projet est créé s'il manque.
    pub fn construire(self: &Arc<Self>, en_pause: bool) -> Result<(), Erreur> {
        let reservation = self.reserver_sauf(CONSTRUIRE, |memoire, menees| {
            raison_de_construire(memoire, menees, en_pause)
        })?;
        let projet = self.memoire.projet();
        if livre(&self.memoire)? {
            return Err(Erreur::refus(
                "Le produit est déjà livré : prépare une évolution dans l'atelier.",
            ));
        }
        if specs_a_construire(&self.memoire)?.is_empty()
            && construction_interrompue(&self.memoire)?.is_none()
        {
            return Err(Erreur::refus(
                "Dépose tes spécifications dans .kabiri/specs/, ou mène l'atelier, avant de construire.",
            ));
        }
        if phase_inachevee(&self.memoire)?.is_some() {
            return Err(Erreur::refus(
                "Un atelier n'est pas terminé. Reprends-le avant de construire.",
            ));
        }
        tickets::creer_le_depot(projet)?;
        // Reprise : les versions d'avant sont celles du premier départ.
        let avant = match self.memoire.lire_note(CONSTRUCTION)? {
            Some((avant, _)) => avant,
            None => tickets::versions(projet)?.join(" "),
        };
        let session = memoire::uuid().map_err(|e| Erreur::Panne(e.to_string()))?;
        tickets::ouvrir_commande(&self.memoire, BUILD, &[], Some(&session))?;
        self.memoire.ecrire_note(CONSTRUCTION, &avant, "")?;
        tokio::spawn(self.clone().conduire(
            reservation,
            Travail::Construction,
            BUILD,
            session,
            |memoire| livre(memoire).unwrap_or(false),
            Self::clore_la_construction,
        ));
        Ok(())
    }

    /// Prend en charge le projet existant, ou reprend la prise en charge interrompue (`reprise`),
    /// dans une session neuve ; la commande déjà close, la reprise vérifie et finit sans session.
    pub fn prendre_en_charge(self: &Arc<Self>, reprise: bool) -> Result<(), Erreur> {
        let reservation = self.reserver_sauf(PRENDRE, |memoire, menees| {
            raison_de_prendre(memoire, menees, reprise)
        })?;
        let depart = prise_en_charge::preparer(&self.memoire, reprise)?;
        if reprise && prise_en_charge::close(&self.memoire)? {
            if let Some(cause) = prise_en_charge::finir(&self.memoire, &depart)? {
                self.memoire.ecrire_note(PRISE_EN_CHARGE, &depart, &cause)?;
            }
            return Ok(());
        }
        let session = memoire::uuid().map_err(|e| Erreur::Panne(e.to_string()))?;
        tickets::ouvrir_commande(&self.memoire, ADOPT, &[], Some(&session))?;
        self.memoire.ecrire_note(PRISE_EN_CHARGE, &depart, "")?;
        tokio::spawn(self.clone().conduire(
            reservation,
            Travail::PriseEnCharge,
            ADOPT,
            session,
            |memoire| prise_en_charge::close(memoire).unwrap_or(false),
            Self::clore_la_prise_en_charge,
        ));
        Ok(())
    }

    /// La session de `/factory:<commande>`, relancée une fois si elle se bloque sans que `fini`
    /// dise le travail fait, jusqu'à sa fin ; `clore` en tire ce qui est à garder.
    async fn conduire(
        self: Arc<Self>,
        reservation: Reservation,
        travail: Travail,
        commande: &'static str,
        id: String,
        fini: fn(&Memoire) -> bool,
        clore: fn(&Self, &Fin) -> Result<(), Erreur>,
    ) {
        let texte = format!("/factory:{commande}");
        let session = Session {
            travail,
            id: &id,
            reprise: false,
            texte: &texte,
            dire: &au_terminal,
        };
        let (fin, _) = reservation
            .mener_seule(session, || fini(&self.memoire), &self.memoire)
            .await;
        // Kabiri s'arrête : l'interruption sera dite au lancement suivant.
        if self.claude.arrete() {
            return;
        }
        let activites = self.clone();
        let close = hors_des_requetes(move || clore(&activites, &fin));
        if let Err(e) = close.await {
            eprintln!("Impossible de fermer le suivi de « {commande} » : {e}");
        }
        drop(reservation);
    }

    /// Finit la prise en charge, ou garde pourquoi elle s'est interrompue ; ferme le suivi resté
    /// ouvert.
    fn clore_la_prise_en_charge(&self, fin: &Fin) -> Result<(), Erreur> {
        let note = self.memoire.lire_note(PRISE_EN_CHARGE)?;
        let depart = note.map(|(depart, _)| depart).unwrap_or_default();
        let cause = if fin.reussie {
            prise_en_charge::finir(&self.memoire, &depart)
        } else {
            let coupee = || format!("{}.", interrompue(fin).trim_end_matches('.'));
            Ok(Some(fin.limite.as_ref().map_or_else(coupee, Limite::notee)))
        };
        let statut = match (&cause, fin.reussie) {
            (_, false) => "échec",
            (Ok(None), true) => "terminé",
            _ => "arrêté",
        };
        self.fermer_le_suivi(ADOPT, statut)?;
        if let Some(cause) = cause? {
            self.memoire.ecrire_note(PRISE_EN_CHARGE, &depart, &cause)?;
        }
        Ok(())
    }

    /// Ferme le suivi resté ouvert ; rien de livré, garde pourquoi la construction s'est
    /// interrompue.
    fn clore_la_construction(&self, fin: &Fin) -> Result<(), Erreur> {
        let livre = livre(&self.memoire)?;
        let statut = match (livre, fin.reussie) {
            (true, _) => "terminé",
            (false, true) => "arrêté",
            (false, false) => "échec",
        };
        self.fermer_le_suivi(BUILD, statut)?;
        if livre {
            return Ok(self.memoire.supprimer(CONSTRUCTION)?);
        }
        let cause = if fin.reussie {
            "La session s'est terminée sans livrer de version".to_string()
        } else {
            let coupee = || interrompue(fin);
            fin.limite.as_ref().map_or_else(coupee, Limite::notee)
        };
        let avant = self
            .memoire
            .lire_note(CONSTRUCTION)?
            .map(|(avant, _)| avant);
        Ok(self
            .memoire
            .ecrire_note(CONSTRUCTION, &avant.unwrap_or_default(), &cause)?)
    }

    /// Commence un atelier sur cette idée, si aucun n'attend d'être validé.
    pub fn commencer(self: &Arc<Self>, idee: &str, en_pause: bool) -> Result<(), Erreur> {
        let idee = tickets::en_une_ligne(idee);
        if idee.is_empty() {
            return Err(Erreur::refus(
                "Écris ton idée en une phrase avant de commencer.",
            ));
        }
        let reservation = self.reserver_l_atelier("commencer", en_pause)?;
        if self.lu()?.is_some_and(|a| a.validee.is_none())
            || phase_inachevee(&self.memoire)?.is_some()
        {
            return Err(Erreur::refus(
                "Un atelier n'est pas terminé. Reprends-le avant d'en commencer un autre.",
            ));
        }
        self.lancer(reservation, self.neuf(idee)?, false)
    }

    /// Reprend l'atelier qui n'est pas validé, à sa phase.
    pub fn reprendre(self: &Arc<Self>, en_pause: bool) -> Result<(), Erreur> {
        let reservation = self.reserver_l_atelier("reprendre", en_pause)?;
        let mut lu = self.lu()?;
        let mut ecrite = phase_inachevee(&self.memoire)?.is_some();
        if let Some(spec) = lu.as_mut().and_then(|a| a.validee.take())
            && !ecrite
        {
            ecrite = rouvrir(&self.memoire, &spec)?;
            if !ecrite {
                lu = None;
            }
        }
        if lu.is_none() && !ecrite {
            return Err(Erreur::refus("aucun atelier à reprendre"));
        }
        let atelier = match lu {
            Some(atelier) => atelier,
            None => self.neuf(String::new())?,
        };
        self.lancer(reservation, atelier, ecrite)
    }

    /// Arrête la session de l'atelier ; mené hors de Kabiri, ferme son suivi resté ouvert.
    pub fn arreter(&self) -> Result<(), Erreur> {
        if self.signaler_l_arret(&self.occupation(), ATELIER) {
            return Ok(());
        }
        if !self.suivi_d_atelier_ouvert()? {
            return Err(Erreur::refus("aucun atelier à arrêter"));
        }
        self.fermer_le_suivi(IDEATE, "arrêté")
    }

    fn fermer_le_suivi(&self, commande: &str, statut: &str) -> Result<(), Erreur> {
        tickets::fermer_commande_libre(&self.memoire, commande, statut)
    }

    /// Ouvre le suivi et lance la session, sans l'attendre. `ecrite` : sa spec dit où reprendre ;
    /// sinon l'idée est redonnée.
    fn lancer(
        self: &Arc<Self>,
        reservation: Reservation,
        mut atelier: Atelier,
        ecrite: bool,
    ) -> Result<(), Erreur> {
        let session = memoire::uuid().map_err(|e| Erreur::Panne(e.to_string()))?;
        let idee = Some(atelier.idee.clone()).filter(|idee| !idee.is_empty());
        tickets::ouvrir_commande(&self.memoire, IDEATE, idee.as_slice(), Some(&session))?;
        atelier.debut = tickets::suivi(&self.memoire)["debut"]
            .as_str()
            .map(String::from);
        atelier.cause.clear();
        atelier.limite = None;
        atelier.bloquee = false;
        self.ecrire(&atelier)?;
        let mut texte = format!("/factory:{IDEATE}");
        if let Some(idee) = idee.filter(|_| !ecrite) {
            texte = format!("{texte} {idee}");
        }
        tokio::spawn(self.clone().mener(reservation, session, texte));
        Ok(())
    }

    /// La session de l'atelier, jusqu'à sa fin ou son arrêt.
    async fn mener(self: Arc<Self>, reservation: Reservation, id: String, texte: String) {
        let session = Session {
            travail: Travail::Atelier,
            id: &id,
            reprise: false,
            texte: &texte,
            dire: &au_terminal,
        };
        let valide = || {
            let lu = self.lu().ok().flatten();
            lu.is_some_and(|a| self.validation(&a).is_ok_and(|(validee, _)| validee))
        };
        let (fin, arretee) = reservation
            .mener_seule(session, valide, &self.memoire)
            .await;
        // Kabiri s'arrête : la session sera close au lancement suivant.
        if self.claude.arrete() {
            return;
        }
        let activites = self.clone();
        let close = hors_des_requetes(move || activites.clore(&fin, arretee));
        if let Err(e) = close.await {
            eprintln!("Impossible de fermer le suivi de l'atelier : {e}");
        }
        drop(reservation);
    }

    /// Au lancement : clôt la session d'un atelier, d'une construction ou d'une prise en charge
    /// que l'arrêt de Kabiri a interrompue.
    pub fn clore_l_interrompu(&self) -> Result<(), Erreur> {
        for (note, commande, arretee) in [
            (CONSTRUCTION, BUILD, KABIRI_ARRETE.to_string()),
            (
                PRISE_EN_CHARGE,
                ADOPT,
                prise_en_charge::interruption(String::new()).cause,
            ),
        ] {
            if let Some((tete, cause)) = self.memoire.lire_note(note)?
                && cause.is_empty()
            {
                self.fermer_le_suivi(commande, "arrêté")?;
                self.memoire.ecrire_note(note, &tete, &arretee)?;
            }
        }
        if self.lu()?.is_none_or(|atelier| atelier.debut.is_none()) {
            return Ok(());
        }
        let fin = Fin {
            reussie: false,
            cause: String::new(),
            limite: None,
            blocage: None,
            introuvable: false,
        };
        self.clore(&fin, true)
    }

    /// Ferme le suivi resté ouvert et garde le coût de la session ; validé, l'atelier garde sa
    /// spec, abandonné il est oublié.
    fn clore(&self, fin: &Fin, arretee: bool) -> Result<(), Erreur> {
        let Some(mut atelier) = self.lu()? else {
            return Ok(());
        };
        let (validee, spec) = self.validation(&atelier)?;
        let statut = match (arretee, fin.reussie) {
            (true, _) => "arrêté",
            (false, false) => "échec",
            (false, true) if validee => "terminé",
            (false, true) => "arrêté",
        };
        self.fermer_le_suivi(IDEATE, statut)?;
        if validee && spec.is_none() {
            return Ok(self.memoire.supprimer(ETAT)?);
        }
        atelier.validee = spec.filter(|_| validee);
        let (cout, tokens) = self.cout_de_la_session(&atelier);
        atelier.cout += cout;
        atelier.tokens = atelier.tokens.zip(tokens).map(|(avant, ici)| avant + ici);
        atelier.debut = None;
        if !validee && !arretee && !fin.reussie {
            atelier.cause.clone_from(&fin.cause);
            atelier.limite.clone_from(&fin.limite);
            atelier.bloquee = fin.blocage.is_some();
        }
        self.ecrire(&atelier)
    }

    /// Vrai si l'atelier est validé : plus de spec en cours, et sa session l'a dit, par le suivi
    /// ou par sa spec. Avec sa spec, s'il y en a une.
    fn validation(&self, atelier: &Atelier) -> io::Result<(bool, Option<PathBuf>)> {
        let spec = spec_validee_depuis(&self.memoire, atelier)?;
        let validee = phase_inachevee(&self.memoire)?.is_none()
            && (tickets::suivi(&self.memoire)["statut"] == "terminé" || spec.is_some());
        Ok((validee, spec))
    }

    /// Le coût en dollars et les tokens, s'ils sont connus, de la session que le suivi compte ;
    /// rien si ce suivi n'est pas le sien.
    fn cout_de_la_session(&self, atelier: &Atelier) -> (f64, Option<u64>) {
        let suivi = tickets::suivi(&self.memoire);
        let sienne = atelier.debut.is_some() && suivi["debut"].as_str() == atelier.debut.as_deref();
        if !sienne {
            return (0.0, Some(0));
        }
        let usd = suivi["cout"]["usd"].as_f64().unwrap_or_default();
        (usd, suivi::tokens_de(&suivi["cout"]))
    }

    fn lu(&self) -> Result<Option<Atelier>, Erreur> {
        let Some(texte) = self.memoire.lire(ETAT)? else {
            return Ok(None);
        };
        serde_json::from_str(&texte)
            .map(Some)
            .map_err(|e| Erreur::Panne(format!("{ETAT} illisible : {e}")))
    }

    fn ecrire(&self, atelier: &Atelier) -> Result<(), Erreur> {
        let texte = serde_json::to_string(atelier).map_err(|e| Erreur::Panne(e.to_string()))?;
        Ok(self.memoire.ecrire(ETAT, &texte, 0o644)?)
    }

    /// La spec que cet atelier a validée, si elle l'est toujours et qu'aucune n'est en cours.
    fn spec_validee(&self, atelier: Option<&Atelier>) -> io::Result<Option<(PathBuf, String)>> {
        let Some(chemin) = atelier.and_then(|a| a.validee.as_ref()) else {
            return Ok(None);
        };
        if phase_inachevee(&self.memoire)?.is_some() {
            return Ok(None);
        }
        Ok(specs(&self.memoire)?
            .into_iter()
            .find(|(c, texte)| c == chemin && est_validee(texte)))
    }

    /// Le nom et le texte de la spec d'évolution validée, dont la page crée le ticket.
    pub fn evolution_validee(&self) -> Result<(String, String), Erreur> {
        self.spec_validee(self.lu()?.as_ref())?
            .filter(|(chemin, _)| est_une_evolution(chemin))
            .map(|(chemin, texte)| (nom_de(&chemin), texte))
            .ok_or_else(|| Erreur::refus("aucune évolution validée"))
    }

    /// L'atelier tel que la page le montre ; `raison` : pourquoi il ne peut ni commencer ni
    /// reprendre ; `specs` : les spécifications à construire sans atelier ; `raison_construire` :
    /// pourquoi la construction ne peut pas démarrer ; `raison_commencer` : pourquoi un autre
    /// atelier ne peut pas commencer. Livré, le produit n'a plus de spec à construire.
    pub fn vue(&self, en_pause: bool) -> Result<Value, Erreur> {
        let menees = self.occupation().sujets();
        let occupee = menees.first().copied();
        let lu = self.lu()?;
        let phase = phase_inachevee(&self.memoire)?;
        let livre = livre(&self.memoire)?;
        let validee = self
            .spec_validee(lu.as_ref())?
            .filter(|(c, _)| !livre || est_une_evolution(c));
        let (etat, verbe) = if occupee == Some(ATELIER) || self.suivi_d_atelier_ouvert()? {
            ("en-cours", None)
        } else if lu.as_ref().is_some_and(|a| a.validee.is_none()) || phase.is_some() {
            ("arrete", Some("reprendre"))
        } else if validee.is_some() {
            ("aucun", Some("reprendre"))
        } else {
            ("aucun", Some("commencer"))
        };
        let raison = match verbe {
            Some(verbe) => raison(&self.memoire, &menees, verbe, en_pause)?,
            None => None,
        };
        // Sans atelier en cours, le formulaire en commence un, même sous une spec validée.
        let raison_commencer = match etat {
            "aucun" => self::raison(&self.memoire, &menees, "commencer", en_pause)?,
            _ => None,
        };
        let a_construire = if etat == "aucun" && validee.is_none() && !livre {
            specs_a_construire(&self.memoire)?
        } else {
            Vec::new()
        };
        let session = lu.as_ref().map(|a| (a, self.cout_de_la_session(a)));
        let cout = session.map(|(a, (usd, _))| a.cout + usd);
        let tokens = session.and_then(|(a, (_, ici))| Some(a.tokens? + ici?));
        let est_une_validee = etat == "aucun" && validee.is_some();
        // La spec que la page donne à lire, l'atelier arrêté ou validé.
        let spec = match etat {
            "arrete" => spec_inachevee(&self.memoire)?,
            "aucun" => validee,
            _ => None,
        };
        let raison_construire = raison_de_construire(&self.memoire, &menees, en_pause)?;
        let prise_en_charge = prise_en_charge::vue(
            &self.memoire,
            |reprise| raison_de_prendre(&self.memoire, &menees, reprise),
            || self.prend_en_charge(),
        )?;
        let spec = spec.map(|(chemin, texte)| json!({"fichier": nom_de(&chemin), "texte": texte}));
        // Validée pendant que la session finit : la dernière phase, pas la première.
        let phase = match (phase, lu.as_ref().filter(|a| a.validee.is_none())) {
            (None, Some(atelier)) if etat == "en-cours" => {
                spec_validee_depuis(&self.memoire, atelier)?.map(|_| PHASES.len())
            }
            _ => phase,
        };
        let mut vue = json!({
            "etat": etat,
            "validee": est_une_validee,
            "spec": spec,
            "idee": lu.as_ref().map(|a| a.idee.as_str()).unwrap_or_default(),
            "phases": PHASES,
            "phase": (etat != "aucun").then(|| phase.unwrap_or(1)),
            "cout": cout,
            "tokens": tokens,
            "cause": lu.as_ref().map(|a| a.cause.as_str()).unwrap_or_default(),
            "raison": raison,
            "raison_commencer": raison_commencer,
            "specs": a_construire,
            "raison_construire": raison_construire,
            "prise_en_charge": prise_en_charge,
        });
        // Absents sans blocage, et sans limite.
        if lu.as_ref().is_some_and(|a| a.bloquee) {
            vue["bloquee"] = json!(true);
        }
        if let Some(limite) = lu.and_then(|a| a.limite) {
            vue["limite"] = json!(limite);
        }
        Ok(vue)
    }
}

/// Ce que la note d'un travail interrompu dit de sa session.
fn interrompue(fin: &Fin) -> String {
    let fait = if fin.blocage.is_some() {
        "bloquée"
    } else {
        "coupée"
    };
    format!("La session s'est {fait} : {}", fin.cause)
}

/// La règle d'attente d'une activité seule.
#[derive(Clone, Copy)]
enum Regle {
    /// « Analyse » et « Développement » vides ; `pause` : Kabiri y est.
    Vides { pause: bool },
    /// La fin des développements et de l'analyse en cours seulement.
    Fin,
}

/// Les tickets qu'une activité seule attend : ceux de « Développement » puis ceux de « Analyse »,
/// chacun dans l'ordre de sa colonne.
fn tickets_attendus(tickets: &[Ticket], menees: &[Sujet], regle: Regle) -> Vec<u64> {
    let mene = |t: &Ticket| menees.contains(&Sujet::Ticket(t.id));
    let developpe = |t: &Ticket| match regle {
        Regle::Vides { .. } => mene(t) || t.statut == Statut::EnCours,
        // Un ticket à la session coupée reste dans « Développement », sans être mené.
        Regle::Fin => mene(t),
    };
    let analyse = |t: &Ticket| match regle {
        Regle::Vides { .. } => t.statut == Statut::Analyse,
        Regle::Fin => t.en_analyse(EtatAnalyse::EnCours),
    };
    let developpes = tickets.iter().filter(|t| developpe(t));
    let analyses = tickets.iter().filter(|t| !developpe(t) && analyse(t));
    developpes.chain(analyses).map(|t| t.id).collect()
}

/// Pourquoi `action` (« La construction pourra commencer ») attend ces tickets.
fn phrase(ids: &[u64], action: &str, regle: Regle) -> String {
    let noms: Vec<String> = ids.iter().map(|id| format!("#{id}")).collect();
    let liste = retour::cinq(&noms);
    match regle {
        Regle::Vides { pause } => {
            let fin = if pause {
                " Kabiri est en pause : ouvre « Kanban » pour continuer."
            } else {
                ""
            };
            format!(
                "{action} quand « Analyse » et « Développement » seront vides. Il y reste {liste}.{fin}"
            )
        }
        Regle::Fin if ids.len() == 1 => {
            format!("{liste} est en cours. {action} quand il sera fini.")
        }
        Regle::Fin => format!("{liste} sont en cours. {action} quand ils seront finis."),
    }
}

/// Ce qui occupe déjà Kabiri.
enum Occupe {
    /// Les tickets attendus, jamais vide.
    Tickets(Vec<u64>),
    Commande(String),
}

/// `menees` : ce que Kabiri mène. Une activité seule passe avant les tickets que `regle` fait
/// attendre ; sans rien de mené, le suivi dit aussi ce qui tourne.
fn ce_qui_occupe(
    memoire: &Memoire,
    menees: &[Sujet],
    regle: Regle,
) -> Result<Option<Occupe>, Erreur> {
    if let Some(&Sujet::Activite(activite)) = menees.first() {
        let commande = match activite {
            Activite::Atelier => IDEATE,
            Activite::Construction => BUILD,
            Activite::PriseEnCharge => ADOPT,
            _ => tickets::Genre::Demande.commande(),
        };
        return Ok(Some(Occupe::Commande(commande.to_string())));
    }
    let ids = tickets_attendus(&tickets::lire(memoire)?.tickets, menees, regle);
    if !ids.is_empty() {
        return Ok(Some(Occupe::Tickets(ids)));
    }
    let commande = tickets::commande_libre(memoire)?
        .and_then(|suivi| suivi["commande"].as_str().map(String::from));
    Ok(commande.map(Occupe::Commande))
}

/// Pourquoi l'atelier ne peut pas `verbe` (« commencer » ou « reprendre »).
fn raison(
    memoire: &Memoire,
    menees: &[Sujet],
    verbe: &str,
    en_pause: bool,
) -> Result<Option<String>, Erreur> {
    let regle = Regle::Vides { pause: en_pause };
    let Some(occupe) = ce_qui_occupe(memoire, menees, regle)? else {
        return Ok(prise_inachevee(memoire));
    };
    Ok(Some(match occupe {
        Occupe::Tickets(ids) => phrase(&ids, &format!("L'atelier pourra {verbe}"), regle),
        Occupe::Commande(commande) => match commande.as_str() {
            IDEATE => {
                "Un atelier est en cours. Finis-le ou arrête-le avant d'en commencer un autre."
                    .to_string()
            }
            BUILD => {
                format!("{UNE_CONSTRUCTION} L'atelier pourra {verbe} quand elle sera finie.")
            }
            ADOPT => format!("{UNE_PRISE} L'atelier pourra {verbe} quand elle sera finie."),
            _ => format!(
                "Une commande est en cours. L'atelier pourra {verbe} quand elle sera finie."
            ),
        },
    }))
}

/// Pourquoi la construction ne peut pas démarrer. La reprendre débloque des tickets : elle
/// n'attend alors que ce qui est en cours.
fn raison_de_construire(
    memoire: &Memoire,
    menees: &[Sujet],
    en_pause: bool,
) -> Result<Option<String>, Erreur> {
    let (regle, verbe) = if construction_interrompue(memoire)?.is_some() {
        (Regle::Fin, "reprendre")
    } else {
        (Regle::Vides { pause: en_pause }, "commencer")
    };
    let Some(occupe) = ce_qui_occupe(memoire, menees, regle)? else {
        return Ok(prise_inachevee(memoire));
    };
    Ok(Some(match occupe {
        Occupe::Tickets(ids) => phrase(&ids, &format!("La construction pourra {verbe}"), regle),
        Occupe::Commande(commande) => match commande.as_str() {
            IDEATE => {
                "Un atelier est en cours. Finis-le ou arrête-le avant de construire.".to_string()
            }
            BUILD => UNE_CONSTRUCTION.to_string(),
            ADOPT => format!("{UNE_PRISE} La construction pourra commencer quand elle sera finie."),
            _ => {
                "Une commande est en cours. La construction pourra commencer quand elle sera finie."
                    .to_string()
            }
        },
    }))
}

/// Pourquoi la prise en charge ne peut pas démarrer, ou reprendre.
fn raison_de_prendre(
    memoire: &Memoire,
    menees: &[Sujet],
    reprise: bool,
) -> Result<Option<String>, Erreur> {
    let verbe = if reprise { "reprendre" } else { "commencer" };
    let occupe = ce_qui_occupe(memoire, menees, Regle::Fin)?;
    Ok(occupe.map(|occupe| match occupe {
        Occupe::Tickets(ids) => phrase(
            &ids,
            &format!("La prise en charge pourra {verbe}"),
            Regle::Fin,
        ),
        Occupe::Commande(_) => prise_en_charge::occupe(reprise),
    }))
}

/// Pourquoi « Terminer » ne peut pas finir l'évolution maintenant.
pub(crate) fn raison_de_terminer(
    memoire: &Memoire,
    occupation: &Occupation,
) -> Result<Option<String>, Erreur> {
    let kanban = tickets::lire(memoire)?;
    let ids = tickets_attendus(&kanban.tickets, &occupation.sujets(), Regle::Fin);
    let attend = !ids.is_empty();
    Ok(attend.then(|| phrase(&ids, "L'évolution pourra se terminer", Regle::Fin)))
}

/// Interrompue, la prise en charge retient l'atelier et la construction.
fn prise_inachevee(memoire: &Memoire) -> Option<String> {
    let inachevee = memoire.chemin(PRISE_EN_CHARGE).exists();
    inachevee.then(|| PAS_FINIE.to_string())
}

/// Le produit est livré : son plan, et une version qu'il n'avait pas avant la construction en
/// cours, s'il y en a une.
pub(crate) fn livre(memoire: &Memoire) -> Result<bool, Erreur> {
    if !memoire.a_un_produit() {
        return Ok(false);
    }
    let avant = memoire.lire_note(CONSTRUCTION)?.map(|(avant, _)| avant);
    let avant = avant.unwrap_or_default();
    Ok(tickets::versions(memoire.projet())?
        .iter()
        .any(|version| !avant.split(' ').any(|ancienne| ancienne == version)))
}

/// Pourquoi la construction est à reprendre : celle que Kabiri a lancée sans rien livrer, ou,
/// hors évolution, le plan inachevé d'un dépôt sans version. `None` si aucune, ou si elle tourne
/// encore hors de Kabiri.
pub(crate) fn construction_interrompue(memoire: &Memoire) -> Result<Option<Interruption>, Erreur> {
    let projet = memoire.projet();
    let cause = match memoire.lire_note(CONSTRUCTION)? {
        // Vide : sa session tourne, ou son suivi n'a pas pu être fermé au lancement.
        Some((_, cause)) if cause.is_empty() => Some(KABIRI_ARRETE.to_string()),
        Some((_, cause)) => Some(cause),
        None => (tickets::a_un_depot(projet)
            && tickets::derniere_demande(memoire)?.is_none()
            && tickets::tache_a_faire(memoire)?.is_some())
        .then(|| "La construction n'est pas finie".to_string()),
    };
    // Sans interruption à dire, `git` n'est pas lancé.
    if cause.is_none() || livre(memoire)? {
        return Ok(None);
    }
    Ok(cause.map(Interruption::lue))
}

/// Un atelier ou une construction a été commencé depuis la page.
pub(crate) fn commence(memoire: &Memoire) -> bool {
    [ETAT, CONSTRUCTION]
        .iter()
        .any(|nom| memoire.chemin(nom).exists())
}

/// Les specs de `.kabiri/specs/`, par nom, avec leur texte.
fn specs(memoire: &Memoire) -> io::Result<Vec<(PathBuf, String)>> {
    let entrees = match fs::read_dir(memoire.chemin("specs")) {
        Ok(entrees) => entrees,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut chemins = entrees
        .map(|entree| entree.map(|e| e.path()))
        .collect::<io::Result<Vec<_>>>()?;
    chemins.retain(|chemin| chemin.extension().is_some_and(|e| e == "md"));
    chemins.sort();
    chemins
        .into_iter()
        .map(|chemin| fs::read_to_string(&chemin).map(|texte| (chemin, texte)))
        .collect()
}

fn nom_de(chemin: &Path) -> String {
    let nom = chemin.file_name().unwrap_or_default();
    nom.to_string_lossy().into_owned()
}

fn est_une_evolution(chemin: &Path) -> bool {
    nom_de(chemin).starts_with("evolution-")
}

/// Les noms des specs d'un produit : celles d'une évolution ne se construisent pas.
fn specs_a_construire(memoire: &Memoire) -> io::Result<Vec<String>> {
    Ok(specs(memoire)?
        .into_iter()
        .filter(|(chemin, _)| !est_une_evolution(chemin))
        .map(|(chemin, _)| nom_de(&chemin))
        .collect())
}

fn est_validee(texte: &str) -> bool {
    texte.lines().any(|l| l.starts_with(TERMINE))
}

fn specs_validees(memoire: &Memoire) -> io::Result<Vec<PathBuf>> {
    Ok(specs(memoire)?
        .into_iter()
        .filter(|(_, texte)| est_validee(texte))
        .map(|(chemin, _)| chemin)
        .collect())
}

/// La spec que cet atelier a validée : validée, et pas avant lui.
fn spec_validee_depuis(memoire: &Memoire, atelier: &Atelier) -> io::Result<Option<PathBuf>> {
    Ok(specs_validees(memoire)?
        .into_iter()
        .find(|spec| !atelier.validees.contains(spec)))
}

/// Remet la spec validée en cours, à sa dernière phase ; `false` si elle n'est plus là.
fn rouvrir(memoire: &Memoire, chemin: &Path) -> Result<bool, Erreur> {
    let Some((_, texte)) = specs(memoire)?.into_iter().find(|(c, _)| c == chemin) else {
        return Ok(false);
    };
    let en_cours = format!("{EN_COURS} · Phase: {}", PHASES.len());
    let lignes = texte.split('\n').map(|l| {
        if l.starts_with(TERMINE) {
            en_cours.as_str()
        } else {
            l
        }
    });
    memoire.ecrire(
        &format!("specs/{}", nom_de(chemin)),
        &lignes.collect::<Vec<_>>().join("\n"),
        0o644,
    )?;
    Ok(true)
}

/// La première spec dont l'atelier n'est pas validé.
fn spec_inachevee(memoire: &Memoire) -> io::Result<Option<(PathBuf, String)>> {
    let inachevee = |texte: &str| texte.lines().any(|l| l.starts_with(EN_COURS));
    Ok(specs(memoire)?
        .into_iter()
        .find(|(_, texte)| inachevee(texte)))
}

/// Sa phase ; `None` s'il n'y en a pas.
fn phase_inachevee(memoire: &Memoire) -> io::Result<Option<usize>> {
    Ok(spec_inachevee(memoire)?.map(|(_, texte)| {
        let phase = texte
            .lines()
            .find(|l| l.starts_with(EN_COURS))
            .and_then(|ligne| ligne.split_once("Phase:"))
            .and_then(|(_, n)| n.trim().parse().ok());
        phase.unwrap_or(1).clamp(1, PHASES.len())
    }))
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;

    use super::*;

    fn activites(cas: &str) -> Arc<Activites> {
        let projet = crate::dossier_de_test(cas);
        let memoire = Arc::new(Memoire::ouvrir(&projet).expect("mémoire"));
        let claude = Claude::new(
            "claude".into(),
            "kabiri".into(),
            projet,
            memoire.clone(),
            None,
        );
        Arc::new(Activites::new(memoire, Arc::new(claude)))
    }

    /// Les demandes en développement ; rien si une autre chose, ou rien, est menée.
    fn demandes(activites: &Activites) -> Option<Vec<Sujet>> {
        activites.sous_verrou(|occupation| match occupation {
            Occupation::Demandes(menees) => Some(menees.iter().map(|m| m.sujet).collect()),
            _ => None,
        })
    }

    /// Les réservations obtenues par ces demandes lancées au même instant sur deux places.
    fn reservees_ensemble(activites: &Arc<Activites>, ids: [u64; 8]) -> Vec<Reservation> {
        let depart = Barrier::new(ids.len());
        thread::scope(|portee| {
            let fils: Vec<_> = (ids.into_iter())
                .map(|id| {
                    let depart = &depart;
                    portee.spawn(move || {
                        depart.wait();
                        activites.reserver_une_demande(id, 2)
                    })
                })
                .collect();
            let obtenues = fils.into_iter().map(|fil| fil.join().expect("fil"));
            obtenues.flatten().collect()
        })
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ096_AC1_deux_demandes_au_plus_et_jamais_a_cote_d_une_activite_seule() {
        let activites = activites("deux-demandes");
        let une = activites.reserver_une_demande(1, 2);
        let deux = activites.reserver_une_demande(2, 2);
        assert!(une.is_some() && deux.is_some());
        assert!(activites.reserver_une_demande(3, 2).is_none());
        // L'analyse les voit toutes les deux : elle peut tourner à côté.
        assert_eq!(
            demandes(&activites),
            Some(vec![Sujet::Ticket(1), Sujet::Ticket(2)])
        );
        assert!(activites.reserver(CONSTRUIRE).is_none());

        // La place rendue est la sienne seule.
        drop(une);
        assert_eq!(demandes(&activites), Some(vec![Sujet::Ticket(2)]));
        // Le nombre permis est donné à chaque réservation.
        assert!(activites.reserver_une_demande(3, 1).is_none());
        let trois = activites.reserver_une_demande(3, 2);
        assert!(trois.is_some());
        drop((deux, trois));
        assert!(activites.libre());

        // Seule : une livraison, comme une construction, ne laisse aucune place.
        for sujet in [Sujet::Ticket(4), CONSTRUIRE] {
            let seule = activites.reserver(sujet).expect("libre");
            assert!(activites.reserver_une_demande(5, 2).is_none());
            assert_eq!(demandes(&activites), None);
            drop(seule);
        }
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ096_AC5_un_meme_ticket_n_est_jamais_developpe_deux_fois_meme_au_meme_instant() {
        let activites = activites("meme-instant");
        for _ in 0..20 {
            let meme = reservees_ensemble(&activites, [7; 8]);
            assert_eq!(meme.len(), 1);
            assert_eq!(demandes(&activites), Some(vec![Sujet::Ticket(7)]));
            drop(meme);

            let autres = reservees_ensemble(&activites, [1, 1, 2, 2, 3, 3, 4, 4]);
            let menees = demandes(&activites).expect("demandes");
            assert_eq!((autres.len(), menees.len()), (2, 2));
            assert_ne!(menees[0], menees[1]);
        }
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ097_AC3_un_ticket_s_arrete_pendant_que_l_autre_travaille() {
        let activites = activites("arret-d-un-sur-deux");
        for (arrete, autre) in [(1, 2), (2, 1)] {
            // Session coupée : le ticket n'est plus mené, l'autre travaille.
            let travail = activites.reserver_une_demande(autre, 1).expect("libre");
            let coupe = activites.arreter_et_reserver(arrete);
            assert!(coupe.is_ok());
            assert_eq!(
                demandes(&activites),
                Some(vec![Sujet::Ticket(autre), Sujet::Ticket(arrete)])
            );
            drop(coupe);
            assert_eq!(demandes(&activites), Some(vec![Sujet::Ticket(autre)]));

            // Session active : elle seule est avertie, et attendue.
            let vise = activites.reserver_une_demande(arrete, 2).expect("place");
            let (signal_vise, signal_autre) = (vise.arret.clone(), travail.arret.clone());
            thread::scope(|portee| {
                let arret = portee.spawn(|| activites.arreter_et_reserver(arrete));
                let attente = tokio::runtime::Builder::new_current_thread()
                    .enable_time()
                    .build()
                    .expect("horloge");
                attente.block_on(async {
                    let court = Duration::from_secs(5);
                    let averti = tokio::time::timeout(court, signal_vise.notified()).await;
                    assert!(averti.is_ok(), "le ticket visé n'est pas averti");
                    let epargne = tokio::time::timeout(PAS_ARRET, signal_autre.notified()).await;
                    assert!(epargne.is_err(), "l'autre est averti");
                });
                assert!(!arret.is_finished());
                drop(vise);
                assert!(arret.join().expect("fil").is_ok());
            });
            assert_eq!(demandes(&activites), Some(vec![Sujet::Ticket(autre)]));
            drop(travail);
        }

        // Une activité seule, elle, retient l'arrêt d'un ticket.
        let _construction = activites.reserver(CONSTRUIRE).expect("libre");
        assert!(activites.arreter_et_reserver(1).is_err());
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ077_AC25_REQ017_AC5_REQ019_AC8_les_tickets_attendus_et_leurs_phrases() {
        let ticket = |id: u64, statut: &str, analyse: Option<&str>| -> Ticket {
            let analyse = analyse.map(|etat| json!({"etat": etat, "cause": null, "cout": null}));
            serde_json::from_value(json!({
                "id": id, "type": "demande", "texte": "x", "statut": statut,
                "local": false, "cree": "2026-01-01T00:00:00Z", "analyse": analyse,
            }))
            .expect("ticket")
        };
        let kanban = [
            ticket(42, "analyse", Some("terminée")),
            ticket(7, "prêt", None),
            ticket(41, "en-cours", None),
            ticket(44, "analyse", Some("en-cours")),
            ticket(43, "en-cours", None),
        ];
        let vides = Regle::Vides { pause: false };
        // « Développement » d'abord, chacun dans l'ordre de sa colonne.
        assert_eq!(tickets_attendus(&kanban, &[], vides), [41, 43, 42, 44]);
        // Ni l'analysé ni la session coupée : seulement ce qui est mené et l'analyse en cours.
        let menes = [Sujet::Ticket(43)];
        assert_eq!(tickets_attendus(&kanban, &menes, Regle::Fin), [43, 44]);
        assert_eq!(tickets_attendus(&kanban, &[], Regle::Fin), [44]);
        // Réservé, pas encore passé dans « Développement » : compté une fois.
        let reserve = [Sujet::Ticket(42)];
        assert_eq!(tickets_attendus(&kanban, &reserve, vides), [42, 41, 43, 44]);

        let construction = "La construction pourra commencer";
        assert_eq!(
            phrase(&[7], construction, vides),
            "La construction pourra commencer quand « Analyse » et « Développement » seront vides. Il y reste #7."
        );
        assert_eq!(
            phrase(&[41, 43, 42, 4, 5], construction, vides),
            "La construction pourra commencer quand « Analyse » et « Développement » seront vides. Il y reste #41, #43, #42, #4, #5."
        );
        assert_eq!(
            phrase(
                &[1, 2, 3, 4, 5, 6, 7, 8],
                "L'atelier pourra reprendre",
                Regle::Vides { pause: true }
            ),
            "L'atelier pourra reprendre quand « Analyse » et « Développement » seront vides. Il y reste #1, #2, #3, #4, #5 et 3 autres. Kabiri est en pause : ouvre « Kanban » pour continuer."
        );
        assert_eq!(
            phrase(&[41], "La construction pourra reprendre", Regle::Fin),
            "#41 est en cours. La construction pourra reprendre quand il sera fini."
        );
        assert_eq!(
            phrase(
                &[41, 43, 42],
                "La prise en charge pourra commencer",
                Regle::Fin
            ),
            "#41, #43, #42 sont en cours. La prise en charge pourra commencer quand ils seront finis."
        );
    }
}
