//! Certificat https du projet : créé au premier lancement, puis réutilisé.

use axum_server::tls_rustls::RustlsConfig;
use rcgen::{CertifiedKey, generate_simple_self_signed};

use crate::memoire::Memoire;

const CERTIFICAT: &str = "certificat.pem";
const CLE: &str = "cle.pem";

pub async fn configuration(memoire: &Memoire) -> Result<RustlsConfig, String> {
    preparer(memoire).map_err(|e| format!("Impossible de préparer le certificat https : {e}"))?;
    RustlsConfig::from_pem_file(memoire.chemin(CERTIFICAT), memoire.chemin(CLE))
        .await
        .map_err(|e| {
            format!(
                "Certificat https illisible : {e}. Supprime .kabiri/certificat.pem et \
                 .kabiri/cle.pem, puis relance kabiri."
            )
        })
}

/// Retire la clé puis le certificat : ils seront recréés. En cas d'échec, dit lequel reste.
pub(crate) fn retirer(memoire: &Memoire) -> Result<(), String> {
    for nom in [CLE, CERTIFICAT] {
        memoire
            .supprimer(nom)
            .map_err(|e| format!("{nom} ne se retire pas ({e})"))?;
    }
    Ok(())
}

/// Crée le certificat et sa clé s'il en manque un ; la clé reste réservée à l'utilisateur.
fn preparer(memoire: &Memoire) -> Result<(), Box<dyn std::error::Error>> {
    if memoire.chemin(CERTIFICAT).try_exists()? && memoire.chemin(CLE).try_exists()? {
        memoire.proteger(CLE, 0o600)?;
        return Ok(());
    }
    let noms = ["localhost", "127.0.0.1", "::1"].map(String::from);
    let CertifiedKey { cert, signing_key } = generate_simple_self_signed(noms)?;
    memoire.ecrire(CLE, &signing_key.serialize_pem(), 0o600)?;
    memoire.ecrire(CERTIFICAT, &cert.pem(), 0o644)?;
    Ok(())
}
