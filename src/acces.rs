//! L'accès à la page : le mot de passe du projet (`.kabiri/acces`), qui ouvre l'accès au réseau,
//! et le jeton (`.kabiri/jeton`) de l'adresse sans mot de passe.

use std::collections::HashMap;
use std::io;
use std::net::IpAddr;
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
/// Saisies fausses, toutes adresses ensemble, avant l'attente commune ; elles sont comptées sur
/// une fenêtre de la durée de l'attente.
const PLAFOND: u32 = 50;
/// Adresses retenues au plus, pour que la mémoire reste bornée.
const ADRESSES: usize = 256;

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

/// Les secondes, arrondies au-dessus, jusqu'à la fin d'une attente ; `None` si elle est finie.
fn secondes_restantes(fin: Instant, maintenant: Instant) -> Option<u64> {
    let reste = fin.saturating_duration_since(maintenant);
    (!reste.is_zero()).then(|| reste.as_secs() + u64::from(reste.subsec_nanos() > 0))
}

/// Les saisies fausses d'une adresse.
#[derive(Default)]
struct Essais {
    faux: u32,
    bloque: Option<Instant>,
}

impl Essais {
    /// Les secondes à attendre avant une nouvelle saisie, s'il le faut.
    fn attente(&mut self, maintenant: Instant) -> Option<u64> {
        let reste = secondes_restantes(self.bloque?, maintenant);
        if reste.is_none() {
            *self = Self::default();
        }
        reste
    }

    /// Compte une saisie fausse : les essais qui restent, ou les secondes à attendre.
    fn echec(&mut self, maintenant: Instant) -> Result<u32, u64> {
        self.faux += 1;
        if self.faux < ESSAIS {
            return Ok(ESSAIS - self.faux);
        }
        self.bloque = Some(maintenant + ATTENTE);
        Err(ATTENTE.as_secs())
    }
}

/// Les saisies fausses : comptées par adresse, et toutes ensemble sous un plafond commun.
#[derive(Default)]
pub struct EssaisParAdresse {
    /// Le compte de chaque adresse et l'instant de sa dernière saisie fausse.
    adresses: HashMap<IpAddr, (Essais, Instant)>,
    /// Début de la fenêtre du compte commun.
    debut: Option<Instant>,
    communs: u32,
    bloque: Option<Instant>,
}

impl EssaisParAdresse {
    /// Les secondes avant une nouvelle saisie depuis cette adresse, s'il faut attendre.
    pub fn attente(&mut self, adresse: IpAddr, maintenant: Instant) -> Option<u64> {
        let commune = self
            .bloque
            .and_then(|fin| secondes_restantes(fin, maintenant));
        let propre = self
            .adresses
            .get_mut(&adresse)
            .and_then(|(essais, _)| essais.attente(maintenant));
        propre.max(commune)
    }

    /// Compte une saisie fausse : les essais qui restent à cette adresse, ou les secondes à
    /// attendre.
    pub fn echec(&mut self, adresse: IpAddr, maintenant: Instant) -> Result<u32, u64> {
        if self
            .debut
            .is_none_or(|debut| maintenant.saturating_duration_since(debut) >= ATTENTE)
        {
            self.debut = Some(maintenant);
            self.communs = 0;
        }
        self.communs += 1;
        if self.adresses.len() >= ADRESSES && !self.adresses.contains_key(&adresse) {
            let ancienne = self
                .adresses
                .iter()
                .min_by_key(|(_, (_, derniere))| derniere);
            if let Some(ancienne) = ancienne.map(|(adresse, _)| *adresse) {
                self.adresses.remove(&ancienne);
            }
        }
        let (essais, derniere) = self
            .adresses
            .entry(adresse)
            .or_insert_with(|| (Essais::default(), maintenant));
        *derniere = maintenant;
        let propre = essais.echec(maintenant);
        if self.communs < PLAFOND {
            return propre;
        }
        self.bloque = Some(maintenant + ATTENTE);
        Err(ATTENTE.as_secs())
    }

    /// Efface le compte de cette adresse ; le compte commun reste.
    pub fn reussite(&mut self, adresse: IpAddr) {
        self.adresses.remove(&adresse);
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

    fn adresse(n: u32) -> IpAddr {
        IpAddr::from(n.to_be_bytes())
    }

    #[test]
    fn REQ021_AC3_chaque_adresse_a_ses_essais_et_son_attente() {
        let debut = Instant::now();
        let mut essais = EssaisParAdresse::default();
        for restants in [4, 3, 2, 1] {
            assert_eq!(essais.echec(adresse(1), debut), Ok(restants));
        }
        assert_eq!(essais.echec(adresse(1), debut), Err(60));
        assert_eq!(essais.attente(adresse(1), debut), Some(60));

        assert_eq!(essais.attente(adresse(2), debut), None);
        assert_eq!(essais.echec(adresse(2), debut), Ok(4));
        essais.reussite(adresse(2));
        assert_eq!(essais.echec(adresse(2), debut), Ok(4));
        assert_eq!(essais.attente(adresse(1), debut), Some(60));

        let apres = debut + ATTENTE;
        assert_eq!(essais.attente(adresse(1), apres), None);
        assert_eq!(essais.echec(adresse(1), apres), Ok(4));
    }

    #[test]
    fn REQ021_AC3_la_table_garde_les_256_dernieres_adresses_trompees() {
        let debut = Instant::now();
        let mut essais = EssaisParAdresse::default();
        // Une lecture de la page ne crée rien.
        assert_eq!(essais.attente(adresse(0), debut), None);
        assert!(essais.adresses.is_empty());

        // Une saisie fausse toutes les 2 s : le plafond commun n'est jamais atteint.
        let instant = |n: u32| debut + Duration::from_secs(2 * u64::from(n));
        for n in 0..256 {
            assert_eq!(essais.echec(adresse(n), instant(n)), Ok(4));
        }
        // La première redevient la plus récente : la deuxième est la plus ancienne.
        assert_eq!(essais.echec(adresse(0), instant(256)), Ok(3));
        assert_eq!(essais.echec(adresse(256), instant(257)), Ok(4));
        assert_eq!(essais.adresses.len(), 256);
        assert!(!essais.adresses.contains_key(&adresse(1)));
        assert_eq!(essais.echec(adresse(0), instant(258)), Ok(2));
        // L'adresse oubliée retrouve ses 5 essais.
        assert_eq!(essais.echec(adresse(1), instant(259)), Ok(4));
        assert_eq!(essais.adresses.len(), 256);
    }

    #[test]
    fn REQ021_AC9_cinquante_saisies_fausses_en_une_minute_bloquent_toutes_les_adresses() {
        let debut = Instant::now();
        let mut essais = EssaisParAdresse::default();
        for n in 0..49 {
            assert_eq!(essais.echec(adresse(n % 13), debut), Ok(4));
            // Une réussite n'efface pas le compte commun.
            essais.reussite(adresse(n % 13));
        }
        let cinquantieme = debut + Duration::from_millis(59_999);
        assert_eq!(essais.attente(adresse(99), cinquantieme), None);
        assert_eq!(essais.echec(adresse(20), cinquantieme), Err(60));
        for n in [0, 20, 99] {
            assert_eq!(essais.attente(adresse(n), cinquantieme), Some(60), "{n}");
        }
        let presque = cinquantieme + Duration::from_millis(59_001);
        assert_eq!(essais.attente(adresse(99), presque), Some(1));

        let apres = cinquantieme + ATTENTE;
        assert_eq!(essais.attente(adresse(99), apres), None);
        assert_eq!(essais.echec(adresse(99), apres), Ok(4));
        assert_eq!(essais.attente(adresse(98), apres), None);
    }

    #[test]
    fn REQ021_AC9_des_erreurs_etalees_sur_plus_d_une_minute_ne_bloquent_personne() {
        let debut = Instant::now();
        let mut essais = EssaisParAdresse::default();
        for n in 0..49 {
            assert_eq!(essais.echec(adresse(n), debut), Ok(4));
        }
        // Une minute après la première, la fenêtre est finie : le compte repart de zéro.
        let apres = debut + ATTENTE;
        assert_eq!(essais.echec(adresse(49), apres), Ok(4));
        assert_eq!(essais.attente(adresse(99), apres), None);
    }
}
