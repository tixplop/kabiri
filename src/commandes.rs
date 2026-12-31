//! La commande interne `kabiri kanban`, appelée par les scripts et les sessions depuis la
//! racine du projet.

use std::io::Read;
use std::path::PathBuf;

use crate::claude::SESSION_DE_TICKET;
use crate::copie;
use crate::factory;
use crate::fusion;
use crate::memoire::{self, Memoire};
use crate::projet;
use crate::rapports;
use crate::tickets::{
    self, Erreur, Genre, Kanban, Saisie, Statut, Ticket, arguments_de_livraison, composer,
    en_une_ligne, numeros,
};

const USAGE: &str =
    "usage : kanban.sh liste | ajouter | soumettre | prochain | prendre | rapport | fait | bloqué";
const USAGE_SOUMETTRE: &str = "usage : kanban.sh soumettre prêt|à-trier [titre] <<< \"<demande>\", soumettre revue|audit [tout | non-livré | vX.Y.Z], ou soumettre livraison [version] [local]";

pub fn executer(arguments: &[String]) -> Result<(), Erreur> {
    let dossier = std::env::current_dir()?;
    if !dossier.join(memoire::DOSSIER).is_dir() {
        return Err(Erreur::refus(
            "pas de .kabiri/ ici : lance depuis la racine du projet",
        ));
    }
    // Lancée dans la copie d'un ticket : le kanban est celui du projet, le plan et le suivi ceux
    // de la copie. Ailleurs, les deux mémoires n'en font qu'une.
    let locale = Memoire::ouvrir(&dossier)?;
    let memoire = copie::memoire_principale(&dossier);
    let (commande, suite) = arguments
        .split_first()
        .ok_or_else(|| Erreur::refus(USAGE))?;
    // L'argument de rang `i`, vide s'il manque.
    let argument = |i: usize| suite.get(i).map_or("", String::as_str);
    // Un numéro illisible ne désigne aucun ticket.
    let numero = || {
        argument(0)
            .parse::<u64>()
            .map_err(|_| Erreur::refus(format!("ticket #{} introuvable", argument(0))))
    };
    match composer(commande).as_str() {
        "liste" => liste(&tickets::lire(&memoire)?),
        "ajouter" => {
            let saisie = Saisie {
                texte: Some(argument(0).to_string()),
                ..Saisie::default()
            };
            let id = tickets::modifier(&memoire, |k| k.creer(&saisie, memoire.projet()))?;
            println!("TICKET: #{id} · demande · à-trier");
        }
        "soumettre" => soumettre(&memoire, suite)?,
        "prochain" => prochain(&tickets::lire(&memoire)?),
        "prendre" => {
            let id = numero()?;
            let session = Some(argument(1)).filter(|s| !s.is_empty());
            let kabiri = std::env::current_exe()
                .map_err(|e| Erreur::Panne(format!("Impossible de trouver kabiri : {e}")))?;
            let (kanban, suivi) =
                tickets::prendre(&memoire, &locale, &scripts()?, &kabiri, id, session)?;
            decrire(&kanban, kanban.trouver(id)?, "en cours");
            print!("{suivi}");
        }
        "rapport" => rapport(&memoire, argument(0))?,
        "fait" => {
            let id = numero()?;
            // Pendant une fusion, le travail est déjà fait : la session dit seulement qu'elle a
            // fini.
            if let Some(copie) = copie::du_ticket(memoire.projet(), id)
                && fusion::noter_resolu(&copie, id)?
            {
                println!("TICKET: #{id} · résolu");
            } else {
                tickets::faire(&memoire, &locale, id)?;
                println!("TICKET: #{id} · fait");
            }
        }
        "bloqué" | "bloque" => {
            let cause = argument(1);
            if cause.is_empty() {
                return Err(Erreur::refus("usage : kanban.sh bloqué <n> \"<cause>\""));
            }
            let id = numero()?;
            tickets::bloquer(&memoire, &locale, id, cause)?;
            println!("TICKET: #{id} · à-trier · bloqué : {cause}");
        }
        _ => return Err(Erreur::refus(USAGE)),
    }
    Ok(())
}

fn scripts() -> Result<PathBuf, Erreur> {
    Ok(factory::preparer().map_err(Erreur::Panne)?.join("scripts"))
}

fn perimetre_en_clair(ticket: &Ticket) -> String {
    match ticket.perimetre.as_deref().unwrap_or_default() {
        "tout" => "tout le projet".to_string(),
        "non-livré" => "ce qui n'est pas livré".to_string(),
        version => format!("depuis la {version}"),
    }
}

/// Le nom d'un ticket sur une ligne, coupé à `longueur` caractères.
pub(crate) fn nom(ticket: &Ticket, longueur: usize) -> String {
    let nom = match ticket.genre {
        Genre::Livraison => {
            let mots = ["Livraison".to_string()];
            mots.into_iter()
                .chain(arguments_de_livraison(ticket))
                .collect::<Vec<_>>()
                .join(" ")
        }
        Genre::Revue => format!("Revue : {}", perimetre_en_clair(ticket)),
        Genre::Audit => format!("Audit de sécurité : {}", perimetre_en_clair(ticket)),
        Genre::Demande => ticket.titre.clone().unwrap_or_else(|| ticket.texte.clone()),
    };
    en_une_ligne(&nom).chars().take(longueur).collect()
}

fn liste(kanban: &Kanban) {
    let colonnes = [
        (Statut::EnCours, "DÉVELOPPEMENT"),
        (Statut::Analyse, "ANALYSE"),
        (Statut::Pret, "PRÊT"),
        (Statut::ATrier, "À TRIER"),
    ];
    for (statut, titre) in colonnes {
        for ticket in kanban.tickets.iter().filter(|t| t.statut == statut) {
            let cause = ticket.cause.as_ref();
            let cause = cause.map_or(String::new(), |c| format!(" · bloqué : {c}"));
            println!("{titre}: #{} {}{cause}", ticket.id, nom(ticket, 160));
        }
    }
    let faits = kanban.tickets.iter().filter(|t| t.statut == Statut::Fait);
    println!("FAITS: {}", faits.count());
}

/// Les arguments d'une livraison, ou le périmètre d'un rapport à rendre.
fn annoncer_cible(ticket: &Ticket) {
    if ticket.genre == Genre::Livraison {
        let arguments = arguments_de_livraison(ticket).join(" ");
        let arguments = if arguments.is_empty() {
            "aucun"
        } else {
            &arguments
        };
        println!("ARGUMENTS: {arguments}");
    } else if ticket.genre.rend_un_rapport() {
        println!("PÉRIMÈTRE: {}", perimetre_en_clair(ticket));
    }
}

fn decrire(kanban: &Kanban, ticket: &Ticket, etat: &str) {
    println!("TICKET: #{} · {} · {etat}", ticket.id, ticket.genre.nom());
    annoncer_cible(ticket);
    match ticket.genre {
        Genre::Livraison => {
            for manquant in kanban.manquants(ticket) {
                let raison = match (&manquant.cause, &manquant.constat) {
                    (Some(cause), _) => format!("est bloqué ({cause})"),
                    (None, constat) => format!(
                        "corrige un constat à régler avant de livrer ({})",
                        constat.as_ref().map_or("", |c| &c.id)
                    ),
                };
                println!(
                    "À CONFIRMER: #{} {raison} et ne partira pas : {}",
                    manquant.id,
                    nom(manquant, 120)
                );
            }
        }
        Genre::Demande => {
            if let Some(titre) = &ticket.titre {
                println!("TITRE: {titre}");
            }
            println!("DEMANDE: {}", ticket.texte);
        }
        Genre::Revue | Genre::Audit => {}
    }
}

/// Le ticket de la session de ticket qui lance la commande.
fn ticket_de_la_session() -> Option<u64> {
    std::env::var(SESSION_DE_TICKET).ok()?.parse().ok()
}

/// Le ticket à prendre : celui de la session s'il est en cours, sinon le premier en cours, sinon
/// le premier de « Prêt ».
fn suivant(kanban: &Kanban, de_la_session: Option<u64>) -> Option<&Ticket> {
    let en_cours = |id| {
        let ticket = kanban.trouver(id).ok();
        ticket.filter(|t| t.statut == Statut::EnCours)
    };
    de_la_session
        .and_then(en_cours)
        .or_else(|| kanban.premier(Statut::EnCours))
        .or_else(|| kanban.premier(Statut::Pret))
}

/// Le ticket en cours, à reprendre, sinon le premier de « Prêt ».
fn prochain(kanban: &Kanban) {
    let ticket = suivant(kanban, ticket_de_la_session());
    match ticket {
        Some(t) if t.statut == Statut::EnCours => decrire(kanban, t, "en cours, à reprendre"),
        Some(t) => decrire(kanban, t, t.statut.nom()),
        None => println!("TICKET: aucun"),
    }
    let reste = kanban
        .tickets
        .iter()
        .filter(|t| t.statut == Statut::Pret && Some(t.id) != ticket.map(|pris| pris.id));
    println!("RESTE: {} dans « Prêt »", reste.count());
}

/// Le rapport tout juste écrit par un ticket ou une commande lancée à la main.
fn rapport(memoire: &Memoire, chemin: &str) -> Result<(), Erreur> {
    let chemin = composer(chemin);
    let dossier = format!("{}/{}/", memoire::DOSSIER, rapports::DOSSIER);
    let fichier = chemin.rsplit_once(&dossier).map_or(&*chemin, |(_, f)| f);
    let projet = memoire.projet();
    let rapport = rapports::rapport(projet, fichier)
        .ok_or_else(|| Erreur::refus(format!("rapport introuvable : {dossier}{fichier}")))?;
    let Some(analyse) = &rapport.analyse else {
        return Err(Erreur::refus(format!(
            "{dossier}{fichier} n'a pas la forme attendue : verdict ou constats absents"
        )));
    };
    rapports::publier(memoire)?;
    let session = ticket_de_la_session();
    let (corrections, livraisons) = tickets::modifier(memoire, |kanban| {
        let ticket = kanban.tickets.iter_mut().find(|t| Some(t.id) == session);
        if let Some(ticket) = ticket.filter(|t| t.genre.rend_un_rapport()) {
            ticket.rapport = Some(rapport.fichier.clone());
        }
        kanban.recevoir(&rapport, projet)
    })?;
    println!("RAPPORT: {fichier} · {}", analyse.verdict);
    if !corrections.is_empty() {
        println!("À CORRIGER: {} dans « À trier »", numeros(&corrections));
    }
    let apres = if corrections.is_empty() {
        String::new()
    } else {
        format!(", après {}", numeros(&corrections))
    };
    for id in livraisons {
        println!("LIVRAISON REPORTÉE: #{id} remise dans « À trier »{apres}");
    }
    Ok(())
}

/// Un nouveau ticket à la fin d'une colonne ; la demande arrive sur l'entrée standard,
/// jamais interprétée.
fn soumettre(memoire: &Memoire, arguments: &[String]) -> Result<(), Erreur> {
    if std::env::var_os(SESSION_DE_TICKET).is_some_and(|v| !v.is_empty()) {
        return Err(Erreur::refus(
            "réservé à l'humain : une session de ticket ne peut pas le faire",
        ));
    }
    let (genre, suite) = arguments
        .split_first()
        .ok_or_else(|| Erreur::refus(USAGE_SOUMETTRE))?;
    let genre = composer(genre);
    let mut saisie = Saisie {
        statut: Some(Statut::Pret.nom().to_string()),
        ..Saisie::default()
    };
    match genre.as_str() {
        "revue" | "audit" => {
            if suite.len() > 1 {
                return Err(Erreur::refus(
                    "périmètre attendu : tout, non-livré, ou une version vX.Y.Z",
                ));
            }
            saisie.perimetre = suite.first().cloned();
            saisie.genre = Some(genre);
        }
        "livraison" => {
            let versions: Vec<&String> = suite.iter().filter(|a| *a != "local").collect();
            if versions.len() > 1 {
                return Err(Erreur::refus(
                    "arguments attendus : [patch | minor | major | vX.Y.Z] [local]",
                ));
            }
            saisie.version = versions.first().map(|v| v.to_string());
            saisie.local = Some(versions.len() < suite.len());
            saisie.genre = Some(genre);
        }
        "prêt" | "à-trier" => {
            let mut entree = String::new();
            std::io::stdin().read_to_string(&mut entree)?;
            if suite.first().is_some_and(|a| a == "titre") {
                let (titre, texte) = entree.split_once('\n').ok_or_else(|| {
                    Erreur::refus("titre attendu sur la première ligne, la demande ensuite")
                })?;
                saisie.titre = Some(titre.to_string());
                saisie.texte = Some(texte.to_string());
            } else {
                saisie.titre = Some(String::new());
                saisie.texte = Some(entree);
            }
            saisie.statut = Some(genre);
        }
        _ => return Err(Erreur::refus(USAGE_SOUMETTRE)),
    }
    let (ticket, place) = tickets::modifier(memoire, |kanban| {
        let id = kanban.creer(&saisie, memoire.projet())?;
        let ticket = kanban.trouver(id)?.clone();
        let colonne = kanban.tickets.iter().filter(|t| t.statut == ticket.statut);
        let place = colonne.count();
        Ok((ticket, place))
    })?;
    println!(
        "TICKET: #{} · {} · {}",
        ticket.id,
        ticket.genre.nom(),
        ticket.statut.nom()
    );
    if ticket.genre == Genre::Demande {
        let titre = ticket.titre.as_deref();
        let titre = titre.unwrap_or("en préparation, il s'affichera sur la page");
        println!("TITRE: {titre}");
    } else {
        annoncer_cible(&ticket);
    }
    let colonne = if ticket.statut == Statut::Pret {
        "Prêt"
    } else {
        "À trier"
    };
    println!("PLACE: {place} dans « {colonne} »");
    // Kabiri traite « Prêt » tant qu'il tient le verrou du projet.
    let traitement = if projet::tourne(memoire)? {
        "en cours"
    } else {
        "arrêté"
    };
    println!("TRAITEMENT: {traitement}");
    Ok(())
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[test]
    fn REQ097_AC1_prochain_rend_d_abord_le_ticket_de_la_session() {
        let mut kanban = Kanban::default();
        let saisie = Saisie {
            texte: Some("trier".to_string()),
            ..Saisie::default()
        };
        for _ in 0..3 {
            let id = kanban
                .creer(&saisie, std::path::Path::new("."))
                .expect("ticket");
            kanban.trouver_mut(id).expect("ticket").statut = Statut::EnCours;
        }
        kanban.trouver_mut(3).expect("ticket").statut = Statut::Fait;
        let rendu = |session| suivant(&kanban, session).map(|t| t.id);
        assert_eq!(rendu(Some(2)), Some(2));
        // Hors d'une session de ticket, ou son ticket plus en cours : comme avant.
        assert_eq!(rendu(None), Some(1));
        assert_eq!(rendu(Some(3)), Some(1));
        assert_eq!(rendu(Some(9)), Some(1));
    }
}
