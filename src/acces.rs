//! Le mot de passe du projet (`.kabiri/acces`) : fixé, il ouvre l'accès au réseau.

use argon2::{Argon2, PasswordHasher};

use crate::memoire::Memoire;

/// Deux lignes : l'empreinte du mot de passe, puis le jeton des appareils connectés.
const ACCES: &str = "acces";
const LONGUEUR_MIN: usize = 8;

/// Vrai si un mot de passe est fixé : Kabiri écoute alors le réseau.
pub fn ouvert(memoire: &Memoire) -> bool {
    memoire.chemin(ACCES).exists()
}

/// Le réglage enregistré, qui change à chaque nouveau mot de passe ; `None` s'il n'y en a pas.
pub fn reglage(memoire: &Memoire) -> Option<String> {
    memoire.lire(ACCES).ok().flatten()
}

/// Demande le mot de passe dans le terminal, sans l'afficher ; une saisie vide est permise.
pub fn saisir() -> Result<String, String> {
    let saisie = rpassword::prompt_password("Nouveau mot de passe (vide pour le retirer) : ")
        .map_err(|e| format!("Impossible de demander le mot de passe : {e}"))?;
    if !saisie.is_empty() && saisie.chars().count() < LONGUEUR_MIN {
        return Err(format!(
            "Mot de passe trop court : {LONGUEUR_MIN} caractères au moins. Rien n'a changé."
        ));
    }
    Ok(saisie)
}

/// Enregistre le mot de passe, ou le retire s'il est vide ; rend la confirmation à afficher.
pub fn appliquer(memoire: &Memoire, mot_de_passe: &str) -> Result<&'static str, String> {
    let erreur = |e: &dyn std::fmt::Display| format!("Impossible de changer le mot de passe : {e}");
    if mot_de_passe.is_empty() {
        memoire.supprimer(ACCES).map_err(|e| erreur(&e))?;
        return Ok("Mot de passe retiré. La page ne s'ouvre plus que sur ce poste.");
    }
    let empreinte = Argon2::default()
        .hash_password(mot_de_passe.as_bytes())
        .map_err(|e| erreur(&e))?;
    let mut jeton = [0; 32];
    getrandom::fill(&mut jeton).map_err(|e| erreur(&e))?;
    let jeton: String = jeton.iter().map(|octet| format!("{octet:02x}")).collect();
    memoire
        .ecrire(ACCES, &format!("{empreinte}\n{jeton}\n"), 0o600)
        .map_err(|e| erreur(&e))?;
    Ok("Mot de passe enregistré. Les appareils connectés devront le saisir.")
}
