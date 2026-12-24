//! Le programme Claude Code du poste.

use std::io;
use std::process::{Command, Stdio};

/// Vérifie que `claude` est installé et connecté ; l'erreur est le message à afficher.
pub fn verifier() -> Result<(), String> {
    // La réponse contient le compte de l'utilisateur : seul le code de sortie sert.
    let statut = Command::new("claude")
        .args(["auth", "status"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match statut {
        Ok(statut) if statut.success() => Ok(()),
        Ok(_) => Err(
            "Claude Code n'est pas connecté. Lance claude, connecte-toi, puis relance kabiri."
                .to_string(),
        ),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            Err("Claude Code est introuvable. Installe-le, puis relance kabiri.".to_string())
        }
        Err(e) => Err(format!("Impossible de lancer claude : {e}")),
    }
}
