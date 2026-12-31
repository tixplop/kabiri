//! Kabiri.

pub mod acces;
mod activites;
pub mod analyse;
mod budget;
pub mod claude;
pub mod cli;
pub mod commandes;
pub mod connus;
pub mod copie;
pub mod discussion;
pub mod factory;
pub mod fusion;
pub mod import;
mod journal;
mod mcp;
pub mod memoire;
mod modeles;
pub mod numeros;
mod prise_en_charge;
pub mod projet;
pub mod proposition;
pub mod questions;
pub mod rapports;
mod reglages;
pub mod relais;
pub mod retour;
pub mod serveur;
pub mod suivi;
pub mod tickets;
mod traitement;
pub mod veille;

/// Ligne affichée par `kabiri --version`, tirée du manifeste.
pub const VERSION: &str = concat!("kabiri ", env!("CARGO_PKG_VERSION"));

/// Un dossier vide sous `.test-data/`, propre au cas de test `nom`.
#[cfg(test)]
pub(crate) fn dossier_de_test(nom: &str) -> std::path::PathBuf {
    let dossier = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(".test-data")
        .join(format!("{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dossier);
    std::fs::create_dir_all(&dossier).expect("dossier du cas");
    dossier
}

/// La mémoire d'un tel dossier.
#[cfg(test)]
pub(crate) fn memoire_de_test(nom: &str) -> memoire::Memoire {
    memoire::Memoire::ouvrir(&dossier_de_test(nom)).expect("mémoire")
}
