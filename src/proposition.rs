//! La proposition de tickets de la discussion : sa forme, le contrôle de ses demandes, la ligne
//! qui cite sa note, la limite de leur texte, et la création de sa note et de ses tickets.

use std::fs;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::memoire::Memoire;
use crate::tickets::{self, Erreur, Kanban, TEXTE_MAX, TITRE_MAX};

/// Le dossier des notes, dans la mémoire.
pub(crate) const DOSSIER: &str = "discussions";
const DEMANDES_MAX: usize = 10;
/// Celui d'une proposition, en chiffres hexadécimaux.
const LONGUEUR_ID: usize = 16;

#[derive(Debug, Serialize, Deserialize)]
pub struct Proposition {
    pub id: String,
    /// Le message en cours à sa réception.
    pub message: String,
    /// Le nom de sa note dans `.kabiri/discussions/` : `AAAA-MM-JJ-<id>.md`.
    pub note: String,
    pub besoin: String,
    pub decisions: Vec<String>,
    pub ecartees: Vec<String>,
    pub sources: Vec<String>,
    pub demandes: Vec<Demande>,
    /// Les tickets créés d'après elle.
    pub tickets: Option<Vec<TicketCree>>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Demande {
    pub titre: String,
    pub texte: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TicketCree {
    pub id: u64,
    pub titre: String,
}

/// Les arguments de l'outil `proposer`.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Saisie {
    besoin: String,
    decisions: Vec<String>,
    ecartees: Vec<String>,
    sources: Vec<String>,
    demandes: Vec<Demande>,
}

/// La proposition reçue pendant ce message, à l'identifiant tiré de `alea` ; refusée en entier
/// au premier défaut.
pub fn recevoir(arguments: &Value, message: String, alea: &str) -> Result<Proposition, Erreur> {
    let saisie = Saisie::deserialize(arguments)
        .map_err(|e| Erreur::refus(format!("Arguments de « proposer » illisibles : {e}")))?;
    let besoin = saisie.besoin.trim();
    if besoin.is_empty() {
        return Err(Erreur::refus(
            "Écris le besoin : il ouvre la note de la discussion.",
        ));
    }
    let demandes = controler(saisie.demandes)?;
    let id = alea[..LONGUEUR_ID].to_string();
    Ok(Proposition {
        note: format!("{}-{id}.md", &tickets::maintenant()[..10]),
        id,
        message,
        besoin: besoin.to_string(),
        decisions: saisie.decisions,
        ecartees: saisie.ecartees,
        sources: saisie.sources,
        demandes,
        tickets: None,
    })
}

/// Les demandes, titre sur une ligne et texte sans espaces autour, ou le premier défaut.
pub fn controler(mut demandes: Vec<Demande>) -> Result<Vec<Demande>, Erreur> {
    if demandes.is_empty() || demandes.len() > DEMANDES_MAX {
        return Err(Erreur::refus(format!(
            "Propose de 1 à {DEMANDES_MAX} demandes."
        )));
    }
    let limite = texte_max();
    for (rang, demande) in demandes.iter_mut().enumerate() {
        demande.titre = tickets::en_une_ligne(&demande.titre);
        demande.texte = demande.texte.trim().to_string();
        let cause = if demande.titre.is_empty() {
            "Donne un titre à ce ticket.".to_string()
        } else if tickets::longueur(&demande.titre) > TITRE_MAX {
            format!("Titre trop long : {TITRE_MAX} caractères au plus.")
        } else if demande.texte.is_empty() {
            "Écris le texte de ce ticket.".to_string()
        } else if tickets::longueur(&demande.texte) > limite {
            format!("Texte trop long : {limite} caractères au plus.")
        } else {
            continue;
        };
        return Err(Erreur::refus(format!("Demande {} : {cause}", rang + 1)));
    }
    Ok(demandes)
}

/// La dernière ligne du texte d'un ticket : elle cite la note.
pub fn citation(note: &str) -> String {
    format!("Note de la discussion : .kabiri/{DOSSIER}/{note}")
}

/// La longueur permise au texte d'une demande : celle d'un ticket, moins la citation et la ligne
/// vide qui la précède. Le nom d'une note a toujours la même longueur.
pub fn texte_max() -> usize {
    let note = format!("AAAA-MM-JJ-{}.md", "0".repeat(LONGUEUR_ID));
    TEXTE_MAX - tickets::longueur(&citation(&note)) - "\n\n".len()
}

/// Les tickets du kanban nés de cette note, dans l'ordre de leur création.
pub fn des_tickets(kanban: &Kanban, note: &str) -> Vec<TicketCree> {
    let nes = kanban
        .tickets
        .iter()
        .filter(|t| t.discussion.as_deref() == Some(note));
    let mut crees: Vec<TicketCree> = nes
        .map(|t| TicketCree {
            id: t.id,
            titre: t.titre.clone().unwrap_or_default(),
        })
        .collect();
    crees.sort_by_key(|ticket| ticket.id);
    crees
}

/// Crée en une écriture les tickets de ces demandes, et la note ; vrai s'ils existaient déjà.
/// En cas d'échec, les tickets présents dans le kanban font foi : sans eux, rien ne reste.
pub fn creer(
    memoire: &Memoire,
    proposition: &Proposition,
    demandes: Vec<Demande>,
) -> Result<(Vec<TicketCree>, bool), Erreur> {
    let note = &proposition.note;
    let chemin = format!("{DOSSIER}/{note}");
    let (mut deja, mut note_ecrite) = (false, false);
    let fait = tickets::modifier(memoire, |kanban| {
        let existants = des_tickets(kanban, note);
        if !existants.is_empty() {
            deja = true;
            return Ok(existants);
        }
        for demande in controler(demandes)? {
            let texte = format!("{}\n\n{}", demande.texte, citation(note));
            kanban.creer_pour_la_discussion(note, &demande.titre, texte, memoire.projet())?;
        }
        let crees = des_tickets(kanban, note);
        fs::create_dir_all(memoire.chemin(DOSSIER))
            .and_then(|()| memoire.ecrire(&chemin, &rediger(proposition, &crees), 0o644))
            .map_err(|e| Erreur::Panne(format!("la note .kabiri/{chemin} ne s'écrit pas ({e})")))?;
        note_ecrite = true;
        Ok(crees)
    });
    let erreur = match fait {
        Ok(crees) => return Ok((crees, deja)),
        Err(erreur) => erreur,
    };
    let presents = tickets::lire(memoire)
        .map(|kanban| des_tickets(&kanban, note))
        .unwrap_or_default();
    if !presents.is_empty() {
        eprintln!("Les tickets de la discussion sont créés, mais : {erreur}");
        return Ok((presents, deja));
    }
    if !note_ecrite {
        return Err(erreur);
    }
    if let Err(e) = memoire.supprimer(&chemin) {
        eprintln!("La note .kabiri/{chemin} n'a pas pu être retirée : {e}");
    }
    Err(Erreur::Panne(format!(
        "le kanban ne s'écrit pas ({erreur})"
    )))
}

/// La note de la discussion, en Markdown.
fn rediger(proposition: &Proposition, crees: &[TicketCree]) -> String {
    let liste = |lignes: &[String]| {
        if lignes.is_empty() {
            return "Aucune.\n".to_string();
        }
        let lignes = lignes.iter();
        lignes
            .map(|ligne| format!("- {}\n", tickets::en_une_ligne(ligne)))
            .collect()
    };
    let tickets: String = crees
        .iter()
        .map(|ticket| format!("- #{} {}\n", ticket.id, ticket.titre))
        .collect();
    format!(
        "# Note de la discussion\n\n## Besoin\n\n{}\n\n## Décisions prises\n\n{}\n\
         ## Options écartées\n\n{}\n## Sources\n\n{}\n## Tickets créés\n\n{tickets}",
        proposition.besoin,
        liste(&proposition.decisions),
        liste(&proposition.ecartees),
        liste(&proposition.sources),
    )
}

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)]

    use serde_json::json;

    use super::*;

    const ALEA: &str = "0123456789abcdef0123456789abcdef";

    fn proposer(arguments: Value) -> Result<Proposition, String> {
        recevoir(&arguments, "m1".to_string(), ALEA).map_err(|e| e.to_string())
    }

    fn une(titre: &str, texte: &str) -> Value {
        json!({"titre": titre, "texte": texte})
    }

    #[test]
    fn REQ056_AC4_AC6_une_proposition_est_prise_en_entier_ou_refusee_avec_sa_cause() {
        let bonne = une("Titre", "Texte");
        let nombre = "Propose de 1 à 10 demandes.";
        let besoin = "Écris le besoin : il ouvre la note de la discussion.";
        let cas = [
            (json!({"besoin": "b", "demandes": []}), nombre.to_string()),
            (json!({"besoin": "b"}), nombre.to_string()),
            (
                json!({"besoin": "b", "demandes": vec![bonne.clone(); 11]}),
                nombre.to_string(),
            ),
            (json!({"demandes": [bonne]}), besoin.to_string()),
            (
                json!({"besoin": " \n ", "demandes": [bonne]}),
                besoin.to_string(),
            ),
        ];
        for (arguments, attendu) in cas {
            let refus = proposer(arguments.clone()).expect_err("refus");
            assert_eq!(refus, attendu, "{arguments}");
        }

        let trop_de_titre = "Titre trop long : 80 caractères au plus.";
        let defauts = [
            (une(" \n ", "Texte"), "Donne un titre à ce ticket."),
            (json!({"texte": "Texte"}), "Donne un titre à ce ticket."),
            (une(&"é".repeat(81), "Texte"), trop_de_titre),
            // Comptée comme par le kanban et la page : un emoji vaut deux.
            (une(&"🍎".repeat(41), "Texte"), trop_de_titre),
            (une("Titre", "  \n "), "Écris le texte de ce ticket."),
            (json!({"titre": "Titre"}), "Écris le texte de ce ticket."),
        ];
        for (defaut, cause) in defauts {
            let arguments = json!({"besoin": "b", "demandes": [bonne, defaut]});
            let refus = proposer(arguments).expect_err("refus");
            assert_eq!(refus, format!("Demande 2 : {cause}"), "{defaut}");
        }
        for illisible in [json!(null), json!({"besoin": "b", "decisions": "une"})] {
            let refus = proposer(illisible).expect_err("refus");
            assert!(refus.starts_with("Arguments de « proposer » illisibles : "));
        }

        // Dix demandes au titre le plus long passent ; les listes absentes sont vides.
        let longue = une(&format!("  {} ", "é".repeat(80)), "Texte");
        let prise = proposer(json!({"besoin": "b", "demandes": vec![longue; 10]})).expect("prise");
        assert_eq!(prise.demandes.len(), 10);
        assert_eq!(prise.demandes[9].titre, "é".repeat(80));
        assert_eq!(prise.id, "0123456789abcdef");
        assert!(
            prise.note.ends_with("-0123456789abcdef.md"),
            "{}",
            prise.note
        );
        assert!(prise.decisions.is_empty() && prise.ecartees.is_empty());
        assert!(prise.sources.is_empty() && prise.tickets.is_none());
    }

    #[test]
    fn REQ056_AC5_le_texte_et_la_ligne_qui_cite_la_note_tiennent_en_4000_caracteres() {
        let limite = texte_max();
        let demande = |texte: String| json!({"besoin": "b", "demandes": [une("Titre", &texte)]});
        let prise = proposer(demande(format!(" {} \n", "é".repeat(limite)))).expect("à la limite");
        let entier = format!("{}\n\n{}", prise.demandes[0].texte, citation(&prise.note));
        assert_eq!(tickets::longueur(&entier), 4000);
        assert!(entier.ends_with(&format!(".kabiri/discussions/{}", prise.note)));
        assert_eq!(
            proposer(demande("é".repeat(limite + 1))).expect_err("un de trop"),
            format!("Demande 1 : Texte trop long : {limite} caractères au plus.")
        );
    }
}
