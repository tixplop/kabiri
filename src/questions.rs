//! Les questions et demandes d'autorisation des sessions, gardées dans le kanban jusqu'à la
//! réponse de la page, déposée dans un fichier à côté.

use std::collections::HashMap;
use std::fmt;
use std::fs;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::memoire::{self, Memoire};
use crate::tickets::{self, Erreur, Kanban};

/// L'outil par lequel une session pose une question ; les autres demandent une autorisation.
pub const DEMANDER: &str = "AskUserQuestion";
pub(crate) const PREFIXE_REPONSE: &str = ".reponse-";
pub(crate) const SANS_ATTENTE: &str = "cette question n'attend plus de réponse";

/// Le travail dont vient une question : un ticket, ou une activité.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Sujet {
    #[serde(rename = "ticket")]
    Ticket(u64),
    #[serde(rename = "activite")]
    Activite(Activite),
    /// L'analyse de ce ticket.
    #[serde(rename = "analyse")]
    Analyse(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Activite {
    Atelier,
    Construction,
    Evolution,
    #[serde(rename = "prise-en-charge")]
    PriseEnCharge,
    /// Ses questions restent dans son fil, jamais dans le kanban.
    Discussion,
}

impl Sujet {
    /// L'argument de `kabiri mcp` : un numéro de ticket, « analyse-<numéro> », « atelier »,
    /// « construction », « evolution », « prise-en-charge » ou « discussion ».
    pub fn lire(texte: &str) -> Option<Self> {
        match texte {
            "atelier" => Some(Self::Activite(Activite::Atelier)),
            "construction" => Some(Self::Activite(Activite::Construction)),
            "evolution" => Some(Self::Activite(Activite::Evolution)),
            "prise-en-charge" => Some(Self::Activite(Activite::PriseEnCharge)),
            "discussion" => Some(Self::Activite(Activite::Discussion)),
            autre => match autre.strip_prefix("analyse-") {
                Some(numero) => numero.parse().ok().map(Self::Analyse),
                None => autre.parse().ok().map(Self::Ticket),
            },
        }
    }
}

impl fmt::Display for Sujet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ticket(id) => write!(f, "{id}"),
            Self::Activite(Activite::Atelier) => f.write_str("atelier"),
            Self::Activite(Activite::Construction) => f.write_str("construction"),
            Self::Activite(Activite::Evolution) => f.write_str("evolution"),
            Self::Activite(Activite::PriseEnCharge) => f.write_str("prise-en-charge"),
            Self::Activite(Activite::Discussion) => f.write_str("discussion"),
            Self::Analyse(id) => write!(f, "analyse-{id}"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Question {
    pub id: String,
    #[serde(flatten)]
    pub sujet: Sujet,
    pub date: String,
    /// `AskUserQuestion`, ou l'outil à autoriser.
    pub outil: String,
    /// L'entrée de l'outil.
    pub entree: Value,
}

/// Ce que la page répond : un texte par question, ou un accord et sa raison.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Reponse {
    #[serde(default, skip_serializing)]
    pub question: String,
    #[serde(default)]
    pub reponses: HashMap<String, String>,
    #[serde(default)]
    pub accord: Option<bool>,
    #[serde(default)]
    pub message: String,
}

fn fichier_reponse(id: &str) -> String {
    format!("{}/{PREFIXE_REPONSE}{id}.json", tickets::DOSSIER)
}

/// Les textes du tableau `questions` d'un `AskUserQuestion` ; `None` s'il n'en a pas la forme.
fn textes(questions: &Value) -> Option<Vec<&str>> {
    let questions = questions.as_array()?;
    let textes: Option<Vec<&str>> = questions.iter().map(|q| q["question"].as_str()).collect();
    textes.filter(|t| !t.is_empty())
}

/// Refuse un tableau `questions` sans texte à montrer.
pub(crate) fn controler_forme(questions: &Value) -> Result<(), Erreur> {
    textes(questions)
        .map(drop)
        .ok_or_else(|| Erreur::refus("question sans texte"))
}

/// La réponse donnée à chacune de ces questions, sans ses blancs ; refusé s'il en manque une.
pub(crate) fn completes(
    questions: &Value,
    reponses: &HashMap<String, String>,
) -> Result<HashMap<String, String>, Erreur> {
    textes(questions)
        .unwrap_or_default()
        .into_iter()
        .map(|texte| match reponses.get(texte).map_or("", |r| r.trim()) {
            "" => Err(Erreur::refus("réponds à chaque question")),
            donnee => Ok((texte.to_string(), donnee.to_string())),
        })
        .collect()
}

/// La mention d'une option recommandée, en minuscules.
const RECOMMANDE: [&str; 3] = ["(recommandé)", "(recommandée)", "(recommended)"];

/// Les réponses recommandées d'un `AskUserQuestion`, si chacune de ses questions a une seule
/// option recommandée ; `None` sinon, ou si l'entrée est mal formée.
pub(crate) fn recommandees(entree: &Value) -> Option<HashMap<String, String>> {
    let textes = textes(&entree["questions"])?;
    let questions = entree["questions"].as_array()?;
    textes
        .into_iter()
        .zip(questions)
        .map(|(texte, question)| {
            let options = question["options"].as_array()?;
            let libelles: Option<Vec<&str>> = options.iter().map(|o| o["label"].as_str()).collect();
            let mut recommandes = libelles?.into_iter().filter(|libelle| {
                let libelle = libelle.to_lowercase();
                RECOMMANDE.iter().any(|mention| libelle.contains(mention))
            });
            match (recommandes.next(), recommandes.next()) {
                (Some(seul), None) => Some((texte.to_string(), seul.to_string())),
                _ => None,
            }
        })
        .collect()
}

/// Vrai si ce libellé est « Rien à développer », recommandé ou non.
fn est_rien_a_developper(libelle: &str) -> bool {
    let mut libelle = libelle.to_lowercase();
    for mention in RECOMMANDE {
        libelle = libelle.replace(mention, "");
    }
    libelle.trim() == "rien à développer"
}

/// Les textes des questions de cet envoi qui proposent « Rien à développer ».
pub(crate) fn proposant_rien_a_developper(entree: &Value) -> Vec<&str> {
    let questions = entree["questions"].as_array().into_iter().flatten();
    questions
        .filter(|q| {
            let mut options = q["options"].as_array().into_iter().flatten();
            options.any(|o| o["label"].as_str().is_some_and(est_rien_a_developper))
        })
        .filter_map(|q| q["question"].as_str())
        .collect()
}

/// Ce que cet envoi répond à « Rien à développer » ; `None` si aucune question ne le propose.
fn confirmation(entree: &Value, reponses: &HashMap<String, String>) -> Option<bool> {
    let reponse = reponses.get(proposant_rien_a_developper(entree).pop()?)?;
    // La page joint ainsi une précision au choix.
    let choix = reponse.split_once(". Précisions\u{a0}:");
    Some(est_rien_a_developper(
        choix.map_or(reponse, |(choix, _)| choix),
    ))
}

/// Pose une question sur la page, et rend son identifiant.
pub fn poser(
    memoire: &Memoire,
    sujet: Sujet,
    outil: &str,
    entree: Value,
) -> Result<String, Erreur> {
    if outil == DEMANDER {
        controler_forme(&entree["questions"])?;
    }
    let id = memoire::alea().map_err(|e| Erreur::Panne(e.to_string()))?;
    tickets::modifier(memoire, |kanban| {
        kanban.tete.questions.push(Question {
            id: id.clone(),
            sujet,
            date: tickets::maintenant(),
            outil: outil.to_string(),
            entree,
        });
        Ok(())
    })?;
    Ok(id)
}

/// La réponse à cette question, une fois donnée ; elle n'est rendue qu'une fois.
pub fn recevoir(memoire: &Memoire, id: &str) -> Result<Option<Reponse>, Erreur> {
    let fichier = fichier_reponse(id);
    let Some(texte) = memoire.lire(&fichier)? else {
        return Ok(None);
    };
    memoire.supprimer(&fichier)?;
    serde_json::from_str(&texte)
        .map(Some)
        .map_err(|e| Erreur::Panne(format!("réponse illisible : {e}")))
}

/// Dépose la réponse pour la session et retire la question ; rend son ticket, s'il y en a un.
/// À appeler sous le verrou du kanban (`tickets::modifier`).
pub fn repondre(
    memoire: &Memoire,
    kanban: &mut Kanban,
    reponse: &Reponse,
) -> Result<Option<u64>, Erreur> {
    let questions = &mut kanban.tete.questions;
    let position = questions
        .iter()
        .position(|q| q.id == reponse.question)
        .ok_or_else(|| Erreur::refus(SANS_ATTENTE))?;
    let question = &questions[position];
    let mut retenue = Reponse::default();
    if question.outil == DEMANDER {
        retenue.reponses = completes(&question.entree["questions"], &reponse.reponses)?;
    } else {
        retenue.accord = Some(
            reponse
                .accord
                .ok_or_else(|| Erreur::refus("choisis « Autoriser » ou « Refuser »"))?,
        );
        retenue.message = reponse.message.trim().to_string();
    }
    let texte = serde_json::to_string(&retenue).map_err(|e| Erreur::Panne(e.to_string()))?;
    memoire.ecrire(&fichier_reponse(&question.id), &texte, 0o600)?;
    let confirme = confirmation(&question.entree, &retenue.reponses);
    let sujet = questions.remove(position).sujet;
    // Seule la réponse venue de la page passe ici : une recommandation acceptée ne confirme pas.
    if let (Sujet::Analyse(id), Some(confirme)) = (sujet, confirme)
        && let Some(analyse) = &mut kanban.trouver_mut(id)?.analyse
    {
        analyse.rien_a_developper = confirme;
    }
    Ok(match sujet {
        Sujet::Ticket(id) | Sujet::Analyse(id) => Some(id),
        Sujet::Activite(_) => None,
    })
}

/// Retire les questions qui n'ont plus personne au bout : celles de `sujet`, ou toutes.
pub fn oublier(memoire: &Memoire, sujet: Option<Sujet>) -> Result<(), Erreur> {
    let vise = |q: &Question| sujet.is_none_or(|s| q.sujet == s);
    // Sans question à retirer, rien n'est écrit.
    if tickets::lire(memoire)?.tete.questions.iter().any(vise) {
        tickets::modifier(memoire, |kanban| {
            kanban.tete.questions.retain(|q| !vise(q));
            Ok(())
        })?;
    }
    if sujet.is_none() {
        effacer_les_reponses(memoire)?;
    }
    Ok(())
}

/// Les réponses qu'aucune session n'a lues.
fn effacer_les_reponses(memoire: &Memoire) -> Result<(), Erreur> {
    let entrees = match fs::read_dir(memoire.chemin(tickets::DOSSIER)) {
        Ok(entrees) => entrees,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    for entree in entrees {
        let entree = entree?;
        if entree
            .file_name()
            .to_string_lossy()
            .starts_with(PREFIXE_REPONSE)
        {
            fs::remove_file(entree.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)]

    use serde_json::json;

    use super::*;

    #[test]
    fn REQ040_AC5_le_sujet_de_la_prise_en_charge_est_lu_et_ecrit() {
        let sujet = Sujet::Activite(Activite::PriseEnCharge);
        assert_eq!(Sujet::lire("prise-en-charge"), Some(sujet));
        assert_eq!(sujet.to_string(), "prise-en-charge");
        let ecrit = serde_json::json!({"activite": "prise-en-charge"});
        assert_eq!(serde_json::to_value(sujet).expect("JSON"), ecrit);
        assert_eq!(
            serde_json::from_value::<Sujet>(ecrit).expect("sujet"),
            sujet
        );
    }

    fn question(texte: &str, libelles: &[&str]) -> Value {
        let options: Vec<Value> = libelles.iter().map(|l| json!({"label": l})).collect();
        json!({"question": texte, "options": options})
    }

    #[test]
    fn REQ082_AC4_seul_le_choix_rien_a_developper_confirme() {
        let close = question("Clore ?", &["Rien à développer", "Développer quand même"]);
        let marquee = question("Clore ?", &["Rien à développer (Recommandé)", "Développer"]);
        let dit = |questions: &[&Value], reponses: &[(&str, &str)]| {
            let reponses = reponses
                .iter()
                .map(|(q, r)| (q.to_string(), r.to_string()))
                .collect();
            confirmation(&json!({"questions": questions}), &reponses)
        };
        for (posee, reponse) in [
            (&close, "Rien à développer"),
            (&close, "Rien à développer. Précisions\u{a0}: déjà corrigé"),
            (&marquee, "Rien à développer (Recommandé)"),
            (
                &marquee,
                "Rien à développer (Recommandé). Précisions\u{a0}: vu",
            ),
        ] {
            assert_eq!(
                dit(&[posee], &[("Clore ?", reponse)]),
                Some(true),
                "{reponse}"
            );
        }
        for reponse in [
            "Développer quand même",
            "Rien à développer, sauf les tests",
            "Rien à développer. Mais corrige le titre",
            "Rien à développer, Développer quand même",
            "Développer quand même. Précisions\u{a0}: Rien à développer",
        ] {
            assert_eq!(
                dit(&[&close], &[("Clore ?", reponse)]),
                Some(false),
                "{reponse}"
            );
        }
        // Posée deux fois dans un envoi : la dernière compte.
        let encore = question("Sûr ?", &["Rien à développer", "Développer quand même"]);
        for (premiere, derniere, attendu) in [
            ("Rien à développer", "Développer quand même", false),
            ("Développer quand même", "Rien à développer", true),
        ] {
            let reponses = [("Clore ?", premiere), ("Sûr ?", derniere)];
            assert_eq!(dit(&[&close, &encore], &reponses), Some(attendu));
        }
        // Une question sans cette option ne dit rien, même répondue par ce texte.
        let autre = question("Titre ?", &["Court", "Long"]);
        assert_eq!(dit(&[&autre], &[("Titre ?", "Rien à développer")]), None);
    }

    #[test]
    fn REQ050_AC3_l_option_recommandee_est_reconnue_a_sa_mention() {
        for libelle in [
            "SQLite (Recommandé)",
            "Oui (Recommandée)",
            "SQLite (Recommended)",
            "(recommandé) SQLite",
            "SQLite (RECOMMANDÉE) et JSON",
            "SQLite (recommended)",
        ] {
            let entree = json!({"questions": [question("Base ?", &["Aucune", libelle])]});
            let attendue = HashMap::from([("Base ?".to_string(), libelle.to_string())]);
            assert_eq!(recommandees(&entree), Some(attendue), "{libelle}");
        }
        for libelle in [
            "SQLite",
            "Recommandé",
            "SQLite (conseillé)",
            "(Non recommandé)",
        ] {
            let entree = json!({"questions": [question("Base ?", &["Aucune", libelle])]});
            assert_eq!(recommandees(&entree), None, "{libelle}");
        }
    }

    #[test]
    fn REQ050_AC4_chaque_question_doit_avoir_une_seule_option_recommandee() {
        let base = question("Base ?", &["SQLite (Recommandé)", "Aucune"]);
        let langue = question("Langue ?", &["Anglais", "Français (Recommandé)"]);
        let mut plusieurs_choix = langue.clone();
        plusieurs_choix["multiSelect"] = json!(true);
        let attendues = HashMap::from([
            ("Base ?".to_string(), "SQLite (Recommandé)".to_string()),
            ("Langue ?".to_string(), "Français (Recommandé)".to_string()),
        ]);
        for seconde in [langue.clone(), plusieurs_choix] {
            let entree = json!({"questions": [base, seconde]});
            assert_eq!(recommandees(&entree), Some(attendues.clone()), "{entree}");
        }
        for seconde in [
            question("Nom ?", &["Kabiri", "Autre"]),
            question("Nom ?", &["Kabiri (Recommandé)", "Autre (Recommandé)"]),
            question("Nom ?", &[]),
            json!({"question": "Nom ?"}),
            json!({"question": "Nom ?", "options": "Kabiri (Recommandé)"}),
            json!({"question": "Nom ?", "options": [{"label": "A (Recommandé)"}, {}]}),
            json!({"options": [{"label": "A (Recommandé)"}]}),
        ] {
            let entree = json!({"questions": [base, seconde]});
            assert_eq!(recommandees(&entree), None, "{entree}");
        }
        for entree in [json!({}), json!({"questions": []}), json!(null)] {
            assert_eq!(recommandees(&entree), None, "{entree}");
        }
    }
}
