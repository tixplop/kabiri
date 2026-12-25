//! Kabiri.

pub mod acces;
mod activites;
mod budget;
pub mod claude;
pub mod cli;
pub mod commandes;
pub mod connus;
pub mod factory;
pub mod import;
pub mod memoire;
pub mod projet;
pub mod questions;
pub mod rapports;
pub mod relais;
pub mod serveur;
pub mod suivi;
pub mod tickets;
mod traitement;

/// Ligne affichée par `kabiri --version`, tirée du manifeste.
pub const VERSION: &str = concat!("kabiri ", env!("CARGO_PKG_VERSION"));
