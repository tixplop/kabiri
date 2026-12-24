//! Une seule activité à la fois (ticket, atelier, construction, évolution à finir), et l'atelier
//! mené depuis la page : le commencer, l'arrêter, le reprendre. Son état est dans
//! `factory/suivis/atelier.json` jusqu'à l'atelier suivant ; sa phase vient de la spec qu'il écrit.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::claude::{Claude, Fin, Session, Travail};
use crate::memoire::{self, Memoire};
use crate::questions::{Activite, Sujet};
use crate::tickets::{self, Erreur, Statut};
use crate::traitement::hors_des_requetes;

const ATELIER: Sujet = Sujet::Activite(Activite::Atelier);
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
    arret: Arc<Notify>,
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

    /// Une session d'atelier lancée par Kabiri est en cours.
    pub fn mene_l_atelier(&self) -> bool {
        self.occupee() == Some(ATELIER)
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
            arret,
        }
    }

    /// Réserve pour le traitement, sauf si une autre activité est en cours.
    pub fn reserver(self: &Arc<Self>, sujet: Sujet) -> Option<Reservation> {
        let mut occupation = self.occupation();
        match *occupation {
            Some(_) => None,
            None => Some(self.prise(&mut occupation, sujet)),
        }
    }

    /// Réserve pour l'atelier, ou dit pourquoi il ne peut pas `verbe`.
    fn reserver_l_atelier(self: &Arc<Self>, verbe: &str) -> Result<Reservation, Erreur> {
        let mut occupation = self.occupation();
        let occupee = occupation.as_ref().map(|o| o.sujet);
        match raison(&self.memoire, occupee, verbe)? {
            Some(raison) => Err(Erreur::refus(raison)),
            None => Ok(self.prise(&mut occupation, ATELIER)),
        }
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
        if let Some(o) = self.occupation().as_ref().filter(|o| o.sujet == ATELIER) {
            o.arret.notify_one();
            return Ok(());
        }
        if !self.suivi_d_atelier_ouvert()? {
            return Err(Erreur::refus("aucun atelier à arrêter"));
        }
        self.fermer_le_suivi("arrêté")
    }

    fn fermer_le_suivi(&self, statut: &str) -> Result<(), Erreur> {
        tickets::fermer_commande_libre(&self.memoire, &self.claude.scripts(), IDEATE, statut)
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
        tickets::ouvrir_commande(
            &self.memoire,
            &self.claude.scripts(),
            IDEATE,
            idee.as_slice(),
            Some(&session),
        )?;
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
        tokio::pin!(session);
        let (fin, arretee) = tokio::select! {
            // La session d'abord : lancée, elle peut être arrêtée.
            biased;
            fin = &mut session => (fin, false),
            () = reservation.arret.notified() => {
                let (_, fin) = tokio::join!(self.claude.arreter_session(ATELIER), session);
                (fin, true)
            }
        };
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

    /// Au lancement : clôt la session d'un atelier que l'arrêt de Kabiri a interrompu.
    pub fn clore_l_interrompu(&self) -> Result<(), Erreur> {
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
        self.fermer_le_suivi(statut)?;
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

    /// L'atelier tel que la page le montre ; `raison` : pourquoi il ne peut ni commencer ni
    /// reprendre.
    pub fn vue(&self) -> Result<Value, Erreur> {
        let occupee = self.occupee();
        let lu = self.lu()?;
        let phase = phase_inachevee(&self.memoire)?;
        let validee = match lu.as_ref().and_then(|a| a.validee.as_ref()) {
            Some(chemin) if phase.is_none() => specs(&self.memoire)?
                .into_iter()
                .find(|(c, texte)| c == chemin && est_validee(texte)),
            _ => None,
        };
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
        let cout = lu.as_ref().map(|a| a.cout + self.cout_de_la_session(a));
        let est_une_validee = etat == "aucun" && validee.is_some();
        // La spec que la page donne à lire, l'atelier arrêté ou validé.
        let spec = match etat {
            "arrete" => spec_inachevee(&self.memoire)?,
            "aucun" => validee,
            _ => None,
        };
        let spec = spec.map(|(chemin, texte)| {
            let fichier = chemin.file_name().unwrap_or_default().to_string_lossy();
            json!({"fichier": fichier, "texte": texte})
        });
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
        }))
    }
}

/// Pourquoi l'atelier ne peut pas `verbe` (« commencer » ou « reprendre ») ; `occupee` :
/// l'activité que Kabiri mène, sinon le kanban et le suivi disent ce qui tourne.
fn raison(
    memoire: &Memoire,
    occupee: Option<Sujet>,
    verbe: &str,
) -> Result<Option<String>, Erreur> {
    let ticket = match occupee {
        Some(Sujet::Ticket(id)) => Some(id),
        _ => tickets::lire(memoire)?
            .premier(Statut::EnCours)
            .map(|t| t.id),
    };
    if let Some(id) = ticket {
        return Ok(Some(format!(
            "Le ticket #{id} est en cours. L'atelier pourra {verbe} quand il sera fini."
        )));
    }
    let commande = match occupee {
        Some(Sujet::Activite(Activite::Atelier)) => Some(IDEATE.to_string()),
        Some(Sujet::Activite(Activite::Construction)) => Some("build".to_string()),
        Some(_) => Some(tickets::Genre::Demande.commande().to_string()),
        None => tickets::commande_libre(memoire)?
            .and_then(|suivi| suivi["commande"].as_str().map(String::from)),
    };
    Ok(commande.map(|commande| match commande.as_str() {
        IDEATE => "Un atelier est en cours. Finis-le ou arrête-le avant d'en commencer un autre."
            .to_string(),
        "build" => format!(
            "Une construction est en cours. L'atelier pourra {verbe} quand elle sera finie."
        ),
        _ => format!("Une commande est en cours. L'atelier pourra {verbe} quand elle sera finie."),
    }))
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
    let nom = chemin.file_name().unwrap_or_default().to_string_lossy();
    memoire.ecrire(
        &format!("specs/{nom}"),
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
