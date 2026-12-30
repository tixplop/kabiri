//! La copie de travail d'un projet (`git worktree`), dans le dossier d'état de l'utilisateur :
//! `kabiri/copies/<empreinte du chemin>/`, avec le code (`code/`, et sa mémoire `.kabiri/`), le
//! chemin de son projet, le ticket qui l'occupe et l'état de départ de chaque ticket.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs::{self, File, Permissions};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::memoire::{self, Memoire};
use crate::tickets::{self, Erreur};
use crate::{analyse, proposition, rapports};

/// Les seuls fichiers de la mémoire du projet que la copie reçoit, avec ceux de `DOSSIERS`,
/// l'analyse du ticket et la note de discussion dont il est né. Tout autre reste dehors.
const FICHIERS: [&str; 17] = [
    "factory/spec.md",
    "factory/spec-archive.md",
    "factory/plan.md",
    "factory/plan-archive.md",
    "factory/design.md",
    "factory/design-system.md",
    "factory/design-archive.md",
    "factory/design-proposal.md",
    "factory/decisions.md",
    "factory/preparation.md",
    "factory/prise-en-charge.tsv",
    "factory/relectures.tsv",
    "factory/suivis/suivi.json",
    "factory/suivis/suivi.js",
    "factory/suivis/suivi-precedent.json",
    "factory/suivis/historique.js",
    "factory/suivis/tests.js",
];
const DOSSIERS: [&str; 4] = [
    "factory/maquettes",
    "factory/durees",
    rapports::DOSSIER,
    "specs",
];

/// L'état de départ d'un ticket, gardé à côté de la copie.
#[derive(Serialize)]
struct Depart {
    branche: String,
    commit: String,
    /// L'empreinte de chaque fichier de mémoire reçu, par son chemin dans `.kabiri/`.
    memoire: BTreeMap<String, String>,
}

/// Le projet se développe dans une copie : il a son dépôt, un commit et aucun sous-module.
pub fn possible(projet: &Path) -> Result<bool, Erreur> {
    if !tickets::a_un_depot(projet) || !tickets::a_un_commit(projet)? {
        return Ok(false);
    }
    let arbre = tickets::git_reussi(projet, &["ls-tree", "-r", "-z", "--full-tree", "HEAD"])?;
    Ok(!arbre
        .split(|&octet| octet == 0)
        .any(|entree| entree.starts_with(b"160000 ")))
}

/// La copie de travail d'un projet.
pub struct Copie {
    projet: PathBuf,
    /// Le dossier des copies de tous les projets.
    copies: PathBuf,
    dossier: PathBuf,
}

impl Copie {
    /// `etat` est le dossier d'état de l'utilisateur.
    pub fn de(projet: &Path, etat: &Path) -> Self {
        let projet = reel(projet);
        let copies = etat.join("kabiri/copies");
        let dossier = copies.join(memoire::empreinte(projet.as_os_str().as_bytes()));
        Self {
            projet,
            copies,
            dossier,
        }
    }

    /// Le chemin de la copie.
    pub fn code(&self) -> PathBuf {
        self.dossier.join("code")
    }

    /// Prépare la copie pour un ticket neuf, au dernier commit de la branche du projet, avec sa
    /// branche et sa mémoire. Rend le verrou de la copie, tenu tant qu'il reste ouvert.
    pub fn preparer(&self, id: u64, discussion: Option<&str>) -> Result<File, Erreur> {
        let panne = |cause: Erreur| {
            Erreur::Panne(format!(
                "Impossible de préparer la copie de travail : {cause}"
            ))
        };
        let verrou = self.verrouiller().map_err(panne)?;
        // Lus sous le verrou, le départ est à jour ; et avant de toucher à la copie.
        let branche = self.branche()?;
        self.preparer_depuis(branche, id, discussion)
            .map_err(panne)?;
        Ok(verrou)
    }

    fn preparer_depuis(
        &self,
        branche: String,
        id: u64,
        discussion: Option<&str>,
    ) -> Result<(), Erreur> {
        let commit = tickets::dernier_commit(&self.projet)?
            .ok_or_else(|| Erreur::refus("le projet n'a aucun commit"))?;
        self.assurer(&commit)?;
        // Écrit en dernier : une préparation coupée ne laisse aucun occupant.
        Memoire::dans(self.dossier.clone()).supprimer("occupant")?;
        self.remettre_a_neuf(id, &commit)?;
        let memoire = self.copier_la_memoire(id, discussion)?;
        self.copier_les_inclus()?;
        let depart = Depart {
            branche,
            commit,
            memoire,
        };
        let note = format!("tickets/{id}");
        fs::create_dir_all(self.dossier.join(&note))?;
        let depart = serde_json::to_string(&depart).map_err(io::Error::from)?;
        let tenue = Memoire::dans(self.dossier.clone());
        tenue.ecrire(&format!("{note}/depart.json"), &depart, 0o600)?;
        tenue.ecrire("occupant", &id.to_string(), 0o600)?;
        Ok(())
    }

    /// La branche sur laquelle est le projet.
    fn branche(&self) -> Result<String, Erreur> {
        let sortie = tickets::git(&self.projet, &["symbolic-ref", "-q", "HEAD"])?;
        let reference = String::from_utf8_lossy(&sortie.stdout);
        reference
            .trim()
            .strip_prefix("refs/heads/")
            .map(String::from)
            .ok_or_else(|| {
                Erreur::refus(
                    "le projet n'est sur aucune branche : reviens sur une branche, puis réessaie",
                )
            })
    }

    /// Le dossier commun du dépôt du projet, qui note ses copies de travail.
    fn depot(&self) -> Result<PathBuf, Erreur> {
        let sortie = tickets::git_reussi(&self.projet, &["rev-parse", "--git-common-dir"])?;
        Ok(reel(&self.projet.join(chemin(sortie.trim_ascii_end()))))
    }

    /// Retrouve la copie d'un projet déplacé, puis prend le verrou de la copie et y note le
    /// projet à qui elle est.
    fn verrouiller(&self) -> Result<File, Erreur> {
        let repris = self.retrouver()?;
        fs::create_dir_all(&self.dossier)?;
        fs::set_permissions(&self.dossier, Permissions::from_mode(0o700))?;
        // Celui d'une copie reprise est déjà tenu : le reprendre bloquerait.
        let verrou = match repris {
            Some(verrou) => verrou,
            None => Memoire::dans(self.dossier.clone()).attendre_verrou("verrou")?,
        };
        // En octets, un chemin n'étant pas toujours du texte ; d'un seul coup, un chemin coupé
        // passerait pour un projet disparu.
        let provisoire = self.dossier.join("projet.tmp");
        fs::write(&provisoire, self.projet.as_os_str().as_bytes())?;
        fs::rename(&provisoire, self.dossier.join("projet"))?;
        Ok(verrou)
    }

    /// Les copies que le dépôt du projet note sous un autre nom que la sienne. Celle d'un projet
    /// qui n'est plus là est reprise, et son verrou rendu. Celle d'un projet encore là lui reste :
    /// un autre worktree du même dépôt n'y touche pas, et d'un projet recopié seule la note est
    /// retirée.
    fn retrouver(&self) -> Result<Option<File>, Erreur> {
        let mut repris = None;
        let notes = match fs::read_dir(self.depot()?.join("worktrees")) {
            Ok(notes) => notes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(repris),
            Err(e) => return Err(e.into()),
        };
        for note in notes {
            let note = note?.path();
            let Some(git) = lire_chemin(&note.join("gitdir"), b"", &note) else {
                continue;
            };
            let Some(code) = git.parent().filter(|code| code.ends_with("code")) else {
                continue;
            };
            let Some(ancien) = code.parent() else {
                continue;
            };
            let ici = |dossier: &Path| dossier.parent().map(reel) == Some(reel(&self.copies));
            if !ici(ancien) || ancien.file_name() == self.dossier.file_name() || !code.exists() {
                continue;
            }
            let nomme = lire_chemin(&code.join(".git"), b"gitdir: ", code).filter(|n| n.is_dir());
            if nomme.as_ref().is_some_and(|n| reel(n) != reel(&note)) {
                fs::remove_dir_all(&note)?;
                continue;
            }
            // Sans le chemin de son projet, rien ne dit qu'elle est abandonnée.
            let Ok(origine) = fs::read(ancien.join("projet")) else {
                continue;
            };
            if chemin(&origine).join(".git").exists() {
                // Sa note ne mène plus à sa copie : la garder bloquerait la branche du ticket.
                if nomme.is_none() {
                    fs::remove_dir_all(&note)?;
                }
            } else if !self.code().exists() {
                let verrou = Memoire::dans(ancien.to_path_buf()).attendre_verrou("verrou")?;
                // Il ne reste au plus que les traces d'un essai précédent.
                for reste in ["verrou", "projet"] {
                    let _ = fs::remove_file(self.dossier.join(reste));
                }
                let _ = fs::remove_dir(&self.dossier);
                fs::rename(ancien, &self.dossier)?;
                repris = Some(verrou);
            }
        }
        Ok(repris)
    }

    /// Le dossier que git tient pour la copie, si elle est bien une copie de ce projet : sans
    /// cela, une commande lancée dans `code/` pourrait agir sur un autre dépôt.
    fn admin(&self) -> Result<Option<PathBuf>, Erreur> {
        let code = self.code();
        let git = code.join(".git");
        let Some(admin) = lire_chemin(&git, b"gitdir: ", &code) else {
            return Ok(None);
        };
        let notes = self.depot()?.join("worktrees");
        let en_est = admin.parent().map(reel) == Some(notes)
            && admin.join("HEAD").is_file()
            && admin.join("commondir").is_file()
            && lire_chemin(&admin.join("gitdir"), b"", &admin)
                .is_some_and(|retour| reel(&retour) == reel(&git));
        Ok(en_est.then_some(admin))
    }

    /// Crée la copie, ou la recrée si elle n'est plus utilisable.
    fn assurer(&self, commit: &str) -> Result<(), Erreur> {
        let code = self.code();
        if self.admin()?.is_some() {
            return Ok(());
        }
        let ou = texte(&code)?;
        if code.exists() {
            // Le projet a été déplacé ; un échec mène à une copie neuve.
            let _ = tickets::git(&self.projet, &["worktree", "repair", ou])?;
            if self.admin()?.is_some() {
                return Ok(());
            }
        }
        effacer(&code)?;
        // Deux `-f` : la note d'une création coupée est verrouillée.
        let ajout = [
            "worktree", "add", "-f", "-f", "--quiet", "--detach", ou, commit,
        ];
        sans_hooks(&self.projet, &ajout)?;
        Ok(())
    }

    /// La copie à l'état exact du commit, sur la branche du ticket ; les fichiers ignorés restent.
    fn remettre_a_neuf(&self, id: u64, commit: &str) -> Result<(), Erreur> {
        let code = self.code();
        let admin = self
            .admin()?
            .ok_or_else(|| Erreur::Panne("la copie n'est pas reconnue par git".into()))?;
        // Laissé par un git arrêté net : personne d'autre ne travaille ici sous le verrou.
        effacer(&admin.join("index.lock"))?;
        let branche = format!("kabiri/ticket-{id}");
        for commande in [
            &["update-ref", "--no-deref", "HEAD", commit][..],
            &["reset", "--quiet", "--hard", commit],
            // Deux `-f` : un dépôt imbriqué résiste à un seul.
            &["clean", "--quiet", "-ffd"],
            &["checkout", "--quiet", "-B", &branche, commit],
        ] {
            sans_hooks(&code, commande)?;
        }
        Ok(())
    }

    /// Remplace la mémoire de la copie par les fichiers permis de celle du projet ; rend leurs
    /// empreintes.
    fn copier_la_memoire(
        &self,
        id: u64,
        discussion: Option<&str>,
    ) -> Result<BTreeMap<String, String>, Erreur> {
        let source = Memoire::de(&self.projet);
        let code = self.code();
        let cible = Memoire::de(&code);
        effacer(&cible.chemin(""))?;
        cible.preparer()?;

        let mut noms: Vec<PathBuf> = FICHIERS.iter().map(PathBuf::from).collect();
        noms.push(analyse::fichier(id).into());
        // Un nom seul : le kanban a pu être retouché à la main.
        if let Some(note) = discussion.filter(|n| Path::new(n).file_name() == Some(OsStr::new(n))) {
            noms.push(Path::new(proposition::DOSSIER).join(note));
        }
        for dossier in DOSSIERS {
            lister(&source.chemin(""), Path::new(dossier), &mut noms)?;
        }

        let mut empreintes = BTreeMap::new();
        for nom in noms {
            if copier(&source.chemin(""), &cible.chemin(""), &nom)? {
                let contenu = fs::read(cible.chemin("").join(&nom))?;
                empreintes.insert(texte(&nom)?.to_string(), memoire::empreinte(&contenu));
            }
        }
        Ok(empreintes)
    }

    /// Les fichiers que `.worktreeinclude` désigne et que git ignore.
    fn copier_les_inclus(&self) -> Result<(), Erreur> {
        let liste = self.projet.join(".worktreeinclude");
        if !liste.is_file() {
            return Ok(());
        }
        let lister = |dossier: &Path, args: &[&str]| -> Result<BTreeSet<PathBuf>, Erreur> {
            let args = [&["ls-files", "-z"], args].concat();
            let sortie = tickets::git_reussi(dossier, &args)?;
            let noms = sortie.split(|&octet| octet == 0);
            Ok(noms.filter(|nom| !nom.is_empty()).map(chemin).collect())
        };
        let exclus = format!("--exclude-from={}", texte(&liste)?);
        let designes = lister(&self.projet, &["--others", "--ignored", &exclus])?;
        let ignores = lister(
            &self.projet,
            &["--others", "--ignored", "--exclude-standard"],
        )?;
        let code = self.code();
        // Suivi au commit de départ, même s'il ne l'est plus dans le projet.
        let suivis = lister(&code, &[])?;
        for nom in designes.intersection(&ignores) {
            if !nom.starts_with(memoire::DOSSIER) && !suivis.contains(nom) {
                copier(&self.projet, &code, nom)?;
            }
        }
        Ok(())
    }
}

/// `git` sans lancer les hooks du dépôt.
fn sans_hooks(dossier: &Path, args: &[&str]) -> Result<Vec<u8>, Erreur> {
    let args = [&["-c", "core.hooksPath=/dev/null"], args].concat();
    tickets::git_reussi(dossier, &args)
}

/// Le chemin réel, ou tel quel s'il n'existe pas.
fn reel(chemin: &Path) -> PathBuf {
    fs::canonicalize(chemin).unwrap_or_else(|_| chemin.to_path_buf())
}

fn chemin(octets: &[u8]) -> PathBuf {
    OsStr::from_bytes(octets).into()
}

fn texte(chemin: &Path) -> Result<&str, Erreur> {
    chemin
        .to_str()
        .ok_or_else(|| Erreur::Panne(format!("chemin illisible : {}", chemin.display())))
}

/// Le chemin écrit après `tete` dans ce fichier de git, relatif à `base` ; aucun s'il n'est pas lu.
fn lire_chemin(fichier: &Path, tete: &[u8], base: &Path) -> Option<PathBuf> {
    let contenu = fs::read(fichier).ok()?;
    let lu = contenu.trim_ascii_end().strip_prefix(tete)?;
    Some(base.join(chemin(lu)))
}

/// Efface un dossier, un fichier ou un lien, sans suivre celui-ci ; absent, rien à faire.
fn effacer(chemin: &Path) -> io::Result<()> {
    // Sans le `/` final, qui ferait suivre un lien.
    let chemin: PathBuf = chemin.components().collect();
    let resultat = match chemin.symlink_metadata() {
        Ok(infos) if infos.is_dir() => fs::remove_dir_all(&chemin),
        Ok(_) => fs::remove_file(&chemin),
        Err(e) => Err(e),
    };
    match resultat {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Ajoute les fichiers ordinaires sous `racine/dossier`, sans traverser de lien.
fn lister(racine: &Path, dossier: &Path, noms: &mut Vec<PathBuf>) -> io::Result<()> {
    if !racine
        .join(dossier)
        .symlink_metadata()
        .is_ok_and(|m| m.is_dir())
    {
        return Ok(());
    }
    for entree in fs::read_dir(racine.join(dossier))? {
        let entree = entree?;
        let nom = dossier.join(entree.file_name());
        if entree.file_type()?.is_dir() {
            lister(racine, &nom, noms)?;
        } else {
            noms.push(nom);
        }
    }
    Ok(())
}

/// Copie `nom` d'une racine à l'autre, si c'est un fichier ordinaire atteint sans lien et que sa
/// place n'est pas derrière un lien. Dit s'il a été copié.
fn copier(depuis: &Path, vers: &Path, nom: &Path) -> io::Result<bool> {
    let mut source = depuis.to_path_buf();
    let mut ordinaire = false;
    for partie in nom.components() {
        source.push(partie);
        match source.symlink_metadata() {
            Ok(infos) if !infos.is_symlink() => ordinaire = infos.is_file(),
            Ok(_) => return Ok(false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        }
    }
    if !ordinaire {
        return Ok(false);
    }
    let mut cible = vers.to_path_buf();
    for partie in nom.parent().into_iter().flat_map(Path::components) {
        cible.push(partie);
        match cible.symlink_metadata() {
            Ok(infos) if infos.is_dir() => {}
            Ok(_) => return Ok(false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => fs::create_dir(&cible)?,
            Err(e) => return Err(e),
        }
    }
    let cible = vers.join(nom);
    if cible.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Ok(false);
    }
    // Un lien resté là serait suivi par la copie.
    effacer(&cible)?;
    fs::copy(source, cible)?;
    Ok(true)
}
