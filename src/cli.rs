//! Arguments de la commande `kabiri`.

use std::ffi::OsString;

const USAGE: &str = "Usage : kabiri [--port <port> | --version]";

#[derive(Debug, PartialEq)]
pub enum Demande {
    Version,
    Lancer { port: Option<u16> },
}

/// Lit les arguments, sans le nom du programme ; l'erreur est le message à afficher.
pub fn lire(arguments: impl Iterator<Item = OsString>) -> Result<Demande, String> {
    let arguments: Vec<OsString> = arguments.collect();
    match arguments.as_slice() {
        [] => Ok(Demande::Lancer { port: None }),
        [option] if option == "--version" => Ok(Demande::Version),
        [option, valeur] if option == "--port" => Ok(Demande::Lancer {
            port: Some(port(&valeur.to_string_lossy())?),
        }),
        _ => Err(USAGE.to_string()),
    }
}

/// Un numéro de port, de 1 à 65535.
pub fn port(valeur: &str) -> Result<u16, String> {
    valeur
        .parse()
        .ok()
        .filter(|&port| port > 0)
        .ok_or_else(|| format!("Port invalide : « {valeur} ». Choisis un nombre entre 1 et 65535."))
}
