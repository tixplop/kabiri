//! La discussion : un seul fil, gardé dans `.kabiri/factory/suivis/discussion.json`, avec les
//! questions de l'agent et les réponses de l'humain. Rien n'en passe par le kanban.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::mcp::lire_objet;
use crate::memoire::{self, Memoire};
use crate::questions::{self, Reponse};
use crate::tickets::{self, Erreur};

const FICHIER: &str = "factory/suivis/discussion.json";
const VERROU: &str = "factory/suivis/.discussion.lock";
const ILLISIBLE: &str = "Le fichier .kabiri/factory/suivis/discussion.json est illisible.";

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Fil {
    /// L'identifiant de la session de Claude Code, une fois ouverte.
    pub session: Option<String>,
    /// Le coût des sessions remplacées, puis celui de la session actuelle.
    pub cout_anterieur: f64,
    pub cout_session: f64,
    pub messages: Vec<Message>,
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

/// Pose dans le message en cours la question de cette entrée d'`AskUserQuestion`, et rend son
/// identifiant.
pub fn poser(memoire: &Memoire, entree: &Value) -> Result<String, Erreur> {
    questions::controler_forme(&entree["questions"])?;
    let id = memoire::alea().map_err(panne)?;
    modifier(memoire, |fil| {
        let message = fil
            .messages
            .last_mut()
            .filter(|message| message.etat == Etat::EnCours)
            .ok_or_else(|| Erreur::refus("aucun message n'attend de réponse"))?;
        message.questions.push(Question {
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

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)]

    use serde_json::json;

    use super::*;
    use crate::memoire_de_test;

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
