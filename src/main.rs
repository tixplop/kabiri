use std::process::ExitCode;

use kabiri::cli::{self, Demande};
use kabiri::memoire::Memoire;
use kabiri::projet::{self, Instance};
use kabiri::serveur::{self, tls};
use kabiri::{claude, factory};

/// Premier port essayé quand le projet n'en retient pas.
const PREMIER_PORT: u16 = 8443;
/// Réservée aux tests : remplace le premier port essayé.
const REGLAGE_PREMIER_PORT: &str = "KABIRI_PREMIER_PORT";

#[tokio::main]
async fn main() -> ExitCode {
    let demande = match cli::lire(std::env::args_os().skip(1)) {
        Ok(demande) => demande,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let Demande::Lancer { port, mode } = demande else {
        println!("{}", kabiri::VERSION);
        return ExitCode::SUCCESS;
    };
    match lancer(port, mode).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// Sert la page du projet du dossier courant, sauf si une instance le fait déjà.
async fn lancer(port_demande: Option<u16>, mode_demande: Option<&str>) -> Result<(), String> {
    claude::verifier()?;
    let dossier =
        std::env::current_dir().map_err(|e| format!("Impossible de lire ce dossier : {e}"))?;
    projet::verifier_dossier(&dossier)?;
    factory::installer(&factory::cache(
        std::env::var_os("XDG_CACHE_HOME"),
        std::env::var_os("HOME"),
    )?)?;
    let memoire =
        Memoire::ouvrir(&dossier).map_err(|e| format!("Impossible de préparer .kabiri/ : {e}"))?;
    let mut verrou = match projet::prendre_instance(&memoire)? {
        Instance::Seule(verrou) => verrou,
        Instance::DejaLancee(port) => {
            println!("Kabiri tourne déjà : https://localhost:{port}");
            if port_demande.is_some() || mode_demande.is_some() {
                println!("Pour changer de port ou de mode, arrête-le d'abord (Ctrl+C).");
            }
            return Ok(());
        }
    };
    let tls = tls::configuration(&memoire).await?;

    let retenu = projet::port_retenu(&memoire)?;
    let voulu = port_demande.or(retenu);
    let premier = match voulu {
        Some(port) => port,
        None => premier_port()?,
    };
    let (port, ecoutes) = serveur::ouvrir(premier)?;
    // Un port voulu mais pris reste retenu : il servira quand il sera libre.
    let a_retenir = voulu.unwrap_or(port);
    if retenu != Some(a_retenir) {
        projet::retenir_port(&memoire, a_retenir)?;
    }
    projet::annoncer_port(&mut verrou, port)?;

    if let Some(voulu) = voulu.filter(|&voulu| voulu != port) {
        println!("Le port {voulu} est pris : page sur {port} pour cette fois.");
    }
    println!("Kabiri tourne : https://localhost:{port}");
    println!("Ctrl+C pour l'arrêter.");
    serveur::servir(ecoutes, tls)
        .await
        .map_err(|e| format!("Le serveur s'est arrêté : {e}"))
}

fn premier_port() -> Result<u16, String> {
    match std::env::var(REGLAGE_PREMIER_PORT) {
        Ok(valeur) => cli::port(&valeur),
        Err(_) => Ok(PREMIER_PORT),
    }
}
