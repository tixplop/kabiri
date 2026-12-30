use std::net::IpAddr;
use std::process::{Command, ExitCode};
use std::sync::Arc;

use kabiri::claude::Claude;
use kabiri::cli::{self, Demande};
use kabiri::connus::{self, Accueil, Inscription};
use kabiri::memoire::Memoire;
use kabiri::projet::{self, Instance};
use kabiri::serveur::{self, tls};
use kabiri::tickets::{self, Erreur};
use kabiri::{acces, claude, commandes, factory, numeros, relais, suivi};

/// Premier port essayé quand le projet n'en retient pas.
const PREMIER_PORT: u16 = 8443;
/// Réservée aux tests : remplace le premier port essayé.
const REGLAGE_PREMIER_PORT: &str = "KABIRI_PREMIER_PORT";
/// Le script d'installation, qui fait aussi la mise à jour.
const INSTALLATION: &str = include_str!("../installer-kabiri.sh");

#[tokio::main]
async fn main() -> ExitCode {
    let demande = match cli::lire(std::env::args_os().skip(1)) {
        Ok(demande) => demande,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let (port, mode, saisie) = match demande {
        Demande::Version => {
            println!("{}", kabiri::VERSION);
            return ExitCode::SUCCESS;
        }
        Demande::MiseAJour => return terminer(mettre_a_jour()),
        Demande::Kanban(arguments) => return interne(commandes::executer(&arguments)),
        Demande::Mcp(arguments) => return interne(relais::executer(&arguments)),
        Demande::Suivi(arguments) => return interne(suivi::executer(&arguments)),
        Demande::Numeros(arguments) => return interne(numeros::executer(&arguments)),
        Demande::MotDePasse => (None, None, true),
        Demande::Lancer { port, mode } => (port, mode, false),
    };
    terminer(lancer(port, mode, saisie).await)
}

/// La fin d'une commande de l'utilisateur.
fn terminer(resultat: Result<(), String>) -> ExitCode {
    match resultat {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// Remplace le programme lancé par la dernière version publiée ; le script dit ce qu'il fait.
fn mettre_a_jour() -> Result<(), String> {
    // Lu avant le lancement : ensuite, le fichier du programme lancé n'est plus là.
    let programme =
        std::env::current_exe().map_err(|e| format!("Impossible de trouver kabiri : {e}"))?;
    let dossier = programme
        .parent()
        .ok_or("Impossible de trouver le dossier de kabiri.")?;
    let etat = Command::new("sh")
        .args(["-c", INSTALLATION])
        .env("KABIRI_DOSSIER", dossier)
        // Toujours la dernière version, même si l'environnement en fixe une.
        .env_remove("KABIRI_VERSION")
        .status()
        .map_err(|e| format!("Impossible de lancer « sh » : {e}"))?;
    if !etat.success() {
        return Err("La mise à jour a échoué.".to_string());
    }
    println!("Si Kabiri tourne déjà, arrête-le (Ctrl+C) puis relance-le.");
    Ok(())
}

/// La fin d'une commande interne.
fn interne(resultat: Result<(), Erreur>) -> ExitCode {
    match resultat {
        Ok(()) => ExitCode::SUCCESS,
        Err(erreur) => {
            eprintln!("ERREUR: {erreur}");
            ExitCode::from(2)
        }
    }
}

/// Sert la page du projet du dossier courant, sauf si une instance le fait déjà ;
/// avec `saisie`, fixe d'abord le mot de passe.
async fn lancer(
    port_demande: Option<u16>,
    mode_demande: Option<&'static str>,
    saisie: bool,
) -> Result<(), String> {
    claude::verifier()?;
    let dossier =
        std::env::current_dir().map_err(|e| format!("Impossible de lire ce dossier : {e}"))?;
    projet::verifier_dossier(&dossier)?;
    let factory = factory::preparer()?;
    let inscription = Inscription::de(&dossier)?;
    let accueil = inscription.accueil()?;
    // Demandés avant de toucher au projet : un refus n'y change rien.
    if accueil == Accueil::Inconnu {
        connus::demander_accord()?;
    }
    let mot_de_passe = saisie.then(acces::saisir).transpose()?;
    // Avant la création de `.kabiri/` : un lancement simultané ne demande alors rien.
    if accueil == Accueil::Nouveau {
        inscription.ajouter().map_err(retenir_impossible)?;
    }
    let memoire =
        Memoire::ouvrir(&dossier).map_err(|e| format!("Impossible de préparer .kabiri/ : {e}"))?;
    let instance = projet::prendre_instance(&memoire)?;
    // Une instance qui tourne se sert de ce qui serait retiré : le nettoyage attend son arrêt.
    // Seule, l'instance nettoie ou pose la marque avant d'ouvrir le port.
    if matches!(instance, Instance::Seule(_)) {
        if accueil == Accueil::Inconnu {
            inscription.preparer(&memoire)?;
        } else {
            inscription.marquer(&memoire).map_err(retenir_impossible)?;
        }
    }
    // Après le nettoyage, qui l'effacerait.
    if let Some(mot_de_passe) = &mot_de_passe {
        println!("{}", acces::appliquer(&memoire, mot_de_passe)?);
    }
    let mut verrou = match instance {
        Instance::Seule(verrou) => verrou,
        // L'instance qui tourne relit le mot de passe d'elle-même. Fixé, son adresse ne change
        // pas ; retiré, elle demande le jeton.
        Instance::DejaLancee(_) if mot_de_passe.as_ref().is_some_and(|m| !m.is_empty()) => {
            return Ok(());
        }
        Instance::DejaLancee(port) => {
            println!("Kabiri tourne déjà : {}", acces::adresse(&memoire, port)?);
            if port_demande.is_some() || mode_demande.is_some() {
                println!("Pour changer de port ou de mode, arrête-le d'abord (Ctrl+C).");
            }
            return Ok(());
        }
    };
    // Avant l'annonce du port : un second lancement le trouve toujours.
    acces::tirer_jeton(&memoire)?;
    let (tls, empreinte) = tls::configuration(&memoire).await?;

    let retenu = projet::port_retenu(&memoire)?;
    let voulu = port_demande.or(retenu);
    let premier = match voulu {
        Some(port) => port,
        None => premier_port()?,
    };
    let reseau = acces::ouvert(&memoire);
    let (port, ecoutes) = serveur::ouvrir(premier, reseau)?;
    // Un port voulu mais pris reste retenu : il servira quand il sera libre.
    let a_retenir = voulu.unwrap_or(port);
    if retenu != Some(a_retenir) {
        projet::retenir_port(&memoire, a_retenir)?;
    }
    projet::annoncer_port(&mut verrou, port)?;

    if let Some(voulu) = voulu.filter(|&voulu| voulu != port) {
        println!("Le port {voulu} est pris : page sur {port} pour cette fois.");
    }
    let kabiri =
        std::env::current_exe().map_err(|e| format!("Impossible de trouver kabiri : {e}"))?;
    let memoire = Arc::new(memoire);
    let claude = Claude::new(
        "claude".into(),
        kabiri,
        factory,
        memoire.clone(),
        mode_demande,
    );
    // Restées en vie après un arrêt brutal : sessions et commande, arrêtées avant qu'une autre
    // démarre.
    claude::arreter_la_session_restee(&memoire).await;
    // Celles d'un Kabiri précédent, avant que l'annonce n'en laisse poser d'autres.
    serveur::oublier_les_questions(&memoire);
    // Aucune analyse ne tourne encore : la page ne doit pas en dire une « en cours ».
    if let Err(e) = tickets::interrompre_les_analyses(&memoire) {
        eprintln!("Impossible de signaler l'analyse interrompue : {e}");
    }
    // Avant l'annonce : un arrêt demandé dès qu'elle paraît est entendu.
    let arret = serveur::demande_d_arret()
        .map_err(|e| format!("Impossible d'écouter les demandes d'arrêt : {e}"))?;
    let lignes = lignes_du_demarrage(
        &acces::adresse(&memoire, port)?,
        port,
        serveur::adresse_du_poste().filter(|_| reseau),
        reseau.then_some(empreinte.as_str()),
    );
    for ligne in lignes {
        println!("{ligne}");
    }
    serveur::servir(memoire, Arc::new(claude), arret, port, reseau, ecoutes, tls)
        .await
        .map_err(|e| format!("Le serveur s'est arrêté : {e}"))
}

fn retenir_impossible(cause: String) -> String {
    format!("Impossible de retenir ce projet : {cause}.")
}

/// Les lignes du démarrage. `poste` et `empreinte` ne sont donnés que si le réseau est ouvert ;
/// l'empreinte s'affiche même quand l'adresse du poste est introuvable.
fn lignes_du_demarrage(
    adresse: &str,
    port: u16,
    poste: Option<IpAddr>,
    empreinte: Option<&str>,
) -> Vec<String> {
    let mut lignes = vec![format!("Kabiri tourne : {adresse}")];
    if let Some(poste) = poste {
        lignes.push(format!("Depuis un autre appareil : https://{poste}:{port}"));
    }
    if let Some(empreinte) = empreinte {
        lignes.push(
            "Avant d'accepter le certificat, compare son empreinte SHA-256 à celle-ci :".into(),
        );
        lignes.push(empreinte.into());
    }
    lignes.push("Ctrl+C pour l'arrêter.".into());
    lignes
}

fn premier_port() -> Result<u16, String> {
    match std::env::var(REGLAGE_PREMIER_PORT) {
        Ok(valeur) => cli::port(&valeur),
        Err(_) => Ok(PREMIER_PORT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(non_snake_case)]
    fn REQ029_AC6_adresse_du_poste_introuvable_seule_sa_ligne_manque() {
        assert_eq!(
            lignes_du_demarrage("https://localhost:8443", 8443, None, Some("AB:CD")),
            [
                "Kabiri tourne : https://localhost:8443",
                "Avant d'accepter le certificat, compare son empreinte SHA-256 à celle-ci :",
                "AB:CD",
                "Ctrl+C pour l'arrêter.",
            ]
        );
    }
}
