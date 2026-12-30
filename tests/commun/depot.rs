//! Un projet sous git et sa copie de travail, pour les tests de la bibliothèque.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use kabiri::copie::Copie;
use kabiri::memoire::Memoire;
use kabiri::tickets::{self, EtatTravail, Statut};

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

/// Les références du dépôt du projet, branches et travaux mis de côté compris.
pub fn references(projet: &Projet) -> String {
    sortie(&projet.dossier, &["for-each-ref", "--format=%(refname)"])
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

/// Indexe et commite tout, comme une session.
pub fn commiter_en_copie(code: &Path, message: &str) {
    sortie(code, &["add", "-A"]);
    committer_en_session(code, message);
}

pub fn tete(dossier: &Path, reference: &str) -> String {
    sortie(dossier, &["rev-parse", reference])
}

/// Ajoute `suite` à la fin du fichier.
pub fn completer(chemin: PathBuf, suite: &str) {
    let texte = lu(chemin.clone());
    poser(chemin, &format!("{texte}{suite}"));
}

/// La copie que voit le Kabiri lancé pour ce projet.
pub fn copie_du_serveur(projet: &Projet) -> Copie {
    Copie::de(&projet.dossier, &projet.etat)
}

/// Des choix de MCP illisibles retiennent le traitement : les tickets écrits par le test restent
/// où il les met.
pub fn retenir_le_traitement(projet: &Projet) {
    ecrire(projet, ".kabiri/mcp.json", "{");
}

/// Ajoute au kanban la demande #`id`, en développement.
pub fn en_developpement(projet: &Projet, id: u64) {
    let ticket = serde_json::json!({"id": id, "type": "demande", "texte": "trier",
        "statut": "en-cours", "local": false, "cree": "2026-01-01T00:00:00Z",
        "travail": "en-cours"});
    let memoire = Memoire::ouvrir(&projet.dossier).expect("mémoire");
    tickets::modifier(&memoire, |kanban| {
        kanban
            .tickets
            .push(serde_json::from_value(ticket).expect("ticket"));
        Ok(())
    })
    .expect("kanban");
}

/// La colonne et le travail du ticket #`id`, écrits dans le kanban.
pub fn noter_le_travail(projet: &Projet, id: u64, statut: Statut, travail: Option<EtatTravail>) {
    let memoire = Memoire::ouvrir(&projet.dossier).expect("mémoire");
    tickets::modifier(&memoire, |kanban| {
        let ticket = kanban.tickets.iter_mut().find(|t| t.id == id);
        let ticket = ticket.expect("ticket");
        ticket.statut = statut;
        ticket.travail = travail;
        Ok(())
    })
    .expect("kanban");
}
