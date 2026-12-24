//! Inclut la factory jointe dans le programme : chemin, contenu et droits de chaque fichier.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const SOURCE: &str = "factory/plugin";

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed={SOURCE}");
    let racine = PathBuf::from(env::var("CARGO_MANIFEST_DIR").map_err(io::Error::other)?);
    let racine = racine.join(SOURCE);
    let mut liste = String::from("&[\n");
    ajouter(&racine, &racine, &mut liste)?;
    liste.push_str("]\n");
    let sortie = PathBuf::from(env::var("OUT_DIR").map_err(io::Error::other)?);
    fs::write(sortie.join("factory.rs"), liste)
}

fn ajouter(racine: &Path, dossier: &Path, liste: &mut String) -> io::Result<()> {
    for entree in fs::read_dir(dossier)? {
        let chemin = entree?.path();
        if chemin.is_dir() {
            ajouter(racine, &chemin, liste)?;
            continue;
        }
        let nom = chemin.strip_prefix(racine).map_err(io::Error::other)?;
        let droits = fs::metadata(&chemin)?.permissions().mode() & 0o777;
        liste.push_str(&format!(
            "({nom:?}, include_bytes!({chemin:?}), {droits:#o}),\n"
        ));
    }
    Ok(())
}
