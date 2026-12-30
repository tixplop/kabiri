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

/// Ce qu'a fait un retour sans blocage.
#[derive(Debug, PartialEq)]
pub enum Retour {
    Ramene,
    /// Le projet a changé depuis le départ du ticket : la fusion passe d'abord.
    AFusionner,
}

/// Ce qu'est devenu au lancement un retour coupé, avec son ticket.
#[derive(Debug)]
pub enum Reprise {
    Ramene(u64),
    /// Le travail du ticket n'est plus là et le code n'avait pas avancé.
    Annule(u64),
    /// Le traitement le reprend : il fusionne d'abord.
    AFusionner(u64),
    Bloque(u64, Blocage),
}

/// Amène le code du ticket `id` dans le projet, puis sa mémoire ; le kanban ne change pas. Bloqué
/// ou à fusionner, rien n'est écrasé.
pub fn ramener(copie: &Copie, projet: &Path, id: u64) -> Result<Retour, Blocage> {
    let resultat = essayer(copie, projet, id);
    if !matches!(resultat, Ok(Retour::Ramene)) {
        // Restée là, la note referait ce retour au lancement.
        let _ = oublier(copie);
    }
    resultat
}

fn essayer(copie: &Copie, projet: &Path, id: u64) -> Result<Retour, Blocage> {
    let Trajet {
        depart,
        arrivee,
        tete,
        code_la,
    } = trajet(copie, id)?;
    let gardee = copie
        .memoire_de(id)
        .ok_or_else(|| Erreur::refus("la mémoire du ticket n'est plus là"))?;
    let source = gardee.chemin("");
    let principale = Memoire::de(projet);
    let avancee = !code_la && tete.as_ref().is_some_and(|t| *t != depart.commit);
    // Code déjà arrivé compris : la mémoire ne va pas sur une branche qui ne l'a pas.
    let tete = sur_la_branche(copie, &depart, tete)?;
    if !code_la {
        controler_le_code(copie, projet, &depart, &tete, &arrivee)?;
    }
    if avancee || memoire_a_ecrire(&source, &principale.chemin(""), &depart, code_la)?.is_none() {
        return Ok(Retour::AFusionner);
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
    let Some(a_ecrire) = memoire_a_ecrire(&source, &principale.chemin(""), &depart, true)? else {
        return Ok(Retour::AFusionner);
    };
    for nom in a_ecrire {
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
    Ok(Retour::Ramene)
}

fn noter(copie: &Copie, note: &Note) -> io::Result<()> {
    let note = serde_json::to_string(note)?;
    copie.tenue().ecrire(NOTE, &note, 0o600)
}

const REPARTIR: &str =
    "Clique sur « Repartir de zéro », dans le ticket, pour le refaire depuis le projet à jour.";

/// Ce que le retour d'un ticket ferait avancer.
struct Trajet {
    depart: Depart,
    arrivee: String,
    /// Le dernier commit de la branche du projet, si elle est là.
    tete: Option<String>,
    /// Un retour coupé a pu avancer le code : seule la mémoire reste.
    code_la: bool,
}

/// Une branche réécrite passe avant tout autre blocage : seul « Repartir de zéro » en sort.
fn trajet(copie: &Copie, id: u64) -> Result<Trajet, Blocage> {
    let depart = copie.depart(id)?;
    let branche = copie::nom_de_branche(id);
    let mut arrivee = copie
        .commit_de(&format!("refs/heads/{branche}"))?
        .ok_or_else(|| Erreur::refus(format!("la branche {branche} n'est plus là")))?;
    // Sans commit propre, une fusion laisse la branche derrière le nouveau départ.
    if copie.est_dans(&arrivee, &depart.commit)? {
        arrivee = depart.commit.clone();
    }
    let tete = copie.commit_de(&format!("refs/heads/{}", depart.branche))?;
    if let Some(tete) = &tete
        && !copie.est_dans(&depart.commit, tete)?
    {
        return Err(Blocage(format!(
            "la branche {} a été réécrite : elle ne contient plus le départ du ticket. {REPARTIR}",
            depart.branche
        )));
    }
    let code_la = arrivee != depart.commit && tete.as_ref() == Some(&arrivee);
    Ok(Trajet {
        depart,
        arrivee,
        tete,
        code_la,
    })
}

/// Le dernier commit de la branche de départ, si le projet y est toujours.
fn sur_la_branche(copie: &Copie, depart: &Depart, tete: Option<String>) -> Result<String, Blocage> {
    tete.filter(|_| copie.branche().ok().as_ref() == Some(&depart.branche))
        .ok_or_else(|| {
            Blocage(format!(
                "le projet n'est plus sur la branche {}. Reviens dessus, puis remets le ticket dans « Prêt ».",
                depart.branche
            ))
        })
}

/// Les contrôles du retour, avant ou après la fusion, sans rien ramener. Un projet qui a avancé et
/// une mémoire changée les passent.
pub fn controler(copie: &Copie, projet: &Path, id: u64) -> Result<(), Blocage> {
    let trajet = trajet(copie, id)?;
    let tete = sur_la_branche(copie, &trajet.depart, trajet.tete)?;
    if !trajet.code_la {
        controler_le_code(copie, projet, &trajet.depart, &tete, &trajet.arrivee)?;
    }
    Ok(())
}

/// Le projet est propre, et rien d'ignoré n'y serait remplacé par ce qui arrive sur `tete`.
fn controler_le_code(
    copie: &Copie,
    projet: &Path,
    depart: &Depart,
    tete: &str,
    arrivee: &str,
) -> Result<(), Blocage> {
    let modifies = tickets::non_commites(projet)?;
    if !modifies.is_empty() {
        return Err(Blocage(format!(
            "des fichiers du projet ne sont pas commités : {}. Commite-les, ou mets-les de côté avec git stash -u, puis remets le ticket dans « Prêt ».",
            cinq(&modifies)
        )));
    }
    let mut changes = changements(projet, tete, arrivee)?;
    if !copie.est_dans(tete, arrivee)? {
        // Pas encore fusionné : un fichier que le projet a retiré depuis le départ n'arrive pas.
        let du_ticket: BTreeSet<PathBuf> = changements(projet, &depart.commit, arrivee)?
            .into_iter()
            .filter(|(etat, _)| *etat == b'A')
            .map(|(_, nom)| nom)
            .collect();
        changes.retain(|(etat, nom)| *etat != b'A' || du_ticket.contains(nom));
    }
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

/// Les fichiers de la mémoire du ticket à écrire ou à effacer dans celle du projet, ou rien si
/// les deux sont à réunir : un fichier changé des deux côtés, ou, le code pas encore arrivé,
/// changé par le projet seul. Le suivi et l'historique sont reportés à part.
fn memoire_a_ecrire(
    source: &Path,
    principale: &Path,
    depart: &Depart,
    code_la: bool,
) -> io::Result<Option<Vec<String>>> {
    let mut noms = noms_compares(depart, source)?;
    noms.extend(noms_compares(depart, principale)?);
    let mut a_ecrire = Vec::new();
    for nom in noms {
        let du_ticket = empreinte_de(source, &nom)?;
        let du_projet = empreinte_de(principale, &nom)?;
        let au_depart = depart.memoire.get(&nom);
        if du_ticket == du_projet {
        } else if du_projet.as_ref() == au_depart {
            a_ecrire.push(nom);
        } else if libre(&nom) {
            if du_ticket.as_ref() != au_depart && du_ticket.is_some() {
                a_ecrire.push(nom);
            }
        } else if !code_la || du_ticket.as_ref() != au_depart {
            return Ok(None);
        }
    }
    Ok(Some(a_ecrire))
}

/// Les fichiers de mémoire à comparer au départ : ceux qui en viennent et ceux de `racine`. Le
/// suivi et l'historique sont reportés à part.
pub(crate) fn noms_compares(depart: &Depart, racine: &Path) -> io::Result<BTreeSet<String>> {
    let du_depart = depart.memoire.keys().filter(|nom| copie::rendu(nom));
    let mut noms: BTreeSet<String> = du_depart.cloned().collect();
    noms.extend(copie::rendus(racine)?);
    noms.retain(|nom| !suivi::est_du_suivi(nom));
    Ok(noms)
}

/// L'empreinte du fichier de mémoire `nom`, s'il est là.
pub(crate) fn empreinte_de(racine: &Path, nom: &str) -> io::Result<Option<String>> {
    Ok(copie::lire(racine, nom)?.map(|contenu| memoire::empreinte(&contenu)))
}

/// Les durées et les journaux ne bloquent jamais un retour : ceux du ticket passent.
pub(crate) fn libre(nom: &str) -> bool {
    nom.starts_with("factory/durees/")
        || nom == "factory/suivis/tests.js"
        || copie::JOURNAUX.contains(&nom)
}

/// Les cinq premiers noms, puis le nombre des autres.
pub(crate) fn cinq(noms: &[String]) -> String {
    let premiers = noms[..noms.len().min(5)].join(", ");
    match noms.len().saturating_sub(5) {
        0 => premiers,
        1 => format!("{premiers} et 1 autre"),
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
    copie.retrouver()?;
    let Some(note) = copie.tenue().lire(NOTE)? else {
        return Ok(None);
    };
    let note: Note = serde_json::from_str(&note).map_err(io::Error::from)?;
    let id = note.ticket;
    let copie = &copie.celle_de(id);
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
        Ok(Retour::Ramene) => Reprise::Ramene(id),
        Ok(Retour::AFusionner) => Reprise::AFusionner(id),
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
