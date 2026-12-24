//! L'accès à la page : le mot de passe du projet (`.kabiri/acces`), qui ouvre l'accès au réseau,
//! et le jeton (`.kabiri/jeton`) de l'adresse sans mot de passe.

use std::io;
use std::time::{Duration, Instant};

use argon2::{Argon2, PasswordHasher, PasswordVerifier};

use crate::memoire::{self, Memoire};

/// Deux lignes : l'empreinte du mot de passe, puis le jeton des appareils connectés.
const ACCES: &str = "acces";
/// Une ligne : le jeton de l'adresse donnée par le terminal.
const JETON: &str = "jeton";
const LONGUEUR_MIN: usize = 8;
/// Saisies fausses avant l'attente.
const ESSAIS: u32 = 5;
const ATTENTE: Duration = Duration::from_secs(60);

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

/// Retire le mot de passe et les appareils connectés.
pub(crate) fn retirer(memoire: &Memoire) -> io::Result<()> {
    memoire.supprimer(ACCES)
}

/// Le jeton gardé ; `None` s'il n'y en a pas ou s'il est vide.
fn jeton(memoire: &Memoire) -> io::Result<Option<String>> {
    let texte = memoire.lire(JETON)?.unwrap_or_default();
    let jeton = texte.trim();
    Ok((!jeton.is_empty()).then(|| jeton.to_string()))
}

/// Tire le jeton s'il manque ; sinon, resserre ses droits. Réservé à l'instance qui sert la page.
pub fn tirer_jeton(memoire: &Memoire) -> Result<(), String> {
    let erreur = |e: &dyn std::fmt::Display| format!("Impossible de préparer .kabiri/jeton : {e}");
    if jeton(memoire).map_err(|e| erreur(&e))?.is_some() {
        return memoire.proteger(JETON, 0o600).map_err(|e| erreur(&e));
    }
    let nouveau = memoire::alea().map_err(|e| erreur(&e))?;
    memoire
        .ecrire(JETON, &format!("{nouveau}\n"), 0o600)
        .map_err(|e| erreur(&e))
}

/// Retire le jeton : le prochain lancement en tire un autre.
pub(crate) fn retirer_jeton(memoire: &Memoire) -> io::Result<()> {
    memoire.supprimer(JETON)
}

/// L'adresse de la page sur ce poste. Elle porte le jeton, sauf avec un mot de passe, ou si une
/// ancienne version, qui n'en tire pas, est celle qui tourne.
pub fn adresse(memoire: &Memoire, port: u16) -> Result<String, String> {
    let adresse = format!("https://localhost:{port}");
    if ouvert(memoire) {
        return Ok(adresse);
    }
    let jeton = jeton(memoire).map_err(|e| format!("Impossible de lire .kabiri/jeton : {e}"))?;
    Ok(match jeton {
        Some(jeton) => format!("{adresse}/?jeton={jeton}"),
        None => adresse,
    })
}

/// Vrai si `recu` est le jeton gardé ; un jeton illisible ne reconnaît rien.
pub fn jeton_reconnu(memoire: &Memoire, recu: &str) -> bool {
    matches!(jeton(memoire), Ok(Some(jeton)) if egaux(&jeton, recu))
}

/// Comparaison de secrets, sans s'arrêter au premier écart ; un secret vide ne reconnaît rien.
fn egaux(secret: &str, recu: &str) -> bool {
    !secret.is_empty()
        && recu.len() == secret.len()
        && recu
            .bytes()
            .zip(secret.bytes())
            .fold(0, |ecart, (a, b)| ecart | (a ^ b))
            == 0
}

/// Enregistre le mot de passe, ou le retire s'il est vide ; rend la confirmation à afficher.
pub fn appliquer(memoire: &Memoire, mot_de_passe: &str) -> Result<&'static str, String> {
    let erreur = |e: &dyn std::fmt::Display| format!("Impossible de changer le mot de passe : {e}");
    if mot_de_passe.is_empty() {
        retirer(memoire).map_err(|e| erreur(&e))?;
        return Ok("Mot de passe retiré. La page ne s'ouvre plus que sur ce poste.");
    }
    let empreinte = Argon2::default()
        .hash_password(mot_de_passe.as_bytes())
        .map_err(|e| erreur(&e))?;
    let jeton = memoire::alea().map_err(|e| erreur(&e))?;
    memoire
        .ecrire(ACCES, &format!("{empreinte}\n{jeton}\n"), 0o600)
        .map_err(|e| erreur(&e))?;
    Ok("Mot de passe enregistré. Les appareils connectés devront le saisir.")
}

/// Le réglage enregistré, pour reconnaître le mot de passe et les appareils connectés.
pub struct Acces {
    empreinte: String,
    jeton: String,
}

impl Acces {
    /// `None` si aucun mot de passe n'est fixé. Un fichier abîmé ne reconnaît rien.
    pub fn lire(memoire: &Memoire) -> io::Result<Option<Self>> {
        Ok(memoire.lire(ACCES)?.map(|texte| {
            let mut lignes = texte.lines().map(String::from);
            Self {
                empreinte: lignes.next().unwrap_or_default(),
                jeton: lignes.next().unwrap_or_default(),
            }
        }))
    }

    /// Vrai si c'est le jeton des appareils connectés.
    pub fn reconnait(&self, jeton: &str) -> bool {
        egaux(&self.jeton, jeton)
    }

    /// Le jeton à donner à l'appareil, si le mot de passe est juste.
    pub fn verifier(&self, mot_de_passe: &str) -> Option<&str> {
        Argon2::default()
            .verify_password(mot_de_passe.as_bytes(), self.empreinte.as_str())
            .ok()
            .map(|()| self.jeton.as_str())
    }
}

/// Les saisies fausses, comptées pour tous les appareils ensemble.
#[derive(Default)]
pub struct Essais {
    faux: u32,
    bloque: Option<Instant>,
}

impl Essais {
    /// Les secondes à attendre avant une nouvelle saisie, s'il le faut.
    pub fn attente(&mut self, maintenant: Instant) -> Option<u64> {
        let reste = self.bloque?.saturating_duration_since(maintenant);
        if reste.is_zero() {
            *self = Self::default();
            return None;
        }
        Some(reste.as_secs() + u64::from(reste.subsec_nanos() > 0))
    }

    /// Compte une saisie fausse : les essais qui restent, ou les secondes à attendre.
    pub fn echec(&mut self, maintenant: Instant) -> Result<u32, u64> {
        self.faux += 1;
        if self.faux < ESSAIS {
            return Ok(ESSAIS - self.faux);
        }
        self.bloque = Some(maintenant + ATTENTE);
        Err(ATTENTE.as_secs())
    }

    pub fn reussite(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[test]
    fn REQ021_AC3_apres_cinq_saisies_fausses_une_minute_puis_cinq_essais() {
        let debut = Instant::now();
        let mut essais = Essais::default();
        for restants in [4, 3, 2, 1] {
            assert_eq!(essais.echec(debut), Ok(restants));
            assert_eq!(essais.attente(debut), None);
        }
        assert_eq!(essais.echec(debut), Err(60));
        assert_eq!(essais.attente(debut), Some(60));
        let presque = debut + Duration::from_millis(59_001);
        assert_eq!(essais.attente(presque), Some(1));
        let apres = debut + Duration::from_secs(60);
        assert_eq!(essais.attente(apres), None);
        assert_eq!(essais.echec(apres), Ok(4));
    }
}
