//! Un projet sous git et sa copie de travail, pour les tests de la bibliothèque.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use kabiri::copie::Copie;

use super::{Projet, ecrire, git, reussie};

/// Un projet avec un premier commit sur `master`, et à côté le dossier d'état.
pub fn projet() -> Projet {
    let projet = Projet::nouveau_dans("code");
    git(&projet, &["init", "--quiet", "--initial-branch=master"]);
    ecrire(&projet, ".gitignore", "target/\n.env\nconf/\n*.secret\n");
    ecrire(&projet, "main.rs", "fn main() {}\n");
    commiter(&projet, "socle");
    ecrire(&projet, ".kabiri/.gitignore", "*\n");
    projet
}

pub fn commiter(projet: &Projet, message: &str) {
    git(projet, &["add", "-A"]);
    git(projet, &["commit", "--quiet", "-m", message]);
}

pub fn etat(projet: &Projet) -> PathBuf {
    projet.dossier.with_file_name("etat")
}

pub fn copie(projet: &Projet) -> Copie {
    Copie::de(&projet.dossier, &etat(projet))
}

/// La sortie de `git` dans ce dossier, qui doit réussir.
pub fn sortie(dossier: &Path, args: &[&str]) -> String {
    let mut git = Command::new("git");
    let sortie = git.arg("-C").arg(dossier).args(args).output().expect("git");
    reussie(sortie).trim().to_string()
}

pub fn lu(chemin: PathBuf) -> String {
    fs::read_to_string(&chemin).unwrap_or_else(|e| panic!("{} : {e}", chemin.display()))
}

pub fn poser(chemin: PathBuf, contenu: &str) {
    fs::create_dir_all(chemin.parent().expect("parent")).expect("dossier");
    fs::write(chemin, contenu).expect("écriture");
}

pub fn committer_en_session(dossier: &Path, message: &str) {
    let identite = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
    sortie(
        dossier,
        &[&identite[..], &["commit", "-qm", message]].concat(),
    );
}
