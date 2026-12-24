//! La factory jointe : le plugin inclus dans le programme, recopié dans le cache de l'utilisateur.

use std::ffi::OsString;
use std::fs::{self, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// Chemin, contenu et droits de chaque fichier du plugin (`build.rs`).
const FICHIERS: &[(&str, &[u8], u32)] = include!(concat!(env!("OUT_DIR"), "/factory.rs"));
/// Il porte la version de Kabiri, que la vue Versions affiche.
const MANIFESTE: &str = ".claude-plugin/plugin.json";

/// Un dossier de l'utilisateur selon la norme XDG : `xdg`, sinon `defaut` dans sa maison.
pub(crate) fn dossier_xdg(
    xdg: Option<OsString>,
    maison: Option<OsString>,
    defaut: &str,
) -> Option<PathBuf> {
    // La norme XDG fait ignorer un chemin relatif.
    let absolu = |valeur: Option<OsString>| valeur.map(PathBuf::from).filter(|c| c.is_absolute());
    absolu(xdg).or_else(|| absolu(maison).map(|maison| maison.join(defaut)))
}

/// Le cache de l'utilisateur : `$XDG_CACHE_HOME`, sinon `~/.cache`.
pub fn cache(xdg: Option<OsString>, maison: Option<OsString>) -> Result<PathBuf, String> {
    dossier_xdg(xdg, maison, ".cache")
        .ok_or_else(|| "Aucun dossier de cache : définis la variable HOME.".to_string())
}

/// Met à jour la copie dans le cache de cet utilisateur, et rend son dossier.
pub fn preparer() -> Result<PathBuf, String> {
    let (xdg, maison) = (std::env::var_os("XDG_CACHE_HOME"), std::env::var_os("HOME"));
    installer(&cache(xdg, maison)?)
}

/// Met la copie de cette version à jour sous `cache`, et rend son dossier.
pub fn installer(cache: &Path) -> Result<PathBuf, String> {
    let version = env!("CARGO_PKG_VERSION");
    let dossier = cache.join("kabiri/factory").join(version);
    if !a_jour(&dossier) {
        recopier(&dossier).map_err(|e| {
            format!(
                "Impossible de copier la factory dans {} : {e}",
                dossier.display()
            )
        })?;
    }
    Ok(dossier)
}

fn contenu(nom: &str, octets: &[u8]) -> Vec<u8> {
    if nom != MANIFESTE {
        return octets.to_vec();
    }
    String::from_utf8_lossy(octets)
        .lines()
        .map(|ligne| {
            if ligne.trim_start().starts_with("\"version\":") {
                format!("  \"version\": \"{}\",\n", env!("CARGO_PKG_VERSION"))
            } else {
                format!("{ligne}\n")
            }
        })
        .collect::<String>()
        .into_bytes()
}

/// Les mêmes fichiers, avec les mêmes contenus et droits, et aucun autre.
fn a_jour(dossier: &Path) -> bool {
    let conformes = FICHIERS.iter().all(|&(nom, octets, droits)| {
        let chemin = dossier.join(nom);
        fs::read(&chemin).is_ok_and(|lu| lu == contenu(nom, octets))
            && fs::metadata(&chemin).is_ok_and(|m| m.permissions().mode() & 0o777 == droits)
    });
    conformes && compter(dossier).is_ok_and(|nombre| nombre == FICHIERS.len())
}

fn compter(dossier: &Path) -> io::Result<usize> {
    let mut nombre = 0;
    for entree in fs::read_dir(dossier)? {
        let entree = entree?;
        nombre += if entree.file_type()?.is_dir() {
            compter(&entree.path())?
        } else {
            1
        };
    }
    Ok(nombre)
}

/// Écrit à côté puis renomme : la copie n'est jamais à moitié faite.
fn recopier(dossier: &Path) -> io::Result<()> {
    let mut provisoire = dossier.as_os_str().to_owned();
    provisoire.push(format!(".tmp-{}", std::process::id()));
    let provisoire = PathBuf::from(provisoire);
    // Restes éventuels : leur absence est le cas normal.
    let _ = fs::remove_dir_all(&provisoire);
    for &(nom, octets, droits) in FICHIERS {
        let chemin = provisoire.join(nom);
        if let Some(parent) = chemin.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&chemin, contenu(nom, octets))?;
        fs::set_permissions(&chemin, Permissions::from_mode(droits))?;
    }
    // Un échec ici fait échouer le renommage, qui le signale.
    let _ = fs::remove_dir_all(dossier);
    if let Err(e) = fs::rename(&provisoire, dossier) {
        let _ = fs::remove_dir_all(&provisoire);
        // Un autre Kabiri a pu faire la même copie en même temps.
        if !a_jour(dossier) {
            return Err(e);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_cache_est_xdg_sinon_le_dossier_cache_de_la_maison() {
        let valeur = |v: &str| Some(OsString::from(v));
        assert_eq!(cache(valeur("/c"), valeur("/m")), Ok("/c".into()));
        for xdg in [None, valeur(""), valeur("relatif")] {
            assert_eq!(cache(xdg, valeur("/m")), Ok("/m/.cache".into()));
        }
        assert!(cache(None, None).is_err());
    }
}
