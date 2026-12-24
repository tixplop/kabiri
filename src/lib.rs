//! Kabiri.

pub mod acces;
pub mod claude;
pub mod cli;
pub mod commandes;
pub mod factory;
pub mod memoire;
pub mod projet;
pub mod rapports;
pub mod serveur;
pub mod tickets;

/// Ligne affichée par `kabiri --version`, tirée du manifeste.
pub const VERSION: &str = concat!("kabiri ", env!("CARGO_PKG_VERSION"));
