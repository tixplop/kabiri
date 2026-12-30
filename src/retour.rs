//! Le retour d'un travail fini de la copie dans le projet (DEC-062) : les contrôles, une note,
//! l'avance du code, puis la mémoire. La note, gardée à côté de la copie jusqu'au rangement du
//! ticket, fait finir ou annuler au lancement un retour coupé. Le verrou de la copie est à
//! l'appelant.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::copie::{self, Copie, Depart};
use crate::memoire::{self, Memoire};
use crate::suivi;
use crate::tickets::{self, Erreur};

/// La note d'un retour, à côté du code de la copie.
const NOTE: &str = "retour.json";
/// L'étape après laquelle les tests font tuer le processus.
const ARRET: &str = "KABIRI_ARRET_DU_RETOUR";
/// Le temps laissé à un git resté en marche avant de retirer ses verrous.
const ATTENTE_DE_GIT: Duration = Duration::from_millis(1500);
/// Les journaux de test, que la copie ne reçoit pas mais rend.
const JOURNAUX: [&str; 2] = ["factory/last-test.log", "factory/full-test.log"];

#[derive(Serialize, Deserialize)]
struct Note {
    ticket: u64,
    branche: String,
    depart: String,
    arrivee: String,
    /// Le code et la mémoire sont dans le projet : il ne reste qu'à ranger le ticket.
    fini: bool,
}

/// Ce qui empêche le retour : la cause affichée sur le ticket.
#[derive(Debug)]
pub struct Blocage(String);

impl fmt::Display for Blocage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Un échec technique, de git ou du disque.
impl From<Erreur> for Blocage {
    fn from(e: Erreur) -> Self {
        let cause = e.to_string();
        Self(format!(
            "le retour dans le projet a échoué : {}. Remets le ticket dans « Prêt » pour réessayer.",
            cause.trim_end_matches('.')
        ))
    }
}

impl From<io::Error> for Blocage {
    fn from(e: io::Error) -> Self {
        Erreur::Panne(e.to_string()).into()
    }
}

/// Ce qu'est devenu au lancement un retour coupé, avec son ticket.
#[derive(Debug)]
pub enum Reprise {
    Ramene(u64),
    /// Le travail du ticket n'est plus là et le code n'avait pas avancé.
    Annule(u64),
    Bloque(u64, Blocage),
}

/// Amène le code du ticket `id` dans le projet, puis sa mémoire ; le kanban ne change pas. Bloqué,
/// rien n'est écrasé.
pub fn ramener(copie: &Copie, projet: &Path, id: u64) -> Result<(), Blocage> {
    let resultat = essayer(copie, projet, id);
    if resultat.is_err() {
        // Restée là, la note referait ce retour au lancement.
        let _ = oublier(copie);
    }
    resultat
}

fn essayer(copie: &Copie, projet: &Path, id: u64) -> Result<(), Blocage> {
    let depart = copie.depart(id)?;
    let branche = copie::nom_de_branche(id);
    let arrivee = copie
        .commit_de(&format!("refs/heads/{branche}"))?
        .ok_or_else(|| Erreur::refus(format!("la branche {branche} n'est plus là")))?;
    let gardee = copie
        .memoire_de(id)
        .ok_or_else(|| Erreur::refus("la mémoire du ticket n'est plus là"))?;
    let source = gardee.chemin("");
    let principale = Memoire::de(projet);
    let tete = copie.commit_de(&format!("refs/heads/{}", depart.branche))?;
    // Un retour coupé a pu avancer le code : seule la mémoire reste.
    let code_la = arrivee != depart.commit && tete.as_ref() == Some(&arrivee);
    let avancee = !code_la && tete.as_ref().is_some_and(|t| *t != depart.commit);
    if avancee {
        return Err(Blocage(format!(
            "la branche {} a avancé depuis le départ du ticket. {REPARTIR}",
            depart.branche
        )));
    }
    memoire_a_ecrire(&source, &principale.chemin(""), &depart)?;
    // Code déjà arrivé compris : la mémoire ne va pas sur une branche qui ne l'a pas.
    if tete.is_none() || copie.branche().ok().as_ref() != Some(&depart.branche) {
        return Err(Blocage(format!(
            "le projet n'est plus sur la branche {}. Reviens dessus, puis remets le ticket dans « Prêt ».",
            depart.branche
        )));
    }
    if !code_la {
        controler_le_code(projet, &depart, &arrivee)?;
    }

    let mut note = Note {
        ticket: id,
        branche: depart.branche.clone(),
        depart: depart.commit.clone(),
        arrivee: arrivee.clone(),
        fini: false,
    };
    noter(copie, &note)?;
    arret("note");
    if !code_la {
        let avance = ["merge", "--quiet", "--ff-only", "--no-autostash"];
        let avance = [&avance[..], &["--no-overwrite-ignore", &arrivee]].concat();
        copie::sans_hooks(projet, &avance)?;
    }
    arret("avance");
    principale.preparer()?;
    // Relue : l'humain a pu écrire pendant l'avance.
    for nom in memoire_a_ecrire(&source, &principale.chemin(""), &depart)? {
        if !source.join(&nom).try_exists()? {
            principale.supprimer(&nom)?;
        } else if !copie::copier(&source, &principale.chemin(""), nom.as_ref())? {
            return Err(Erreur::refus(format!(
                "{}/{nom} ne peut pas être remplacé",
                memoire::DOSSIER
            ))
            .into());
        }
        arret("memoire");
    }
    suivi::reporter(&gardee, &principale)?;
    arret("suivi");
    note.fini = true;
    noter(copie, &note)?;
    Ok(())
}

fn noter(copie: &Copie, note: &Note) -> io::Result<()> {
    let note = serde_json::to_string(note)?;
    copie.tenue().ecrire(NOTE, &note, 0o600)
}

const REPARTIR: &str =
    "Clique sur « Repartir de zéro », dans le ticket, pour le refaire depuis le projet à jour.";

/// Le projet est propre, et rien d'ignoré n'y serait remplacé.
fn controler_le_code(projet: &Path, depart: &Depart, arrivee: &str) -> Result<(), Blocage> {
    let modifies = tickets::non_commites(projet)?;
    if !modifies.is_empty() {
        return Err(Blocage(format!(
            "des fichiers du projet ne sont pas commités : {}. Mets-les de côté avec git stash -u, sans les commiter, puis remets le ticket dans « Prêt ».",
            cinq(&modifies)
        )));
    }
    let changes = changements(projet, &depart.commit, arrivee)?;
    for (_, nom) in changes.iter().filter(|(etat, _)| *etat == b'A') {
        // Lui ou un de ses dossiers : un fichier que git ne suit pas lui prend sa place.
        let mut parties: Vec<&Path> = nom.ancestors().collect();
        parties.pop();
        let pris = parties.into_iter().rev().find(|partie| {
            let suivi = changes.iter().any(|(e, n)| *e == b'D' && n == partie);
            let la = projet.join(partie).symlink_metadata();
            !suivi && la.is_ok_and(|infos| partie == nom || !infos.is_dir())
        });
        if let Some(pris) = pris {
            return Err(Blocage(format!(
                "le fichier {}, ignoré par git, serait remplacé. Déplace-le, puis remets le ticket dans « Prêt ».",
                pris.display()
            )));
        }
    }
    Ok(())
}

/// Les fichiers de la mémoire du ticket à écrire ou à effacer dans celle du projet. Le suivi et
/// l'historique sont reportés à part.
fn memoire_a_ecrire(
    source: &Path,
    principale: &Path,
    depart: &Depart,
) -> Result<Vec<String>, Blocage> {
    let rendu = |nom: &str| {
        copie::FICHIERS.contains(&nom)
            || copie::DOSSIERS
                .iter()
                .any(|dossier| Path::new(nom).starts_with(dossier))
    };
    let mut noms: BTreeSet<String> = depart
        .memoire
        .keys()
        .filter(|nom| rendu(nom))
        .cloned()
        .collect();
    let mut trouves: Vec<PathBuf> = copie::FICHIERS
        .iter()
        .chain(&JOURNAUX)
        .map(PathBuf::from)
        .collect();
    for dossier in copie::DOSSIERS {
        copie::lister(source, Path::new(dossier), &mut trouves)?;
    }
    noms.extend(trouves.iter().filter_map(|n| n.to_str()).map(String::from));

    let lire = |racine: &Path, nom: &str| -> io::Result<Option<String>> {
        if !copie::ordinaire(racine, nom.as_ref())? {
            return Ok(None);
        }
        Ok(Some(memoire::empreinte(&fs::read(racine.join(nom))?)))
    };
    let (mut a_ecrire, mut conflits) = (Vec::new(), Vec::new());
    for nom in noms.into_iter().filter(|nom| !suivi::est_du_suivi(nom)) {
        let du_ticket = lire(source, &nom)?;
        let du_projet = lire(principale, &nom)?;
        let au_depart = depart.memoire.get(&nom);
        if du_ticket == du_projet {
        } else if du_projet.as_ref() == au_depart {
            a_ecrire.push(nom);
        } else if du_ticket.as_ref() != au_depart {
            // Les durées et les journaux ne bloquent jamais : ceux du ticket passent.
            let libre = nom.starts_with("factory/durees/")
                || nom == "factory/suivis/tests.js"
                || JOURNAUX.contains(&nom.as_str());
            if !libre {
                conflits.push(nom);
            } else if du_ticket.is_some() {
                a_ecrire.push(nom);
            }
        }
    }
    if conflits.is_empty() {
        return Ok(a_ecrire);
    }
    Err(Blocage(format!(
        "des fichiers de {}/ ont changé depuis le départ du ticket : {}. {REPARTIR}",
        memoire::DOSSIER,
        cinq(&conflits)
    )))
}

/// Les cinq premiers noms, puis le nombre des autres.
fn cinq(noms: &[String]) -> String {
    let premiers = noms[..noms.len().min(5)].join(", ");
    match noms.len().saturating_sub(5) {
        0 => premiers,
        autres => format!("{premiers} et {autres} autres"),
    }
}

/// Les fichiers qui changent d'un commit à l'autre, avec leur lettre : `A`, `D`, `M` ou `T`.
fn changements(projet: &Path, de: &str, a: &str) -> Result<Vec<(u8, PathBuf)>, Erreur> {
    let args = ["diff", "--name-status", "-z", "--no-renames", de, a];
    let sortie = tickets::git_reussi(projet, &args)?;
    let mut champs = copie::noms(&sortie);
    let mut changes = Vec::new();
    while let (Some(etat), Some(nom)) = (champs.next(), champs.next()) {
        let etat = etat.as_os_str().as_encoded_bytes();
        changes.push((etat.first().copied().unwrap_or_default(), nom));
    }
    Ok(changes)
}

/// Au lancement, avant toute session : finit ou annule le retour qu'une note dit commencé. Ramené,
/// sa note reste jusqu'à `oublier`.
pub fn reprendre_le_retour(copie: &Copie, projet: &Path) -> Result<Option<Reprise>, Erreur> {
    if !tickets::a_un_depot(projet) {
        return Ok(None);
    }
    // La copie d'un projet déplacé, avec sa note.
    drop(copie.retrouver()?);
    let Some(note) = copie.tenue().lire(NOTE)? else {
        return Ok(None);
    };
    let note: Note = serde_json::from_str(&note).map_err(io::Error::from)?;
    let id = note.ticket;
    // Son travail a pu être effacé depuis : rien n'est à refaire.
    if note.fini {
        return Ok(Some(Reprise::Ramene(id)));
    }
    let lire_la_tete = || copie.commit_de(&format!("refs/heads/{}", note.branche));
    let mut tete = lire_la_tete()?;
    if tete.as_ref() == Some(&note.depart) || tete.as_ref() == Some(&note.arrivee) {
        liberer_les_verrous(projet, &note.branche)?;
        // Un git resté en marche a pu finir son avance pendant l'attente.
        tete = lire_la_tete()?;
    }
    let au_depart = tete.as_ref() == Some(&note.depart);
    let code_la = note.depart != note.arrivee && tete.as_ref() == Some(&note.arrivee);
    if au_depart
        && note.depart != note.arrivee
        && copie.branche().ok().as_ref() == Some(&note.branche)
    {
        remettre(projet, &note)?;
    }
    let branche = format!("refs/heads/{}", copie::nom_de_branche(id));
    let perdu = copie.memoire_de(id).is_none() || copie.commit_de(&branche)?.is_none();
    if perdu && !code_la {
        oublier(copie)?;
        return Ok(Some(Reprise::Annule(id)));
    }
    Ok(Some(match ramener(copie, projet, id) {
        Ok(()) => Reprise::Ramene(id),
        Err(blocage) => Reprise::Bloque(id, blocage),
    }))
}

/// Retire les verrous qu'un git tué avec Kabiri a laissés, après lui avoir laissé le temps de
/// finir.
fn liberer_les_verrous(projet: &Path, branche: &str) -> Result<(), Erreur> {
    let reference = format!("refs/heads/{branche}.lock");
    let mut args = vec!["rev-parse"];
    for verrou in ["index.lock", "HEAD.lock", "ORIG_HEAD.lock", &reference] {
        args.extend(["--git-path", verrou]);
    }
    let sortie = tickets::git_reussi(projet, &args)?;
    let verrous: Vec<PathBuf> = String::from_utf8_lossy(&sortie)
        .lines()
        .map(|verrou| projet.join(verrou))
        .collect();
    let limite = Instant::now() + ATTENTE_DE_GIT;
    while verrous.iter().any(|v| v.exists()) && Instant::now() < limite {
        sleep(Duration::from_millis(50));
    }
    for verrou in verrous {
        copie::effacer(&verrou)?;
    }
    Ok(())
}

/// Remet au départ les fichiers que git avait commencé à écrire : identiques à ceux de l'arrivée,
/// absents, vides ou à moitié écrits. Un seul fichier d'une autre main, et rien n'est touché.
fn remettre(projet: &Path, note: &Note) -> Result<(), Erreur> {
    let mut ajoutes = BTreeMap::new();
    let mut autres = Vec::new();
    for (etat, nom) in changements(projet, &note.depart, &note.arrivee)? {
        let present = contenu(projet, &nom)?;
        if let Some((contenu, lien)) = &present {
            let au = |commit: &str| -> Result<Vec<u8>, Erreur> {
                let objet = format!("{commit}:{}", nom.display());
                // Comme git l'écrit : fins de ligne et filtres compris ; un lien tel quel.
                let forme = if *lien { "blob" } else { "--filters" };
                tickets::git_reussi(projet, &["cat-file", forme, &objet])
            };
            let de_git = (etat != b'A' && au(&note.depart)? == *contenu)
                || (etat != b'D' && au(&note.arrivee)?.starts_with(contenu));
            if !de_git {
                return Ok(());
            }
        }
        if etat == b'A' {
            ajoutes.insert(nom, present.is_some());
        } else {
            autres.push(nom);
        }
    }
    for (nom, present) in &ajoutes {
        if *present {
            copie::effacer(&projet.join(nom))?;
            // Ses dossiers, s'ils restent vides.
            for dossier in nom.ancestors().skip(1) {
                if dossier.as_os_str().is_empty() || fs::remove_dir(projet.join(dossier)).is_err() {
                    break;
                }
            }
        }
    }
    let ajoutes: Vec<PathBuf> = ajoutes.into_keys().collect();
    // Sans aucun nom, rien n'est lancé : `reset` remettrait tout.
    for (commande, noms) in [("reset", ajoutes), ("checkout", autres)] {
        let args = [commande, "--quiet", &note.depart];
        copie::sans_hooks_par_lots(projet, &args, &noms)?;
    }
    Ok(())
}

/// Le contenu du fichier ou la cible du lien `nom`, et si c'en est un ; rien s'il n'est pas là,
/// ou derrière autre chose qu'un dossier.
fn contenu(projet: &Path, nom: &Path) -> io::Result<Option<(Vec<u8>, bool)>> {
    let derriere = nom
        .ancestors()
        .skip(1)
        .any(|d| projet.join(d).symlink_metadata().is_ok_and(|m| !m.is_dir()));
    let chemin = projet.join(nom);
    let Ok(infos) = chemin.symlink_metadata() else {
        return Ok(None);
    };
    if derriere || infos.is_dir() {
        Ok(None)
    } else if infos.is_symlink() {
        let cible = fs::read_link(chemin)?.into_os_string().into_encoded_bytes();
        Ok(Some((cible, true)))
    } else {
        Ok(Some((fs::read(chemin)?, false)))
    }
}

/// Efface la note, une fois le ticket rangé.
pub fn oublier(copie: &Copie) -> io::Result<()> {
    copie.tenue().supprimer(NOTE)
}

/// Porte dans le projet le suivi et l'historique du ticket `id`, à chacune de ses fins.
pub fn reporter_le_suivi(copie: &Copie, projet: &Path, id: u64) -> Result<(), Erreur> {
    if let Some(gardee) = copie.memoire_de(id) {
        suivi::reporter(&gardee, &Memoire::de(projet))?;
    }
    Ok(())
}

fn arret(etape: &str) {
    if std::env::var(ARRET).is_ok_and(|voulue| voulue == etape) {
        std::process::exit(137);
    }
}
