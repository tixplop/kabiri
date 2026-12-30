//! Ce que reçoit la session de fusion, dans `.kabiri/factory/fusion/` de la copie : les demandes
//! en cause, les commits reçus, les conflits ou les échecs, et les trois versions de chaque
//! fichier en conflit.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::{dossier, lire_la_note};
use crate::copie::{self, Copie};
use crate::memoire::{self, Memoire};
use crate::tickets::{self, Erreur, Genre};

/// Le dossier que la session de fusion lit ; jamais ramené dans le projet.
fn ici(copie: &Copie) -> PathBuf {
    Memoire::de(&copie.code()).chemin("factory/fusion")
}

pub(crate) fn effacer(copie: &Copie) -> std::io::Result<()> {
    copie::effacer(&ici(copie))
}

/// Écrit le dossier de la session ; `echecs` dit ce qui est rouge, pour une correction.
pub(crate) fn ecrire(
    copie: &Copie,
    projet: &Path,
    id: u64,
    echecs: Option<&str>,
) -> Result<(), Erreur> {
    let note = lire_la_note(copie, id)?;
    let depart = copie.depart(id)?;
    let (depuis, date) = note
        .origine
        .clone()
        .unwrap_or_else(|| (depart.commit.clone(), depart.date.clone()));
    let jusqu_a = note.projet.clone().unwrap_or(depart.commit);
    let cible = ici(copie);
    copie::effacer(&cible)?;
    fs::create_dir_all(&cible)?;

    let kanban = tickets::lire(&Memoire::de(projet))?;
    let demande = |t: &tickets::Ticket| {
        let titre = t.titre.as_ref().map(|titre| format!(" — {titre}"));
        format!(
            "### #{}{}\n\n{}\n\n",
            t.id,
            titre.unwrap_or_default(),
            t.texte
        )
    };
    let mut texte = format!(
        "# Fusion du ticket #{id}\n\nGarde le comportement voulu par chaque demande.\n\n## Demande de ce ticket\n\n{}",
        demande(kanban.trouver(id)?)
    );
    // Sans date de départ, seuls les commits disent ce qui a changé.
    if let Some(date) = date {
        texte += "## Autres demandes faites depuis le départ du ticket\n\n";
        let faites = kanban.tickets.iter().filter(|t| {
            t.id != id && t.genre == Genre::Demande && t.fini.as_ref().is_some_and(|f| *f >= date)
        });
        texte.extend(faites.map(demande));
    }
    let ticket = copie.code();
    let commits = tickets::git_reussi(
        &ticket,
        &["log", "--format=- %h %B", &format!("{depuis}..{jusqu_a}")],
    )?;
    texte += "## Commits reçus du projet\n\n";
    texte += &String::from_utf8_lossy(&commits);

    if let Some(echecs) = echecs {
        texte += "\n## Ce qui échoue\n\n";
        texte += echecs;
    } else {
        texte += "\n## Conflits à résoudre\n\n";
        for nom in &note.code_en_conflit {
            texte += &format!("- {nom}\n");
            for (etage, version) in [(1, "depart"), (2, "ticket"), (3, "projet")] {
                let args = ["show", &format!(":{etage}:{nom}")];
                let sortie = tickets::git(&ticket, &args)?;
                // Absent de cette version : ajouté ou effacé d'un côté.
                if sortie.status.success() {
                    let fichier = cible.join(version).join(nom);
                    fs::create_dir_all(fichier.parent().unwrap_or(&cible))?;
                    fs::write(fichier, sortie.stdout)?;
                }
            }
        }
        let mut fichiers = BTreeSet::new();
        for (nom, fichier) in &note.memoire_en_conflit {
            texte += &format!("- {nom}, dans .kabiri/{fichier}\n");
            fichiers.insert(fichier);
        }
        let avant = dossier(copie, id);
        let versions = [
            ("depart", copie.textes(id)),
            ("ticket", avant.join("ticket")),
            ("projet", Memoire::de(&avant.join("projet")).chemin("")),
        ];
        for fichier in fichiers {
            for (version, source) in &versions {
                let vers = cible.join(version).join(memoire::DOSSIER);
                fs::create_dir_all(&vers)?;
                copie::copier(source, &vers, fichier.as_ref())?;
            }
        }
    }
    fs::write(cible.join("demandes.md"), texte)?;
    Ok(())
}
