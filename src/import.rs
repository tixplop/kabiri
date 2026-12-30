//! Reprise d'un projet simple-factory : sa mémoire, `../project/`, est proposée puis copiée dans
//! `.kabiri/`. La copie se fait à part, puis prend sa place par renommage ; ce qui s'y trouvait
//! déjà est mis de côté, jamais effacé.

use std::fs::{self, File, FileTimes};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::memoire::{DOSSIER, Memoire};
use crate::questions::PREFIXE_REPONSE;
use crate::tickets::{self, Erreur, Kanban};
use crate::{projet, rapports};

/// Les dossiers de la mémoire. `factory`, qui contient le plan, est mis en place en dernier : tant
/// qu'il manque, l'import est proposé de nouveau.
const DOSSIERS: [&str; 3] = [rapports::DOSSIER, "specs", "factory"];
const PROVISOIRE: &str = "import.tmp";
const VERROU: &str = "import.lock";

/// Ce que la page montre de la mémoire à importer.
#[derive(Debug, Serialize)]
pub struct Proposition {
    /// La dernière version livrée, s'il y en a une.
    version: Option<String>,
    exigences: usize,
    tickets: usize,
    rapports: usize,
    /// Ce que `.kabiri/` contient déjà et que l'import mettra de côté.
    de_cote: Option<DeCote>,
}

#[derive(Debug, Serialize)]
struct DeCote {
    dossiers: Vec<&'static str>,
    vers: String,
}

/// L'ancienne mémoire à importer : celle du produit de ce dossier, quand `.kabiri/` n'en a pas.
fn ancienne(memoire: &Memoire) -> Option<PathBuf> {
    if memoire.a_un_produit() {
        return None;
    }
    let ancienne = projet::ancienne_memoire(memoire.projet());
    let plan = fs::read_to_string(ancienne.join("factory/plan.md")).ok()?;
    let produit = plan
        .lines()
        .find_map(|ligne| ligne.strip_prefix("Produit:"))?
        .split_whitespace()
        .next()?;
    (memoire.projet().file_name()?.to_str()? == produit).then_some(ancienne)
}

pub fn possible(memoire: &Memoire) -> bool {
    ancienne(memoire).is_some()
}

pub fn proposition(memoire: &Memoire) -> Option<Proposition> {
    let ancienne = ancienne(memoire)?;
    // Un fichier absent ou illisible compte pour rien.
    let lire =
        |nom: &str| fs::read_to_string(ancienne.join("factory").join(nom)).unwrap_or_default();
    let kanban: Value = serde_json::from_str(&lire("suivis/kanban.json")).unwrap_or_default();
    let historique = lire("suivis/historique.js");
    let version = tickets::commandes_passees(&historique)
        .rev()
        .find_map(|commande| commande["version"].as_str().map(String::from));
    Some(Proposition {
        version,
        exigences: lire("spec.md")
            .lines()
            .filter(|ligne| ligne.starts_with("### REQ-"))
            .count(),
        tickets: kanban["tickets"].as_array().map_or(0, Vec::len),
        rapports: rapports::noms(&ancienne.join(rapports::DOSSIER)).len(),
        de_cote: de_cote(&ancienne, memoire),
    })
}

fn de_cote(ancienne: &Path, memoire: &Memoire) -> Option<DeCote> {
    let dossiers: Vec<_> = DOSSIERS
        .into_iter()
        .filter(|nom| ancienne.join(nom).is_dir() && a_du_contenu(&memoire.chemin(nom)))
        .collect();
    (!dossiers.is_empty()).then(|| DeCote {
        dossiers,
        vers: format!("{DOSSIER}/{}", nom_de_cote(memoire)),
    })
}

/// Vrai si le dossier contient autre chose que des verrous ; dans le doute, vrai.
fn a_du_contenu(dossier: &Path) -> bool {
    match fs::read_dir(dossier) {
        Ok(entrees) => entrees.into_iter().any(|entree| {
            entree.map_or(true, |entree| {
                !ecarte(&entree.file_name().to_string_lossy())
                    && (!entree.path().is_dir() || a_du_contenu(&entree.path()))
            })
        }),
        Err(e) => e.kind() != ErrorKind::NotFound,
    }
}

/// Le nom daté d'une mise de côté qui n'en écrase aucune.
fn nom_de_cote(memoire: &Memoire) -> String {
    let base = format!("avant-import-{}", &tickets::maintenant()[..10]);
    let mut nom = base.clone();
    let mut rang = 1;
    while memoire.chemin(&nom).symlink_metadata().is_ok() {
        rang += 1;
        nom = format!("{base}-{rang}");
    }
    nom
}

/// Ce qu'aucun lien de l'ancienne mémoire ne doit quitter : le dossier parent du code, chemin
/// réel, qui contient `project/` et le code.
struct Limite<'a> {
    code: &'a Path,
    parent: PathBuf,
}

impl<'a> Limite<'a> {
    fn du(code: &'a Path) -> std::io::Result<Self> {
        let mut parent = fs::canonicalize(code)?;
        parent.pop();
        Ok(Self { code, parent })
    }

    /// Refuse un chemin qui mène hors de la limite, en le nommant depuis le code.
    fn verifier(&self, chemin: &Path) -> Result<(), Erreur> {
        if fs::canonicalize(chemin)?.starts_with(&self.parent) {
            return Ok(());
        }
        let nom = chemin.strip_prefix(self.code).unwrap_or(chemin);
        Err(Erreur::refus(format!(
            "le lien {} mène hors du dossier qui contient project/ et ton code. Remplace-le par \
             le vrai fichier ou dossier, puis réessaie",
            nom.display()
        )))
    }
}

/// Copie l'ancienne mémoire dans `.kabiri/` ; une erreur n'y laisse rien.
pub fn importer(memoire: &Memoire) -> Result<(), Erreur> {
    // Deux appareils peuvent le demander en même temps.
    let _seul = memoire.attendre_verrou(VERROU)?;
    let ancienne = ancienne(memoire).ok_or_else(|| Erreur::refus("aucun projet à importer"))?;
    let provisoire = memoire.chemin(PROVISOIRE);
    // Le reste d'une copie coupée.
    effacer(&provisoire)?;
    let fait = fs::create_dir(&provisoire)
        .map_err(|e| Erreur::Panne(e.to_string()))
        .and_then(|()| {
            let limite = Limite::du(memoire.projet())?;
            // `project/` peut être lui-même un lien.
            limite.verifier(&ancienne)?;
            // Les dossiers en cours de copie, contre les liens qui y reviennent.
            let mut chaine = vec![fs::canonicalize(&ancienne)?];
            for nom in DOSSIERS {
                let source = ancienne.join(nom);
                if source.is_dir() {
                    copier(&source, &provisoire.join(nom), &limite, &mut chaine)?;
                }
            }
            verifier_le_kanban(&provisoire)?;
            // Sur la copie, avant qu'elle prenne sa place : aucun ticket ne démarre seul.
            tickets::tout_remettre_a_trier(&Memoire::dans(provisoire.clone()))
                .map_err(Erreur::Panne)?;
            installer(&provisoire, memoire)
        });
    let _ = effacer(&provisoire);
    fait
}

/// Un kanban que Kabiri ne lirait pas arrête l'import avant que rien ne soit en place.
fn verifier_le_kanban(provisoire: &Path) -> Result<(), Erreur> {
    let illisible =
        || Erreur::refus("../project/factory/suivis/kanban.json est illisible : corrige-le");
    match fs::read_to_string(provisoire.join("factory/suivis/kanban.json")) {
        Ok(texte) => serde_json::from_str::<Kanban>(&texte)
            .map(drop)
            .map_err(|_| illisible()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(_) => Err(illisible()),
    }
}

/// Met chaque dossier copié à sa place, et de côté celui qui s'y trouvait ; en cas d'échec,
/// remet tout comme avant.
fn installer(provisoire: &Path, memoire: &Memoire) -> Result<(), Erreur> {
    let cote = memoire.chemin(&nom_de_cote(memoire));
    let mut faits: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    for nom in DOSSIERS {
        let (source, place) = (provisoire.join(nom), memoire.chemin(nom));
        if !source.is_dir() {
            continue;
        }
        let range = a_du_contenu(&place).then(|| cote.join(nom));
        let libere = match &range {
            Some(range) => fs::create_dir_all(&cote)
                .and_then(|()| fs::rename(&place, range))
                .map_err(Erreur::from),
            None => effacer(&place),
        };
        if libere.is_ok() {
            faits.push((place.clone(), range));
        }
        if let Err(e) = libere.and_then(|()| fs::rename(&source, &place).map_err(Into::into)) {
            for (place, range) in faits {
                let _ = effacer(&place);
                if let Some(range) = range {
                    let _ = fs::rename(range, place);
                }
            }
            // Seulement s'il est vide : rien de ce qui y reste n'est perdu.
            let _ = fs::remove_dir(&cote);
            return Err(e);
        }
    }
    Ok(())
}

/// Efface un dossier ; qu'il n'existe pas n'est pas une erreur.
fn effacer(dossier: &Path) -> Result<(), Erreur> {
    match fs::remove_dir_all(dossier) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Verrous et réponses n'ont de sens que pour les processus qui les ont écrits.
fn ecarte(nom: &str) -> bool {
    nom.starts_with(PREFIXE_REPONSE)
        || (nom.starts_with('.') && (nom.ends_with(".lock") || nom.ends_with(".lock.d")))
}

/// Copie un dossier ou un fichier, en suivant les liens ; un lien qui sort de la limite est refusé.
/// La copie n'en contient aucun, pour que Kabiri n'écrive jamais dans l'ancienne mémoire. Un lien
/// qui ne mène à rien ou qui revient sur un dossier en cours de copie, et tout autre genre
/// d'entrée (tube, socket), sont laissés.
fn copier(
    source: &Path,
    copie: &Path,
    limite: &Limite,
    chaine: &mut Vec<PathBuf>,
) -> Result<(), Erreur> {
    let echec = |e: std::io::Error| {
        Erreur::Panne(format!("impossible de copier {} ({e})", source.display()))
    };
    let infos = match fs::metadata(source) {
        Ok(infos) => infos,
        Err(e) if e.kind() != ErrorKind::PermissionDenied && source.is_symlink() => return Ok(()),
        Err(e) => return Err(echec(e)),
    };
    // Avant toute lecture.
    if source.is_symlink() {
        limite.verifier(source)?;
    }
    if infos.is_dir() {
        let reel = fs::canonicalize(source).map_err(echec)?;
        if chaine.iter().any(|dossier| dossier.starts_with(&reel)) {
            return Ok(());
        }
        fs::create_dir(copie).map_err(echec)?;
        chaine.push(reel);
        for entree in fs::read_dir(source).map_err(echec)? {
            let nom = entree.map_err(echec)?.file_name();
            if !ecarte(&nom.to_string_lossy()) {
                copier(&source.join(&nom), &copie.join(&nom), limite, chaine)?;
            }
        }
        chaine.pop();
    } else if infos.is_file() {
        let octets = fs::read(source).map_err(echec)?;
        // Un fichier texte : de l'UTF-8 sans octet nul.
        let texte = std::str::from_utf8(&octets)
            .ok()
            .filter(|t| !t.contains('\0'));
        let recrit = texte.map(reecrire);
        fs::write(copie, recrit.as_ref().map_or(&octets[..], |t| t.as_bytes())).map_err(echec)?;
        // La date départage les rapports d'un même jour.
        let dates = FileTimes::new().set_modified(infos.modified().map_err(echec)?);
        File::options()
            .write(true)
            .open(copie)
            .and_then(|fichier| fichier.set_times(dates))
            .map_err(echec)?;
        fs::set_permissions(copie, infos.permissions()).map_err(echec)?;
    }
    Ok(())
}

/// Les chemins `project/…` de l'ancienne mémoire deviennent `.kabiri/…`, qu'ils partent du code
/// (`../project/…`) ou de la racine de l'ancien projet. Un autre dossier `project/` reste.
fn reecrire(texte: &str) -> String {
    const ANCIEN: &str = "project/";
    let nom = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    // Rien avant qui prolonge le chemin ; `\n` d'un texte JSON compte pour un blanc.
    let debute = |avant: &str| {
        avant.ends_with("\\n")
            || avant.ends_with("\\t")
            || !avant.ends_with(|c| nom(c) || c == '.' || c == '/')
    };
    let mut recrit = String::with_capacity(texte.len());
    let mut copie = 0;
    for (i, _) in texte.match_indices(ANCIEN) {
        let suite = &texte[i + ANCIEN.len()..];
        let memoire = DOSSIERS
            .iter()
            .any(|d| suite.strip_prefix(d).is_some_and(|r| !r.starts_with(nom)));
        let avant = &texte[..i];
        let avant = avant.strip_suffix("../").unwrap_or(avant);
        if memoire && debute(avant) {
            recrit.push_str(&texte[copie..avant.len()]);
            recrit.push_str(DOSSIER);
            recrit.push('/');
            copie = i + ANCIEN.len();
        }
    }
    recrit.push_str(&texte[copie..]);
    recrit
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[test]
    fn REQ008_AC2_seuls_les_chemins_de_l_ancienne_memoire_sont_recrits() {
        for (avant, apres) in [
            ("project/factory/plan.md", ".kabiri/factory/plan.md"),
            ("`project/reviews/r.md`.", "`.kabiri/reviews/r.md`."),
            ("(../project/specs/p.md)", "(.kabiri/specs/p.md)"),
            (r"a\nproject/factory", r"a\n.kabiri/factory"),
            (
                "é project/factory, project/specs.",
                "é .kabiri/factory, .kabiri/specs.",
            ),
        ] {
            assert_eq!(reecrire(avant), apres);
        }
        for garde in [
            "my-project/factory/a",
            "src/project/factory",
            "/home/x/project/factory",
            "../../project/factory",
            "project/src/main.rs",
            "project/factory_bot",
            "project/",
        ] {
            assert_eq!(reecrire(garde), garde);
        }
    }
}
