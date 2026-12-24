//! Certificat https du projet : créé au premier lancement, puis réutilisé.

use aws_lc_rs::digest::{SHA256, digest};
use axum_server::tls_rustls::RustlsConfig;
use rcgen::{CertifiedKey, generate_simple_self_signed};
use rustls_pki_types::CertificateDer;
use rustls_pki_types::pem::PemObject;

use crate::memoire::Memoire;

const CERTIFICAT: &str = "certificat.pem";
const CLE: &str = "cle.pem";

/// La configuration du serveur et l'empreinte SHA-256 du certificat qu'il présente.
pub async fn configuration(memoire: &Memoire) -> Result<(RustlsConfig, String), String> {
    preparer(memoire).map_err(|e| format!("Impossible de préparer le certificat https : {e}"))?;
    charger(memoire).await.map_err(|e| {
        format!(
            "Certificat https illisible : {e}. Supprime .kabiri/certificat.pem et \
             .kabiri/cle.pem, puis relance kabiri."
        )
    })
}

/// Lit chaque fichier une seule fois : l'empreinte est celle des octets donnés au serveur.
async fn charger(memoire: &Memoire) -> Result<(RustlsConfig, String), Box<dyn std::error::Error>> {
    let certificat = std::fs::read(memoire.chemin(CERTIFICAT))?;
    let cle = std::fs::read(memoire.chemin(CLE))?;
    // Le premier certificat du fichier : celui que le serveur présente comme le sien.
    let empreinte = empreinte(&CertificateDer::from_pem_slice(&certificat)?);
    let configuration = RustlsConfig::from_pem(certificat, cle).await?;
    Ok((configuration, empreinte))
}

/// Le SHA-256 du certificat au format DER, écrit comme le fait `openssl x509 -fingerprint`.
fn empreinte(certificat: &[u8]) -> String {
    let octets: Vec<String> = digest(&SHA256, certificat)
        .as_ref()
        .iter()
        .map(|octet| format!("{octet:02X}"))
        .collect();
    octets.join(":")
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
