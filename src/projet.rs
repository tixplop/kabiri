//! Le dossier du projet, et ce que Kabiri en retient : son port, et l'instance qui tourne.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::memoire::{DOSSIER, Memoire};
use crate::{cli, tickets};

const PORT: &str = "port";
/// Verrou de l'instance qui tourne ; il contient le port qu'elle sert.
const INSTANCE: &str = "instance";

/// Refuse, avant d'y créer quoi que ce soit, un dossier avec du code et sans mémoire que Kabiri
/// ne pourrait pas prendre en charge, faute de dépôt à sa racine ou de commit.
pub fn verifier_dossier(dossier: &Path) -> Result<(), String> {
    let nouveau = sans_code(dossier).map_err(|e| format!("Impossible de lire ce dossier : {e}"))?;
    // Mémoire de Kabiri, ou mémoire simple-factory à côté du code.
    let memoire =
        dossier.join(DOSSIER).is_dir() || ancienne_memoire(dossier).join("factory").is_dir();
    if nouveau || memoire {
        return Ok(());
    }
    if !tickets::a_un_depot(dossier) {
        return Err(
            "Ce dossier contient du code, mais pas de dépôt git à sa racine. Rien n'a été créé.\n\
             Crée le dépôt (git init), fais un premier commit, puis relance kabiri.\n\
             Si le dépôt est dans un dossier parent, lance kabiri depuis ce dossier."
                .to_string(),
        );
    }
    match tickets::a_un_commit(dossier) {
        Ok(true) => Ok(()),
        Ok(false) => Err("Ce dépôt git n'a aucun commit. Rien n'a été créé.\n\
             Fais un premier commit, puis relance kabiri."
            .to_string()),
        Err(e) => Err(format!(
            "Git ne peut pas lire ce dépôt. Rien n'a été créé.\n{e}"
        )),
    }
}

/// Là où simple-factory gardait la mémoire du projet, à côté du dossier du code.
pub(crate) fn ancienne_memoire(dossier: &Path) -> PathBuf {
    dossier.join("../project")
}

/// Vrai si le dossier ne contient rien, hors README, licence, `.gitignore`, `.git/` et `.kabiri/`.
pub(crate) fn sans_code(dossier: &Path) -> io::Result<bool> {
    for entree in dossier.read_dir()? {
        let entree = entree?;
        let nom = entree.file_name();
        let nom = nom.to_string_lossy();
        // Un autre Kabiri peut créer `.kabiri/` pendant la lecture.
        let admis = nom == ".git"
            || nom == DOSSIER
            || (entree.path().is_file() && (nom == ".gitignore" || est_notice(&nom)));
        if !admis {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Un README ou une licence, d'après son nom.
fn est_notice(nom: &str) -> bool {
    let nom = nom.to_ascii_lowercase();
    let (base, extension) = nom.split_once('.').unwrap_or((&nom, ""));
    // Une licence a souvent un suffixe : `LICENSE-MIT`.
    let famille = base.split('-').next().unwrap_or(base);
    ["", "md", "txt", "rst"].contains(&extension)
        && (base == "readme" || base == "copying" || ["license", "licence"].contains(&famille))
}

pub fn port_retenu(memoire: &Memoire) -> Result<Option<u16>, String> {
    let texte = memoire
        .lire(PORT)
        .map_err(|e| format!("Impossible de lire .kabiri/port : {e}"))?;
    texte
        .map(|texte| {
            cli::port(texte.trim()).map_err(|_| {
                "Le fichier .kabiri/port est illisible : corrige-le ou supprime-le.".to_string()
            })
        })
        .transpose()
}

pub fn retenir_port(memoire: &Memoire, port: u16) -> Result<(), String> {
    memoire
        .ecrire(PORT, &format!("{port}\n"), 0o644)
        .map_err(|e| format!("Impossible d'écrire .kabiri/port : {e}"))
}

pub enum Instance {
    /// Ce processus est la seule instance, tant que le fichier reste ouvert.
    Seule(File),
    /// Une autre instance sert déjà ce projet, sur ce port.
    DejaLancee(u16),
}

pub fn prendre_instance(memoire: &Memoire) -> Result<Instance, String> {
    let erreur = |e: io::Error| format!("Impossible de verrouiller .kabiri/instance : {e}");
    // L'autre instance n'écrit son port qu'une fois ouvert : lui en laisser le temps.
    let limite = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(verrou) = memoire.verrouiller(INSTANCE).map_err(erreur)? {
            // Le port d'un lancement précédent ne doit pas passer pour le nôtre.
            verrou.set_len(0).map_err(erreur)?;
            return Ok(Instance::Seule(verrou));
        }
        // Le verrou peut n'être pris que le temps d'un coup d'œil de `tourne`.
        if tourne(memoire).map_err(erreur)? {
            let texte = memoire.lire(INSTANCE).map_err(erreur)?.unwrap_or_default();
            if let Some(Ok(port)) = texte.strip_suffix('\n').map(cli::port) {
                return Ok(Instance::DejaLancee(port));
            }
        }
        if Instant::now() > limite {
            return Err(
                "Kabiri tourne déjà pour ce projet, mais n'a pas donné son adresse.".to_string(),
            );
        }
        sleep(Duration::from_millis(20));
    }
}

/// Une instance de Kabiri sert ce projet.
pub(crate) fn tourne(memoire: &Memoire) -> io::Result<bool> {
    memoire.occupe(INSTANCE)
}

/// Écrit dans le verrou le port servi, pour les lancements suivants.
pub fn annoncer_port(verrou: &mut File, port: u16) -> Result<(), String> {
    writeln!(verrou, "{port}").map_err(|e| format!("Impossible d'écrire .kabiri/instance : {e}"))
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::fs;

    use super::*;

    /// Un dossier `code/` vide, seul dans son parent sous `.test-data/`.
    fn dossier(cas: &str) -> PathBuf {
        let code = crate::dossier_de_test(&format!("type-{cas}")).join("code");
        fs::create_dir(&code).expect("dossier du cas");
        code
    }

    #[test]
    fn REQ004_AC1_vide_ou_seulement_notices_et_git_est_un_nouveau_projet() {
        let projet = dossier("nouveau");
        assert_eq!(verifier_dossier(&projet), Ok(()), "vide");
        fs::create_dir(projet.join(".git")).expect(".git");
        for nom in [
            "README",
            "README.md",
            "readme.txt",
            "LICENSE",
            "LICENCE.md",
            "LICENSE-MIT",
            "COPYING",
            ".gitignore",
        ] {
            fs::write(projet.join(nom), "x").expect("fichier");
            assert_eq!(verifier_dossier(&projet), Ok(()), "{nom}");
        }
        assert!(sans_code(&projet).expect("lecture"));
    }

    #[test]
    fn REQ004_AC1_tout_autre_fichier_ou_dossier_compte_comme_du_code() {
        for (cas, nom) in [
            "main.rs",
            "Cargo.toml",
            ".env",
            "readme.py",
            "license.js",
            "src/",
            "README/",
        ]
        .iter()
        .enumerate()
        {
            let projet = dossier(&format!("code-{cas}"));
            match nom.strip_suffix('/') {
                Some(sous_dossier) => fs::create_dir(projet.join(sous_dossier)),
                None => fs::write(projet.join(nom), "x"),
            }
            .expect("entrée");
            assert!(verifier_dossier(&projet).is_err(), "{nom}");
        }
    }

    #[test]
    fn un_coup_d_oeil_sur_l_instance_ne_passe_pas_pour_une_instance() {
        let memoire = Memoire::ouvrir(&dossier("coup-d-oeil")).expect("mémoire");
        // Le port qu'a laissé un lancement précédent.
        memoire.ecrire(INSTANCE, "8443\n", 0o644).expect("port");
        let regard = fs::File::open(memoire.chemin(INSTANCE)).expect("verrou");
        regard.lock_shared().expect("verrou partagé");
        let lacher = std::thread::spawn(move || {
            sleep(Duration::from_millis(50));
            drop(regard);
        });
        assert!(matches!(prendre_instance(&memoire), Ok(Instance::Seule(_))));
        lacher.join().expect("fil");
    }

    #[test]
    fn code_avec_une_memoire_est_repris() {
        for (cas, memoire) in [".kabiri", "../project/factory"].iter().enumerate() {
            let projet = dossier(&format!("memoire-{cas}"));
            fs::write(projet.join("main.rs"), "x").expect("code");
            assert!(verifier_dossier(&projet).is_err());
            fs::create_dir_all(projet.join(memoire)).expect("mémoire");
            assert_eq!(verifier_dossier(&projet), Ok(()), "{memoire}");
        }
    }
}
