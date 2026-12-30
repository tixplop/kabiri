//! Une seule activité à la fois (ticket, atelier, construction, évolution à finir), et ce que la
//! page mène : l'atelier, qu'elle commence, arrête et reprend, la construction et la prise en
//! charge. L'état de l'atelier est dans `factory/suivis/atelier.json` jusqu'à l'atelier suivant ;
//! sa phase vient de la spec qu'il écrit. `factory/suivis/construction` dit qu'une construction
//! n'est pas livrée, `factory/suivis/prise-en-charge` qu'une prise en charge n'est pas finie.

use std::fs;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::claude::{Claude, Fin, Session, Travail};
use crate::mcp;
use crate::memoire::{self, Memoire, PRISE_EN_CHARGE};
use crate::prise_en_charge;
use crate::questions::{Activite, Sujet};
use crate::tickets::{self, Erreur, Statut};
use crate::traitement::hors_des_requetes;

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
    /// Pourquoi sa dernière session s'est coupée ; vide sinon.
    cause: String,
    /// Les specs validées avant lui : elles ne le valident pas.
    validees: Vec<PathBuf>,
    /// Sa spec, une fois validé : la page la montre jusqu'à l'atelier suivant.
    validee: Option<PathBuf>,
}

struct Occupation {
    sujet: Sujet,
    arret: Arc<Notify>,
}

pub(crate) struct Activites {
    memoire: Arc<Memoire>,
    claude: Arc<Claude>,
    occupation: Mutex<Option<Occupation>>,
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

impl Drop for Reservation {
    fn drop(&mut self) {
        *self.activites.occupation() = None;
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

    fn occupation(&self) -> MutexGuard<'_, Option<Occupation>> {
        self.occupation
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn occupee(&self) -> Option<Sujet> {
        self.occupation().as_ref().map(|o| o.sujet)
    }

    /// Fait `action` d'après l'activité menée : aucune ne commence ni ne finit pendant ce temps.
    pub(crate) fn sous_verrou<T>(&self, action: impl FnOnce(Option<Sujet>) -> T) -> T {
        let occupation = self.occupation();
        action(occupation.as_ref().map(|o| o.sujet))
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
            validees: specs_validees(&self.memoire)?,
            ..Atelier::default()
        })
    }

    fn prise(self: &Arc<Self>, occupation: &mut Option<Occupation>, sujet: Sujet) -> Reservation {
        let arret = Arc::new(Notify::new());
        *occupation = Some(Occupation {
            sujet,
            arret: arret.clone(),
        });
        Reservation {
            activites: self.clone(),
            sujet,
            arret,
        }
    }

    /// Demande à l'activité menée sur ce sujet de s'arrêter ; faux s'il n'y en a pas.
    fn signaler_l_arret(&self, occupation: Option<&Occupation>, sujet: Sujet) -> bool {
        let menee = occupation.filter(|o| o.sujet == sujet);
        menee.inspect(|o| o.arret.notify_one()).is_some()
    }

    /// Demande l'arrêt sans attendre la fin : un test sait alors que la demande est là.
    #[cfg(test)]
    pub(crate) fn demander_l_arret(&self, sujet: Sujet) -> bool {
        self.signaler_l_arret(self.occupation().as_ref(), sujet)
    }

    /// Réserve ce sujet, après avoir arrêté l'activité qui le mène et attendu qu'elle rende sa
    /// réservation. Bloque : à appeler hors des fils qui servent les requêtes.
    pub(crate) fn arreter_et_reserver(
        self: &Arc<Self>,
        sujet: Sujet,
    ) -> Result<Reservation, Erreur> {
        loop {
            {
                let mut occupation = self.occupation();
                if occupation.is_none() {
                    return Ok(self.prise(&mut occupation, sujet));
                }
                if !self.signaler_l_arret(occupation.as_ref(), sujet) {
                    return Err(Erreur::refus(
                        "Une autre activité est en cours : réessaie quand elle sera finie.",
                    ));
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

    /// Réserve pour le traitement, sauf si une autre activité est en cours.
    pub fn reserver(self: &Arc<Self>, sujet: Sujet) -> Option<Reservation> {
        let mut occupation = self.occupation();
        match *occupation {
            Some(_) => None,
            None => Some(self.prise(&mut occupation, sujet)),
        }
    }

    /// Réserve pour ce sujet, sauf si les choix de MCP sont illisibles ou si `raison` dit, de
    /// l'activité menée, pourquoi il ne peut pas.
    fn reserver_sauf(
        self: &Arc<Self>,
        sujet: Sujet,
        raison: impl FnOnce(&Memoire, Option<Sujet>) -> Result<Option<String>, Erreur>,
    ) -> Result<Reservation, Erreur> {
        mcp::lire(&self.memoire)?;
        let mut occupation = self.occupation();
        let occupee = occupation.as_ref().map(|o| o.sujet);
        match raison(&self.memoire, occupee)? {
            Some(raison) => Err(Erreur::refus(raison)),
            None => Ok(self.prise(&mut occupation, sujet)),
        }
    }

    /// Réserve pour l'atelier, ou dit pourquoi il ne peut pas `verbe`.
    fn reserver_l_atelier(self: &Arc<Self>, verbe: &str) -> Result<Reservation, Erreur> {
        self.reserver_sauf(ATELIER, |memoire, occupee| raison(memoire, occupee, verbe))
    }

    /// Construit le produit, ou reprend sa construction, depuis les spécifications de
    /// `.kabiri/specs/` ; le dépôt du projet est créé s'il manque.
    pub fn construire(self: &Arc<Self>) -> Result<(), Erreur> {
        let reservation = self.reserver_sauf(CONSTRUIRE, raison_de_construire)?;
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
            Self::clore_la_construction,
        ));
        Ok(())
    }

    /// Prend en charge le projet existant, ou reprend la prise en charge interrompue (`reprise`),
    /// dans une session neuve ; la commande déjà close, la reprise vérifie et finit sans session.
    pub fn prendre_en_charge(self: &Arc<Self>, reprise: bool) -> Result<(), Erreur> {
        let reservation = self.reserver_sauf(PRENDRE, |memoire, occupee| {
            let occupe = ce_qui_occupe(memoire, occupee)?;
            Ok(occupe.map(|_| prise_en_charge::occupe(reprise)))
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
            Self::clore_la_prise_en_charge,
        ));
        Ok(())
    }

    /// La session de `/factory:<commande>`, jusqu'à sa fin ; `clore` en tire ce qui est à garder.
    async fn conduire(
        self: Arc<Self>,
        reservation: Reservation,
        travail: Travail,
        commande: &'static str,
        id: String,
        clore: fn(&Self, &Fin) -> Result<(), Erreur>,
    ) {
        let texte = format!("/factory:{commande}");
        let fin = self
            .claude
            .session(Session {
                travail,
                id: &id,
                reprise: false,
                texte: &texte,
            })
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
            Ok(Some(format!(
                "La session s'est coupée : {}.",
                fin.cause.trim_end_matches('.')
            )))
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
            format!("La session s'est coupée : {}", fin.cause)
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
    pub fn commencer(self: &Arc<Self>, idee: &str) -> Result<(), Erreur> {
        let idee = tickets::en_une_ligne(idee);
        if idee.is_empty() {
            return Err(Erreur::refus(
                "Écris ton idée en une phrase avant de commencer.",
            ));
        }
        let reservation = self.reserver_l_atelier("commencer")?;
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
    pub fn reprendre(self: &Arc<Self>) -> Result<(), Erreur> {
        let reservation = self.reserver_l_atelier("reprendre")?;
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
        if self.signaler_l_arret(self.occupation().as_ref(), ATELIER) {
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
        let session = self.claude.session(Session {
            travail: Travail::Atelier,
            id: &id,
            reprise: false,
            texte: &texte,
        });
        let (fin, arretee) = reservation.mener(session).await;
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
                prise_en_charge::interruption(String::new()),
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
        };
        self.clore(&fin, true)
    }

    /// Ferme le suivi resté ouvert et garde le coût de la session ; validé, l'atelier garde sa
    /// spec, abandonné il est oublié.
    fn clore(&self, fin: &Fin, arretee: bool) -> Result<(), Erreur> {
        let Some(mut atelier) = self.lu()? else {
            return Ok(());
        };
        // Validé : plus de spec en cours, et la session l'a dit, par le suivi ou par sa spec.
        let spec = spec_validee_depuis(&self.memoire, &atelier)?;
        let validee = phase_inachevee(&self.memoire)?.is_none()
            && (tickets::suivi(&self.memoire)["statut"] == "terminé" || spec.is_some());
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
        atelier.cout += self.cout_de_la_session(&atelier);
        atelier.debut = None;
        if !validee && !arretee && !fin.reussie {
            atelier.cause.clone_from(&fin.cause);
        }
        self.ecrire(&atelier)
    }

    fn cout_de_la_session(&self, atelier: &Atelier) -> f64 {
        let suivi = tickets::suivi(&self.memoire);
        let sienne = atelier.debut.is_some() && suivi["debut"].as_str() == atelier.debut.as_deref();
        let cout = suivi["cout"]["usd"].as_f64().filter(|_| sienne);
        cout.unwrap_or_default()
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
    pub fn vue(&self) -> Result<Value, Erreur> {
        let occupee = self.occupee();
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
            Some(verbe) => raison(&self.memoire, occupee, verbe)?,
            None => None,
        };
        // Sans atelier en cours, le formulaire en commence un, même sous une spec validée.
        let raison_commencer = match etat {
            "aucun" => self::raison(&self.memoire, occupee, "commencer")?,
            _ => None,
        };
        let a_construire = if etat == "aucun" && validee.is_none() && !livre {
            specs_a_construire(&self.memoire)?
        } else {
            Vec::new()
        };
        let cout = lu.as_ref().map(|a| a.cout + self.cout_de_la_session(a));
        let est_une_validee = etat == "aucun" && validee.is_some();
        // La spec que la page donne à lire, l'atelier arrêté ou validé.
        let spec = match etat {
            "arrete" => spec_inachevee(&self.memoire)?,
            "aucun" => validee,
            _ => None,
        };
        let raison_construire = raison_de_construire(&self.memoire, occupee)?;
        let occupe = ce_qui_occupe(&self.memoire, occupee)?.is_some();
        let prise_en_charge =
            prise_en_charge::vue(&self.memoire, occupe, || self.prend_en_charge())?;
        let spec = spec.map(|(chemin, texte)| json!({"fichier": nom_de(&chemin), "texte": texte}));
        // Validée pendant que la session finit : la dernière phase, pas la première.
        let phase = match (phase, lu.as_ref().filter(|a| a.validee.is_none())) {
            (None, Some(atelier)) if etat == "en-cours" => {
                spec_validee_depuis(&self.memoire, atelier)?.map(|_| PHASES.len())
            }
            _ => phase,
        };
        Ok(json!({
            "etat": etat,
            "validee": est_une_validee,
            "spec": spec,
            "idee": lu.as_ref().map(|a| a.idee.as_str()).unwrap_or_default(),
            "phases": PHASES,
            "phase": (etat != "aucun").then(|| phase.unwrap_or(1)),
            "cout": cout,
            "cause": lu.map(|a| a.cause).unwrap_or_default(),
            "raison": raison,
            "raison_commencer": raison_commencer,
            "specs": a_construire,
            "raison_construire": raison_construire,
            "prise_en_charge": prise_en_charge,
        }))
    }
}

/// Ce qui occupe déjà Kabiri.
enum Occupe {
    Ticket(u64),
    Commande(String),
}

/// `occupee` : l'activité que Kabiri mène, sinon le kanban et le suivi disent ce qui tourne.
fn ce_qui_occupe(memoire: &Memoire, occupee: Option<Sujet>) -> Result<Option<Occupe>, Erreur> {
    let ticket = match occupee {
        Some(Sujet::Ticket(id)) => Some(id),
        _ => tickets::lire(memoire)?
            .premier(Statut::EnCours)
            .map(|t| t.id),
    };
    if let Some(id) = ticket {
        return Ok(Some(Occupe::Ticket(id)));
    }
    let commande = match occupee {
        Some(ATELIER) => Some(IDEATE.to_string()),
        Some(CONSTRUIRE) => Some(BUILD.to_string()),
        Some(PRENDRE) => Some(ADOPT.to_string()),
        Some(_) => Some(tickets::Genre::Demande.commande().to_string()),
        None => tickets::commande_libre(memoire)?
            .and_then(|suivi| suivi["commande"].as_str().map(String::from)),
    };
    Ok(commande.map(Occupe::Commande))
}

/// Pourquoi l'atelier ne peut pas `verbe` (« commencer » ou « reprendre »).
fn raison(
    memoire: &Memoire,
    occupee: Option<Sujet>,
    verbe: &str,
) -> Result<Option<String>, Erreur> {
    let Some(occupe) = ce_qui_occupe(memoire, occupee)? else {
        return Ok(prise_inachevee(memoire));
    };
    Ok(Some(match occupe {
        Occupe::Ticket(id) => {
            format!("Le ticket #{id} est en cours. L'atelier pourra {verbe} quand il sera fini.")
        }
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

/// Pourquoi la construction ne peut pas démarrer.
fn raison_de_construire(
    memoire: &Memoire,
    occupee: Option<Sujet>,
) -> Result<Option<String>, Erreur> {
    let Some(occupe) = ce_qui_occupe(memoire, occupee)? else {
        return Ok(prise_inachevee(memoire));
    };
    Ok(Some(match occupe {
        Occupe::Ticket(id) => format!(
            "Le ticket #{id} est en cours. La construction pourra commencer quand il sera fini."
        ),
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
pub(crate) fn construction_interrompue(memoire: &Memoire) -> Result<Option<String>, Erreur> {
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
    Ok(cause)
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
