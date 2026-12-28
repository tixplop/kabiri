//! La discussion : un seul fil, gardé dans `.kabiri/factory/suivis/discussion.json`, avec les
//! questions de l'agent et les réponses de l'humain ; envoyer, renvoyer, arrêter et recommencer,
//! une réponse à la fois. Rien n'en passe par le kanban, le suivi ni les activités.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::mem;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Notify, watch};

use crate::activites;
use crate::claude::{Claude, Replique};
use crate::mcp::lire_objet;
use crate::memoire::{self, Memoire};
use crate::proposition::{self, Demande, Proposition};
use crate::questions::{self, Activite, Reponse, Sujet};
use crate::tickets::{self, Erreur};
use crate::traitement::hors_des_requetes;

const FICHIER: &str = "factory/suivis/discussion.json";
const VERROU: &str = "factory/suivis/.discussion.lock";
const ILLISIBLE: &str = "Le fichier .kabiri/factory/suivis/discussion.json est illisible.";
const SUJET: Sujet = Sujet::Activite(Activite::Discussion);
/// En caractères, pas en octets.
const LONGUEUR_MAX: usize = 4000;
/// Ce qu'une session neuve reçoit au plus, en caractères.
const REPRISE_MAX: usize = 100_000;
const FIL_A_REPRENDRE: &str = "La session précédente de cette discussion est perdue. Voici le fil enregistré, du plus ancien au plus récent, pour que tu t'en souviennes ; n'y réponds pas.\n\n<fil>\n";
const A_TRAITER: &str = "</fil>\n\nMessage à traiter :\n";
const DEJA: &str = "Message non envoyé : l'agent répond déjà. Attends la fin de sa réponse.";
const REMPLACEE: &str =
    "Aucun ticket créé. Cette proposition a été remplacée. Relis la nouvelle avant de créer.";
const EFFACEE: &str =
    "Aucun ticket créé. Cette proposition a été effacée par une nouvelle discussion.";

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Fil {
    /// L'identifiant de la session de Claude Code, une fois ouverte.
    pub session: Option<String>,
    /// Le coût des sessions remplacées, puis celui de la session actuelle.
    pub cout_anterieur: f64,
    pub cout_session: f64,
    pub messages: Vec<Message>,
    /// La dernière proposition de tickets de l'agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposition: Option<Proposition>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub date: String,
    pub texte: String,
    pub etat: Etat,
    pub cause: Option<String>,
    pub questions: Vec<Question>,
    pub reponse: Option<ReponseAgent>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Etat {
    EnCours,
    Repondu,
    Arrete,
    Interrompu,
    Erreur,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Question {
    pub id: String,
    pub date: String,
    /// Le tableau `questions` d'`AskUserQuestion`.
    pub questions: Value,
    /// Le texte de chaque question et sa réponse.
    pub reponses: Option<HashMap<String, String>>,
    /// Faux dès qu'elle est répondue, ou que la réponse de l'agent est finie, arrêtée ou coupée.
    pub attend: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ReponseAgent {
    pub date: String,
    pub texte: String,
}

fn panne(e: impl ToString) -> Erreur {
    Erreur::Panne(e.to_string())
}

/// Le fil, vide tant qu'il n'a pas de fichier ; refusé si le fichier ne peut pas être compris.
pub fn lire(memoire: &Memoire) -> Result<Fil, Erreur> {
    lire_objet(memoire, FICHIER).ok_or_else(|| Erreur::refus(ILLISIBLE))
}

fn verrouiller(memoire: &Memoire) -> io::Result<File> {
    fs::create_dir_all(memoire.chemin(tickets::DOSSIER))?;
    memoire.attendre_verrou(VERROU)
}

/// À appeler sous le verrou.
fn ecrire(memoire: &Memoire, fil: &Fil) -> Result<(), Erreur> {
    let texte = serde_json::to_string(fil).map_err(panne)?;
    memoire
        .ecrire(FICHIER, &format!("{texte}\n"), 0o600)
        .map_err(panne)
}

/// Lit, modifie et réécrit le fil sous verrou ; un refus ou un fichier illisible n'écrit rien.
pub fn modifier<T>(
    memoire: &Memoire,
    action: impl FnOnce(&mut Fil) -> Result<T, Erreur>,
) -> Result<T, Erreur> {
    let _verrou = verrouiller(memoire).map_err(panne)?;
    let mut fil = lire(memoire)?;
    let resultat = action(&mut fil)?;
    ecrire(memoire, &fil)?;
    Ok(resultat)
}

/// Remplace le fil par un fil vide, sans le lire : seul moyen de sortir d'un fichier illisible.
pub fn remplacer(memoire: &Memoire) -> Result<(), Erreur> {
    let _verrou = verrouiller(memoire).map_err(panne)?;
    ecrire(memoire, &Fil::default())
}

/// Au lancement : un message resté en cours n'aura plus de réponse. Un fil illisible reste tel
/// quel.
pub fn clore_l_interrompu(memoire: &Memoire) -> Result<(), Erreur> {
    let en_cours = |message: &Message| message.etat == Etat::EnCours;
    // Rien à écrire : ni fichier créé, ni fichier illisible touché.
    if !lire(memoire).is_ok_and(|fil| fil.messages.iter().any(en_cours)) {
        return Ok(());
    }
    modifier(memoire, |fil| {
        for message in fil.messages.iter_mut().filter(|message| en_cours(message)) {
            message.etat = Etat::Interrompu;
            ne_plus_attendre(message);
        }
        Ok(())
    })
}

fn ne_plus_attendre(message: &mut Message) {
    for question in &mut message.questions {
        question.attend = false;
    }
}

/// Pose dans le message en cours la question de cette entrée d'`AskUserQuestion`, et rend son
/// identifiant.
pub fn poser(memoire: &Memoire, entree: &Value) -> Result<String, Erreur> {
    questions::controler_forme(&entree["questions"])?;
    let id = memoire::alea().map_err(panne)?;
    modifier(memoire, |fil| {
        message_en_cours(fil)?.questions.push(Question {
            id: id.clone(),
            date: tickets::maintenant(),
            questions: entree["questions"].clone(),
            reponses: None,
            attend: true,
        });
        Ok(())
    })?;
    Ok(id)
}

/// Le message qui attend sa réponse.
fn message_en_cours(fil: &mut Fil) -> Result<&mut Message, Erreur> {
    fil.messages
        .last_mut()
        .filter(|message| message.etat == Etat::EnCours)
        .ok_or_else(|| Erreur::refus("aucun message n'attend de réponse"))
}

/// Garde la proposition de ces arguments de `proposer` à la place de la précédente, et rend le
/// nombre de ses demandes.
pub fn proposer(memoire: &Memoire, arguments: &Value) -> Result<usize, Erreur> {
    let alea = memoire::alea().map_err(panne)?;
    modifier(memoire, |fil| {
        let message = message_en_cours(fil)?.id.clone();
        let recue = proposition::recevoir(arguments, message, &alea)?;
        let demandes = recue.demandes.len();
        fil.proposition = Some(recue);
        Ok(demandes)
    })
}

/// Crée les tickets de la proposition `id` avec ces demandes ; vrai s'ils existaient déjà. Le
/// verrou du fil est pris avant celui du kanban, jamais l'inverse.
pub fn creer(memoire: &Memoire, id: &str, demandes: Vec<Demande>) -> Result<bool, Erreur> {
    let non_cree = |erreur| avec_cause("Aucun ticket créé", erreur);
    let _verrou = verrouiller(memoire).map_err(|e| non_cree(panne(e)))?;
    let mut fil = lire(memoire).map_err(non_cree)?;
    let proposee = fil
        .proposition
        .as_mut()
        .ok_or_else(|| Erreur::refus(EFFACEE))?;
    if proposee.id != id {
        return Err(Erreur::refus(REMPLACEE));
    }
    if proposee.tickets.is_some() {
        return Ok(true);
    }
    let (crees, deja) = proposition::creer(memoire, proposee, demandes).map_err(non_cree)?;
    proposee.tickets = Some(crees);
    // Les tickets sont créés : sans leurs numéros dans le fil, la vue les prend au kanban.
    if let Err(e) = ecrire(memoire, &fil) {
        eprintln!("Les tickets de la discussion sont créés, mais le fil n'est pas écrit : {e}");
    }
    Ok(deja)
}

/// La réponse à cette question, une fois donnée ; refusée si plus rien ne la fera venir.
pub fn recevoir(memoire: &Memoire, id: &str) -> Result<Option<Reponse>, Erreur> {
    let question = lire(memoire)?
        .messages
        .into_iter()
        .flat_map(|message| message.questions)
        .find(|question| question.id == id);
    match question {
        Some(Question {
            reponses: Some(reponses),
            ..
        }) => Ok(Some(Reponse {
            reponses,
            ..Reponse::default()
        })),
        Some(Question { attend: true, .. }) => Ok(None),
        _ => Err(Erreur::refus(questions::SANS_ATTENTE)),
    }
}

/// Garde dans le fil la réponse de l'humain à la question `reponse.question`.
pub fn repondre(memoire: &Memoire, reponse: &Reponse) -> Result<(), Erreur> {
    modifier(memoire, |fil| {
        let question = fil
            .messages
            .iter_mut()
            .flat_map(|message| &mut message.questions)
            .find(|question| question.id == reponse.question && question.attend)
            .ok_or_else(|| Erreur::refus(questions::SANS_ATTENTE))?;
        question.reponses = Some(questions::completes(
            &question.questions,
            &reponse.reponses,
        )?);
        question.attend = false;
        Ok(())
    })
}

/// La réponse en cours : de quoi demander son arrêt, et attendre qu'elle soit finie.
struct EnCours {
    arret: Arc<Notify>,
    finie: watch::Receiver<()>,
}

/// La réponse réservée, jusqu'à l'abandon de cette valeur.
struct Prise {
    discussion: Arc<Discussion>,
    arret: Arc<Notify>,
    /// Son abandon réveille qui attend la fin.
    _finie: watch::Sender<()>,
}

impl Drop for Prise {
    fn drop(&mut self) {
        *self.discussion.en_cours() = None;
    }
}

/// Ce que la page fait du fil.
pub(crate) struct Discussion {
    memoire: Arc<Memoire>,
    claude: Arc<Claude>,
    /// Une réponse à la fois.
    en_cours: Mutex<Option<EnCours>>,
}

impl Discussion {
    pub(crate) fn new(memoire: Arc<Memoire>, claude: Arc<Claude>) -> Self {
        Self {
            memoire,
            claude,
            en_cours: Mutex::default(),
        }
    }

    fn en_cours(&self) -> MutexGuard<'_, Option<EnCours>> {
        self.en_cours.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Réserve la réponse, sauf si une autre est en cours.
    fn prendre(self: &Arc<Self>) -> Option<Prise> {
        let mut en_cours = self.en_cours();
        if en_cours.is_some() {
            return None;
        }
        let arret = Arc::new(Notify::new());
        let (finie, fin) = watch::channel(());
        *en_cours = Some(EnCours {
            arret: arret.clone(),
            finie: fin,
        });
        Some(Prise {
            discussion: self.clone(),
            arret,
            _finie: finie,
        })
    }

    /// Ce que la page lit : sans la session.
    pub(crate) fn vue(&self) -> Result<Value, Erreur> {
        let fil = lire(&self.memoire).ok();
        let illisible = fil.is_none();
        let fil = fil.unwrap_or_default();
        // Sans le contenu de sa note.
        let proposee = fil.proposition.map(|p| {
            // Fil pas à jour, après un arrêt brutal : le kanban, s'il est lisible, les a.
            let crees = p.tickets.or_else(|| {
                let kanban = tickets::lire(&self.memoire).ok()?;
                Some(proposition::des_tickets(&kanban, &p.note)).filter(|t| !t.is_empty())
            });
            json!({
                "id": p.id,
                "message": p.message,
                "texte_max": proposition::texte_max(),
                "demandes": p.demandes,
                "tickets": crees,
            })
        });
        Ok(json!({
            "produit": activites::livre(&self.memoire)?,
            "illisible": illisible,
            "cout": fil.cout_anterieur + fil.cout_session,
            "messages": fil.messages,
            "proposition": proposee,
        }))
    }

    /// Ajoute ce message au fil et lance sa réponse, sans l'attendre.
    pub(crate) fn envoyer(self: &Arc<Self>, texte: &str) -> Result<(), Erreur> {
        let texte = texte.trim();
        if texte.is_empty() {
            return Err(Erreur::refus("Écris ton message avant de l'envoyer."));
        }
        if texte.chars().count() > LONGUEUR_MAX {
            return Err(Erreur::refus(
                "Message trop long : 4 000 caractères au plus.",
            ));
        }
        let id = memoire::alea().map_err(|e| non_envoye(panne(e)))?;
        self.lancer(|fil| {
            fil.messages.push(Message {
                id,
                date: tickets::maintenant(),
                texte: texte.to_string(),
                etat: Etat::EnCours,
                cause: None,
                questions: Vec::new(),
                reponse: None,
            });
            Ok(())
        })
    }

    /// Relance la réponse au dernier message, resté sans elle.
    pub(crate) fn renvoyer(self: &Arc<Self>, id: &str) -> Result<(), Erreur> {
        self.lancer(|fil| {
            let message = fil
                .messages
                .last_mut()
                .filter(|m| {
                    m.id == id && matches!(m.etat, Etat::Arrete | Etat::Interrompu | Etat::Erreur)
                })
                .ok_or_else(|| {
                    Erreur::refus("Message non envoyé : il ne peut plus être renvoyé.")
                })?;
            message.etat = Etat::EnCours;
            message.cause = None;
            Ok(())
        })
    }

    /// Met le dernier message en cours, comme `choisir` le dit, et lance sa session.
    fn lancer(
        self: &Arc<Self>,
        choisir: impl FnOnce(&mut Fil) -> Result<(), Erreur>,
    ) -> Result<(), Erreur> {
        if !activites::livre(&self.memoire).map_err(non_envoye)? {
            return Err(Erreur::refus(
                "Message non envoyé : il n'y a pas encore de produit livré. Commence par l'atelier.",
            ));
        }
        let prise = self.prendre().ok_or_else(|| Erreur::refus(DEJA))?;
        lire(&self.memoire).map_err(non_envoye)?;
        let neuve = memoire::uuid().map_err(|e| non_envoye(panne(e)))?;
        let (message, texte, session, reprise) = modifier(&self.memoire, |fil| {
            choisir(fil)?;
            let reprise = fil.session.is_some();
            // Enregistrée avant le lancement.
            let session = fil.session.get_or_insert(neuve).clone();
            let message = fil
                .messages
                .last()
                .ok_or_else(|| panne("fil sans message"))?;
            Ok((message.id.clone(), message.texte.clone(), session, reprise))
        })
        .map_err(|e| match e {
            Erreur::Panne(_) => non_envoye(e),
            refus => refus,
        })?;
        let discussion = self.clone();
        tokio::spawn(async move {
            let claude = &discussion.claude;
            let replique = claude.discuter(&session, reprise, &texte);
            let (mut replique, mut arretee) =
                activites::mener(claude, SUJET, &prise.arret, replique).await;
            // Session perdue : une seule autre tentative, dans une session neuve.
            if replique == Replique::SessionInconnue && !arretee && !claude.arrete() {
                let memoire = discussion.memoire.clone();
                match hors_des_requetes(move || repartir(&memoire)).await {
                    // Un arrêt demandé entre les deux tentatives vaut pour la seconde.
                    Ok((session, entree)) => {
                        let neuve = claude.discuter(&session, false, &entree);
                        (replique, arretee) =
                            activites::mener(claude, SUJET, &prise.arret, neuve).await;
                    }
                    Err(e) => {
                        replique = Replique::Erreur {
                            cause: e.to_string(),
                            cout: None,
                        };
                    }
                }
            }
            // Kabiri s'arrête : le message reste en cours, à signaler au lancement suivant.
            if discussion.claude.arrete() {
                return;
            }
            let memoire = discussion.memoire.clone();
            let fini = hors_des_requetes(move || finir(&memoire, &message, replique, arretee));
            if let Err(e) = fini.await {
                eprintln!("La réponse de la discussion est perdue : {e}");
            }
            drop(prise);
        });
        Ok(())
    }

    /// Arrête la réponse en cours, et ne rend la main qu'une fois sa session finie.
    pub(crate) async fn arreter(&self) -> Result<(), Erreur> {
        let mut finie = {
            let en_cours = self.en_cours();
            let reponse = en_cours
                .as_ref()
                .ok_or_else(|| Erreur::refus("aucune réponse à arrêter"))?;
            reponse.arret.notify_one();
            reponse.finie.clone()
        };
        // Rien n'est jamais envoyé : l'erreur dit que la réponse est finie.
        let _ = finie.changed().await;
        Ok(())
    }

    /// Remplace le fil, même illisible, par un fil vide ; refusé pendant une réponse.
    pub(crate) fn nouvelle(self: &Arc<Self>) -> Result<(), Erreur> {
        let inchangee = |cause: &str| {
            format!(
                "La discussion n'a pas changé. {}. Réessaie.",
                cause.trim_end_matches('.')
            )
        };
        let _prise = self
            .prendre()
            .ok_or_else(|| Erreur::refus(inchangee("L'agent répond encore")))?;
        remplacer(&self.memoire).map_err(|e| Erreur::Panne(inchangee(&e.to_string())))
    }
}

/// Un échec d'envoi, avec sa cause.
fn non_envoye(erreur: Erreur) -> Erreur {
    avec_cause("Message non envoyé", erreur)
}

/// « <echec> : <cause>. Réessaie. », la cause sans majuscule ni point répété.
fn avec_cause(echec: &str, erreur: Erreur) -> Erreur {
    let phrase = |cause: String| {
        let cause = cause.trim_end_matches('.');
        let mut lettres = cause.chars();
        let initiale = lettres.next().into_iter().flat_map(char::to_lowercase);
        let cause: String = initiale.chain(lettres).collect();
        format!("{echec} : {cause}. Réessaie.")
    };
    match erreur {
        Erreur::Refus(cause) => Erreur::Refus(phrase(cause)),
        Erreur::Panne(cause) => Erreur::Panne(phrase(cause)),
    }
}

/// Remplace la session perdue : son identifiant neuf, et l'entrée qui lui redonne le fil. Le
/// coût de l'ancienne est mis de côté.
fn repartir(memoire: &Memoire) -> Result<(String, String), Erreur> {
    let neuve = memoire::uuid().map_err(panne)?;
    modifier(memoire, |fil| {
        fil.cout_anterieur += mem::take(&mut fil.cout_session);
        fil.session = Some(neuve.clone());
        let entree = entree_de_reprise(&fil.messages, fil.proposition.as_ref())?;
        Ok((neuve, entree))
    })
}

/// Le fil et la dernière proposition, puis le dernier message, à traiter. Les messages les plus
/// anciens sont laissés, en entier, au-delà de `REPRISE_MAX` caractères.
fn entree_de_reprise(
    messages: &[Message],
    proposition: Option<&Proposition>,
) -> Result<String, Erreur> {
    let (dernier, passes) = messages
        .split_last()
        .ok_or_else(|| panne("fil sans message"))?;
    let mut traite = dernier.texte.clone();
    let posees = echanges(dernier);
    if !posees.is_empty() {
        traite = format!("{traite}\n\nTes questions déjà posées sur ce message :\n{posees}");
    }
    let proposee = proposition.map(proposition_redite).unwrap_or_default();
    let longueur = |texte: &str| texte.chars().count();
    let mut reste = REPRISE_MAX.saturating_sub(
        longueur(FIL_A_REPRENDRE) + longueur(A_TRAITER) + longueur(&traite) + longueur(&proposee),
    );
    let mut gardes = Vec::new();
    for message in passes.iter().rev() {
        let mut bloc = format!("Humain : {}\n{}", message.texte, echanges(message));
        if let Some(reponse) = &message.reponse {
            bloc = format!("{bloc}Toi : {}\n", reponse.texte);
        }
        let Some(apres) = reste.checked_sub(longueur(&bloc)) else {
            break;
        };
        reste = apres;
        gardes.push(bloc);
    }
    if gardes.is_empty() && posees.is_empty() && proposee.is_empty() {
        return Ok(traite);
    }
    gardes.reverse();
    Ok(format!(
        "{FIL_A_REPRENDRE}{}{proposee}{A_TRAITER}{traite}",
        gardes.concat()
    ))
}

/// La proposition, telle que l'agent l'a faite, et si ses tickets sont créés.
fn proposition_redite(proposition: &Proposition) -> String {
    let etat = match &proposition.tickets {
        Some(crees) => {
            let numeros: Vec<u64> = crees.iter().map(|ticket| ticket.id).collect();
            format!("les tickets sont créés : {}", tickets::numeros(&numeros))
        }
        None => "les tickets ne sont pas créés".to_string(),
    };
    let mut lignes = format!("Toi, dernière proposition de tickets ({etat}) :\n");
    for (rang, demande) in proposition.demandes.iter().enumerate() {
        let (titre, texte) = (&demande.titre, &demande.texte);
        lignes += &format!("Demande {} : {titre}\n{texte}\n", rang + 1);
    }
    lignes
}

/// Les questions posées sur ce message, chacune avec la réponse de l'humain si elle est venue.
fn echanges(message: &Message) -> String {
    let mut lignes = String::new();
    for question in &message.questions {
        for posee in question.questions.as_array().into_iter().flatten() {
            let Some(texte) = posee["question"].as_str() else {
                continue;
            };
            lignes += &format!("Toi, question : {texte}\n");
            if let Some(reponse) = question.reponses.as_ref().and_then(|r| r.get(texte)) {
                lignes += &format!("Humain : {reponse}\n");
            }
        }
    }
    lignes
}

/// Garde dans le message ce que sa session a rendu ; ses questions n'attendent plus.
fn finir(memoire: &Memoire, id: &str, replique: Replique, arretee: bool) -> Result<(), Erreur> {
    modifier(memoire, |fil| {
        // Cumulé par la session : le plus grand reçu, jamais une somme.
        if let Replique::Reponse { cout, .. } | Replique::Erreur { cout, .. } = &replique {
            fil.cout_session = fil.cout_session.max(cout.unwrap_or_default());
        }
        let message = fil
            .messages
            .iter_mut()
            .find(|message| message.id == id)
            .ok_or_else(|| Erreur::refus("le message n'est plus dans le fil"))?;
        ne_plus_attendre(message);
        (message.etat, message.cause) = match replique {
            _ if arretee => (Etat::Arrete, None),
            Replique::Reponse { texte, .. } => {
                message.reponse = Some(ReponseAgent {
                    date: tickets::maintenant(),
                    texte,
                });
                (Etat::Repondu, None)
            }
            Replique::SessionInconnue => (Etat::Erreur, Some("session introuvable".to_string())),
            Replique::Erreur { cause, .. } => (Etat::Erreur, Some(cause)),
        };
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)]

    use serde_json::json;

    use super::*;
    use crate::memoire_de_test;
    use crate::proposition::{Demande, TicketCree};

    fn message(etat: Etat) -> Message {
        Message {
            id: "m1".to_string(),
            date: tickets::maintenant(),
            texte: "Une idée".to_string(),
            etat,
            cause: None,
            questions: Vec::new(),
            reponse: None,
        }
    }

    fn ajouter(memoire: &Memoire, etat: Etat) {
        modifier(memoire, |fil| {
            fil.messages.push(message(etat));
            Ok(())
        })
        .expect("message ajouté");
    }

    fn une_question() -> Value {
        json!({"questions": [{"question": "Nom ?"}, {"question": "Langue ?"}]})
    }

    fn reponse(question: &str, reponses: &[(&str, &str)]) -> Reponse {
        Reponse {
            question: question.to_string(),
            reponses: reponses
                .iter()
                .map(|(q, r)| (q.to_string(), r.to_string()))
                .collect(),
            ..Reponse::default()
        }
    }

    #[test]
    fn REQ055_AC5_le_fil_redonne_garde_les_messages_recents_entiers_dans_la_limite() {
        let numero = |n: usize, etat| Message {
            texte: format!("message {n}"),
            reponse: Some(ReponseAgent {
                date: tickets::maintenant(),
                texte: "é".repeat(30_000),
            }),
            ..message(etat)
        };
        let seul = [message(Etat::EnCours)];
        assert_eq!(entree_de_reprise(&seul, None).expect("entrée"), "Une idée");

        let mut fil: Vec<Message> = (1..=5).map(|n| numero(n, Etat::Repondu)).collect();
        fil.push(message(Etat::EnCours));
        let entree = entree_de_reprise(&fil, None).expect("entrée");
        assert!(entree.chars().count() <= REPRISE_MAX);
        // En caractères : trois réponses de 30 000 « é » tiennent, la quatrième non.
        assert_eq!(entree.matches(&"é".repeat(30_000)).count(), 3);
        for (n, garde) in [(1, false), (2, false), (3, true), (4, true), (5, true)] {
            assert_eq!(entree.contains(&format!("message {n}\n")), garde, "{n}");
        }
        assert!(entree.find("message 3") < entree.find("message 5"));
        assert!(entree.ends_with("Message à traiter :\nUne idée"));
    }

    #[test]
    fn REQ055_AC5_le_fil_redonne_porte_la_derniere_proposition_dans_la_limite() {
        let seul = [message(Etat::EnCours)];
        let mut proposition = Proposition {
            id: "p1".to_string(),
            message: "m1".to_string(),
            note: "2026-01-01-p1.md".to_string(),
            besoin: "Le besoin".to_string(),
            decisions: Vec::new(),
            ecartees: Vec::new(),
            sources: Vec::new(),
            demandes: vec![
                Demande {
                    titre: "Exporter".to_string(),
                    texte: "En CSV.".to_string(),
                },
                Demande {
                    titre: "Importer".to_string(),
                    texte: "Du CSV.".to_string(),
                },
            ],
            tickets: None,
        };
        // Même sans autre échange, la proposition est redonnée, avant le message à traiter.
        let entree = entree_de_reprise(&seul, Some(&proposition)).expect("entrée");
        let attendue = "Toi, dernière proposition de tickets (les tickets ne sont pas créés) :\nDemande 1 : Exporter\nEn CSV.\nDemande 2 : Importer\nDu CSV.\n</fil>\n\nMessage à traiter :\nUne idée";
        assert!(entree.starts_with(FIL_A_REPRENDRE), "{entree}");
        assert!(entree.ends_with(attendue), "{entree}");

        proposition.tickets = Some(vec![TicketCree {
            id: 4,
            titre: "Exporter".to_string(),
        }]);
        let entree = entree_de_reprise(&seul, Some(&proposition)).expect("entrée");
        assert!(
            entree.contains("(les tickets sont créés : #4) :"),
            "{entree}"
        );

        // Comptée dans la limite : elle prend la place d'un ancien message.
        proposition.demandes[0].texte = "é".repeat(30_000);
        let repondu = || Message {
            reponse: Some(ReponseAgent {
                date: tickets::maintenant(),
                texte: "à".repeat(30_000),
            }),
            ..message(Etat::Repondu)
        };
        let fil = [repondu(), repondu(), repondu(), message(Etat::EnCours)];
        let entree = entree_de_reprise(&fil, Some(&proposition)).expect("entrée");
        assert!(entree.chars().count() <= REPRISE_MAX);
        assert_eq!(entree.matches(&"à".repeat(30_000)).count(), 2);
        assert!(entree.contains(&"é".repeat(30_000)));
    }

    #[test]
    fn REQ055_AC8_un_fil_illisible_est_refuse_sans_etre_touche_puis_remplace() {
        let memoire = memoire_de_test("discussion-illisible");
        // Sans fichier, le fil est vide.
        let vide = lire(&memoire).expect("fil vide");
        assert!(vide.messages.is_empty() && vide.session.is_none());
        assert_eq!((vide.cout_anterieur, vide.cout_session), (0.0, 0.0));
        ajouter(&memoire, Etat::EnCours);
        assert_eq!(lire(&memoire).expect("relu").messages[0].texte, "Une idée");

        for contenu in ["", "{abîmé", "{}", r#"[null, 0, 0, []]"#] {
            memoire.ecrire(FICHIER, contenu, 0o600).expect("fichier");
            let refus = |erreur: Erreur| {
                assert!(matches!(erreur, Erreur::Refus(_)), "{contenu} : {erreur:?}");
                assert_eq!(erreur.to_string(), ILLISIBLE, "{contenu}");
            };
            refus(lire(&memoire).expect_err("lecture"));
            refus(modifier(&memoire, |_| Ok(())).expect_err("écriture"));
            refus(poser(&memoire, &une_question()).expect_err("question"));
            refus(repondre(&memoire, &reponse("q", &[])).expect_err("réponse"));
            refus(recevoir(&memoire, "q").expect_err("attente"));
            let reste = memoire.lire(FICHIER).expect("lecture");
            assert_eq!(reste.as_deref(), Some(contenu), "intact");
        }

        remplacer(&memoire).expect("remplacé");
        assert!(lire(&memoire).expect("relu").messages.is_empty());
    }

    #[test]
    fn REQ058_AC4_les_tickets_restent_crees_si_le_fil_ne_s_ecrit_pas() {
        let memoire = memoire_de_test("discussion-creation");
        let id = "0123456789abcdef";
        modifier(&memoire, |fil| {
            fil.proposition = Some(Proposition {
                id: id.to_string(),
                message: "m1".to_string(),
                note: format!("2026-01-01-{id}.md"),
                besoin: "Le besoin".to_string(),
                decisions: Vec::new(),
                ecartees: Vec::new(),
                sources: Vec::new(),
                demandes: Vec::new(),
                tickets: None,
            });
            Ok(())
        })
        .expect("proposition");
        // Un dossier à la place du fichier provisoire : le fil ne s'écrit pas.
        let provisoire = format!("{FICHIER}.tmp-{}", std::process::id());
        fs::create_dir(memoire.chemin(&provisoire)).expect("dossier");
        let demandes = vec![Demande {
            titre: "Exporter".to_string(),
            texte: "En CSV.".to_string(),
        }];
        assert!(!creer(&memoire, id, demandes).expect("créés"));
        let kanban = tickets::lire(&memoire).expect("kanban");
        assert_eq!(kanban.tickets.len(), 1);
        assert!(
            lire(&memoire)
                .expect("fil")
                .proposition
                .expect("p")
                .tickets
                .is_none()
        );
    }

    #[test]
    fn REQ053_AC6_une_question_se_pose_et_se_repond_dans_le_message_en_cours() {
        let memoire = memoire_de_test("discussion-question");
        let refus = |erreur: Erreur, texte: &str| assert_eq!(erreur.to_string(), texte);
        let sans_message = "aucun message n'attend de réponse";
        refus(
            poser(&memoire, &une_question()).expect_err("fil vide"),
            sans_message,
        );
        ajouter(&memoire, Etat::Repondu);
        refus(
            poser(&memoire, &une_question()).expect_err("fini"),
            sans_message,
        );
        ajouter(&memoire, Etat::EnCours);
        for entree in [json!({}), json!({"questions": []})] {
            refus(
                poser(&memoire, &entree).expect_err("forme"),
                "question sans texte",
            );
        }

        let id = poser(&memoire, &une_question()).expect("posée");
        assert!(recevoir(&memoire, &id).expect("en attente").is_none());
        for incomplete in [&[][..], &[("Nom ?", "Kabiri"), ("Langue ?", "  ")][..]] {
            refus(
                repondre(&memoire, &reponse(&id, incomplete)).expect_err("incomplète"),
                "réponds à chaque question",
            );
        }
        let entiere = reponse(&id, &[("Nom ?", "Kabiri"), ("Langue ?", "français")]);
        repondre(&memoire, &entiere).expect("répondue");
        let recue = recevoir(&memoire, &id).expect("reçue").expect("donnée");
        assert_eq!(recue.reponses, entiere.reponses);
        refus(
            repondre(&memoire, &entiere).expect_err("seconde"),
            questions::SANS_ATTENTE,
        );

        // La réponse de l'agent finie, arrêtée ou coupée : la question n'attend plus.
        let abandonnee = poser(&memoire, &une_question()).expect("posée");
        modifier(&memoire, |fil| {
            fil.messages[1].questions[1].attend = false;
            Ok(())
        })
        .expect("finie");
        for id in [abandonnee.as_str(), "inconnue"] {
            refus(
                recevoir(&memoire, id).expect_err(id),
                questions::SANS_ATTENTE,
            );
        }
        refus(
            repondre(&memoire, &reponse(&abandonnee, &[])).expect_err("abandonnée"),
            questions::SANS_ATTENTE,
        );
    }
}
