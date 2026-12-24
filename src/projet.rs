//! Ce que Kabiri retient d'un projet : son port, et l'instance qui tourne.

use std::fs::File;
use std::io::{self, Write};
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::cli;
use crate::memoire::Memoire;

const PORT: &str = "port";
/// Verrou de l'instance qui tourne ; il contient le port qu'elle sert.
const INSTANCE: &str = "instance";

pub fn port_retenu(memoire: &Memoire) -> Result<Option<u16>, String> {
    let texte = memoire
        .lire(PORT)
        .map_err(|e| format!("Impossible de lire .kabiri/port : {e}"))?;
    texte
        .map(|texte| {
            cli::port(texte.trim()).map_err(|_| {
                "Le fichier .kabiri/port est illisible : corrige-le ou supprime-le.".to_string()
            })
        })
        .transpose()
}

pub fn retenir_port(memoire: &Memoire, port: u16) -> Result<(), String> {
    memoire
        .ecrire(PORT, &format!("{port}\n"), 0o644)
        .map_err(|e| format!("Impossible d'écrire .kabiri/port : {e}"))
}

pub enum Instance {
    /// Ce processus est la seule instance, tant que le fichier reste ouvert.
    Seule(File),
    /// Une autre instance sert déjà ce projet, sur ce port.
    DejaLancee(u16),
}

pub fn prendre_instance(memoire: &Memoire) -> Result<Instance, String> {
    let erreur = |e: io::Error| format!("Impossible de verrouiller .kabiri/instance : {e}");
    if let Some(verrou) = memoire.verrouiller(INSTANCE).map_err(erreur)? {
        // Le port d'un lancement précédent ne doit pas passer pour le nôtre.
        verrou.set_len(0).map_err(erreur)?;
        return Ok(Instance::Seule(verrou));
    }
    // L'autre instance n'écrit son port qu'une fois ouvert : lui en laisser le temps.
    let limite = Instant::now() + Duration::from_secs(5);
    loop {
        let texte = memoire.lire(INSTANCE).map_err(erreur)?.unwrap_or_default();
        if let Some(Ok(port)) = texte.strip_suffix('\n').map(cli::port) {
            return Ok(Instance::DejaLancee(port));
        }
        if Instant::now() > limite {
            return Err(
                "Kabiri tourne déjà pour ce projet, mais n'a pas donné son adresse.".to_string(),
            );
        }
        sleep(Duration::from_millis(20));
    }
}

/// Écrit dans le verrou le port servi, pour les lancements suivants.
pub fn annoncer_port(verrou: &mut File, port: u16) -> Result<(), String> {
    writeln!(verrou, "{port}").map_err(|e| format!("Impossible d'écrire .kabiri/instance : {e}"))
}
