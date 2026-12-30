//! La mémoire du projet, dans `.kabiri/` : chemins, écriture atomique, verrou.

use std::fs::{self, File, OpenOptions, Permissions, TryLockError};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use aws_lc_rs::digest::{SHA256, digest};

pub(crate) const DOSSIER: &str = ".kabiri";
/// La note d'une prise en charge lancée par Kabiri, présente tant qu'elle n'est pas finie.
pub(crate) const PRISE_EN_CHARGE: &str = "factory/suivis/prise-en-charge";

/// L'empreinte SHA-256, en hexadécimal.
pub(crate) fn empreinte(octets: &[u8]) -> String {
    hexadecimal(digest(&SHA256, octets).as_ref())
}

fn hexadecimal(octets: &[u8]) -> String {
    octets.iter().map(|octet| format!("{octet:02x}")).collect()
}

/// 32 octets tirés au hasard, en hexadécimal.
pub(crate) fn alea() -> Result<String, getrandom::Error> {
    let mut octets = [0; 32];
    getrandom::fill(&mut octets)?;
    Ok(hexadecimal(&octets))
}

/// Un UUID de version 4, comme Claude Code en attend pour une session.
pub(crate) fn uuid() -> Result<String, getrandom::Error> {
    let a = alea()?;
    Ok(format!(
        "{}-{}-4{}-8{}-{}",
        &a[..8],
        &a[8..12],
        &a[13..16],
        &a[17..20],
        &a[20..32]
    ))
}

/// La date et la taille d'un fichier : elles changent quand il est réécrit.
pub(crate) type Signature = (Option<SystemTime>, u64);

pub struct Memoire {
    dossier: PathBuf,
}

impl Memoire {
    /// Ouvre la mémoire du projet, en la créant au besoin ; elle est réservée à l'utilisateur
    /// et s'ignore elle-même dans git.
    pub fn ouvrir(projet: &Path) -> io::Result<Self> {
        let memoire = Self::de(projet);
        memoire.preparer()?;
        Ok(memoire)
    }

    /// La mémoire du projet, sans rien créer.
    pub(crate) fn de(projet: &Path) -> Self {
        Self::dans(projet.join(DOSSIER))
    }

    /// Une mémoire tenue dans ce dossier, qui n'est pas encore le `.kabiri/` du projet.
    pub(crate) fn dans(dossier: PathBuf) -> Self {
        Self { dossier }
    }

    /// Crée la mémoire au besoin, comme à son ouverture.
    pub(crate) fn preparer(&self) -> io::Result<()> {
        fs::create_dir_all(&self.dossier)?;
        fs::set_permissions(&self.dossier, Permissions::from_mode(0o700))?;
        if !self.chemin(".gitignore").try_exists()? {
            self.ecrire(".gitignore", "*\n", 0o644)?;
        }
        Ok(())
    }

    /// Le dossier du projet.
    pub fn projet(&self) -> &Path {
        self.dossier.parent().unwrap_or(&self.dossier)
    }

    pub fn chemin(&self, nom: &str) -> PathBuf {
        self.dossier.join(nom)
    }

    /// La signature d'un fichier, sans le lire ; aucune s'il n'est pas là.
    pub(crate) fn signature(&self, nom: &str) -> Option<Signature> {
        let infos = fs::metadata(self.chemin(nom)).ok()?;
        Some((infos.modified().ok(), infos.len()))
    }

    /// Le plan de la factory nomme le produit dès sa construction ; une prise en charge l'écrit
    /// avant d'être finie.
    pub fn a_un_produit(&self) -> bool {
        self.chemin("factory/plan.md").is_file() && !self.chemin(PRISE_EN_CHARGE).exists()
    }

    /// La note d'un travail pas fini : sa première ligne, puis la cause de son interruption,
    /// vide pendant sa session.
    pub(crate) fn lire_note(&self, nom: &str) -> io::Result<Option<(String, String)>> {
        Ok(self.lire(nom)?.map(|texte| {
            let (tete, cause) = texte.split_once('\n').unwrap_or((&texte, ""));
            (tete.to_string(), cause.to_string())
        }))
    }

    pub(crate) fn ecrire_note(&self, nom: &str, tete: &str, cause: &str) -> io::Result<()> {
        self.ecrire(nom, &format!("{tete}\n{cause}"), 0o644)
    }

    /// Le texte d'un fichier, ou `None` s'il n'existe pas.
    pub fn lire(&self, nom: &str) -> io::Result<Option<String>> {
        match fs::read_to_string(self.chemin(nom)) {
            Ok(texte) => Ok(Some(texte)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Remplace un fichier d'un seul coup : un lecteur voit l'ancien ou le nouveau, jamais un morceau.
    pub fn ecrire(&self, nom: &str, contenu: &str, droits: u32) -> io::Result<()> {
        let provisoire = self.chemin(&format!("{nom}.tmp-{}", std::process::id()));
        let mut fichier = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(droits)
            .open(&provisoire)?;
        fichier.write_all(contenu.as_bytes())?;
        fichier.sync_all()?;
        fs::rename(&provisoire, self.chemin(nom))
    }

    /// Efface un fichier ; qu'il n'existe pas n'est pas une erreur.
    pub fn supprimer(&self, nom: &str) -> io::Result<()> {
        match fs::remove_file(self.chemin(nom)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Restreint les droits d'un fichier existant.
    pub fn proteger(&self, nom: &str, droits: u32) -> io::Result<()> {
        fs::set_permissions(self.chemin(nom), Permissions::from_mode(droits))
    }

    /// Prend le verrou `nom`, tenu tant que le fichier rendu reste ouvert ;
    /// `None` si un autre processus le tient.
    pub fn verrouiller(&self, nom: &str) -> io::Result<Option<File>> {
        let fichier = self.fichier_verrou(nom)?;
        match fichier.try_lock() {
            Ok(()) => Ok(Some(fichier)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    /// Un autre tient le verrou `nom`. Le coup d'œil est partagé : il ne gêne pas les autres.
    pub fn occupe(&self, nom: &str) -> io::Result<bool> {
        match self.fichier_verrou(nom)?.try_lock_shared() {
            Ok(()) => Ok(false),
            Err(TryLockError::WouldBlock) => Ok(true),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    /// Comme `verrouiller`, mais attend que le verrou se libère.
    pub fn attendre_verrou(&self, nom: &str) -> io::Result<File> {
        let fichier = self.fichier_verrou(nom)?;
        fichier.lock()?;
        Ok(fichier)
    }

    fn fichier_verrou(&self, nom: &str) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.chemin(nom))
    }
}
