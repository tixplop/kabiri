//! Les tickets du projet, dans `.kabiri/factory/suivis/kanban.json` et son double `kanban.js`.
//! L'ordre des tickets dans le fichier est leur ordre dans chaque colonne.

use std::collections::{BTreeSet, VecDeque};
use std::env;
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStringExt;
use std::path::Path;
use std::process::{Command, Output};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;

use crate::claude::PROGRAMME;
use crate::memoire::Memoire;
use crate::questions::Question;
use crate::rapports::{self, Forme, Rapport, Releve};
use crate::suivi::{self, Contexte};

pub(crate) const DOSSIER: &str = "factory/suivis";
const FICHIER: &str = "factory/suivis/kanban.json";
const DOUBLE: &str = "factory/suivis/kanban.js";
const VERROU: &str = "factory/suivis/.kanban.lock";
const SUIVI: &str = "factory/suivis/suivi.json";
const HISTORIQUE: &str = "factory/suivis/historique.js";
const PLAN: &str = "factory/plan.md";
/// La cause d'un ticket arrêté par l'humain.
pub(crate) const ARRETE: &str = "arrêté à ta demande";
const SCHEMA: &str =
    "https://raw.githubusercontent.com/tixplop/simple-factory/master/schemas/kanban.schema.json";
pub(crate) const TITRE_MAX: usize = 80;
/// Une demande aussi courte est son propre titre.
const TITRE_COURT: usize = 50;
pub(crate) const TEXTE_MAX: usize = 4000;
const PERIMETRES: &str = "périmètre attendu : tout, non-livré, ou une version vX.Y.Z";

/// Le refus d'un envoi que Kabiri ne comprend pas.
pub(crate) const REQUETE_ILLISIBLE: &str = "requête illisible";

#[derive(Debug)]
pub enum Erreur {
    /// La demande est refusée : rien n'a été écrit.
    Refus(String),
    /// Le poste n'a pas permis de la traiter.
    Panne(String),
}

impl Erreur {
    pub fn refus(message: impl Into<String>) -> Self {
        Self::Refus(message.into())
    }
}

impl fmt::Display for Erreur {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refus(message) | Self::Panne(message) => f.write_str(message),
        }
    }
}

impl From<io::Error> for Erreur {
    fn from(e: io::Error) -> Self {
        Self::Panne(format!("Impossible de traiter les tickets : {e}"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Genre {
    /// Traitée par `improve`.
    Demande,
    /// Traitée par `release`.
    Livraison,
    /// Traitée par `review`.
    Revue,
    /// Traité par `security`.
    Audit,
}

impl Genre {
    /// Le nom du fichier ; un genre inconnu donne une demande.
    fn lire(nom: Option<&str>) -> Self {
        match nom {
            Some("livraison") => Self::Livraison,
            Some("revue") => Self::Revue,
            Some("audit") => Self::Audit,
            _ => Self::Demande,
        }
    }

    pub fn nom(self) -> &'static str {
        match self {
            Self::Demande => "demande",
            Self::Livraison => "livraison",
            Self::Revue => "revue",
            Self::Audit => "audit",
        }
    }

    /// La commande de la factory qui traite un ticket de ce genre.
    pub(crate) fn commande(self) -> &'static str {
        match self {
            Self::Demande => "improve",
            Self::Livraison => "release",
            Self::Revue => "review",
            Self::Audit => "security",
        }
    }

    /// Le code n'est pas modifié : le résultat est un rapport.
    pub fn rend_un_rapport(self) -> bool {
        matches!(self, Self::Revue | Self::Audit)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Statut {
    #[serde(rename = "à-trier")]
    ATrier,
    #[serde(rename = "prêt")]
    Pret,
    #[serde(rename = "analyse")]
    Analyse,
    #[serde(rename = "en-cours")]
    EnCours,
    #[serde(rename = "fait")]
    Fait,
}

impl Statut {
    pub fn nom(self) -> &'static str {
        match self {
            Self::ATrier => "à-trier",
            Self::Pret => "prêt",
            Self::Analyse => "analyse",
            Self::EnCours => "en-cours",
            Self::Fait => "fait",
        }
    }
}

/// Où en est l'analyse d'une demande.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum EtatAnalyse {
    #[serde(rename = "en-cours")]
    EnCours,
    #[serde(rename = "terminée")]
    Terminee,
    #[serde(rename = "échouée")]
    Echouee,
    #[serde(rename = "interrompue")]
    Interrompue,
}

/// L'analyse d'une demande, sans son texte.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Analyse {
    pub etat: EtatAnalyse,
    pub cause: Option<String>,
    /// En dollars.
    pub cout: Option<f64>,
    /// Le total des tokens de la session ; absent s'il est inconnu.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
    /// Le départ de l'analyse, tant qu'elle est en cours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debut: Option<String>,
    /// Pendant l'analyse, l'humain a choisi « Rien à développer » ; sur un ticket fait, il est
    /// clos par elle.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rien_a_developper: bool,
}

/// Le constat d'un rapport dont une demande est née.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Constat {
    pub rapport: String,
    pub id: String,
    pub severite: String,
    pub bloquant: bool,
}

/// Où en est le travail d'une demande développée dans la copie.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum EtatTravail {
    /// En cours de développement.
    #[serde(rename = "en-cours")]
    EnCours,
    /// Mis de côté, à reprendre.
    #[serde(rename = "gardé")]
    Garde,
    /// Fini, pas encore dans le projet.
    #[serde(rename = "fini")]
    Fini,
}

/// Ce que la fusion d'un ticket avec le projet qui a avancé a réglé.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fusion {
    /// Le nom de chaque conflit résolu, tous ; vide sans conflit.
    pub conflits: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ticket {
    pub id: u64,
    #[serde(rename = "type")]
    pub genre: Genre,
    #[serde(default)]
    pub titre: Option<String>,
    /// Trouvé d'après la demande : retrouvé si elle change.
    #[serde(default)]
    pub titre_auto: bool,
    pub texte: String,
    pub statut: Statut,
    pub version: Option<String>,
    pub local: bool,
    pub cree: String,
    pub pret: Option<String>,
    pub pris: Option<String>,
    pub fini: Option<String>,
    pub commande: Option<String>,
    pub session: Option<String>,
    pub cause: Option<String>,
    pub bloque: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub perimetre: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rapport: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub constat: Option<Constat>,
    /// La spec d'évolution dont la demande est née, par son nom dans `.kabiri/specs/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<String>,
    /// La discussion dont la demande est née : sa note, par son nom dans `.kabiri/discussions/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discussion: Option<String>,
    /// Absente tant que la demande n'a pas été analysée.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analyse: Option<Analyse>,
    /// Les demandes dont celle-ci dépend, par numéros croissants : absente, jamais établie ;
    /// vide, elle ne dépend de rien.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depend_de: Option<Vec<u64>>,
    /// L'humain a corrigé la liste.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub depend_corrige: bool,
    /// Absent : développée dans le dossier principal, ou aucun travail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub travail: Option<EtatTravail>,
    /// Absent : le travail est entré dans le projet sans fusion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fusion: Option<Fusion>,
}

impl Ticket {
    /// Une analyse finie se développe, qu'elle ait abouti ou non.
    fn est_analyse(&self) -> bool {
        let etat = self.analyse.as_ref().map(|a| a.etat);
        matches!(etat, Some(EtatAnalyse::Terminee | EtatAnalyse::Echouee))
    }

    /// Dans « Analyse », avec une analyse dans cet état.
    pub(crate) fn en_analyse(&self, etat: EtatAnalyse) -> bool {
        self.statut == Statut::Analyse && self.analyse.as_ref().is_some_and(|a| a.etat == etat)
    }

    fn terminer(&mut self) {
        self.statut = Statut::Fait;
        self.fini = Some(maintenant());
        self.travail = None;
    }

    /// Sorti de « Développement », son travail dans la copie est à reprendre ; fini, il le reste.
    fn garder_le_travail(&mut self) {
        if self.travail == Some(EtatTravail::EnCours) {
            self.travail = Some(EtatTravail::Garde);
        }
    }

    /// Au retour dans « À trier », seule une analyse terminée vaut encore.
    fn oublier_l_analyse_inaboutie(&mut self) {
        self.analyse.take_if(|a| a.etat != EtatAnalyse::Terminee);
    }
}

/// Ce que la page ou une session donne d'un ticket.
#[derive(Debug, Default, Deserialize)]
pub struct Saisie {
    #[serde(rename = "type")]
    pub genre: Option<String>,
    pub titre: Option<String>,
    pub texte: Option<String>,
    pub version: Option<String>,
    pub local: Option<bool>,
    pub perimetre: Option<String>,
    pub statut: Option<String>,
    /// Le ticket avant lequel le ranger ; sinon à la fin de la colonne.
    pub avant: Option<u64>,
    /// Le constat dont naît une demande.
    pub constat: Option<Source>,
    /// La liste de dépendances corrigée à la main ; ignorée à la création.
    pub depend_de: Option<Vec<u64>>,
    /// Seul un rapport à corriger le pose : la page et les sessions ne le donnent pas.
    #[serde(skip)]
    pub bloquant: bool,
}

/// Un constat d'un rapport, tel qu'on le désigne.
#[derive(Debug, Deserialize)]
pub struct Source {
    pub rapport: String,
    pub id: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Tete {
    #[serde(rename = "$schema")]
    schema: String,
    format: u32,
    suivant: u64,
    /// Celles des sessions, en attente d'une réponse sur la page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) questions: Vec<Question>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Kanban {
    #[serde(flatten)]
    pub(crate) tete: Tete,
    pub tickets: Vec<Ticket>,
}

impl Default for Kanban {
    fn default() -> Self {
        Self {
            tete: Tete {
                schema: SCHEMA.to_string(),
                format: 1,
                suivant: 1,
                questions: Vec::new(),
            },
            tickets: Vec::new(),
        }
    }
}

/// Le kanban tel qu'il est écrit ; vide s'il n'existe pas.
pub fn lire(memoire: &Memoire) -> Result<Kanban, Erreur> {
    let illisible = || {
        Erreur::refus(format!(
            ".kabiri/{FICHIER} est illisible : corrige-le ou restaure-le, rien n'a été écrit"
        ))
    };
    match memoire.lire(FICHIER) {
        Ok(None) => Ok(Kanban::default()),
        Ok(Some(texte)) => serde_json::from_str(&texte).map_err(|_| illisible()),
        Err(_) => Err(illisible()),
    }
}

/// Ramène « Prêt », « Analyse » et « Développement » dans « À trier », sans changer l'ordre :
/// aucun ne démarre seul.
/// En cas d'échec, dit quel fichier est en faute.
pub(crate) fn tout_remettre_a_trier(memoire: &Memoire) -> Result<(), String> {
    let en_file = |t: &Ticket| matches!(t.statut, Statut::Pret | Statut::Analyse | Statut::EnCours);
    let kanban = lire(memoire).map_err(|_| "kanban.json est illisible".to_string())?;
    // Rien à déplacer : rien n'est écrit.
    if !kanban.tickets.iter().any(en_file) {
        return Ok(());
    }
    modifier(memoire, |kanban| {
        for ticket in kanban.tickets.iter_mut().filter(|t| en_file(t)) {
            ticket.statut = Statut::ATrier;
            ticket.pret = None;
            ticket.pris = None;
            ticket.commande = None;
            ticket.garder_le_travail();
            ticket.oublier_l_analyse_inaboutie();
        }
        Ok(())
    })
    .map_err(|e| format!("kanban.json ou kanban.js ne s'écrit pas ({e})"))
}

/// Aucune session ne tourne pour les analyses notées « en cours » : elles sont interrompues.
pub fn interrompre_les_analyses(memoire: &Memoire) -> Result<(), Erreur> {
    let coupee = |t: &Ticket| t.en_analyse(EtatAnalyse::EnCours);
    // Sans analyse coupée, rien n'est écrit.
    if !lire(memoire)?.tickets.iter().any(coupee) {
        return Ok(());
    }
    modifier(memoire, |kanban| {
        for ticket in kanban.tickets.iter_mut().filter(|t| coupee(t)) {
            if let Some(analyse) = &mut ticket.analyse {
                analyse.etat = EtatAnalyse::Interrompue;
                analyse.debut = None;
            }
        }
        Ok(())
    })
}

/// Lit, modifie et réécrit le kanban sous verrou ; une erreur de `action` n'écrit rien.
pub fn modifier<T>(
    memoire: &Memoire,
    action: impl FnOnce(&mut Kanban) -> Result<T, Erreur>,
) -> Result<T, Erreur> {
    fs::create_dir_all(memoire.chemin(DOSSIER))?;
    let _verrou = memoire.attendre_verrou(VERROU)?;
    let mut kanban = lire(memoire)?;
    let resultat = action(&mut kanban)?;
    let texte = kanban.ecrit()?;
    memoire.ecrire(FICHIER, &texte, 0o644)?;
    let double = format!("kanbanRecu({});\n", texte.trim_end());
    memoire.ecrire(DOUBLE, &double, 0o644)?;
    Ok(resultat)
}

impl Kanban {
    /// Un en-tête indenté, puis une ligne par ticket.
    fn ecrit(&self) -> Result<String, Erreur> {
        let json = |e: serde_json::Error| Erreur::Panne(e.to_string());
        let tete = serde_json::to_string_pretty(&self.tete).map_err(json)?;
        let lignes = self
            .tickets
            .iter()
            .map(|t| serde_json::to_string(t).map(|ligne| format!("\n    {ligne}")))
            .collect::<Result<Vec<_>, _>>()
            .map_err(json)?;
        Ok(format!(
            "{},\n  \"tickets\": [{}\n  ]\n}}\n",
            tete.trim_end_matches("\n}"),
            lignes.join(",")
        ))
    }

    fn position(&self, id: u64) -> Result<usize, Erreur> {
        self.tickets
            .iter()
            .position(|t| t.id == id)
            .ok_or_else(|| Erreur::refus(format!("ticket #{id} introuvable")))
    }

    pub fn trouver(&self, id: u64) -> Result<&Ticket, Erreur> {
        Ok(&self.tickets[self.position(id)?])
    }

    pub(crate) fn trouver_mut(&mut self, id: u64) -> Result<&mut Ticket, Erreur> {
        let position = self.position(id)?;
        Ok(&mut self.tickets[position])
    }

    /// La position d'un ticket qui se modifie encore : dans « À trier » ou « Prêt ».
    fn libre(&self, id: u64) -> Result<usize, Erreur> {
        let position = self.position(id)?;
        let etat = match self.tickets[position].statut {
            Statut::ATrier | Statut::Pret => return Ok(position),
            Statut::Analyse => {
                return Err(Erreur::refus(format!(
                    "Le ticket #{id} est en analyse : il ne se modifie plus."
                )));
            }
            Statut::EnCours => "en cours",
            Statut::Fait => "fait",
        };
        Err(Erreur::refus(format!(
            "le ticket #{id} est {etat} : il ne se modifie plus"
        )))
    }

    fn en_cours(&self, id: u64) -> Result<&Ticket, Erreur> {
        let ticket = self.trouver(id)?;
        if ticket.statut == Statut::EnCours {
            Ok(ticket)
        } else {
            Err(Erreur::refus(format!("le ticket #{id} n'est pas en cours")))
        }
    }

    /// Le premier ticket de la colonne.
    pub fn premier(&self, statut: Statut) -> Option<&Ticket> {
        self.tickets.iter().find(|t| t.statut == statut)
    }

    /// Ce que ce ticket attend encore : les tickets de sa liste présents et pas faits.
    pub fn attend(&self, ticket: &Ticket) -> Vec<u64> {
        let pas_fait = |id: &u64| self.trouver(*id).is_ok_and(|t| t.statut != Statut::Fait);
        let liste = ticket.depend_de.iter().flatten().copied();
        liste.filter(pas_fait).collect()
    }

    /// Le plus court chemin de dépendances de `de` à `vers`, extrémités comprises. La liste
    /// d'un ticket fait ne retient plus rien : elle n'est pas suivie.
    pub fn chaine(&self, de: u64, vers: u64) -> Option<Vec<u64>> {
        let mut vus = BTreeSet::from([de]);
        let mut chemins = VecDeque::from([vec![de]]);
        while let Some(chemin) = chemins.pop_front() {
            let dernier = *chemin.last()?;
            if dernier == vers {
                return Some(chemin);
            }
            let ticket = self.trouver(dernier).ok();
            let ticket = ticket.filter(|t| t.statut != Statut::Fait);
            let liste = ticket.and_then(|t| t.depend_de.as_deref());
            // Un numéro déjà vu n'est pas suivi : une boucle écrite à la main s'arrête là.
            for &suivant in liste.unwrap_or_default() {
                if vus.insert(suivant) {
                    chemins.push_back([chemin.as_slice(), &[suivant]].concat());
                }
            }
        }
        None
    }

    /// Les demandes que reçoit l'analyse de ce ticket, par numéro, avant qu'elle ne le
    /// déplace : les pas faites qui le précèdent et celles qu'il attend déjà, sans celles qui
    /// dépendent de lui.
    pub(crate) fn precedentes(&self, id: u64) -> Vec<&Ticket> {
        let Ok(position) = self.position(id) else {
            return Vec::new();
        };
        let ticket = &self.tickets[position];
        let attendus = self.attend(ticket);
        let precede = |rang: usize, autre: &Ticket| match autre.statut {
            Statut::EnCours => true,
            // Venu de « Prêt », le ticket ira à la fin de « Analyse ».
            Statut::Analyse => ticket.statut == Statut::Pret || rang < position,
            Statut::Pret => ticket.statut == Statut::Pret && rang < position,
            _ => false,
        };
        let autres = self.tickets.iter().enumerate();
        let mut precedentes: Vec<&Ticket> = autres
            .filter(|&(rang, t)| precede(rang, t) || attendus.contains(&t.id))
            .map(|(_, t)| t)
            .filter(|t| t.genre == Genre::Demande && t.id != id)
            .filter(|t| self.chaine(t.id, id).is_none())
            .collect();
        precedentes.sort_by_key(|t| t.id);
        precedentes
    }

    /// Crée un ticket et rend son numéro.
    pub fn creer(&mut self, saisie: &Saisie, projet: &Path) -> Result<u64, Erreur> {
        let id = self.tete.suivant;
        let mut ticket = Ticket {
            id,
            genre: Genre::lire(saisie.genre.as_deref()),
            titre: None,
            titre_auto: false,
            texte: String::new(),
            statut: Statut::ATrier,
            version: None,
            local: false,
            cree: maintenant(),
            pret: None,
            pris: None,
            fini: None,
            commande: None,
            session: None,
            cause: None,
            bloque: None,
            perimetre: None,
            rapport: None,
            constat: None,
            spec: None,
            discussion: None,
            analyse: None,
            depend_de: None,
            depend_corrige: false,
            travail: None,
            fusion: None,
        };
        if let Some(source) = saisie
            .constat
            .as_ref()
            .filter(|_| ticket.genre == Genre::Demande)
        {
            ticket.constat = Some(self.constat_de(source, saisie.bloquant, projet)?);
        }
        remplir(&mut ticket, saisie, projet)?;
        self.tickets.push(ticket);
        self.tete.suivant += 1;
        let statut = saisie.statut.as_deref().unwrap_or(Statut::ATrier.nom());
        self.placer(id, statut, saisie.avant)?;
        Ok(id)
    }

    /// La demande d'une spec d'évolution validée, à la fin de « Prêt » : une seule par spec.
    pub fn creer_pour_la_spec(
        &mut self,
        nom: &str,
        texte: &str,
        projet: &Path,
    ) -> Result<u64, Erreur> {
        if let Some(deja) = self.tickets.iter().find(|t| t.spec.as_deref() == Some(nom)) {
            return Err(Erreur::refus(format!(
                "cette spec a déjà le ticket #{}",
                deja.id
            )));
        }
        // Le titre de la spec, s'il tient ; sinon il sera trouvé comme pour toute demande.
        let titre = texte
            .lines()
            .find_map(|l| l.strip_prefix("# "))
            .filter(|titre| longueur(&en_une_ligne(titre)) <= TITRE_MAX);
        let saisie = Saisie {
            titre: titre.map(String::from),
            texte: Some(format!(
                "Réalise l'évolution décrite dans la spec `.kabiri/specs/{nom}`."
            )),
            statut: Some(Statut::Pret.nom().to_string()),
            ..Saisie::default()
        };
        let id = self.creer(&saisie, projet)?;
        self.trouver_mut(id)?.spec = Some(nom.to_string());
        Ok(id)
    }

    /// Une demande née d'une discussion, à la fin de « Prêt », avec la note d'où elle vient.
    pub fn creer_pour_la_discussion(
        &mut self,
        note: &str,
        titre: &str,
        texte: String,
        projet: &Path,
    ) -> Result<(), Erreur> {
        let saisie = Saisie {
            titre: Some(titre.to_string()),
            texte: Some(texte),
            statut: Some(Statut::Pret.nom().to_string()),
            ..Saisie::default()
        };
        let id = self.creer(&saisie, projet)?;
        self.trouver_mut(id)?.discussion = Some(note.to_string());
        Ok(())
    }

    /// Le constat désigné, s'il est dans les rapports et n'a pas encore de ticket.
    fn constat_de(
        &self,
        source: &Source,
        bloquant: bool,
        projet: &Path,
    ) -> Result<Constat, Erreur> {
        let rapport = rapports::rapport(projet, &source.rapport);
        let releve = rapport
            .as_ref()
            .and_then(|r| r.constats().iter().find(|c| c.id == source.id))
            .ok_or_else(|| Erreur::refus("constat introuvable dans les rapports"))?;
        if let Some(deja) = self.ticket_du_constat(&source.rapport, &source.id) {
            return Err(Erreur::refus(format!(
                "ce constat a déjà le ticket #{}",
                deja.id
            )));
        }
        Ok(Constat {
            rapport: source.rapport.clone(),
            id: releve.id.clone(),
            severite: releve.severite.to_string(),
            bloquant,
        })
    }

    fn ticket_du_constat(&self, rapport: &str, id: &str) -> Option<&Ticket> {
        self.tickets.iter().find(|t| {
            let constat = t.constat.as_ref();
            constat.is_some_and(|c| c.rapport == rapport && c.id == id)
        })
    }

    /// Une demande dans « À trier » par constat qui n'en a pas encore, dans leur ordre : en tête
    /// de la colonne s'ils sont à corriger avant de livrer. Rend le dernier numéro créé.
    fn creer_constats(
        &mut self,
        rapport: &Rapport,
        constats: &[&Releve],
        bloquant: bool,
        projet: &Path,
    ) -> Result<Option<u64>, Erreur> {
        let tete = self.premier(Statut::ATrier).map(|t| t.id);
        let mut dernier = None;
        for releve in constats {
            if self
                .ticket_du_constat(&rapport.fichier, &releve.id)
                .is_some()
            {
                continue;
            }
            let saisie = Saisie {
                titre: Some(releve.demande.titre.clone()),
                texte: Some(releve.demande.texte.clone()),
                constat: Some(Source {
                    rapport: rapport.fichier.clone(),
                    id: releve.id.clone(),
                }),
                bloquant,
                avant: tete.filter(|_| bloquant),
                ..Saisie::default()
            };
            dernier = Some(self.creer(&saisie, projet)?);
        }
        Ok(dernier)
    }

    /// Les tickets de tous les constats critiques et majeurs d'un rapport.
    pub fn creer_les_graves(&mut self, fichier: &str, projet: &Path) -> Result<u64, Erreur> {
        let rapport = rapports::rapport(projet, fichier)
            .filter(|r| r.analyse.is_some())
            .ok_or_else(|| Erreur::refus("rapport introuvable"))?;
        let graves: Vec<&Releve> = rapport
            .constats()
            .iter()
            .filter(|c| c.est_grave())
            .collect();
        self.creer_constats(&rapport, &graves, false, projet)?
            .ok_or_else(|| Erreur::refus("ces constats ont déjà leur ticket"))
    }

    /// Un rapport tout juste écrit. À corriger avant livraison : ses constats bloquants passent
    /// en tête de « À trier », et les livraisons de « Prêt » y reviennent juste après.
    /// Rend les tickets à corriger et les livraisons reportées.
    pub fn recevoir(
        &mut self,
        rapport: &Rapport,
        projet: &Path,
    ) -> Result<(Vec<u64>, Vec<u64>), Erreur> {
        let analyse = rapport.analyse.as_ref();
        if analyse.is_none_or(|a| a.verdict != rapports::A_CORRIGER) {
            return Ok((Vec::new(), Vec::new()));
        }
        let livraisons: Vec<u64> = self
            .tickets
            .iter()
            .filter(|t| t.genre == Genre::Livraison && t.statut == Statut::Pret)
            .map(|t| t.id)
            .collect();
        self.creer_constats(rapport, &rapport.bloquants(), true, projet)?;
        let corrections: Vec<u64> = self
            .tickets
            .iter()
            .filter(|t| {
                let constat = t.constat.as_ref();
                constat.is_some_and(|c| c.rapport == rapport.fichier && c.bloquant)
                    && t.statut != Statut::Fait
            })
            .map(|t| t.id)
            .collect();
        // Les livraisons se rangent après la dernière correction de « À trier », sinon en tête.
        let a_trier: Vec<u64> = self
            .tickets
            .iter()
            .filter(|t| t.statut == Statut::ATrier)
            .map(|t| t.id)
            .collect();
        let apres = a_trier.iter().rposition(|id| corrections.contains(id));
        let suivant = a_trier.get(apres.map_or(0, |i| i + 1)).copied();
        let nature = if rapport.forme == Forme::Audit {
            "Audit de sécurité"
        } else {
            "Revue"
        };
        let abord = if corrections.is_empty() {
            String::new()
        } else {
            format!(", {} d'abord", numeros(&corrections))
        };
        let cause = format!("{nature} : {}{abord}", rapports::A_CORRIGER);
        for &id in &livraisons {
            self.placer(id, Statut::ATrier.nom(), suivant)?;
            let ticket = self.trouver_mut(id)?;
            ticket.cause = Some(cause.clone());
            ticket.bloque = Some(maintenant());
        }
        Ok((corrections, livraisons))
    }

    /// Dans « À trier » et « Prêt », la saisie entière, liste comprise ; dans « Analyse », la
    /// liste seule.
    pub fn modifier(&mut self, id: u64, saisie: &Saisie, projet: &Path) -> Result<u64, Erreur> {
        let position = self.position(id)?;
        let ticket = &self.tickets[position];
        let liste = saisie.depend_de.as_deref();
        if liste.is_some() && ticket.genre != Genre::Demande {
            return Err(Erreur::refus(format!(
                "Le ticket #{id} n'est pas une demande. Rien n'a été enregistré."
            )));
        }
        let seule = liste.is_some() && saisie.titre.is_none() && saisie.texte.is_none();
        if !seule {
            self.libre(id)?;
        } else if ticket.en_analyse(EtatAnalyse::EnCours) {
            return Err(Erreur::refus(format!(
                "L'analyse du ticket #{id} est en cours : sa liste se corrige après. Rien n'a \
                 été enregistré."
            )));
        } else if ticket.statut != Statut::Analyse {
            return Err(Erreur::refus(format!(
                "Le ticket #{id} n'est plus dans « Analyse ». Rien n'a été enregistré."
            )));
        }
        // La liste est contrôlée avant que la saisie ne change le ticket.
        let correction = match liste {
            Some(liste) => self.correction(id, liste)?,
            None => None,
        };
        let ticket = &mut self.tickets[position];
        if !seule {
            remplir(ticket, saisie, projet)?;
        }
        if let Some(liste) = correction {
            ticket.depend_de = Some(liste);
            ticket.depend_corrige = true;
        }
        Ok(id)
    }

    /// La liste reçue, par numéros croissants, si elle change celle du ticket #`id` ; refusée
    /// au premier numéro que ce ticket ne peut pas attendre.
    fn correction(&self, id: u64, recue: &[u64]) -> Result<Option<Vec<u64>>, Erreur> {
        let ancienne = self.trouver(id)?.depend_de.as_deref().unwrap_or_default();
        let recue: BTreeSet<u64> = recue.iter().copied().collect();
        if recue == ancienne.iter().copied().collect() {
            return Ok(None);
        }
        let refus = |message: String| Err(Erreur::refus(message));
        for &autre in &recue {
            if autre == id {
                return refus(format!(
                    "Le ticket #{id} ne peut pas s'attendre lui-même. Rien n'a été enregistré."
                ));
            }
            let decoche = format!("Décoche #{autre}, puis réessaie.");
            let Ok(ticket) = self.trouver(autre) else {
                return refus(format!(
                    "Le ticket #{autre} n'existe pas. Rien n'a été enregistré. {decoche}"
                ));
            };
            if ticket.genre != Genre::Demande {
                return refus(format!(
                    "Le ticket #{autre} n'est pas une demande. Rien n'a été enregistré. {decoche}"
                ));
            }
            if let Some(chaine) = self.chaine(autre, id) {
                let suite: Vec<String> = chaine[1..].iter().map(|n| format!("#{n}")).collect();
                let deja = if suite.len() == 1 { "déjà " } else { "" };
                return refus(format!(
                    "#{autre} attend {deja}{} : ces tickets s'attendraient sans fin. Rien n'a été \
                     enregistré. {decoche}",
                    suite.join(", qui attend ")
                ));
            }
        }
        Ok(Some(recue.into_iter().collect()))
    }

    /// Abandonne le travail gardé d'un ticket de « À trier » : la saisie est enregistrée comme
    /// par `modifier`, et il revient dans « Prêt » comme un ticket neuf.
    pub fn repartir(&mut self, id: u64, saisie: &Saisie, projet: &Path) -> Result<u64, Erreur> {
        let ticket = self.trouver(id)?;
        if ticket.statut != Statut::ATrier {
            return Err(Erreur::refus(format!(
                "Le ticket #{id} n'est plus dans « À trier » : rien n'a changé. Ferme ce panneau \
                 pour voir où il en est."
            )));
        }
        if ticket.travail.is_none() {
            return Err(Erreur::refus(format!(
                "Le ticket #{id} n'a plus de travail gardé : rien n'a changé. Clique sur « Mettre \
                 dans Prêt » pour le développer."
            )));
        }
        self.modifier(id, saisie, projet)?;
        self.placer(id, Statut::Pret.nom(), None)?;
        let ticket = self.trouver_mut(id)?;
        ticket.travail = None;
        ticket.analyse = None;
        Ok(id)
    }

    /// Passe dans « Fait » le ticket en cours dont le travail fini vient d'entrer dans le projet,
    /// avec ce que sa `fusion` a réglé, s'il y en a eu une.
    pub fn ranger_le_ramene(&mut self, id: u64, fusion: Option<Fusion>) -> Result<u64, Erreur> {
        if self.en_cours(id)?.travail != Some(EtatTravail::Fini) {
            return Err(Erreur::refus(format!(
                "le ticket #{id} n'a pas de travail fini à ranger"
            )));
        }
        let ticket = self.trouver_mut(id)?;
        ticket.terminer();
        ticket.fusion = fusion;
        Ok(id)
    }

    pub fn deplacer(&mut self, id: u64, saisie: &Saisie) -> Result<u64, Erreur> {
        self.libre(id)?;
        let statut = saisie.statut.as_deref().unwrap_or_default();
        self.placer(id, statut, saisie.avant)?;
        Ok(id)
    }

    pub fn supprimer(&mut self, id: u64) -> Result<u64, Erreur> {
        let position = self.libre(id)?;
        self.tickets.remove(position);
        let listes = self.tickets.iter_mut().filter_map(|t| t.depend_de.as_mut());
        for liste in listes {
            liste.retain(|&autre| autre != id);
        }
        Ok(id)
    }

    /// Range un ticket dans « À trier » ou « Prêt » : avant le ticket donné, sinon à la fin.
    fn placer(&mut self, id: u64, statut: &str, avant: Option<u64>) -> Result<(), Erreur> {
        let statut = [Statut::ATrier, Statut::Pret]
            .into_iter()
            .find(|s| s.nom() == statut)
            .ok_or_else(|| Erreur::refus("un ticket se range dans « À trier » ou dans « Prêt »"))?;
        if avant == Some(id) {
            return Ok(());
        }
        let mut ticket = self.tickets.remove(self.position(id)?);
        let place = self
            .tickets
            .iter()
            .position(|t| Some(t.id) == avant && t.statut == statut)
            .unwrap_or(self.tickets.len());
        if ticket.statut != statut {
            ticket.statut = statut;
            ticket.pret = (statut == Statut::Pret).then(maintenant);
        }
        if statut == Statut::Pret {
            ticket.cause = None;
            ticket.bloque = None;
        }
        self.tickets.insert(place, ticket);
        Ok(())
    }

    /// La tête de « Prêt ». Une demande au travail gardé qui attend encore est passée : elle ne
    /// retient pas celle qu'elle attend.
    fn tete_de_pret(&self) -> Option<&Ticket> {
        self.tickets.iter().find(|t| {
            t.statut == Statut::Pret && (t.travail.is_none() || self.attend(t).is_empty())
        })
    }

    /// Ni ticket en développement ni ticket dans « Analyse », et la tête de « Prêt » n'attend
    /// rien : elle se développe sans analyse. Sinon, une demande s'y analyse.
    fn depart_direct(&self) -> bool {
        self.premier(Statut::EnCours).is_none()
            && self.premier(Statut::Analyse).is_none()
            && self
                .tete_de_pret()
                .is_none_or(|t| self.attend(t).is_empty())
    }

    /// Le ticket à développer : un ticket de « Développement » que Kabiri ne mène pas encore
    /// (`menes`). Sinon, s'il reste une des `places`, le premier de « Analyse » dont l'analyse
    /// est finie et qui n'attend rien, puis la tête de « Prêt » si elle part directement ou
    /// reprend son travail. À côté d'un autre, chacun a sa copie et ses dépendances établies.
    pub(crate) fn a_developper(&self, menes: &[u64], places: usize) -> Option<&Ticket> {
        let developpes = || self.tickets.iter().filter(|t| t.statut == Statut::EnCours);
        if let Some(repris) = developpes().find(|t| !menes.contains(&t.id)) {
            return Some(repris);
        }
        // Rien à côté d'un ticket sans copie : une livraison, une revue et un audit n'en ont pas.
        if developpes().count() >= places || developpes().any(|t| t.travail.is_none()) {
            return None;
        }
        let seul = developpes().next().is_none();
        let peut_partir = |t: &&Ticket| seul || t.depend_de.is_some();
        let analyse = || {
            self.tickets.iter().find(|t| {
                t.statut == Statut::Analyse
                    && t.est_analyse()
                    && self.attend(t).is_empty()
                    && peut_partir(t)
            })
        };
        let tete = || {
            self.tete_de_pret()
                .filter(|t| t.travail.is_some() || self.depart_direct())
                .filter(peut_partir)
        };
        analyse().or_else(tete)
    }

    /// En pause, le ticket de « Développement » à reprendre quand même : ni mené (`menes`), ni
    /// retenu par la pause (`retenus`). Un ticket retenu garde sa place parmi les `places`.
    pub(crate) fn a_reprendre(
        &self,
        menes: &[u64],
        retenus: &[u64],
        places: usize,
    ) -> Option<&Ticket> {
        let developpes = || self.tickets.iter().filter(|t| t.statut == Statut::EnCours);
        let pris = |t: &&Ticket| menes.contains(&t.id) || retenus.contains(&t.id);
        if developpes().filter(pris).count() >= places {
            return None;
        }
        developpes().find(|t| !pris(t))
    }

    /// La demande à analyser : d'abord une analyse interrompue, sinon la tête de « Prêt » mise
    /// là avant `seuil`, si elle ne part pas directement et n'a pas de travail gardé.
    pub(crate) fn a_analyser(&self, seuil: &str) -> Option<&Ticket> {
        let interrompue = self
            .tickets
            .iter()
            .find(|t| t.en_analyse(EtatAnalyse::Interrompue));
        interrompue.or_else(|| {
            self.tete_de_pret().filter(|t| {
                t.genre == Genre::Demande
                    && t.travail.is_none()
                    && !self.depart_direct()
                    && t.pret.as_deref().is_none_or(|pret| pret <= seuil)
            })
        })
    }

    /// Note l'analyse en cours ; venu de « Prêt », le ticket passe à la fin de « Analyse ».
    pub(crate) fn commencer_l_analyse(&mut self, id: u64) -> Result<(), Erreur> {
        let position = self.position(id)?;
        if self.tickets[position].statut == Statut::Pret {
            let mut ticket = self.tickets.remove(position);
            ticket.statut = Statut::Analyse;
            self.tickets.push(ticket);
        }
        self.trouver_mut(id)?.analyse = Some(Analyse {
            etat: EtatAnalyse::EnCours,
            cause: None,
            cout: None,
            tokens: None,
            debut: Some(maintenant()),
            rien_a_developper: false,
        });
        Ok(())
    }

    /// Remet un ticket non réalisé en tête de « À trier », avec la cause.
    pub(crate) fn renvoyer(&mut self, id: u64, cause: &str) -> Result<(), Erreur> {
        let tete = self.premier(Statut::ATrier).map(|t| t.id);
        self.placer(id, Statut::ATrier.nom(), tete)?;
        let ticket = self.trouver_mut(id)?;
        ticket.cause = Some(cause.trim().to_string());
        ticket.bloque = Some(maintenant());
        ticket.pris = None;
        ticket.commande = None;
        ticket.garder_le_travail();
        ticket.oublier_l_analyse_inaboutie();
        Ok(())
    }

    /// Les demandes à faire qui attendent un titre : numéro et texte.
    pub(crate) fn sans_titre(&self) -> impl Iterator<Item = (u64, &str)> {
        self.tickets
            .iter()
            .filter(|t| t.genre == Genre::Demande && t.titre.is_none() && t.statut != Statut::Fait)
            .map(|t| (t.id, t.texte.as_str()))
    }

    /// Pose le titre trouvé pour ce texte, si la demande l'attend toujours.
    pub(crate) fn titrer(&mut self, id: u64, texte: &str, titre: String) {
        if self.sans_titre().any(|attend| attend == (id, texte))
            && let Ok(ticket) = self.trouver_mut(id)
        {
            ticket.titre = Some(titre);
            ticket.titre_auto = true;
        }
    }

    /// Ceux qui manqueraient à cette livraison : bloqués depuis sa mise en file, ou constats
    /// à corriger avant de livrer.
    pub fn manquants(&self, livraison: &Ticket) -> Vec<&Ticket> {
        self.tickets
            .iter()
            .filter(|t| {
                let depuis = matches!((&t.bloque, &livraison.pret), (Some(b), Some(p)) if b >= p);
                let constat = t.constat.as_ref().is_some_and(|c| c.bloquant);
                depuis || (constat && t.statut != Statut::Fait)
            })
            .collect()
    }
}

/// Le titre rendu par Claude Code, s'il en est un : court, sur une ligne, sans balise.
pub(crate) fn titre_trouve(sortie: &str) -> Option<String> {
    let titre = titre_de(sortie);
    let valable = !titre.is_empty() && longueur(&titre) <= TITRE_MAX && !titre.contains('<');
    valable.then_some(titre)
}

/// « #1, #2 ».
pub fn numeros(ids: &[u64]) -> String {
    let numeros = ids.iter().map(|id| format!("#{id}"));
    numeros.collect::<Vec<_>>().join(", ")
}

/// Contrôle la saisie selon le genre du ticket, et l'y reporte.
fn remplir(ticket: &mut Ticket, saisie: &Saisie, projet: &Path) -> Result<(), Erreur> {
    let propre_de = |valeur: &Option<String>| valeur.as_deref().unwrap_or("").trim().to_string();
    match ticket.genre {
        Genre::Livraison => {
            let version = propre_de(&saisie.version);
            let admise =
                ["patch", "minor", "major"].contains(&version.as_str()) || est_un_numero(&version);
            if !version.is_empty() && !admise {
                return Err(Erreur::refus("version attendue : vX.Y.Z"));
            }
            ticket.version = (!version.is_empty()).then_some(version);
            ticket.local = saisie.local == Some(true);
        }
        Genre::Revue | Genre::Audit => {
            let mut perimetre = composer(&propre_de(&saisie.perimetre));
            if perimetre.is_empty() {
                let defaut = if ticket.genre == Genre::Audit {
                    "tout"
                } else {
                    "non-livré"
                };
                perimetre = defaut.to_string();
            }
            let numero = est_un_numero(&perimetre);
            if !numero && perimetre != "tout" && perimetre != "non-livré" {
                return Err(Erreur::refus(PERIMETRES));
            }
            if numero && !version_existe(projet, &perimetre)? {
                return Err(Erreur::refus(format!(
                    "la version {perimetre} n'existe pas"
                )));
            }
            ticket.perimetre = Some(perimetre);
        }
        Genre::Demande => remplir_demande(ticket, saisie)?,
    }
    Ok(())
}

/// Comptée comme le champ de la page la compte.
pub(crate) fn longueur(texte: &str) -> usize {
    texte.encode_utf16().count()
}

fn remplir_demande(ticket: &mut Ticket, saisie: &Saisie) -> Result<(), Erreur> {
    let texte = saisie.texte.as_deref().unwrap_or("").trim();
    if texte.is_empty() {
        return Err(Erreur::refus("écris ta demande avant de créer le ticket"));
    }
    if longueur(texte) > TEXTE_MAX {
        return Err(Erreur::refus(
            "demande trop longue : 4 000 caractères au plus",
        ));
    }
    let donne = saisie.titre.as_deref().or(ticket.titre.as_deref());
    let mut titre = en_une_ligne(donne.unwrap_or(""));
    if longueur(&titre) > TITRE_MAX {
        return Err(Erreur::refus(format!(
            "titre trop long : {TITRE_MAX} caractères au plus"
        )));
    }
    let inchange = ticket.titre.as_deref() == Some(titre.as_str());
    // Un titre trouvé ne vaut plus pour une demande qui change.
    if ticket.titre_auto && inchange && texte != ticket.texte {
        titre.clear();
    }
    if titre.is_empty() || ticket.titre.as_deref() != Some(titre.as_str()) {
        ticket.titre_auto = titre.is_empty();
    }
    if titre.is_empty() && longueur(texte) <= TITRE_COURT && !texte.contains('\n') {
        titre = titre_de(texte);
    }
    ticket.titre = (!titre.is_empty()).then_some(titre);
    ticket.texte = texte.to_string();
    Ok(())
}

/// Sans espaces répétés ni retours à la ligne.
pub fn en_une_ligne(texte: &str) -> String {
    texte.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Une demande courte mise en titre : sans point final ni guillemets autour, avec une majuscule.
fn titre_de(texte: &str) -> String {
    let ligne = en_une_ligne(texte);
    let ligne = ligne.trim_end_matches(['.', ' ']);
    let guillemets = ['"', '«', '»', '“', '”'];
    let cite = ligne
        .strip_prefix(['"', '«', '“'])
        .and_then(|reste| reste.strip_suffix(['"', '»', '”']))
        .filter(|dedans| !dedans.contains(guillemets));
    en_majuscule(cite.map_or(ligne, str::trim))
}

/// Le texte, sa première lettre en majuscule.
pub(crate) fn en_majuscule(texte: &str) -> String {
    let mut lettres = texte.chars();
    match lettres.next() {
        Some(premiere) => premiere.to_uppercase().chain(lettres).collect(),
        None => String::new(),
    }
}

/// Recompose les accents des mots-clés (« prêt », « bloqué », « synthèse »), qu'un terminal ou un
/// fichier peut décomposer.
pub fn composer(texte: &str) -> String {
    texte
        .replace("e\u{301}", "é")
        .replace("e\u{302}", "ê")
        .replace("a\u{300}", "à")
        .replace("a\u{302}", "â")
        .replace("e\u{300}", "è")
        .replace("E\u{301}", "É")
}

/// `vX.Y.Z`.
fn est_un_numero(version: &str) -> bool {
    version.strip_prefix('v').is_some_and(|numero| {
        let parties: Vec<&str> = numero.split('.').collect();
        parties.len() == 3
            && parties
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|o| o.is_ascii_digit()))
    })
}

pub(crate) fn git(projet: &Path, args: &[&str]) -> Result<Output, Erreur> {
    Ok(commande_git(projet, args).output()?)
}

/// Héritées d'un hook, ces variables feraient agir git ailleurs que dans le dossier donné.
pub(crate) fn sans_git_herite(commande: &mut Command) {
    for heritee in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
    ] {
        commande.env_remove(heritee);
    }
}

/// `core.fsmonitor` nomme un programme, comme `uploadpack` qu'un clone partiel lance pour aller
/// chercher un objet manquant : ceux des réglages d'un dépôt ne sont jamais lancés.
pub(crate) fn commande_git(projet: &Path, args: &[&str]) -> Command {
    let mut commande = Command::new("git");
    commande
        .arg("-C")
        .arg(projet)
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .env("GIT_NO_LAZY_FETCH", "1");
    sans_git_herite(&mut commande);
    commande
}

/// Le projet a son dépôt, à sa racine : celui d'un dossier parent ne compte pas.
pub(crate) fn a_un_depot(projet: &Path) -> bool {
    projet.join(".git").exists()
}

/// Crée le dépôt du projet s'il n'en a pas.
pub(crate) fn creer_le_depot(projet: &Path) -> Result<(), Erreur> {
    if a_un_depot(projet) {
        return Ok(());
    }
    git_reussi(projet, &["init", "--quiet"]).map(drop)
}

/// La sortie d'une commande `git` qui doit réussir.
pub(crate) fn git_reussi(projet: &Path, args: &[&str]) -> Result<Vec<u8>, Erreur> {
    reussie(args, git(projet, args)?)
}

pub(crate) fn reussie(args: &[&str], sortie: Output) -> Result<Vec<u8>, Erreur> {
    if sortie.status.success() {
        return Ok(sortie.stdout);
    }
    let mut mots = args.iter();
    let commande = loop {
        match mots.next() {
            // Le réglage qui suit `-c` n'est pas la commande.
            Some(&"-c") => _ = mots.next(),
            Some(mot) if mot.starts_with('-') => {}
            mot => break mot,
        }
    };
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    Err(Erreur::Panne(format!(
        "git {} : {}",
        commande.unwrap_or(&""),
        erreur.trim()
    )))
}

/// Le dépôt du projet a au moins un commit ; un `git` en échec pour une autre raison est une
/// erreur, avec son message.
pub(crate) fn a_un_commit(projet: &Path) -> Result<bool, Erreur> {
    Ok(dernier_commit(projet)?.is_some())
}

/// L'empreinte entière du dernier commit, s'il y en a un ; mêmes erreurs que `a_un_commit`.
pub(crate) fn dernier_commit(projet: &Path) -> Result<Option<String>, Erreur> {
    let sortie = git(projet, &["rev-parse", "-q", "--verify", "HEAD"])?;
    // Avec `-q`, une référence absente sort en 1 sans rien écrire.
    match sortie.status.code() {
        Some(0) => Ok(Some(
            String::from_utf8_lossy(&sortie.stdout).trim().to_string(),
        )),
        Some(1) if sortie.stderr.is_empty() => Ok(None),
        _ => {
            let erreur = String::from_utf8_lossy(&sortie.stderr);
            Err(Erreur::Panne(erreur.trim().to_string()))
        }
    }
}

/// La plus grande de ces versions `vX.Y.Z`, comparées nombre par nombre.
pub(crate) fn plus_grande(versions: Vec<String>) -> Option<String> {
    let numero = |version: &String| -> Vec<u64> {
        let parties = version.trim_start_matches('v').split('.');
        parties.map(|p| p.parse().unwrap_or(0)).collect()
    };
    versions.into_iter().max_by_key(numero)
}

/// Les tags `vX.Y.Z` atteignables depuis HEAD, comme `dernier_tag` de la factory ; sans dépôt ou
/// sans commit, aucun.
pub(crate) fn versions(projet: &Path) -> Result<Vec<String>, Erreur> {
    if !a_un_depot(projet) {
        return Ok(Vec::new());
    }
    tags_atteignables(projet)
}

/// Les mêmes, que le dépôt soit à la racine du projet ou au-dessus.
pub(crate) fn tags_atteignables(projet: &Path) -> Result<Vec<String>, Erreur> {
    let sortie = git(projet, &["tag", "--merged", "HEAD", "--list", "v[0-9]*"])?;
    if !sortie.status.success() {
        return Ok(Vec::new());
    }
    Ok(String::from_utf8_lossy(&sortie.stdout)
        .lines()
        .filter(|tag| est_un_numero(tag))
        .map(String::from)
        .collect())
}

/// Sans dépôt à la racine, rien à vérifier.
fn version_existe(projet: &Path, version: &str) -> Result<bool, Erreur> {
    if !a_un_depot(projet) {
        return Ok(true);
    }
    let tag = format!("refs/tags/{version}");
    let sortie = git(projet, &["rev-parse", "-q", "--verify", &tag])?;
    Ok(sortie.status.success())
}

/// La date en temps universel, à la seconde ; `SUIVI_MAINTENANT` la remplace dans les tests.
pub(crate) fn maintenant() -> String {
    std::env::var("SUIVI_MAINTENANT")
        .ok()
        .filter(|date| !date.is_empty())
        .unwrap_or_else(|| il_y_a(0))
}

/// La date d'il y a ce nombre de secondes, comparable comme texte à celles des tickets.
pub(crate) fn il_y_a(secondes: u64) -> String {
    dater(OffsetDateTime::now_utc() - Duration::from_secs(secondes))
}

/// `AAAA-MM-JJTHH:MM:SSZ`, pour une date en temps universel.
pub(crate) fn dater(t: OffsetDateTime) -> String {
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

/// Les arguments d'une livraison : sa version, et « local ».
pub fn arguments_de_livraison(ticket: &Ticket) -> Vec<String> {
    let local = ticket.local.then(|| "local".to_string());
    ticket.version.clone().into_iter().chain(local).collect()
}

/// Un script de la factory, lancé depuis la racine du projet.
fn script(scripts: &Path, kabiri: &Path, projet: &Path, nom: &str) -> Command {
    let mut commande = Command::new("bash");
    commande
        .arg(scripts.join(nom))
        .current_dir(projet)
        .env(PROGRAMME, kabiri);
    commande
}

/// Les arguments de la commande qui traite ce ticket ; « non-livré » se résout au lancement.
fn arguments(
    ticket: &Ticket,
    scripts: &Path,
    kabiri: &Path,
    projet: &Path,
) -> Result<Vec<String>, Erreur> {
    let perimetre = ticket.perimetre.as_deref().unwrap_or_default();
    Ok(match ticket.genre {
        Genre::Demande => vec![ticket.texte.clone()],
        Genre::Livraison => arguments_de_livraison(ticket),
        _ if perimetre == "tout" => vec!["dépôt entier".to_string()],
        _ if perimetre != "non-livré" => vec![perimetre.to_string()],
        _ => {
            let sortie = script(scripts, kabiri, projet, "perimetre-review.sh").output()?;
            let texte = String::from_utf8_lossy(&sortie.stdout);
            let trouve = texte.lines().find_map(|l| l.strip_prefix("PÉRIMÈTRE: "));
            let refus = || {
                let erreurs = String::from_utf8_lossy(&sortie.stderr);
                let message = format!("{texte}{erreurs}").trim().to_string();
                Erreur::refus(if message.is_empty() {
                    "périmètre introuvable".to_string()
                } else {
                    message
                })
            };
            vec![trouve.ok_or_else(refus)?.to_string()]
        }
    })
}

/// Ce qui est demandé à la session qui traite ce ticket.
pub(crate) fn demande_de_session(
    ticket: &Ticket,
    scripts: &Path,
    kabiri: &Path,
    projet: &Path,
) -> Result<String, Erreur> {
    let commande = format!("/factory:{}", ticket.genre.commande());
    let mots = [vec![commande], arguments(ticket, scripts, kabiri, projet)?].concat();
    Ok(mots.join(" "))
}

/// Le suivi de la commande en cours.
pub(crate) fn suivi(memoire: &Memoire) -> Value {
    let texte = memoire.lire(SUIVI).ok().flatten().unwrap_or_default();
    // Un suivi absent ou coupé ne dit rien.
    serde_json::from_str(&texte).unwrap_or_default()
}

/// Passe un ticket dans « Développement » et démarre le suivi de sa commande, au compte de `session`.
/// Rend le kanban à jour et ce que le suivi a écrit.
///
/// Fini, le ticket revient seulement dans « Développement » : aucune commande ne s'ouvre, et il
/// retrouve la sienne.
///
/// Comme pour `faire`, `bloquer` et `arreter`, `principale` tient le kanban et `memoire`, celle du
/// ticket, son plan et son suivi : deux mémoires différentes pour une demande développée dans la
/// copie, la même deux fois sinon.
pub fn prendre(
    principale: &Memoire,
    memoire: &Memoire,
    scripts: &Path,
    kabiri: &Path,
    id: u64,
    session: Option<&str>,
) -> Result<(Kanban, String), Erreur> {
    let projet = principale.projet();
    let arguments = arguments(lire(principale)?.trouver(id)?, scripts, kabiri, projet)?;
    let dans_la_copie = memoire.chemin("") != principale.chemin("");
    let (genre, fini) = modifier(principale, |kanban| {
        kanban.trouver(id)?;
        // Deux tickets en cours ont chacun leur copie.
        let gene = |t: &&Ticket| {
            t.statut == Statut::EnCours && t.id != id && !(dans_la_copie && t.travail.is_some())
        };
        if let Some(autre) = kanban.tickets.iter().find(gene) {
            return Err(Erreur::refus(format!(
                "le ticket #{} est déjà en cours",
                autre.id
            )));
        }
        let ticket = kanban.trouver_mut(id)?;
        match ticket.statut {
            Statut::EnCours => {}
            statut
                if statut == Statut::Pret
                    || (statut == Statut::Analyse && ticket.est_analyse()) =>
            {
                ticket.statut = Statut::EnCours;
                ticket.pris = Some(maintenant());
            }
            _ => {
                return Err(Erreur::refus(format!(
                    "le ticket #{id} n'est pas dans « Prêt »"
                )));
            }
        }
        ticket.cause = None;
        if ticket.travail == Some(EtatTravail::Fini) {
            return Ok((ticket.genre, true));
        }
        if dans_la_copie {
            ticket.travail = Some(EtatTravail::EnCours);
        }
        ticket.session = session.map(String::from);
        if ticket.genre.rend_un_rapport() {
            ticket.rapport = None;
        }
        Ok((ticket.genre, false))
    })?;
    let texte = if fini {
        String::new()
    } else {
        ouvrir_commande(memoire, genre.commande(), &arguments, session)?
    };
    // Fini, la commande reste celle que son suivi porte : sa carte y garde son coût.
    let debut = suivi(memoire)["debut"].as_str().map(String::from);
    modifier(principale, |kanban| {
        kanban.trouver_mut(id)?.commande = debut;
        Ok(())
    })?;
    Ok((lire(principale)?, texte))
}

/// Démarre, ou reprend s'il est ouvert, le suivi d'une commande au compte de `session` ; rend ce
/// que le suivi dit. Sans `session`, celle de l'environnement compte.
pub(crate) fn ouvrir_commande(
    memoire: &Memoire,
    commande: &str,
    arguments: &[String],
    session: Option<&str>,
) -> Result<String, Erreur> {
    let mut contexte = Contexte::de_l_environnement();
    if let Some(session) = session {
        contexte.session = session.to_string();
    }
    let debut = ["début", commande].map(String::from);
    let demande = [debut.as_slice(), arguments].concat();
    suivi::tenir(memoire, &contexte, &demande)
        .map_err(|e| Erreur::refus(format!("le suivi n'a pas démarré : {e}")))
}

/// Le suivi d'une commande qui n'est pas finie.
pub(crate) fn suivi_ouvert(memoire: &Memoire) -> Option<Value> {
    let suivi = suivi(memoire);
    let ouvert = ["en-cours", "en-attente"]
        .map(Some)
        .contains(&suivi["statut"].as_str());
    ouvert.then_some(suivi)
}

/// Le suivi de la commande en cours qu'aucun ticket ne porte.
pub(crate) fn commande_libre(memoire: &Memoire) -> Result<Option<Value>, Erreur> {
    let Some(suivi) = suivi_ouvert(memoire) else {
        return Ok(None);
    };
    let debut = suivi["debut"].as_str();
    let porte = lire(memoire)?
        .tickets
        .iter()
        // La commande aussi : un atelier peut commencer à la seconde où un ticket a été pris.
        .any(|t| {
            t.commande.is_some()
                && t.commande.as_deref() == debut
                && suivi["commande"] == t.genre.commande()
        });
    Ok((!porte).then_some(suivi))
}

/// Les tâches à faire du plan : le rang de leur ligne « Statut: » et leur titre.
fn taches_a_faire(plan: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut titre = None;
    plan.lines().enumerate().filter_map(move |(rang, ligne)| {
        if let Some(tache) = ligne.strip_prefix("### T-") {
            titre = Some(tache.split_once('—').map_or(tache, |(_, t)| t).trim());
        } else if ligne.starts_with("##") {
            titre = None;
        } else if ligne.starts_with("Statut: à-faire") {
            return titre.map(|titre| (rang, titre));
        }
        None
    })
}

/// Le titre de la première tâche à faire du plan.
pub(crate) fn tache_a_faire(memoire: &Memoire) -> io::Result<Option<String>> {
    let plan = memoire.lire(PLAN)?.unwrap_or_default();
    Ok(taches_a_faire(&plan)
        .next()
        .map(|(_, titre)| titre.to_string()))
}

/// Le plan, ses tâches à faire passées « bloquée » avec cette cause ; rien s'il n'en a pas.
fn bloquer_les_taches(plan: &str, cause: &str) -> Option<String> {
    let rangs: Vec<usize> = taches_a_faire(plan).map(|(rang, _)| rang).collect();
    if rangs.is_empty() {
        return None;
    }
    let lignes = plan.split_inclusive('\n').enumerate().map(|(rang, ligne)| {
        if !rangs.contains(&rang) {
            return ligne.to_string();
        }
        let fin = if ligne.ends_with("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        format!("Statut: bloquée{fin}Cause: {cause}{fin}")
    });
    Some(lignes.collect())
}

/// La demande de la dernière commande `improve` qui en avait une : suivie, sinon passée.
pub(crate) fn derniere_demande(memoire: &Memoire) -> io::Result<Option<String>> {
    let demande = |commande: &Value| {
        let improve = commande["commande"] == Genre::Demande.commande();
        let texte = en_une_ligne(commande["arguments"].as_str().unwrap_or_default());
        (improve && !texte.is_empty()).then_some(texte)
    };
    if let Some(texte) = demande(&suivi(memoire)) {
        return Ok(Some(texte));
    }
    let historique = memoire.lire(HISTORIQUE)?.unwrap_or_default();
    Ok(commandes_passees(&historique)
        .rev()
        .find_map(|commande| demande(&commande)))
}

/// Les commandes de `historique.js`, une ligne `demande({…});` chacune, de la première à la
/// dernière ; une ligne coupée est passée.
pub(crate) fn commandes_passees(historique: &str) -> impl DoubleEndedIterator<Item = Value> {
    historique.lines().filter_map(|ligne| {
        let commande = ligne.strip_prefix("demande(")?.strip_suffix(");")?;
        serde_json::from_str(commande).ok()
    })
}

/// Ferme le suivi resté ouvert d'une commande `commande` qu'aucun ticket ne porte.
pub(crate) fn fermer_commande_libre(
    memoire: &Memoire,
    commande: &str,
    fin: &str,
) -> Result<(), Erreur> {
    if commande_libre(memoire)?.is_some_and(|suivi| suivi["commande"] == commande) {
        clore(memoire, fin);
    }
    Ok(())
}

/// Ferme le suivi resté ouvert après un verdict : il passerait pour une commande en cours.
fn fermer(memoire: &Memoire, ticket: &Ticket, fin: &str) -> Result<(), Erreur> {
    let debut = suivi_ouvert(memoire).map(|s| s["debut"].as_str().map(String::from));
    if debut.is_some_and(|debut| debut == ticket.commande) {
        clore(memoire, fin);
    }
    Ok(())
}

/// Le verdict d'un ticket, ou la fin d'une session, vaut même si le suivi ne se ferme pas : son
/// refus est ignoré. Appelé sous le verrou du kanban, que le suivi ne prend donc jamais.
fn clore(memoire: &Memoire, fin: &str) {
    let demande = ["fin", fin].map(String::from);
    let _ = suivi::tenir(memoire, &Contexte::de_l_environnement(), &demande);
}

/// Les fichiers modifiés et non commités du projet ; sans dépôt à la racine, aucun.
pub(crate) fn non_commites(projet: &Path) -> Result<Vec<String>, Erreur> {
    lire_l_etat(projet, "--untracked-files=all", false)
}

/// Parmi eux, les seuls fichiers que git suit déjà.
pub(crate) fn suivis_modifies(projet: &Path) -> Result<Vec<String>, Erreur> {
    lire_l_etat(projet, "--untracked-files=no", false)
}

/// Comme `non_commites`, sans lancer de programme choisi par le dépôt : pour la prise en charge,
/// avant que l'humain ait accepté le projet.
pub(crate) fn non_commites_sans_programmes(projet: &Path) -> Result<Vec<String>, Erreur> {
    lire_l_etat(projet, "--untracked-files=all", true)
}

/// Comme `suivis_modifies`, avec la même protection.
pub(crate) fn suivis_modifies_sans_programmes(projet: &Path) -> Result<Vec<String>, Erreur> {
    lire_l_etat(projet, "--untracked-files=no", true)
}

/// Les variables d'environnement qui coupent les filtres `clean` et `process` des réglages du
/// dépôt, numérotées à la suite de celles déjà là. Jamais par `-c`, qui coupe un nom au premier `=`.
fn sans_filtres(projet: &Path) -> Result<Vec<(String, OsString)>, Erreur> {
    let args = [
        "config",
        "--show-scope",
        "--null",
        "--name-only",
        "--get-regexp",
        r"^filter\.",
    ];
    let sortie = git(projet, &args)?;
    // Sans filtre, `git config` sort en 1.
    let lus = match sortie.status.code() {
        Some(1) => Vec::new(),
        _ => reussie(&args, sortie)?,
    };
    // Des paires : la portée, puis la clé `filter.<nom>.<variable>`.
    let mut champs = lus.split(|&octet| octet == 0);
    let mut filtres = BTreeSet::new();
    while let (Some(portee), Some(cle)) = (champs.next(), champs.next()) {
        if matches!(portee, b"local" | b"worktree")
            && let Some(fin) = cle.iter().rposition(|&octet| octet == b'.')
        {
            filtres.insert(&cle[..fin]);
        }
    }
    let premier = env::var("GIT_CONFIG_COUNT")
        .ok()
        .and_then(|nombre| nombre.parse().ok())
        .unwrap_or(0_usize);
    let reglages = filtres.iter().flat_map(|filtre| {
        [("clean", ""), ("process", ""), ("required", "false")].map(|(variable, valeur)| {
            let cle = [filtre, b".".as_slice(), variable.as_bytes()].concat();
            (OsString::from_vec(cle), OsString::from(valeur))
        })
    });
    let mut variables = Vec::new();
    let mut nombre = premier;
    for (cle, valeur) in reglages {
        variables.push((format!("GIT_CONFIG_KEY_{nombre}"), cle));
        variables.push((format!("GIT_CONFIG_VALUE_{nombre}"), valeur));
        nombre += 1;
    }
    if nombre > premier {
        variables.push(("GIT_CONFIG_COUNT".to_string(), nombre.to_string().into()));
    }
    Ok(variables)
}

fn lire_l_etat(projet: &Path, nouveaux: &str, prudent: bool) -> Result<Vec<String>, Erreur> {
    if !a_un_depot(projet) {
        return Ok(Vec::new());
    }
    // Sans verrou facultatif : une session commite peut-être au même moment.
    let mut args = vec![
        "--no-optional-locks",
        "status",
        "--porcelain",
        "-z",
        "--no-renames",
        nouveaux,
    ];
    let mut variables = Vec::new();
    if prudent {
        // `git status` dans un sous-module suivrait les réglages de celui-ci.
        args.push("--ignore-submodules=dirty");
        variables = sans_filtres(projet)?;
    }
    let mut commande = commande_git(projet, &args);
    let sortie = reussie(&args, commande.envs(variables).output()?)?;
    // Chaque entrée : deux lettres d'état, une espace, le chemin.
    Ok(sortie
        .split(|&octet| octet == 0)
        .filter_map(|entree| entree.get(3..))
        .map(|chemin| String::from_utf8_lossy(chemin).into_owned())
        .collect())
}

/// Passe le ticket en cours dans « Fait ». Développé dans la copie, il est seulement noté fini et
/// reste en cours : `ranger_le_ramene` le range une fois son travail dans le projet.
pub fn faire(principale: &Memoire, memoire: &Memoire, id: u64) -> Result<(), Erreur> {
    if !non_commites(memoire.projet())?.is_empty() {
        return Err(Erreur::refus(format!(
            "le code a des modifications non commitées : le ticket #{id} n'est pas fait"
        )));
    }
    modifier(principale, |kanban| {
        let ticket = kanban.en_cours(id)?;
        if ticket.genre.rend_un_rapport() && ticket.rapport.is_none() {
            return Err(Erreur::refus(format!(
                "le ticket #{id} n'a pas de rapport : « kanban.sh rapport <chemin> » d'abord"
            )));
        }
        fermer(memoire, ticket, "terminé")?;
        let ticket = kanban.trouver_mut(id)?;
        match ticket.travail {
            Some(EtatTravail::EnCours | EtatTravail::Fini) => {
                ticket.travail = Some(EtatTravail::Fini);
            }
            _ => ticket.terminer(),
        }
        Ok(())
    })
}

/// Remet le ticket en cours en tête de « À trier », avec la cause.
pub fn bloquer(
    principale: &Memoire,
    memoire: &Memoire,
    id: u64,
    cause: &str,
) -> Result<(), Erreur> {
    modifier(principale, |kanban| {
        fermer(memoire, kanban.en_cours(id)?, "échec")?;
        kanban.renvoyer(id, cause)
    })
}

/// Arrête le ticket en cours à la demande de l'humain : son suivi est fermé et il revient en tête
/// de « À trier ». Sans travail gardé, les tâches que sa demande laissait à faire sont
/// abandonnées.
pub(crate) fn arreter(principale: &Memoire, memoire: &Memoire, id: u64) -> Result<(), Erreur> {
    modifier(principale, |kanban| {
        if kanban.en_cours(id)?.travail.is_none() {
            // Avant la fermeture du suivi, qui relit le plan.
            let plan = memoire.lire(PLAN)?.unwrap_or_default();
            let cause = format!("ticket #{id} {ARRETE}");
            if let Some(plan) = bloquer_les_taches(&plan, &cause) {
                memoire.ecrire(PLAN, &plan, 0o644)?;
            }
        }
        fermer(memoire, kanban.en_cours(id)?, "arrêté")?;
        kanban.renvoyer(id, ARRETE)
    })
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[test]
    fn REQ014_AC9_seules_les_taches_a_faire_du_plan_sont_bloquees() {
        for sans in [
            "",
            "### T-001 — socle\nStatut: fait\n",
            "## Notes\nStatut: à-faire\n",
        ] {
            assert_eq!(bloquer_les_taches(sans, "cause"), None, "{sans:?}");
        }
        // Les fins de ligne restent, et la dernière ligne peut ne pas en avoir.
        let plan = "### T-001 — a\r\nStatut: à-faire\r\n### T-002 — b\nStatut: à-faire";
        let bloque = "### T-001 — a\r\nStatut: bloquée\r\nCause: x\r\n### T-002 — b\nStatut: bloquée\nCause: x\n";
        assert_eq!(bloquer_les_taches(plan, "x").as_deref(), Some(bloque));
    }

    #[test]
    fn REQ012_AC3_seul_un_titre_court_et_sans_balise_est_retenu() {
        let propre = "Ajouter l'export CSV".to_string();
        assert_eq!(titre_trouve("« ajouter l'export CSV ».\n"), Some(propre));
        let long = "a".repeat(TITRE_MAX + 1);
        for refuse in ["", "  \n", ".", "<demande>", long.as_str()] {
            assert_eq!(titre_trouve(refuse), None, "{refuse:?}");
        }
        let mut kanban = Kanban::default();
        let saisie = Saisie {
            texte: Some("une demande bien trop longue pour servir elle-même de titre".into()),
            ..Saisie::default()
        };
        kanban.creer(&saisie, Path::new(".")).expect("ticket");
        kanban.titrer(1, "un texte modifié entre-temps", "Périmé".into());
        assert_eq!(kanban.tickets[0].titre, None);
    }

    /// La ligne d'un ticket #1 telle que `kanban.json` l'écrit, suivie de ces champs facultatifs.
    fn ligne(statut: &str, suite: &str) -> String {
        format!(
            r#"{{"id":1,"type":"demande","titre":"T","titre_auto":false,"texte":"t","statut":"{statut}","version":null,"local":false,"cree":"c","pret":null,"pris":null,"fini":null,"commande":null,"session":null,"cause":null,"bloque":null{suite}}}"#
        )
    }

    /// Un `kanban.json` de ce seul ticket.
    fn fichier(ligne: &str) -> String {
        format!(
            "{{\n  \"$schema\": \"s\",\n  \"format\": 1,\n  \"suivant\": 2,\n  \"tickets\": [\n    {ligne}\n  ]\n}}\n"
        )
    }

    fn schema_du_ticket() -> serde_json::Value {
        let schema: serde_json::Value =
            serde_json::from_str(include_str!("../factory/schemas/kanban.schema.json"))
                .expect("schéma");
        schema["properties"]["tickets"]["items"].clone()
    }

    fn analyse_a(etat: EtatAnalyse) -> Analyse {
        Analyse {
            etat,
            cause: None,
            cout: None,
            tokens: None,
            debut: None,
            rien_a_developper: false,
        }
    }

    /// Les demandes #1, #2…, chacune dans sa colonne avec sa liste ; dans « Analyse », analysée.
    fn demandes(tickets: &[(Statut, Option<&[u64]>)]) -> Kanban {
        let mut kanban = Kanban::default();
        let saisie = Saisie {
            texte: Some("trier".to_string()),
            ..Saisie::default()
        };
        for &(statut, liste) in tickets {
            let id = kanban.creer(&saisie, Path::new(".")).expect("ticket");
            let ticket = kanban.trouver_mut(id).expect("ticket");
            ticket.statut = statut;
            ticket.depend_de = liste.map(<[u64]>::to_vec);
            ticket.analyse = (statut == Statut::Analyse).then(|| analyse_a(EtatAnalyse::Terminee));
        }
        kanban
    }

    fn a_developper(kanban: &Kanban) -> Option<u64> {
        kanban.a_developper(&[], 1).map(|t| t.id)
    }

    fn a_analyser(kanban: &Kanban) -> Option<u64> {
        kanban.a_analyser("z").map(|t| t.id)
    }

    fn attend(kanban: &Kanban, id: u64) -> Vec<u64> {
        kanban.attend(kanban.trouver(id).expect("ticket"))
    }

    /// Comme `demandes`, où chaque ticket de « Développement » a sa copie et chaque autre ticket
    /// sa liste de dépendances, vide s'il n'en donne pas.
    fn menees(tickets: &[(Statut, &[u64])]) -> Kanban {
        let listes: Vec<_> = tickets.iter().map(|&(s, liste)| (s, Some(liste))).collect();
        let mut kanban = demandes(&listes);
        for ticket in &mut kanban.tickets {
            if ticket.statut == Statut::EnCours {
                ticket.travail = Some(EtatTravail::EnCours);
            }
        }
        kanban
    }

    #[test]
    fn REQ014_AC3_REQ097_AC2_en_pause_ne_repart_qu_un_ticket_que_la_pause_ne_retient_pas() {
        let kanban = menees(&[
            (Statut::EnCours, &[]),
            (Statut::EnCours, &[]),
            (Statut::Pret, &[]),
        ]);
        let repris = |menes: &[u64], retenus: &[u64], places| {
            kanban.a_reprendre(menes, retenus, places).map(|t| t.id)
        };
        assert_eq!(repris(&[], &[3], 2), Some(1));
        // Un ticket coupé attend « Continuer » ; l'autre repart.
        assert_eq!(repris(&[], &[1], 2), Some(2));
        assert_eq!(repris(&[], &[1, 2], 2), None);
        // Il garde sa place : réglé sur 1, l'autre ne la prend pas.
        assert_eq!(repris(&[], &[1], 1), None);
        assert_eq!(repris(&[2], &[], 1), None);
        // Aucun nouveau départ.
        assert_eq!(repris(&[1, 2], &[], 2), None);
    }

    fn du_ticket(kanban: &mut Kanban, id: u64) -> &mut Ticket {
        kanban.trouver_mut(id).expect("ticket")
    }

    /// Le choix, à côté des tickets menés, sur deux places.
    fn a_cote(kanban: &Kanban, menes: &[u64]) -> Option<u64> {
        kanban.a_developper(menes, 2).map(|t| t.id)
    }

    #[test]
    fn REQ096_AC2_la_seconde_demarre_analysee_sans_attente_et_avec_une_place() {
        use Statut::{Analyse, EnCours, Fait};
        let mut kanban = menees(&[(EnCours, &[]), (Analyse, &[3]), (Analyse, &[])]);
        for etat in [EtatAnalyse::Terminee, EtatAnalyse::Echouee] {
            du_ticket(&mut kanban, 3).analyse = Some(analyse_a(etat));
            assert_eq!(a_cote(&kanban, &[1]), Some(3), "{etat:?}");
        }
        assert_eq!(
            kanban.a_developper(&[1], 1).map(|t| t.id),
            None,
            "une place"
        );
        du_ticket(&mut kanban, 3).analyse = Some(analyse_a(EtatAnalyse::EnCours));
        assert_eq!(a_cote(&kanban, &[1]), None, "analyse pas finie");
        // Ce dont #2 dépend est dans « Fait ».
        du_ticket(&mut kanban, 3).statut = Fait;
        assert_eq!(a_cote(&kanban, &[1]), Some(2));
        // Les deux places prises.
        let pleine = menees(&[(EnCours, &[]), (EnCours, &[]), (Analyse, &[])]);
        assert_eq!(a_cote(&pleine, &[1, 2]), None);
        // Un ticket de « Développement » que personne ne mène est repris d'abord, dans l'ordre
        // de la colonne, quel que soit le nombre de places.
        assert_eq!(a_cote(&pleine, &[1]), Some(2));
        assert_eq!(a_cote(&pleine, &[]), Some(1));
        assert_eq!(pleine.a_developper(&[1], 1).map(|t| t.id), Some(2));
    }

    #[test]
    fn REQ096_AC4_sans_dependances_etablies_une_demande_ne_demarre_pas_a_cote() {
        use Statut::{Analyse, EnCours, Pret};
        let mut kanban = menees(&[(EnCours, &[]), (Analyse, &[]), (Analyse, &[])]);
        du_ticket(&mut kanban, 2).depend_de = None;
        assert_eq!(a_cote(&kanban, &[1]), Some(3));
        du_ticket(&mut kanban, 3).depend_de = None;
        assert_eq!(a_cote(&kanban, &[1]), None);
        // De même pour une demande au travail gardé.
        let mut gardee = menees(&[(EnCours, &[]), (Pret, &[])]);
        du_ticket(&mut gardee, 2).travail = Some(EtatTravail::Garde);
        du_ticket(&mut gardee, 2).depend_de = None;
        assert_eq!(a_cote(&gardee, &[1]), None);
        // Plus aucun ticket en développement : elle part.
        du_ticket(&mut gardee, 1).statut = Statut::Fait;
        assert_eq!(a_cote(&gardee, &[]), Some(2));
        du_ticket(&mut kanban, 1).statut = Statut::Fait;
        assert_eq!(a_cote(&kanban, &[]), Some(2));
    }

    #[test]
    fn REQ096_AC6_sans_copie_un_seul_ticket_est_en_developpement() {
        use Statut::{Analyse, EnCours, Pret};
        let mut kanban = menees(&[(EnCours, &[]), (Analyse, &[]), (Pret, &[])]);
        du_ticket(&mut kanban, 3).travail = Some(EtatTravail::Garde);
        assert_eq!(a_cote(&kanban, &[1]), Some(2), "à côté d'une copie");
        // Commencé dans le dossier principal.
        du_ticket(&mut kanban, 1).travail = None;
        assert_eq!(a_cote(&kanban, &[1]), None);
        du_ticket(&mut kanban, 2).statut = Statut::Fait;
        assert_eq!(a_cote(&kanban, &[1]), None, "travail gardé");
        du_ticket(&mut kanban, 1).travail = Some(EtatTravail::EnCours);
        assert_eq!(a_cote(&kanban, &[1]), Some(3));
        // Une livraison, une revue et un audit n'ont pas de copie.
        du_ticket(&mut kanban, 1).travail = None;
        for genre in [Genre::Livraison, Genre::Revue, Genre::Audit] {
            du_ticket(&mut kanban, 1).genre = genre;
            assert_eq!(a_cote(&kanban, &[1]), None, "{genre:?}");
        }
    }

    #[test]
    fn REQ096_AC6_un_second_ticket_n_est_pris_que_si_les_deux_ont_une_copie() {
        let principale = crate::memoire_de_test("prendre-deux-principale");
        let copie = crate::memoire_de_test("prendre-deux-copie");
        let mut depart = menees(&[(Statut::EnCours, &[]), (Statut::Pret, &[])]);
        du_ticket(&mut depart, 1).travail = None;
        modifier(&principale, |kanban| {
            *kanban = depart;
            Ok(())
        })
        .expect("kanban");
        let prendre = |du_ticket: &Memoire| {
            let (scripts, kabiri) = (Path::new("scripts"), Path::new("kabiri"));
            super::prendre(&principale, du_ticket, scripts, kabiri, 2, None).map(|_| ())
        };
        let refuse = |resultat: Result<(), Erreur>| {
            assert!(
                matches!(&resultat, Err(Erreur::Refus(m)) if m == "le ticket #1 est déjà en cours"),
                "{resultat:?}"
            );
        };
        // Le premier n'a pas de copie, puis c'est le second qui n'en aurait pas.
        refuse(prendre(&copie));
        modifier(&principale, |kanban| {
            kanban.trouver_mut(1)?.travail = Some(EtatTravail::EnCours);
            Ok(())
        })
        .expect("copie du premier");
        refuse(prendre(&principale));
        prendre(&copie).expect("chacun sa copie");
        let kanban = lire(&principale).expect("kanban");
        assert_eq!(kanban.trouver(2).expect("#2").statut, Statut::EnCours);
    }

    #[test]
    fn REQ077_AC2_une_livraison_une_revue_ou_un_audit_ne_demarre_jamais_a_cote() {
        use Statut::{Analyse, EnCours, Fait, Pret};
        for genre in [Genre::Livraison, Genre::Revue, Genre::Audit] {
            let mut kanban = menees(&[(EnCours, &[]), (Pret, &[]), (Pret, &[])]);
            du_ticket(&mut kanban, 2).genre = genre;
            // Il attend, et rien de placé dessous n'avance.
            assert_eq!(a_cote(&kanban, &[1]), None, "{genre:?}");
            du_ticket(&mut kanban, 1).statut = Analyse;
            du_ticket(&mut kanban, 1).analyse = Some(analyse_a(EtatAnalyse::EnCours));
            assert_eq!(a_cote(&kanban, &[]), None, "{genre:?} et « Analyse »");
            du_ticket(&mut kanban, 1).statut = Fait;
            assert_eq!(a_cote(&kanban, &[]), Some(2), "{genre:?} seul");
        }
    }

    #[test]
    fn REQ077_AC5_chaque_place_libre_prend_la_premiere_analysee_de_haut_en_bas() {
        use Statut::{Analyse, EnCours, Fait, Pret};
        let mut kanban = menees(&[
            (EnCours, &[]),
            (Analyse, &[]),
            (Analyse, &[1]),
            (Analyse, &[]),
            (Analyse, &[]),
            (Pret, &[]),
        ]);
        du_ticket(&mut kanban, 2).analyse = Some(analyse_a(EtatAnalyse::Interrompue));
        assert_eq!(a_cote(&kanban, &[1]), Some(4));
        // Close par son analyse, elle n'est pas prise.
        du_ticket(&mut kanban, 4).statut = Fait;
        assert_eq!(a_cote(&kanban, &[1]), Some(5));
        // La tête de « Prêt » attend que « Analyse » soit vide, puis son analyse.
        du_ticket(&mut kanban, 5).statut = Fait;
        assert_eq!(a_cote(&kanban, &[1]), None);
        for id in [2, 3] {
            du_ticket(&mut kanban, id).statut = Fait;
        }
        assert_eq!(a_cote(&kanban, &[1]), None, "jamais sans analyse à côté");
    }

    #[test]
    fn REQ077_AC22_le_travail_garde_attend_une_place_et_les_analyses_pretes() {
        use Statut::{Analyse, EnCours, Fait, Pret};
        let mut kanban = menees(&[
            (EnCours, &[]),
            (EnCours, &[]),
            (Analyse, &[]),
            (Pret, &[]),
            (Pret, &[]),
        ]);
        du_ticket(&mut kanban, 4).travail = Some(EtatTravail::Garde);
        du_ticket(&mut kanban, 5).travail = Some(EtatTravail::Garde);
        assert_eq!(a_cote(&kanban, &[1, 2]), None, "aucune place");
        du_ticket(&mut kanban, 2).statut = Fait;
        assert_eq!(a_cote(&kanban, &[1]), Some(3), "l'analysée d'abord");
        // Une demande de « Analyse » qui dépend d'elle ne la bloque pas.
        du_ticket(&mut kanban, 3).depend_de = Some(vec![4]);
        assert_eq!(a_cote(&kanban, &[1]), Some(4));
        // Elle attend sa place : celle placée derrière attend aussi.
        du_ticket(&mut kanban, 4).depend_de = None;
        assert_eq!(a_cote(&kanban, &[1]), None);
        // Elle attend une demande pas faite : celle placée derrière avance.
        du_ticket(&mut kanban, 4).depend_de = Some(vec![1]);
        assert_eq!(a_cote(&kanban, &[1]), Some(5));
    }

    #[test]
    fn REQ084_AC2_une_demande_qui_attend_ne_retient_pas_celle_placee_derriere() {
        use Statut::{Analyse, EnCours};
        let kanban = menees(&[(EnCours, &[]), (Analyse, &[1]), (Analyse, &[])]);
        assert_eq!(a_cote(&kanban, &[1]), Some(3));
        // Le nombre de développements suit les places.
        assert_eq!(kanban.a_developper(&[1], 1).map(|t| t.id), None);
    }

    /// La correction d'une liste, seule comme depuis « Analyse » ou avec le titre et la demande.
    fn correction(liste: &[u64], texte: Option<&str>) -> Saisie {
        Saisie {
            titre: texte.map(String::from),
            texte: texte.map(String::from),
            depend_de: Some(liste.to_vec()),
            ..Saisie::default()
        }
    }

    /// La correction refusée avec ce message, sans que rien ne change.
    fn refus_de_correction(kanban: &mut Kanban, id: u64, saisie: &Saisie, message: &str) {
        let avant = kanban.ecrit().expect("texte");
        let resultat = kanban.modifier(id, saisie, Path::new("."));
        assert!(
            matches!(&resultat, Err(Erreur::Refus(m)) if m == message),
            "{message} : {resultat:?}"
        );
        assert_eq!(kanban.ecrit().expect("texte"), avant, "{message}");
    }

    #[test]
    fn REQ085_AC2_la_correction_est_refusee_hors_de_ses_colonnes_et_pour_les_autres_types() {
        let projet = Path::new(".");
        let commencee = "L'analyse du ticket #2 est en cours : sa liste se corrige après. \
                         Rien n'a été enregistré.";
        let partie = "Le ticket #2 n'est plus dans « Analyse ». Rien n'a été enregistré.";
        let mut kanban = demandes(&[(Statut::ATrier, None), (Statut::Analyse, None)]);
        kanban.tickets[1].analyse = Some(analyse_a(EtatAnalyse::EnCours));
        refus_de_correction(&mut kanban, 2, &correction(&[1], None), commencee);
        refus_de_correction(
            &mut kanban,
            2,
            &correction(&[1], Some("après")),
            "Le ticket #2 est en analyse : il ne se modifie plus.",
        );
        // Passé ailleurs entre-temps, y compris revenu dans « À trier » ou « Prêt ».
        for statut in [Statut::EnCours, Statut::Fait, Statut::ATrier, Statut::Pret] {
            let mut kanban = demandes(&[(Statut::ATrier, None), (statut, None)]);
            refus_de_correction(&mut kanban, 2, &correction(&[1], None), partie);
        }
        for (statut, etat) in [(Statut::EnCours, "en cours"), (Statut::Fait, "fait")] {
            let mut kanban = demandes(&[(Statut::ATrier, None), (statut, None)]);
            let message = format!("le ticket #2 est {etat} : il ne se modifie plus");
            refus_de_correction(&mut kanban, 2, &correction(&[1], Some("après")), &message);
        }
        for genre in [Genre::Livraison, Genre::Revue, Genre::Audit] {
            for statut in [Statut::ATrier, Statut::Pret] {
                let mut kanban = demandes(&[(Statut::ATrier, None), (statut, None)]);
                kanban.tickets[1].genre = genre;
                for liste in [&[1][..], &[]] {
                    refus_de_correction(
                        &mut kanban,
                        2,
                        &correction(liste, None),
                        "Le ticket #2 n'est pas une demande. Rien n'a été enregistré.",
                    );
                }
                // Sans liste, ce ticket se modifie comme avant.
                kanban
                    .modifier(2, &Saisie::default(), projet)
                    .expect("modification");
            }
        }
    }

    #[test]
    fn REQ085_AC3_une_liste_fausse_est_refusee_en_nommant_les_tickets_sans_rien_changer() {
        // #2 attend #1, #3 attend #2, #4 attend #3 ; #5 est une livraison.
        let mut kanban = demandes(&[
            (Statut::ATrier, None),
            (Statut::Pret, Some(&[1])),
            (Statut::ATrier, Some(&[2])),
            (Statut::Analyse, Some(&[3])),
            (Statut::ATrier, None),
        ]);
        kanban.tickets[4].genre = Genre::Livraison;
        let sans_fin = "ces tickets s'attendraient sans fin. Rien n'a été enregistré.";
        for (liste, message) in [
            (
                &[1][..],
                "Le ticket #1 ne peut pas s'attendre lui-même. Rien n'a été enregistré."
                    .to_string(),
            ),
            (
                &[9],
                "Le ticket #9 n'existe pas. Rien n'a été enregistré. Décoche #9, puis réessaie."
                    .to_string(),
            ),
            (
                &[5],
                "Le ticket #5 n'est pas une demande. Rien n'a été enregistré. Décoche #5, puis \
                 réessaie."
                    .to_string(),
            ),
            (
                &[2],
                format!("#2 attend déjà #1 : {sans_fin} Décoche #2, puis réessaie."),
            ),
            (
                &[3],
                format!("#3 attend #2, qui attend #1 : {sans_fin} Décoche #3, puis réessaie."),
            ),
            (
                &[4],
                format!(
                    "#4 attend #3, qui attend #2, qui attend #1 : {sans_fin} Décoche #4, puis \
                     réessaie."
                ),
            ),
            // Plusieurs numéros en faute : le premier est cité.
            (
                &[9, 5],
                "Le ticket #5 n'est pas une demande. Rien n'a été enregistré. Décoche #5, puis \
                 réessaie."
                    .to_string(),
            ),
        ] {
            refus_de_correction(&mut kanban, 1, &correction(liste, Some("après")), &message);
        }
        // Envoyée seule depuis « Analyse », une boucle est refusée de même.
        kanban.tickets[0].depend_de = None;
        kanban.tickets[1].depend_de = Some(vec![4]);
        refus_de_correction(
            &mut kanban,
            4,
            &correction(&[2], None),
            &format!("#2 attend déjà #4 : {sans_fin} Décoche #2, puis réessaie."),
        );
        // La liste juste ne passe pas sans le reste de la saisie.
        refus_de_correction(
            &mut kanban,
            2,
            &correction(&[], Some("  ")),
            "écris ta demande avant de créer le ticket",
        );
        // Un ticket fait déjà dans la liste peut y rester.
        let mut kanban = demandes(&[
            (Statut::ATrier, Some(&[2])),
            (Statut::Fait, Some(&[1])),
            (Statut::ATrier, None),
        ]);
        kanban
            .modifier(1, &correction(&[2, 3], Some("après")), Path::new("."))
            .expect("correction");
        assert_eq!(kanban.tickets[0].depend_de, Some(vec![2, 3]));
        // La liste d'un ticket fait ne retient plus rien : elle ne ferme aucune boucle.
        let mut kanban = demandes(&[
            (Statut::ATrier, None),
            (Statut::Fait, Some(&[1])),
            (Statut::ATrier, Some(&[2])),
        ]);
        kanban
            .modifier(1, &correction(&[3], Some("après")), Path::new("."))
            .expect("correction");
        assert_eq!(kanban.tickets[0].depend_de, Some(vec![3]));
    }

    #[test]
    fn REQ085_AC4_seule_une_liste_changee_compte_comme_une_correction() {
        let projet = Path::new(".");
        for (ancienne, recue, attendue, corrige) in [
            (None, &[][..], None, false),
            (Some(&[][..]), &[][..], Some(vec![]), false),
            (Some(&[1, 2][..]), &[2, 1, 2][..], Some(vec![1, 2]), false),
            (None, &[2, 1, 2][..], Some(vec![1, 2]), true),
            (Some(&[1, 2][..]), &[][..], Some(vec![]), true),
            (Some(&[1, 2][..]), &[2][..], Some(vec![2]), true),
        ] {
            let mut kanban = demandes(&[
                (Statut::ATrier, None),
                (Statut::ATrier, None),
                (Statut::Pret, ancienne),
            ]);
            kanban
                .modifier(3, &correction(recue, Some("après")), projet)
                .expect("correction");
            let ticket = &kanban.tickets[2];
            assert_eq!(ticket.depend_de, attendue, "{ancienne:?} {recue:?}");
            assert_eq!(ticket.depend_corrige, corrige, "{ancienne:?} {recue:?}");
            assert_eq!(ticket.texte, "après");
            // Enregistrer sans la liste ne la touche pas.
            let saisie = Saisie {
                texte: Some("encore".to_string()),
                ..Saisie::default()
            };
            kanban.modifier(3, &saisie, projet).expect("modification");
            assert_eq!(kanban.tickets[2].depend_de, attendue);
            assert_eq!(kanban.tickets[2].depend_corrige, corrige);
        }
        // À la création, la liste est ignorée.
        let mut kanban = demandes(&[(Statut::ATrier, None)]);
        kanban
            .creer(&correction(&[1], Some("trier")), projet)
            .expect("ticket");
        assert_eq!(kanban.tickets[1].depend_de, None);
        assert!(!kanban.tickets[1].depend_corrige);
    }

    #[test]
    fn REQ085_AC6_REQ012_AC2_dans_analyse_seule_la_liste_se_modifie() {
        let projet = Path::new(".");
        let message = "Le ticket #2 est en analyse : il ne se modifie plus.";
        for etat in [
            EtatAnalyse::Terminee,
            EtatAnalyse::Echouee,
            EtatAnalyse::Interrompue,
        ] {
            let mut kanban = demandes(&[
                (Statut::ATrier, None),
                (Statut::Analyse, None),
                (Statut::Analyse, None),
            ]);
            kanban.tickets[1].analyse = Some(analyse_a(etat));
            let avant = kanban.tickets[1].clone();
            // Avec un titre ou un texte, ou sans liste, le refus reste.
            for (titre, texte, liste) in [
                (Some("T"), None, Some(vec![1])),
                (None, Some("après"), Some(vec![1])),
                (None, Some("après"), None),
                (None, None, None),
            ] {
                let saisie = Saisie {
                    titre: titre.map(String::from),
                    texte: texte.map(String::from),
                    depend_de: liste,
                    ..Saisie::default()
                };
                refus_de_correction(&mut kanban, 2, &saisie, message);
            }
            assert!(kanban.supprimer(2).is_err());
            assert!(kanban.deplacer(2, &Saisie::default()).is_err());

            kanban
                .modifier(2, &correction(&[1], None), projet)
                .expect("correction");
            let ids: Vec<u64> = kanban.tickets.iter().map(|t| t.id).collect();
            assert_eq!(ids, [1, 2, 3], "même place");
            let ticket = &kanban.tickets[1];
            assert_eq!(ticket.depend_de, Some(vec![1]), "{etat:?}");
            assert!(ticket.depend_corrige);
            assert_eq!(
                (&ticket.titre, &ticket.texte, ticket.statut, &ticket.analyse),
                (&avant.titre, &avant.texte, avant.statut, &avant.analyse)
            );
        }
    }

    #[test]
    fn REQ083_AC8_la_liste_est_facultative_et_vide_se_distingue_d_absente() {
        for (champs, liste, corrige) in [
            ("", None, false),
            (r#","depend_de":[]"#, Some(vec![]), false),
            (
                r#","depend_de":[1,4],"depend_corrige":true"#,
                Some(vec![1, 4]),
                true,
            ),
        ] {
            let texte = fichier(&ligne("prêt", champs));
            let kanban: Kanban = serde_json::from_str(&texte).expect("kanban");
            assert_eq!(kanban.tickets[0].depend_de, liste);
            assert_eq!(kanban.tickets[0].depend_corrige, corrige);
            assert_eq!(kanban.ecrit().expect("texte"), texte);
        }
        // Un ticket sans liste n'attend personne.
        let sans = demandes(&[(Statut::ATrier, None), (Statut::Pret, None)]);
        assert!(attend(&sans, 2).is_empty());
        assert_eq!(a_developper(&sans), Some(2));

        let ticket = schema_du_ticket();
        let liste = &ticket["properties"]["depend_de"];
        assert_eq!(liste["type"], "array");
        assert_eq!(liste["items"]["type"], "integer");
        assert_eq!(ticket["properties"]["depend_corrige"]["type"], "boolean");
        let requis = ticket["required"].as_array().expect("requis");
        assert!(
            requis
                .iter()
                .all(|c| c != "depend_de" && c != "depend_corrige")
        );
    }

    #[test]
    fn REQ084_AC1_une_demande_attend_les_tickets_de_sa_liste_pas_faits() {
        // #2, analysée, dépend de #1 et d'un numéro qui n'existe plus.
        for (statut, attendus, developpe) in [
            (Statut::ATrier, vec![1], None),
            (Statut::Pret, vec![1], None),
            (Statut::Analyse, vec![1], None),
            (Statut::EnCours, vec![1], Some(1)),
            (Statut::Fait, vec![], Some(2)),
        ] {
            let mut kanban = demandes(&[(statut, None), (Statut::Analyse, Some(&[1, 9]))]);
            kanban.tickets[0].analyse = Some(analyse_a(EtatAnalyse::EnCours));
            assert_eq!(attend(&kanban, 2), attendus, "{statut:?}");
            assert_eq!(a_developper(&kanban), developpe, "{statut:?}");
        }
        // Une correction compte aussitôt.
        let mut kanban = demandes(&[(Statut::ATrier, None), (Statut::Analyse, Some(&[]))]);
        assert_eq!(a_developper(&kanban), Some(2));
        kanban.tickets[1].depend_de = Some(vec![1]);
        assert_eq!(a_developper(&kanban), None);
    }

    #[test]
    fn REQ084_AC3_REQ077_AC1_une_tete_de_pret_qui_attend_est_analysee_apres_son_delai() {
        let mut kanban = demandes(&[
            (Statut::Pret, Some(&[2])),
            (Statut::ATrier, None),
            (Statut::Pret, None),
        ]);
        kanban.tickets[0].pret = Some("b".to_string());
        assert_eq!(a_developper(&kanban), None);
        assert!(kanban.a_analyser("a").is_none(), "avant son délai");
        assert_eq!(a_analyser(&kanban), Some(1));
        kanban.commencer_l_analyse(1).expect("analyse");
        assert_eq!(a_analyser(&kanban), Some(3));

        // Rien à attendre : elle part directement.
        for liste in [vec![], vec![2]] {
            let mut kanban = demandes(&[(Statut::Pret, None), (Statut::Fait, None)]);
            kanban.tickets[0].depend_de = Some(liste);
            assert_eq!(a_developper(&kanban), Some(1));
            assert_eq!(a_analyser(&kanban), None);
        }
    }

    #[test]
    fn REQ083_AC1_l_analyse_recoit_les_demandes_pas_faites_qui_precedent() {
        let precedentes = |kanban: &Kanban, id: u64| -> Vec<u64> {
            kanban.precedentes(id).iter().map(|t| t.id).collect()
        };
        // #6, en tête de « Prêt », s'analyse.
        let mut kanban = demandes(&[
            (Statut::Pret, None),
            (Statut::EnCours, None),
            (Statut::Fait, None),
            (Statut::Analyse, None),
            (Statut::Analyse, Some(&[6])),
            (Statut::Pret, Some(&[7, 3, 5, 99])),
            (Statut::ATrier, None),
            (Statut::ATrier, None),
            (Statut::Analyse, Some(&[5])),
            (Statut::Pret, None),
        ]);
        // #1 est plus haut dans « Prêt » ; #5 dépend de #6, #9 aussi par #5 ; #7 est déjà
        // attendue ; #3 est faite, #8 et #10 ne précèdent pas.
        assert_eq!(precedentes(&kanban, 6), [1, 2, 4, 7]);

        // Interrompue dans « Analyse » : ce qui la précède là, et le développement.
        assert_eq!(precedentes(&kanban, 4), [2]);

        // Seules les demandes sont des dépendances.
        kanban.tickets[1].genre = Genre::Livraison;
        assert_eq!(precedentes(&kanban, 6), [1, 4, 7]);
        assert!(precedentes(&demandes(&[(Statut::Pret, None)]), 1).is_empty());
    }

    #[test]
    fn REQ084_AC5_une_demande_supprimee_disparait_de_toutes_les_listes() {
        let mut kanban = demandes(&[
            (Statut::ATrier, None),
            (Statut::Analyse, Some(&[1])),
            (Statut::Pret, Some(&[1, 4])),
            (Statut::ATrier, None),
        ]);
        assert_eq!(a_developper(&kanban), None);
        kanban.supprimer(1).expect("suppression");
        let listes: Vec<_> = kanban.tickets.iter().map(|t| t.depend_de.clone()).collect();
        assert_eq!(listes, [Some(vec![]), Some(vec![4]), None]);
        assert_eq!(a_developper(&kanban), Some(2));
    }

    #[test]
    fn REQ077_AC5_le_developpement_prend_la_premiere_analysee_qui_n_attend_rien() {
        let mut kanban = demandes(&[
            (Statut::Analyse, None),
            (Statut::Analyse, Some(&[5])),
            (Statut::Analyse, None),
            (Statut::Analyse, None),
            (Statut::ATrier, None),
            (Statut::Pret, None),
        ]);
        kanban.tickets[0].analyse = Some(analyse_a(EtatAnalyse::EnCours));
        kanban.tickets[2].analyse = Some(analyse_a(EtatAnalyse::Echouee));
        assert_eq!(a_developper(&kanban), Some(3));
        kanban.tickets[4].statut = Statut::Fait;
        assert_eq!(a_developper(&kanban), Some(2));
        // Toutes attendent : la tête de « Prêt » n'est pas prise tant qu'« Analyse » n'est pas vide.
        kanban.tickets[4].statut = Statut::ATrier;
        for ticket in &mut kanban.tickets[1..4] {
            ticket.depend_de = Some(vec![5]);
        }
        assert_eq!(a_developper(&kanban), None);
        kanban.tickets.drain(..4);
        assert_eq!(a_developper(&kanban), Some(6));
    }

    #[test]
    fn la_chaine_des_dependances_se_nomme_et_se_termine_sur_une_boucle() {
        // #1 et #2 forment une boucle, écrite à la main.
        let kanban = demandes(&[
            (Statut::ATrier, Some(&[2])),
            (Statut::ATrier, Some(&[1, 3])),
            (Statut::ATrier, None),
            (Statut::ATrier, Some(&[1])),
        ]);
        assert_eq!(kanban.chaine(4, 3), Some(vec![4, 1, 2, 3]));
        assert_eq!(kanban.chaine(1, 2), Some(vec![1, 2]));
        assert_eq!(kanban.chaine(1, 4), None);
        assert_eq!(kanban.chaine(3, 1), None);
    }

    #[test]
    fn REQ012_AC2_AC7_un_ticket_en_analyse_en_developpement_ou_fait_ne_bouge_plus() {
        let projet = Path::new(".");
        let saisie = |texte: &str| Saisie {
            texte: Some(texte.to_string()),
            statut: Some("à-trier".to_string()),
            ..Saisie::default()
        };
        for (statut, message) in [
            (
                Statut::Analyse,
                "Le ticket #1 est en analyse : il ne se modifie plus.",
            ),
            (
                Statut::EnCours,
                "le ticket #1 est en cours : il ne se modifie plus",
            ),
            (
                Statut::Fait,
                "le ticket #1 est fait : il ne se modifie plus",
            ),
        ] {
            let mut kanban = Kanban::default();
            kanban.creer(&saisie("avant"), projet).expect("ticket");
            kanban.tickets[0].statut = statut;
            let avant = kanban.ecrit().expect("texte");
            for resultat in [
                kanban.modifier(1, &saisie("après"), projet),
                kanban.deplacer(1, &saisie("")),
                kanban.supprimer(1),
            ] {
                assert!(
                    matches!(&resultat, Err(Erreur::Refus(m)) if m == message),
                    "{resultat:?}"
                );
            }
            assert_eq!(kanban.ecrit().expect("texte"), avant);
        }
        // La page ne range aucun ticket dans « Analyse ».
        let mut kanban = Kanban::default();
        kanban.creer(&saisie("avant"), projet).expect("ticket");
        let vers_l_analyse = Saisie {
            statut: Some("analyse".to_string()),
            ..Saisie::default()
        };
        assert!(kanban.deplacer(1, &vers_l_analyse).is_err());
        assert_eq!(kanban.tickets[0].statut, Statut::ATrier);
    }

    #[test]
    fn REQ009_AC22_analyse_se_lit_et_s_ecrit_et_un_kanban_sans_elle_sans_conversion() {
        let lu = |texte: &str| serde_json::from_str::<Kanban>(texte).expect("kanban");

        // Un kanban d'avant : mêmes noms, aucun champ de plus.
        for (statut, attendu) in [
            ("à-trier", Statut::ATrier),
            ("prêt", Statut::Pret),
            ("en-cours", Statut::EnCours),
            ("fait", Statut::Fait),
        ] {
            let ancien = fichier(&ligne(statut, ""));
            let kanban = lu(&ancien);
            assert_eq!(kanban.tickets[0].statut, attendu);
            assert_eq!(kanban.tickets[0].analyse, None);
            assert_eq!(kanban.ecrit().expect("texte"), ancien);
        }

        for (etat, attendu) in [
            ("en-cours", EtatAnalyse::EnCours),
            ("terminée", EtatAnalyse::Terminee),
            ("échouée", EtatAnalyse::Echouee),
            ("interrompue", EtatAnalyse::Interrompue),
        ] {
            for (cause, cout, lus) in [
                ("null", "null", (None, None)),
                (
                    r#""coupée""#,
                    "0.25",
                    (Some("coupée".to_string()), Some(0.25)),
                ),
            ] {
                let analyse =
                    format!(r#","analyse":{{"etat":"{etat}","cause":{cause},"cout":{cout}}}"#);
                let texte = fichier(&ligne("analyse", &analyse));
                let kanban = lu(&texte);
                assert_eq!(kanban.tickets[0].statut, Statut::Analyse);
                let (cause, cout) = lus;
                let etat = attendu;
                assert_eq!(
                    kanban.tickets[0].analyse,
                    Some(Analyse {
                        etat,
                        cause,
                        cout,
                        tokens: None,
                        debut: None,
                        rien_a_developper: false,
                    })
                );
                assert_eq!(kanban.ecrit().expect("texte"), texte);
            }
        }
        assert_eq!(Statut::Analyse.nom(), "analyse");
    }

    #[test]
    fn REQ077_AC18_l_heure_de_depart_se_lit_et_s_ecrit_et_reste_facultative() {
        let heure = "2026-01-01T10:00:00Z";
        for (champ, debut) in [
            (String::new(), None),
            (format!(r#","debut":"{heure}""#), Some(heure.to_string())),
        ] {
            let analyse =
                format!(r#","analyse":{{"etat":"en-cours","cause":null,"cout":null{champ}}}"#);
            let texte = fichier(&ligne("analyse", &analyse));
            let kanban: Kanban = serde_json::from_str(&texte).expect("kanban");
            let lue = kanban.tickets[0].analyse.as_ref().expect("analyse");
            assert_eq!(lue.debut, debut);
            assert_eq!(kanban.ecrit().expect("texte"), texte);
        }

        let analyse = &schema_du_ticket()["properties"]["analyse"];
        assert_eq!(analyse["properties"]["debut"]["$ref"], "#/$defs/date");
        assert_eq!(
            analyse["required"],
            serde_json::json!(["etat", "cause", "cout"])
        );
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ107_AC8_les_tokens_d_une_analyse_sont_facultatifs_et_jamais_mis_a_zero() {
        for (champ, tokens) in [("", None), (r#","tokens":9643685"#, Some(9_643_685))] {
            let analyse =
                format!(r#","analyse":{{"etat":"terminée","cause":null,"cout":0.25{champ}}}"#);
            let texte = fichier(&ligne("analyse", &analyse));
            let kanban: Kanban = serde_json::from_str(&texte).expect("kanban");
            let lue = kanban.tickets[0].analyse.as_ref().expect("analyse");
            assert_eq!(lue.tokens, tokens);
            assert_eq!(kanban.ecrit().expect("texte"), texte);
        }

        let analyse = &schema_du_ticket()["properties"]["analyse"];
        assert_eq!(analyse["properties"]["tokens"]["type"], "integer");
        assert_eq!(
            analyse["required"],
            serde_json::json!(["etat", "cause", "cout"])
        );
    }

    /// La mémoire d'un projet à part, sans les transcriptions ni les sessions de ce poste.
    fn memoire_a_part(nom: &str) -> (std::path::PathBuf, Memoire) {
        let projet = std::env::temp_dir().join(format!("{nom}-{}", std::process::id()));
        // SAFETY: nextest, qui lance les tests du projet, donne à chacun son processus : aucun
        // autre fil n'y touche à l'environnement. `cargo test` ne le garantirait pas.
        unsafe { std::env::set_var("CLAUDE_CONFIG_DIR", projet.join("claude")) };
        let memoire = Memoire::ouvrir(&projet).expect("mémoire");
        (projet, memoire)
    }

    /// Une demande par état d'analyse, toutes dans « Analyse » : #1 à #4.
    fn en_analyse(memoire: &Memoire, projet: &Path) {
        let etats = [
            EtatAnalyse::Terminee,
            EtatAnalyse::Echouee,
            EtatAnalyse::EnCours,
            EtatAnalyse::Interrompue,
        ];
        modifier(memoire, |kanban| {
            for etat in etats {
                let saisie = Saisie {
                    texte: Some("trier".to_string()),
                    ..Saisie::default()
                };
                let id = kanban.creer(&saisie, projet)?;
                let ticket = kanban.trouver_mut(id)?;
                ticket.statut = Statut::Analyse;
                ticket.analyse = Some(analyse_a(etat));
            }
            Ok(())
        })
        .expect("tickets");
    }

    #[test]
    fn REQ077_AC2_AC5_le_developpement_saute_les_analyses_pas_finies_et_attend_analyse_vide() {
        let (projet, memoire) = memoire_a_part("choix");
        en_analyse(&memoire, &projet);
        let mut kanban = lire(&memoire).expect("kanban");
        // Les analyses en cours et interrompue en tête : la première finie passe.
        kanban.tickets.rotate_left(2);
        assert_eq!(kanban.a_developper(&[], 1).map(|t| t.id), Some(1));
        let mut tete = kanban.tickets[0].clone();
        tete.id = 5;
        tete.statut = Statut::Pret;
        tete.analyse = None;
        for genre in [Genre::Livraison, Genre::Revue, Genre::Audit] {
            tete.genre = genre;
            // #3 et #4, pas finies, restent seules dans « Analyse ».
            kanban.tickets.truncate(2);
            kanban.tickets.push(tete.clone());
            assert!(kanban.a_developper(&[], 1).is_none(), "{genre:?}");
            assert_eq!(kanban.a_analyser("z").map(|t| t.id), Some(4), "{genre:?}");
            kanban.tickets.drain(..2);
            assert_eq!(
                kanban.a_developper(&[], 1).map(|t| t.id),
                Some(5),
                "{genre:?}"
            );
            assert!(kanban.a_analyser("z").is_none(), "{genre:?}");
            kanban = lire(&memoire).expect("kanban");
            kanban.tickets.rotate_left(2);
        }
        std::fs::remove_dir_all(&projet).expect("ménage");
    }

    #[test]
    fn REQ077_AC1_AC5_AC19_une_demande_se_developpe_ou_s_analyse_jamais_les_deux() {
        let mut modele = Kanban::default();
        let saisie = Saisie {
            texte: Some("trier".to_string()),
            ..Saisie::default()
        };
        modele.creer(&saisie, Path::new(".")).expect("ticket");
        modele.tickets[0].statut = Statut::Pret;
        // La demande #1 en tête de « Prêt », à côté d'un ticket #2 dans cet état.
        let choix = |statut, etat: Option<EtatAnalyse>| {
            let mut autre = modele.tickets[0].clone();
            autre.id = 2;
            autre.statut = statut;
            autre.analyse = etat.map(analyse_a);
            let kanban = Kanban {
                tickets: vec![modele.tickets[0].clone(), autre],
                ..Kanban::default()
            };
            let developpe = kanban.a_developper(&[], 1).map(|t| t.id);
            (developpe, kanban.a_analyser("z").map(|t| t.id))
        };
        for statut in [Statut::ATrier, Statut::Pret, Statut::Fait] {
            assert_eq!(choix(statut, None), (Some(1), None), "{statut:?}");
        }
        assert_eq!(choix(Statut::EnCours, None), (Some(2), Some(1)));
        let en_analyse = [
            (EtatAnalyse::EnCours, (None, Some(1))),
            (EtatAnalyse::Terminee, (Some(2), Some(1))),
            (EtatAnalyse::Echouee, (Some(2), Some(1))),
            (EtatAnalyse::Interrompue, (None, Some(2))),
        ];
        for (etat, attendu) in en_analyse {
            assert_eq!(choix(Statut::Analyse, Some(etat)), attendu, "{etat:?}");
        }
    }

    #[test]
    fn REQ009_AC22_seule_une_analyse_finie_se_developpe_et_le_ticket_la_garde() {
        let (projet, memoire) = memoire_a_part("prise");
        en_analyse(&memoire, &projet);
        let absent = Path::new("/nulle/part");
        for id in [3, 4] {
            let refus = prendre(&memoire, &memoire, absent, absent, id, None).expect_err("refus");
            assert_eq!(
                refus.to_string(),
                format!("le ticket #{id} n'est pas dans « Prêt »")
            );
        }
        for id in [1, 2] {
            let avant = lire(&memoire).expect("kanban");
            let avant = &avant.trouver(id).expect("ticket").analyse;
            let (kanban, _) = prendre(&memoire, &memoire, absent, absent, id, None).expect("pris");
            let ticket = kanban.trouver(id).expect("ticket");
            assert_eq!(ticket.statut, Statut::EnCours);
            assert!(ticket.pris.is_some());
            assert!(avant.is_some());
            assert_eq!(&ticket.analyse, avant);
            bloquer(&memoire, &memoire, id, "cause").expect("bloqué");
        }
        std::fs::remove_dir_all(&projet).expect("ménage");
    }

    #[test]
    fn REQ009_AC22_un_retour_dans_a_trier_ne_garde_qu_une_analyse_terminee() {
        let (projet, memoire) = memoire_a_part("retour");
        let gardees = |memoire: &Memoire| {
            let mut tickets = lire(memoire).expect("kanban").tickets;
            tickets.sort_by_key(|t| t.id);
            assert!(tickets.iter().all(|t| t.statut == Statut::ATrier));
            tickets
                .iter()
                .map(|t| t.analyse.as_ref().map(|a| a.etat))
                .collect::<Vec<_>>()
        };
        let attendues = [Some(EtatAnalyse::Terminee), None, None, None];

        en_analyse(&memoire, &projet);
        modifier(&memoire, |kanban| {
            (1..=4).try_for_each(|id| kanban.renvoyer(id, "cause"))
        })
        .expect("renvoyés");
        assert_eq!(gardees(&memoire), attendues);

        std::fs::remove_file(memoire.chemin(FICHIER)).expect("kanban");
        en_analyse(&memoire, &projet);
        tout_remettre_a_trier(&memoire).expect("remis");
        assert_eq!(gardees(&memoire), attendues);
        std::fs::remove_dir_all(&projet).expect("ménage");
    }

    #[test]
    fn REQ012_AC1_un_titre_donne_reste_un_titre_trouve_suit_la_demande() {
        let mut ticket = {
            let mut kanban = Kanban::default();
            let saisie = Saisie {
                texte: Some("« trier ».".to_string()),
                ..Saisie::default()
            };
            kanban.creer(&saisie, Path::new(".")).expect("ticket");
            kanban.tickets.remove(0)
        };
        assert_eq!(
            (ticket.titre.as_deref(), ticket.titre_auto),
            (Some("Trier"), true)
        );
        let longue = "une demande bien trop longue pour servir elle-même de titre";
        let mut modifier = |titre: Option<&str>, texte: &str| {
            let saisie = Saisie {
                titre: titre.map(String::from),
                texte: Some(texte.to_string()),
                ..Saisie::default()
            };
            remplir_demande(&mut ticket, &saisie).expect("saisie");
            (ticket.titre.clone(), ticket.titre_auto)
        };
        assert_eq!(modifier(Some("Trier"), longue), (None, true));
        let donne = (Some("Mon titre".to_string()), false);
        assert_eq!(modifier(Some(" Mon  titre "), longue), donne);
        assert_eq!(modifier(None, "autre chose"), donne);
        assert_eq!(
            modifier(Some(""), "autre chose"),
            (Some("Autre chose".to_string()), true)
        );
    }

    #[test]
    fn REQ030_AC11_kabiri_ouvre_et_ferme_le_suivi_sans_les_scripts() {
        let (projet, memoire) = memoire_a_part("suivi");
        let lu = |nom: &str| {
            let fichier = format!("{DOSSIER}/{nom}");
            memoire.lire(&fichier).expect("lecture").unwrap_or_default()
        };
        let statut = || suivi(&memoire)["statut"].clone();

        // Atelier, construction, évolution : une commande qu'aucun ticket ne porte.
        for commande in ["ideate", "build", "improve"] {
            let texte = ouvrir_commande(&memoire, commande, &[], Some("s-1")).expect("ouvert");
            assert_eq!(texte, "SUIVI: en-cours · 0 %\n");
            assert_eq!(suivi(&memoire)["commande"], commande);
            assert_eq!(lu(".sessions"), "s-1\n");
            fermer_commande_libre(&memoire, commande, "arrêté").expect("fermé");
            assert_eq!(statut(), "arrêté");
        }

        // Un ticket ; les scripts ne sont nulle part.
        let saisie = Saisie {
            texte: Some("trier".to_string()),
            statut: Some("prêt".to_string()),
            ..Saisie::default()
        };
        for _ in 0..2 {
            modifier(&memoire, |k| k.creer(&saisie, &projet)).expect("ticket");
        }
        let absent = Path::new("/nulle/part");
        let (_, texte) = prendre(&memoire, &memoire, absent, absent, 1, Some("s-2")).expect("pris");
        assert_eq!(texte, "SUIVI: en-cours · 0 %\n");
        assert_eq!(suivi(&memoire)["arguments"], "trier");
        bloquer(&memoire, &memoire, 1, "cause").expect("bloqué");
        assert_eq!(statut(), "échec");

        // Le suivi qui ne se ferme pas n'empêche pas le verdict.
        prendre(&memoire, &memoire, absent, absent, 2, None).expect("pris");
        let verrou = memoire.chemin(&format!("{DOSSIER}/.lock"));
        std::fs::remove_file(&verrou).expect("verrou");
        std::fs::create_dir(&verrou).expect("verrou impossible");
        bloquer(&memoire, &memoire, 2, "cause").expect("verdict");
        assert_eq!(statut(), "en-cours");
        let refus = ouvrir_commande(&memoire, "build", &[], None).expect_err("refus");
        assert!(
            refus
                .to_string()
                .starts_with("le suivi n'a pas démarré : Impossible de tenir le suivi : "),
            "{refus}"
        );
        std::fs::remove_dir_all(&projet).expect("ménage");
    }

    /// Les demandes avec leur travail, `None` pour celles qui n'en ont pas.
    fn avec_travail(
        tickets: &[(Statut, Option<&[u64]>)],
        travaux: &[(u64, EtatTravail)],
    ) -> Kanban {
        let mut kanban = demandes(tickets);
        for &(id, travail) in travaux {
            kanban.trouver_mut(id).expect("ticket").travail = Some(travail);
        }
        kanban
    }

    #[test]
    fn REQ077_AC22_une_demande_au_travail_garde_reprend_sans_analyse() {
        use Statut::{Analyse as Ana, EnCours, Pret};
        for travail in [EtatTravail::Garde, EtatTravail::Fini] {
            let choix = |tickets: &[(Statut, Option<&[u64]>)], id| {
                let kanban = avec_travail(tickets, &[(id, travail)]);
                (a_developper(&kanban), a_analyser(&kanban))
            };
            // Seule, ou devant une autre : elle reprend, sans analyse.
            assert_eq!(choix(&[(Pret, None), (Pret, None)], 1), (Some(1), None));
            // Un développement en cours : elle attend, les suivantes aussi.
            assert_eq!(
                choix(&[(EnCours, None), (Pret, None), (Pret, None)], 2),
                (Some(1), None)
            );
            // Une demande de « Analyse » prête passe avant ; les suivantes attendent.
            assert_eq!(
                choix(&[(Ana, None), (Pret, None), (Pret, None)], 2),
                (Some(1), None)
            );
            // Elle dépend d'une demande placée derrière : passée, celle-ci avance.
            assert_eq!(
                choix(&[(Pret, Some(&[2])), (Pret, None)], 1),
                (Some(2), None)
            );
            // Elle attend, et un développement tourne : la suivante est analysée.
            assert_eq!(
                choix(&[(EnCours, None), (Pret, Some(&[3])), (Pret, None)], 2),
                (Some(1), Some(3))
            );
            // Une demande de « Analyse » qui dépend d'elle ne la bloque pas.
            assert_eq!(
                choix(&[(Ana, Some(&[2])), (Pret, None)], 2),
                (Some(2), None)
            );
        }
        // Une analyse en cours, donc pas prête, ne la retient pas.
        let mut kanban = avec_travail(&[(Ana, None), (Pret, None)], &[(2, EtatTravail::Garde)]);
        kanban.tickets[0].analyse = Some(analyse_a(EtatAnalyse::EnCours));
        assert_eq!(
            (a_developper(&kanban), a_analyser(&kanban)),
            (Some(2), None)
        );
        // Revenue dans « À trier » puis remise dans « Prêt », elle garde son analyse.
        kanban.tickets[1].analyse = Some(analyse_a(EtatAnalyse::Terminee));
        kanban.renvoyer(2, "cause").expect("renvoyé");
        kanban.placer(2, "prêt", None).expect("prêt");
        let ticket = kanban.trouver(2).expect("ticket");
        assert_eq!(ticket.analyse, Some(analyse_a(EtatAnalyse::Terminee)));
    }

    /// Une mémoire principale, celle d'une copie à côté, et la demande #1 dans « Prêt ».
    fn avec_copie(nom: &str) -> (std::path::PathBuf, Memoire, Memoire) {
        let (projet, memoire) = memoire_a_part(nom);
        let copie = Memoire::ouvrir(&projet.join("copie")).expect("mémoire de la copie");
        let saisie = Saisie {
            texte: Some("trier".to_string()),
            statut: Some("prêt".to_string()),
            ..Saisie::default()
        };
        modifier(&memoire, |k| k.creer(&saisie, &projet)).expect("ticket");
        for memoire in [&memoire, &copie] {
            std::fs::create_dir_all(memoire.chemin(DOSSIER)).expect("dossier");
            memoire.ecrire(PLAN, PLAN_A_FAIRE, 0o644).expect("plan");
        }
        (projet, memoire, copie)
    }

    const PLAN_A_FAIRE: &str = "### T-001 — Trier\nStatut: à-faire\n";

    fn pris(memoire: &Memoire, copie: &Memoire) -> Ticket {
        let absent = Path::new("/nulle/part");
        let (kanban, _) = prendre(memoire, copie, absent, absent, 1, None).expect("pris");
        kanban.tickets[0].clone()
    }

    fn le_ticket(memoire: &Memoire) -> Ticket {
        lire(memoire).expect("kanban").tickets[0].clone()
    }

    fn ranger(memoire: &Memoire) -> Result<u64, Erreur> {
        modifier(memoire, |k| k.ranger_le_ramene(1, None))
    }

    #[test]
    fn REQ095_AC3_le_ticket_fait_garde_sa_fusion() {
        let (projet, memoire, copie) = avec_copie("fusion");
        // Au-delà de ce que la page nomme : la liste entière est gardée.
        let conflits: Vec<String> = (1..=7).map(|n| format!("src/{n}.css")).collect();
        for (id, fusion) in [
            (1, Some(conflits.clone())),
            (2, Some(Vec::new())),
            (3, None),
        ] {
            if id > 1 {
                let saisie = Saisie {
                    texte: Some("suivante".to_string()),
                    statut: Some("prêt".to_string()),
                    ..Saisie::default()
                };
                modifier(&memoire, |k| k.creer(&saisie, &projet)).expect("ticket");
            }
            let absent = Path::new("/nulle/part");
            prendre(&memoire, &copie, absent, absent, id, None).expect("pris");
            faire(&memoire, &copie, id).expect("fini");
            let fusion = fusion.map(|conflits| Fusion { conflits });
            modifier(&memoire, |k| k.ranger_le_ramene(id, fusion.clone())).expect("rangé");
        }

        // Relu du disque, comme par un Kabiri relancé.
        let relue = Memoire::ouvrir(&projet).expect("mémoire");
        let tickets = lire(&relue).expect("kanban").tickets;
        let gardees: Vec<_> = tickets
            .iter()
            .map(|t| (t.id, t.statut, t.fusion.clone().map(|f| f.conflits)))
            .collect();
        assert_eq!(
            gardees,
            [
                (1, Statut::Fait, Some(conflits)),
                (2, Statut::Fait, Some(Vec::new())),
                (3, Statut::Fait, None),
            ]
        );
        // Un ticket sans fusion n'en dit rien.
        let fichier = relue
            .lire(&format!("{DOSSIER}/kanban.json"))
            .expect("kanban")
            .expect("écrit");
        assert_eq!(fichier.matches(r#""fusion":"#).count(), 2, "{fichier}");
        assert!(fichier.contains(r#""fusion":{"conflits":[]}"#), "{fichier}");
        std::fs::remove_dir_all(&projet).expect("ménage");
    }

    #[test]
    fn REQ013_AC3_une_demande_de_la_copie_n_est_faite_qu_une_fois_ramenee() {
        let (projet, memoire, copie) = avec_copie("faire");
        let ticket = pris(&memoire, &copie);
        assert_eq!(ticket.travail, Some(EtatTravail::EnCours));
        assert_eq!(suivi(&copie)["statut"], "en-cours");
        assert_eq!(suivi(&memoire), Value::Null);
        assert_eq!(ticket.commande.as_deref(), suivi(&copie)["debut"].as_str());

        // Le travail n'est pas fini : rien à ranger.
        ranger(&memoire).expect_err("pas fini");

        // Les fichiers contrôlés sont ceux de la copie.
        let code = copie.projet();
        git_reussi(code, &["init", "--quiet"]).expect("dépôt");
        std::fs::write(code.join("oublie.rs"), "x").expect("fichier");
        let refus = faire(&memoire, &copie, 1).expect_err("refus");
        assert!(refus.to_string().contains("non commitées"), "{refus}");
        std::fs::remove_file(code.join("oublie.rs")).expect("ménage");

        // Une seconde fois : rien ne change.
        for _ in 0..2 {
            faire(&memoire, &copie, 1).expect("fini");
            let ticket = le_ticket(&memoire);
            assert_eq!(
                (ticket.statut, ticket.travail, ticket.fini),
                (Statut::EnCours, Some(EtatTravail::Fini), None)
            );
            assert_eq!(suivi(&copie)["statut"], "terminé");
        }

        ranger(&memoire).expect("rangé");
        let ticket = le_ticket(&memoire);
        assert_eq!((ticket.statut, ticket.travail), (Statut::Fait, None));
        assert!(ticket.fini.is_some());
        ranger(&memoire).expect_err("déjà rangé");
        std::fs::remove_dir_all(&projet).expect("ménage");
    }

    #[test]
    fn REQ087_AC3_un_ticket_fini_pas_ramene_garde_son_travail() {
        let (projet, memoire, copie) = avec_copie("ramener");
        pris(&memoire, &copie);
        faire(&memoire, &copie, 1).expect("fini");
        // Le retour bloqué le renvoie dans « À trier ».
        bloquer(&memoire, &copie, 1, "branche avancée").expect("bloqué");
        let ticket = le_ticket(&memoire);
        assert_eq!(
            (ticket.statut, ticket.travail, ticket.cause.as_deref()),
            (
                Statut::ATrier,
                Some(EtatTravail::Fini),
                Some("branche avancée")
            )
        );
        // Remis dans « Prêt » et repris, il reste fini : seul le retour est à retenter.
        modifier(&memoire, |k| k.placer(1, "prêt", None)).expect("prêt");
        assert_eq!(pris(&memoire, &copie).travail, Some(EtatTravail::Fini));
        // Aucune commande n'est rouverte.
        assert_eq!(suivi(&copie)["statut"], "terminé");
        arreter(&memoire, &copie, 1).expect("arrêté");
        assert_eq!(le_ticket(&memoire).travail, Some(EtatTravail::Fini));
        std::fs::remove_dir_all(&projet).expect("ménage");
    }

    #[test]
    fn REQ088_AC1_tout_remettre_a_trier_garde_le_travail() {
        let (projet, memoire, copie) = avec_copie("tout-remettre");
        pris(&memoire, &copie);
        tout_remettre_a_trier(&memoire).expect("remis");
        let ticket = le_ticket(&memoire);
        assert_eq!(
            (ticket.statut, ticket.travail),
            (Statut::ATrier, Some(EtatTravail::Garde))
        );
        std::fs::remove_dir_all(&projet).expect("ménage");
    }

    #[test]
    fn REQ014_AC9_l_arret_d_une_demande_de_la_copie_garde_son_plan() {
        for arret in [true, false] {
            let (projet, memoire, copie) = avec_copie("arret");
            pris(&memoire, &copie);
            if arret {
                arreter(&memoire, &copie, 1).expect("arrêté");
            } else {
                bloquer(&memoire, &copie, 1, "cause").expect("bloqué");
            }
            let ticket = le_ticket(&memoire);
            assert_eq!(
                (ticket.statut, ticket.travail),
                (Statut::ATrier, Some(EtatTravail::Garde))
            );
            for memoire in [&memoire, &copie] {
                let plan = memoire.lire(PLAN).expect("lecture");
                assert_eq!(plan.as_deref(), Some(PLAN_A_FAIRE), "{arret}");
            }
            let fin = if arret { "arrêté" } else { "échec" };
            assert_eq!(suivi(&copie)["statut"], fin);
            std::fs::remove_dir_all(&projet).expect("ménage");
        }
    }

    #[test]
    fn REQ088_AC2_remise_dans_pret_elle_reprend_son_travail() {
        let (projet, memoire, copie) = avec_copie("reprise");
        pris(&memoire, &copie);
        bloquer(&memoire, &copie, 1, "cause").expect("bloqué");
        modifier(&memoire, |k| {
            k.deplacer(
                1,
                &Saisie {
                    statut: Some("prêt".to_string()),
                    ..Saisie::default()
                },
            )
        })
        .expect("prêt");
        let kanban = lire(&memoire).expect("kanban");
        assert_eq!(kanban.tickets[0].travail, Some(EtatTravail::Garde));
        assert_eq!(a_developper(&kanban), Some(1));
        assert_eq!(pris(&memoire, &copie).travail, Some(EtatTravail::EnCours));

        // Dans le dossier principal, aucun travail n'est noté.
        bloquer(&memoire, &copie, 1, "cause").expect("bloqué");
        modifier(&memoire, |k| {
            k.trouver_mut(1)?.travail = None;
            k.placer(1, "prêt", None)
        })
        .expect("prêt");
        assert_eq!(pris(&memoire, &memoire).travail, None);
        std::fs::remove_dir_all(&projet).expect("ménage");
    }

    #[test]
    fn REQ088_AC2_le_travail_se_lit_et_s_ecrit_et_reste_facultatif() {
        let sans = fichier(&ligne("prêt", ""));
        let kanban: Kanban = serde_json::from_str(&sans).expect("kanban");
        assert_eq!(kanban.tickets[0].travail, None);
        assert_eq!(kanban.ecrit().expect("écrit"), sans);
        let schema = schema_du_ticket();
        for (nom, etat) in [
            ("en-cours", EtatTravail::EnCours),
            ("gardé", EtatTravail::Garde),
            ("fini", EtatTravail::Fini),
        ] {
            let avec = fichier(&ligne("prêt", &format!(r#","travail":"{nom}""#)));
            let kanban: Kanban = serde_json::from_str(&avec).expect("kanban");
            assert_eq!(kanban.tickets[0].travail, Some(etat));
            assert_eq!(kanban.ecrit().expect("écrit"), avec);
            let admis = schema["properties"]["travail"]["enum"].as_array();
            assert!(admis.is_some_and(|a| a.contains(&nom.into())), "{nom}");
        }
    }

    /// Une demande revenue dans « À trier » avec sa cause, son analyse et ce travail.
    fn a_refaire(travail: EtatTravail) -> Kanban {
        let mut kanban = avec_travail(
            &[
                (Statut::Pret, None),
                (Statut::ATrier, None),
                (Statut::Pret, None),
            ],
            &[(2, travail)],
        );
        let ticket = &mut kanban.tickets[1];
        ticket.cause = Some("cause".to_string());
        ticket.bloque = Some("hier".to_string());
        ticket.analyse = Some(analyse_a(EtatAnalyse::Terminee));
        kanban
    }

    fn en_json(kanban: &Kanban) -> String {
        serde_json::to_string(kanban).expect("json")
    }

    #[test]
    fn REQ088_AC4_AC12_repartir_de_zero_enregistre_la_saisie_et_met_dans_pret() {
        for travail in [EtatTravail::Garde, EtatTravail::Fini] {
            let mut kanban = a_refaire(travail);
            let saisie = Saisie {
                titre: Some("Nouveau titre".to_string()),
                texte: Some("nouveau texte".to_string()),
                depend_de: Some(vec![1]),
                ..Saisie::default()
            };
            assert_eq!(
                kanban.repartir(2, &saisie, Path::new(".")).expect("refait"),
                2
            );
            let ticket = kanban.tickets.last().expect("à la fin");
            assert_eq!(ticket.id, 2);
            assert_eq!(ticket.statut, Statut::Pret);
            assert!(ticket.pret.is_some());
            assert_eq!(
                (ticket.titre.as_deref(), ticket.texte.as_str()),
                (Some("Nouveau titre"), "nouveau texte")
            );
            assert_eq!(ticket.depend_de, Some(vec![1]));
            assert_eq!(ticket.travail, None);
            assert_eq!(
                (&ticket.cause, &ticket.bloque, &ticket.analyse),
                (&None, &None, &None)
            );
        }
    }

    #[test]
    fn REQ088_AC4_AC12_AC13_repartir_de_zero_refuse_ne_change_rien() {
        let parti = "Le ticket #2 n'est plus dans « À trier » : rien n'a changé. Ferme ce \
                     panneau pour voir où il en est.";
        let sans = "Le ticket #2 n'a plus de travail gardé : rien n'a changé. Clique sur \
                    « Mettre dans Prêt » pour le développer.";
        let saisie = |texte: &str, liste: &[u64]| correction(liste, Some(texte));
        let refus = |mut kanban: Kanban, saisie: &Saisie, message: &str| {
            let avant = en_json(&kanban);
            let refus = kanban
                .repartir(2, saisie, Path::new("."))
                .expect_err("refus");
            assert_eq!(refus.to_string(), message);
            assert_eq!(en_json(&kanban), avant);
        };
        for statut in [Statut::Pret, Statut::Analyse, Statut::EnCours, Statut::Fait] {
            let mut kanban = a_refaire(EtatTravail::Garde);
            kanban.tickets[1].statut = statut;
            refus(kanban, &saisie("après", &[]), parti);
        }
        let mut kanban = a_refaire(EtatTravail::Garde);
        kanban.tickets[1].travail = None;
        refus(kanban, &saisie("après", &[]), sans);
        refus(
            a_refaire(EtatTravail::Garde),
            &saisie("  ", &[]),
            "écris ta demande avant de créer le ticket",
        );
        refus(
            a_refaire(EtatTravail::Fini),
            &saisie("après", &[9]),
            "Le ticket #9 n'existe pas. Rien n'a été enregistré. Décoche #9, puis réessaie.",
        );
    }

    #[test]
    fn REQ012_AC2_un_ticket_au_travail_en_developpement_ne_bouge_pas() {
        for travail in [EtatTravail::EnCours, EtatTravail::Fini] {
            let mut kanban = avec_travail(&[(Statut::EnCours, None)], &[(1, travail)]);
            let avant = en_json(&kanban);
            let saisie = Saisie {
                texte: Some("après".to_string()),
                statut: Some("prêt".to_string()),
                ..Saisie::default()
            };
            let projet = Path::new(".");
            kanban.modifier(1, &saisie, projet).expect_err("modifier");
            kanban.deplacer(1, &saisie).expect_err("déplacer");
            kanban.supprimer(1).expect_err("supprimer");
            kanban.repartir(1, &saisie, projet).expect_err("repartir");
            assert_eq!(en_json(&kanban), avant);
        }
    }
}
