//! Les copies de travail d'un projet (`git worktree`), dans le dossier d'état de l'utilisateur :
//! `kabiri/copies/<empreinte du chemin>/`, avec deux emplacements au plus — le code (`code/` puis
//! `code-2/`, et sa mémoire `.kabiri/`), son verrou et le ticket qui l'occupe —, et en commun le
//! chemin du projet et le travail et l'état de départ de chaque ticket.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs::{self, File, Permissions};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::memoire::{self, Memoire};
use crate::tickets::{self, Erreur, Statut, Ticket};
use crate::{analyse, claude, factory, fusion, proposition, rapports};

/// Les seuls fichiers de la mémoire du projet que la copie reçoit, avec ceux de `DOSSIERS`,
/// l'analyse du ticket et la note de discussion dont il est né. Tout autre reste dehors.
pub(crate) const FICHIERS: [&str; 17] = [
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
pub(crate) const DOSSIERS: [&str; 4] = [
    "factory/maquettes",
    "factory/durees",
    rapports::DOSSIER,
    "specs",
];

/// Les journaux de test, que la copie ne reçoit pas mais rend.
pub(crate) const JOURNAUX: [&str; 2] = ["factory/last-test.log", "factory/full-test.log"];

/// Un retour peut rendre au projet le fichier de mémoire `nom`.
pub(crate) fn rendu(nom: &str) -> bool {
    FICHIERS.contains(&nom)
        || DOSSIERS
            .iter()
            .any(|dossier| Path::new(nom).starts_with(dossier))
}

/// Les noms que cette mémoire peut rendre au projet : ceux de `FICHIERS` et des journaux, là ou
/// non, et les fichiers des `DOSSIERS`.
pub(crate) fn rendus(racine: &Path) -> io::Result<Vec<String>> {
    let mut noms: Vec<PathBuf> = FICHIERS
        .iter()
        .chain(&JOURNAUX)
        .map(PathBuf::from)
        .collect();
    for dossier in DOSSIERS {
        lister(racine, Path::new(dossier), &mut noms)?;
    }
    let noms = noms.iter().filter_map(|nom| nom.to_str());
    Ok(noms.map(String::from).collect())
}

/// Le contenu de `racine/nom`, si c'est un fichier ordinaire atteint sans lien.
pub(crate) fn lire(racine: &Path, nom: &str) -> io::Result<Option<Vec<u8>>> {
    if !ordinaire(racine, nom.as_ref())? {
        return Ok(None);
    }
    fs::read(racine.join(nom)).map(Some)
}

/// Le dossier des textes de départ, à côté de `depart.json`.
const TEXTES: &str = "depart";

/// L'état de départ d'un ticket, gardé à côté de la copie.
#[derive(Deserialize, Serialize)]
pub(crate) struct Depart {
    pub(crate) branche: String,
    pub(crate) commit: String,
    /// L'empreinte de chaque fichier de mémoire reçu, par son chemin dans `.kabiri/`.
    pub(crate) memoire: BTreeMap<String, String>,
    /// Le moment du départ ; absent d'un départ gardé par une version précédente.
    #[serde(default)]
    pub(crate) date: Option<String>,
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

/// Nomme le projet à une session qui travaille dans sa copie.
pub(crate) const PROJET: &str = "KABIRI_PROJET";

/// Donne aux sessions d'une copie et à leurs scripts le verrou des tests commun aux deux
/// emplacements (DEC-070) : les scripts de la factory y attendent leur tour.
pub(crate) const TESTS: &str = "KABIRI_TESTS";

/// La mémoire principale d'une commande interne lancée dans `ici` : celle du projet nommé par
/// `KABIRI_PROJET` si `ici` est dans sa copie, sinon la sienne. La variable, héritée ailleurs, ne
/// fait ainsi écrire dans aucun autre projet.
pub fn memoire_principale(ici: &Path) -> Memoire {
    if let Some(projet) = std::env::var_os(PROJET).map(PathBuf::from)
        && let Some(copie) = du_projet(&projet)
        && let ici = reel(ici)
        && copie
            .emplacements()
            .any(|c| ici.starts_with(reel(&c.code())))
    {
        return Memoire::de(&projet);
    }
    Memoire::de(ici)
}

/// La mémoire où le suivi et les maquettes du ticket s'écrivent pendant son développement : celle
/// de la copie qui a son travail, sinon la principale.
fn memoire_du_ticket(projet: &Path, ticket: &Ticket) -> Memoire {
    match ticket.travail.and_then(|_| du_ticket(projet, ticket.id)) {
        Some(copie) => Memoire::de(&copie.code()),
        None => Memoire::de(projet),
    }
}

/// Les tickets de « Développement », chacun avec sa mémoire.
pub(crate) fn en_developpement(principale: &Memoire) -> Result<Vec<(u64, Memoire)>, Erreur> {
    let kanban = tickets::lire(principale)?;
    let tickets = kanban.tickets.iter();
    Ok(tickets
        .filter(|t| t.statut == Statut::EnCours)
        .map(|t| (t.id, memoire_du_ticket(principale.projet(), t)))
        .collect())
}

/// La mémoire où la page lit `suivi.json` et `tests.js` : celle du seul ticket en développement,
/// sinon la principale, comme avec deux tickets.
pub(crate) fn memoire_lue(principale: &Memoire) -> Memoire {
    match en_developpement(principale).map(<[_; 1]>::try_from) {
        Ok(Ok([(_, seule)])) => seule,
        _ => Memoire::de(principale.projet()),
    }
}

/// Le dossier où se rouvre la session de chaque ticket qui a un travail : la copie de son dernier
/// emplacement, si elle est là.
pub(crate) fn dossiers(principale: &Memoire) -> BTreeMap<u64, String> {
    let (Some(copie), Ok(kanban)) = (du_projet(principale.projet()), tickets::lire(principale))
    else {
        return BTreeMap::new();
    };
    let avec_travail = kanban.tickets.iter().filter(|t| t.travail.is_some());
    avec_travail
        .filter_map(|t| {
            let code = copie.dernier(t.id).code();
            code.is_dir()
                .then(|| (t.id, code.to_string_lossy().into_owned()))
        })
        .collect()
}

/// Les tests de cette copie attendent leur tour (DEC-070) : la marque de `lib.sh`, d'un processus
/// vivant.
pub(crate) fn attend_son_tour(memoire: &Memoire) -> bool {
    let marque = memoire.lire("factory/.tests.attente").ok().flatten();
    let processus = marque.and_then(|texte| texte.trim().parse::<u32>().ok());
    // Le processus 0 désigne le groupe de l'appelant.
    processus.is_some_and(|processus| processus > 0 && claude::vit(processus))
}

pub(crate) const SANS_DOSSIER_D_ETAT: &str =
    "Impossible de préparer la copie de travail : aucun dossier d'état (HOME absent)";

/// La copie du projet, si l'utilisateur a un dossier d'état.
pub(crate) fn du_projet(projet: &Path) -> Option<Copie> {
    let etat = factory::dossier_xdg(
        std::env::var_os("XDG_STATE_HOME"),
        std::env::var_os("HOME"),
        ".local/state",
    )?;
    Some(Copie::de(projet, &etat))
}

/// L'emplacement qui a en place le travail du ticket.
pub(crate) fn du_ticket(projet: &Path, id: u64) -> Option<Copie> {
    du_projet(projet)?.du_ticket(id).ok().flatten()
}

/// Ce qui distingue les noms de chaque emplacement ; le premier garde ceux d'avant le second.
const EMPLACEMENTS: [&str; 2] = ["", "-2"];

/// Le verrou du projet sous lequel un emplacement est choisi puis préparé.
const CHOIX: &str = "choix";

/// Un emplacement de copie de travail d'un projet.
#[derive(Clone)]
pub struct Copie {
    projet: PathBuf,
    /// Le dossier des copies de tous les projets.
    copies: PathBuf,
    dossier: PathBuf,
    /// La fin des noms de cet emplacement.
    suffixe: &'static str,
}

impl Copie {
    /// Le premier emplacement ; `etat` est le dossier d'état de l'utilisateur.
    pub fn de(projet: &Path, etat: &Path) -> Self {
        let projet = reel(projet);
        let copies = etat.join("kabiri/copies");
        let dossier = copies.join(memoire::empreinte(projet.as_os_str().as_bytes()));
        Self {
            projet,
            copies,
            dossier,
            suffixe: EMPLACEMENTS[0],
        }
    }

    /// Le chemin de la copie.
    pub fn code(&self) -> PathBuf {
        self.dossier.join(self.nom("code"))
    }

    /// Le verrou des tests, commun aux deux emplacements.
    pub(crate) fn verrou_des_tests(&self) -> PathBuf {
        self.dossier.join("tests.lock")
    }

    fn nom(&self, de: &str) -> String {
        format!("{de}{}", self.suffixe)
    }

    /// Les deux emplacements du projet, créés ou non.
    fn emplacements(&self) -> impl Iterator<Item = Self> {
        EMPLACEMENTS.into_iter().map(|suffixe| Self {
            suffixe,
            ..self.clone()
        })
    }

    fn existe(&self) -> bool {
        self.dossier.join(self.nom("verrou")).exists()
    }

    /// Les emplacements qui existent.
    pub fn toutes(&self) -> Vec<Self> {
        self.emplacements().filter(Self::existe).collect()
    }

    /// L'emplacement où est le travail du ticket.
    pub fn du_ticket(&self, id: u64) -> io::Result<Option<Self>> {
        for copie in self.toutes() {
            if copie.occupant()? == Some(id) {
                return Ok(Some(copie));
            }
        }
        Ok(None)
    }

    /// Le dernier emplacement du ticket, d'après sa note ; sans elle, le premier.
    fn dernier(&self, id: u64) -> Self {
        let note = self.tenue().lire(&note_de_l_emplacement(id)).ok().flatten();
        let note = note.unwrap_or_default();
        let note_est = |copie: &Self| copie.nom("code") == note;
        self.emplacements().find(note_est).unwrap_or_else(|| Self {
            suffixe: EMPLACEMENTS[0],
            ..self.clone()
        })
    }

    /// Celui qui a son travail en place, sinon celui-ci.
    pub(crate) fn celle_de(&self, id: u64) -> Self {
        let sienne = self.du_ticket(id).ok().flatten();
        sienne.unwrap_or_else(|| self.clone())
    }

    fn libre(&self) -> io::Result<bool> {
        Ok(!self.tenue().occupe(&self.nom("verrou"))?)
    }

    /// L'emplacement à donner au ticket : le sien ; un libre sans occupant ; un libre, jamais
    /// celui d'un ticket en développement ; enfin un nouveau.
    pub fn pour(&self, id: u64) -> Result<Self, Erreur> {
        self.retrouver()?;
        if let Some(sienne) = self.du_ticket(id)? {
            return Ok(sienne);
        }
        let kanban = tickets::lire(&Memoire::de(&self.projet))?;
        let en_developpement = |id| {
            let mut tickets = kanban.tickets.iter();
            tickets.any(|t| t.id == id && t.statut == Statut::EnCours)
        };
        let mut occupee = None;
        for copie in self.toutes() {
            if !copie.libre()? {
                continue;
            }
            match copie.occupant()? {
                None => return Ok(copie),
                Some(autre) if !en_developpement(autre) => occupee = occupee.or(Some(copie)),
                Some(_) => {}
            }
        }
        occupee
            .or_else(|| self.emplacements().find(|copie| !copie.existe()))
            .ok_or_else(|| Erreur::refus("aucune copie de travail n'est libre"))
    }

    /// Choisit l'emplacement du ticket et le lui donne (`occuper`), un seul choix à la fois : deux
    /// tickets n'ont jamais le même, ni un ticket deux.
    pub fn reserver(
        &self,
        id: u64,
        neuf: bool,
        discussion: Option<&str>,
    ) -> Result<(Self, File), Erreur> {
        // Avant de créer le dossier, qu'un projet déplacé reprend tel quel.
        self.retrouver().map_err(non_preparee)?;
        let choisir = || -> Result<(Self, File), Erreur> {
            fs::create_dir_all(&self.dossier)?;
            let choix = self.tenue().attendre_verrou(CHOIX)?;
            let copie = self.pour(id)?;
            // Le sien, déjà tenu : attendre son verrou le développerait une seconde fois.
            if copie.existe() && !copie.libre()? {
                let cause = format!("le ticket #{id} est déjà en développement");
                return Err(Erreur::refus(cause));
            }
            Ok((copie, choix))
        };
        let (copie, _choix) = choisir().map_err(non_preparee)?;
        let verrou = copie.occuper(id, neuf, discussion)?;
        Ok((copie, verrou))
    }

    /// Donne la copie au ticket `id`, après avoir mis de côté le travail d'un autre : `neuf`,
    /// elle est préparée au dernier commit de la branche du projet, avec sa branche et sa
    /// mémoire ; sinon son travail gardé lui est rendu. Rend le verrou de la copie, tenu tant
    /// qu'il reste ouvert.
    pub fn occuper(&self, id: u64, neuf: bool, discussion: Option<&str>) -> Result<File, Erreur> {
        let panne = non_preparee;
        let verrou = self.verrouiller().map_err(panne)?;
        // Lus sous le verrou, le départ est à jour ; et avant de toucher à la copie.
        let branche = neuf.then(|| self.branche()).transpose()?;
        let occupant = self.occupant().map_err(|e| panne(e.into()))?;
        if let Some(autre) = occupant.filter(|&autre| autre != id) {
            self.mettre_de_cote(autre).map_err(panne)?;
        }
        match branche {
            Some(branche) => self.preparer_depuis(branche, id, discussion),
            None => self.reprendre(id, occupant == Some(id)),
        }
        .map_err(panne)?;
        self.tenue()
            .ecrire(&note_de_l_emplacement(id), &self.nom("code"), 0o600)
            .map_err(|e| panne(e.into()))?;
        Ok(verrou)
    }

    /// La mémoire du ticket, mise de côté ou dans la copie ; aucune si elle n'est plus là.
    pub fn memoire_de(&self, id: u64) -> Option<Memoire> {
        let gardee = self.memoire_gardee(id);
        if gardee.is_dir() {
            return Some(Memoire::dans(gardee));
        }
        let code = self.code();
        let ici = self.occupant().ok().flatten() == Some(id);
        (ici && code.join(memoire::DOSSIER).is_dir()).then(|| Memoire::de(&code))
    }

    /// L'état de départ du ticket.
    pub(crate) fn depart(&self, id: u64) -> Result<Depart, Erreur> {
        let note = format!("tickets/{id}/depart.json");
        let depart = self.tenue().lire(&note)?;
        let depart = depart.ok_or_else(|| Erreur::refus("son état de départ n'est plus là"))?;
        Ok(serde_json::from_str(&depart).map_err(io::Error::from)?)
    }

    /// Remplace l'état de départ du ticket.
    pub(crate) fn noter_le_depart(&self, id: u64, depart: &Depart) -> io::Result<()> {
        let depart = serde_json::to_string(depart)?;
        let note = format!("tickets/{id}/depart.json");
        self.tenue().ecrire(&note, &depart, 0o600)
    }

    /// Le dossier des textes de départ du ticket.
    pub(crate) fn textes(&self, id: u64) -> PathBuf {
        self.dossier.join(format!("tickets/{id}/{TEXTES}"))
    }

    /// `ancetre` est `commit` ou l'un de ses ancêtres.
    pub(crate) fn est_dans(&self, ancetre: &str, commit: &str) -> Result<bool, Erreur> {
        let args = ["merge-base", "--is-ancestor", ancetre, commit];
        let sortie = tickets::git(&self.projet, &args)?;
        if sortie.status.code() != Some(1) {
            tickets::reussie(&args, sortie)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Le texte d'un fichier de mémoire au départ du ticket, s'il a été gardé.
    pub fn texte_de_depart(&self, id: u64, nom: &str) -> io::Result<Option<String>> {
        self.tenue().lire(&format!("tickets/{id}/{TEXTES}/{nom}"))
    }

    /// Efface le travail des tickets qui n'en ont plus dans le kanban du projet.
    pub(crate) fn nettoyer_les_abandonnes(&self) -> Result<(), Erreur> {
        self.nettoyer(|| {
            let kanban = tickets::lire(&Memoire::de(&self.projet))?;
            let gardes = kanban.tickets.iter().filter(|t| t.travail.is_some());
            Ok(gardes.map(|t| t.id).collect())
        })
    }

    /// Efface la branche, la référence et le dossier de tout ticket absent de `gardes`, lus sous
    /// les verrous des copies : un ticket a pu repartir entre-temps. Une copie occupée n'est pas
    /// touchée, ni son ticket ; les deux occupées, rien n'est fait : l'appel suivant s'en
    /// chargera.
    pub fn nettoyer(
        &self,
        gardes: impl FnOnce() -> Result<Vec<u64>, Erreur>,
    ) -> Result<(), Erreur> {
        if !tickets::a_un_depot(&self.projet) {
            return Ok(());
        }
        self.retrouver()?;
        if !self.dossier.is_dir() {
            return Ok(());
        }
        // Pendant ce temps, aucun ticket pas encore noté au kanban n'est préparé.
        let _choix = self.tenue().attendre_verrou(CHOIX)?;
        let (mut libres, mut tenus) = (Vec::new(), BTreeSet::new());
        for copie in self.toutes() {
            match self.tenue().verrouiller(&copie.nom("verrou"))? {
                Some(verrou) => libres.push((copie, verrou)),
                None => tenus.extend(copie.occupant()?),
            }
        }
        if libres.is_empty() {
            return Ok(());
        }
        self.noter_le_projet()?;
        let gardes = gardes()?;
        let mut ids = BTreeSet::new();
        for (copie, _) in &libres {
            ids.extend(copie.occupant()?);
        }
        match fs::read_dir(self.dossier.join("tickets")) {
            Ok(entrees) => {
                for entree in entrees {
                    let nom = entree?.file_name();
                    ids.extend(nom.to_str().and_then(|nom| nom.parse::<u64>().ok()));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        // Un ticket qui résiste ne retient pas les suivants.
        let mut resultat = Ok(());
        for id in ids {
            if !gardes.contains(&id) && !tenus.contains(&id) {
                resultat = resultat.and(self.effacer_le_travail(id, &libres));
            }
        }
        resultat
    }

    fn effacer_le_travail(&self, id: u64, libres: &[(Self, File)]) -> Result<(), Erreur> {
        for (copie, _) in libres {
            copie.quitter(id)?;
        }
        let branche = format!("refs/heads/{}", nom_de_branche(id));
        if self.commit_de(&branche)?.is_some() {
            sans_hooks(
                &self.projet,
                &["branch", "--quiet", "-D", &nom_de_branche(id)],
            )?;
        }
        self.liberer_la_reference(id)?;
        sans_hooks(&self.projet, &["update-ref", "-d", &reference(id)])?;
        // En dernier : c'est par lui qu'un effacement coupé est repris.
        effacer(&self.dossier.join(format!("tickets/{id}")))?;
        Ok(())
    }

    /// Retire de cet emplacement tout ce qui est au ticket `id`.
    fn quitter(&self, id: u64) -> Result<(), Erreur> {
        let code = self.code();
        let occupe = self.occupant()? == Some(id);
        if self.reconnaitre()? {
            let dessus = self.tete_sur(id)?;
            if occupe || dessus {
                let commit = tickets::dernier_commit(&self.projet)?
                    .ok_or_else(|| Erreur::refus("le projet n'a aucun commit"))?;
                if occupe {
                    self.vider(&commit)?;
                    effacer(&code.join(memoire::DOSSIER))?;
                } else {
                    // Les fichiers, à un autre ticket ou à personne, restent.
                    sans_hooks(&code, &["update-ref", "--no-deref", "HEAD", &commit])?;
                }
            }
        } else if occupe || !code.exists() {
            // La note d'une copie perdue retiendrait la branche.
            effacer(&code)?;
            let retrait = ["worktree", "remove", "-f", "-f", texte(&code)?];
            let _ = tickets::git(&self.projet, &retrait)?;
        }
        if occupe {
            self.tenue().supprimer(&self.nom("occupant"))?;
        }
        Ok(())
    }

    /// La HEAD de cet emplacement est sur la branche du ticket `id`.
    fn tete_sur(&self, id: u64) -> Result<bool, Erreur> {
        let tete = tickets::git(&self.code(), &["symbolic-ref", "-q", "HEAD"])?;
        let branche = format!("refs/heads/{}", nom_de_branche(id));
        Ok(tete.stdout.trim_ascii_end() == branche.as_bytes())
    }

    /// Git refuse une branche sortie ailleurs : l'autre emplacement resté sur celle du ticket
    /// s'en détache, fichiers inchangés.
    fn detacher_des_autres(&self, id: u64) -> Result<(), Erreur> {
        for autre in self.toutes() {
            if autre.suffixe != self.suffixe && autre.reconnaitre()? && autre.tete_sur(id)? {
                sans_hooks(&autre.code(), &["update-ref", "--no-deref", "HEAD", "HEAD"])?;
            }
        }
        Ok(())
    }

    /// Met de côté les fichiers non commités et la mémoire du ticket qui occupe la copie. Chaque
    /// étape se rejoue, et `occupant` n'est effacé qu'en dernier.
    fn mettre_de_cote(&self, id: u64) -> Result<(), Erreur> {
        // Sans copie, il n'y a plus rien à prendre : ce qui l'a déjà été reste.
        if self.reconnaitre()? {
            // Une fusion pas commitée ne passe pas pour des fichiers du ticket.
            fusion::reprendre(self, id)?;
            self.garder_les_fichiers(id)?;
            let ici = self.code().join(memoire::DOSSIER);
            if ici.is_dir() {
                fs::rename(ici, self.memoire_gardee(id))?;
            }
        }
        self.tenue().supprimer(&self.nom("occupant"))?;
        Ok(())
    }

    /// Range sous la référence du ticket un commit de ses fichiers, fait avec un index à part :
    /// ni la branche ni HEAD ne bougent.
    pub(crate) fn garder_les_fichiers(&self, id: u64) -> Result<(), Erreur> {
        let code = self.code();
        let note = self.dossier.join(format!("tickets/{id}"));
        fs::create_dir_all(&note)?;
        let index = note.join("index");
        effacer(&index)?;
        effacer(&note.join("index.lock"))?;
        let a_part = |args: &[&str], chemins: &[PathBuf]| -> Result<Vec<u8>, Erreur> {
            let mut git = tickets::commande_git(&code, args);
            git.args(chemins).env("GIT_INDEX_FILE", &index);
            signer_kabiri(&mut git);
            tickets::reussie(args, git.output()?)
        };
        a_part(&["read-tree", "HEAD"], &[])?;
        // Ajoutés par la session, même ignorés : seul l'index de la copie le sait.
        let ajoutes = tickets::git_reussi(
            &code,
            &[
                "diff",
                "--cached",
                "--name-only",
                "-z",
                "--no-renames",
                "--ita-visible-in-index",
                "--diff-filter=A",
            ],
        )?;
        // Un dossier est un dépôt imbriqué, pris plus bas.
        let ajoutes: Vec<PathBuf> = noms(&ajoutes)
            .filter(|nom| !code.join(nom).is_dir())
            .collect();
        for lot in ajoutes.chunks(500) {
            a_part(&["update-index", "--add", "--remove", "--"], lot)?;
        }
        // Les fichiers d'un dépôt imbriqué, ajoutés un à un : `add` n'en garderait que le commit.
        let nouveaux = a_part(&["ls-files", "-z", "--others", "--exclude-standard"], &[])?;
        for depot in noms(&nouveaux).filter(|nom| nom.as_os_str().as_bytes().ends_with(b"/")) {
            let siens = tickets::git_reussi(
                &code.join(&depot),
                &[
                    "ls-files",
                    "-z",
                    "--cached",
                    "--others",
                    "--exclude-standard",
                ],
            )?;
            let siens: Vec<PathBuf> = noms(&siens)
                .filter(|nom| !nom.as_os_str().as_bytes().ends_with(b"/"))
                .map(|nom| depot.join(nom))
                .collect();
            for lot in siens.chunks(500) {
                a_part(&["update-index", "--add", "--remove", "--"], lot)?;
            }
        }
        a_part(&["add", "-A"], &[])?;
        let arbre = a_part(&["write-tree"], &[])?;
        let arbre = String::from_utf8_lossy(&arbre);
        let commit = a_part(
            &[
                "commit-tree",
                arbre.trim(),
                "-p",
                "HEAD",
                "-m",
                "Travail mis de côté",
            ],
            &[],
        )?;
        self.liberer_la_reference(id)?;
        let commit = String::from_utf8_lossy(&commit);
        sans_hooks(&code, &["update-ref", &reference(id), commit.trim()])?;
        effacer(&index)?;
        Ok(())
    }

    /// Rend au ticket son travail gardé, là où il est resté ou d'où il a été mis. Rien n'est refait
    /// à neuf s'il en manque une partie.
    fn reprendre(&self, id: u64, en_place: bool) -> Result<(), Erreur> {
        let introuvable = |cause: &str| {
            Erreur::refus(format!(
                "le travail gardé du ticket #{id} est introuvable : {cause}"
            ))
        };
        let sans_memoire = || introuvable("sa mémoire n'est plus là");
        let gardee = self.memoire_gardee(id);
        let ici = self.code().join(memoire::DOSSIER);
        if en_place {
            if !self.reconnaitre()? {
                return Err(introuvable("la copie de travail n'est plus là"));
            }
            if gardee.is_dir() {
                fs::rename(gardee, ici)?;
            } else if !ici.is_dir() {
                return Err(sans_memoire());
            }
            return Ok(());
        }
        let branche = nom_de_branche(id);
        let bout = self
            .commit_de(&format!("refs/heads/{branche}"))?
            .ok_or_else(|| introuvable(&format!("sa branche {branche} n'est plus là")))?;
        let travail = self
            .commit_de(&reference(id))?
            .ok_or_else(|| introuvable("ses fichiers non commités ne sont plus là"))?;
        if !gardee.is_dir() {
            return Err(sans_memoire());
        }
        self.assurer(&bout)?;
        self.detacher_des_autres(id)?;
        self.vider(&bout)?;
        let code = self.code();
        sans_hooks(&code, &["checkout", "--quiet", &branche])?;
        // La mémoire d'une préparation coupée, à personne.
        effacer(&ici)?;
        self.copier_les_inclus()?;
        self.rendre_les_fichiers(&travail)?;
        self.noter_l_occupant(id)?;
        fs::rename(gardee, ici)?;
        Ok(())
    }

    /// Rend à la copie propre les fichiers rangés dans le commit `travail`, puis l'index à la
    /// branche : ils restent non commités.
    fn rendre_les_fichiers(&self, travail: &str) -> Result<(), Erreur> {
        let code = self.code();
        sans_hooks(&code, &["read-tree", "--reset", "-u", travail])?;
        sans_hooks(&code, &["reset", "--quiet"])?;
        self.rajouter_les_ignores(travail)
    }

    /// Rend au ticket `id` les fichiers non commités rangés sous sa référence.
    pub(crate) fn rendre_les_ranges(&self, id: u64) -> Result<(), Erreur> {
        let travail = self
            .commit_de(&reference(id))?
            .ok_or_else(|| Erreur::refus("ses fichiers non commités ne sont plus là"))?;
        self.rendre_les_fichiers(&travail)
    }

    /// Un fichier ignoré que la session avait ajouté le redevient : sans cela, la prochaine mise
    /// de côté ne le prendrait pas.
    fn rajouter_les_ignores(&self, travail: &str) -> Result<(), Erreur> {
        let code = self.code();
        let ajoutes = [
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--diff-filter=A",
            "HEAD",
            travail,
        ];
        let ajoutes: BTreeSet<PathBuf> = noms(&tickets::git_reussi(&code, &ajoutes)?).collect();
        let ignores = [
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
        ];
        let ignores: BTreeSet<PathBuf> = noms(&tickets::git_reussi(&code, &ignores)?).collect();
        let forces: Vec<&PathBuf> = ajoutes.intersection(&ignores).collect();
        sans_hooks_par_lots(&code, &["add", "-f"], &forces)
    }

    /// Le dossier des notes de la copie, à côté du code.
    pub(crate) fn tenue(&self) -> Memoire {
        Memoire::dans(self.dossier.clone())
    }

    /// Le ticket dont le travail est dans la copie.
    pub(crate) fn occupant(&self) -> io::Result<Option<u64>> {
        let note = self.tenue().lire(&self.nom("occupant"))?;
        Ok(note.and_then(|id| id.parse().ok()))
    }

    fn noter_l_occupant(&self, id: u64) -> io::Result<()> {
        let note = self.nom("occupant");
        self.tenue().ecrire(&note, &id.to_string(), 0o600)
    }

    fn memoire_gardee(&self, id: u64) -> PathBuf {
        self.dossier.join(format!("tickets/{id}/memoire"))
    }

    /// Le commit que désigne cette référence du projet, si elle est là.
    pub(crate) fn commit_de(&self, reference: &str) -> Result<Option<String>, Erreur> {
        let nom = format!("{reference}^{{commit}}");
        let sortie = tickets::git(&self.projet, &["rev-parse", "--verify", "--quiet", &nom])?;
        let commit = String::from_utf8_lossy(&sortie.stdout);
        Ok(sortie.status.success().then(|| commit.trim().to_string()))
    }

    /// Retire le verrou qu'un git arrêté net a laissé sur la référence du ticket : Kabiri seul
    /// l'écrit, sous le verrou de la copie.
    fn liberer_la_reference(&self, id: u64) -> Result<(), Erreur> {
        effacer(&self.depot()?.join(format!("{}.lock", reference(id))))?;
        Ok(())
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
        self.tenue().supprimer(&self.nom("occupant"))?;
        // Avant la branche, pour que `nettoyer` trouve une préparation coupée ; sans la mémoire
        // qu'un travail abandonné a laissée.
        fs::create_dir_all(self.dossier.join(format!("tickets/{id}")))?;
        effacer(&self.memoire_gardee(id))?;
        fusion::oublier(self, id)?;
        self.detacher_des_autres(id)?;
        self.remettre_a_neuf(id, &commit)?;
        let date = tickets::maintenant();
        let memoire = self.copier_la_memoire(id, discussion)?;
        self.copier_les_inclus()?;
        // Les textes avant `depart.json`, qui dit que le départ est complet.
        self.garder_les_textes(id, &Memoire::de(&self.code()).chemin(""))?;
        let depart = Depart {
            branche,
            commit,
            memoire,
            date: Some(date),
        };
        self.noter_le_depart(id, &depart)?;
        self.noter_l_occupant(id)?;
        Ok(())
    }

    /// Garde le texte de la mémoire `recue`, suivi excepté, à la place de tout ancien.
    pub(crate) fn garder_les_textes(&self, id: u64, recue: &Path) -> Result<(), Erreur> {
        let textes = self.textes(id);
        effacer(&textes)?;
        fs::create_dir_all(&textes)?;
        let suivi = Path::new(tickets::DOSSIER);
        for nom in FICHIERS.iter().map(Path::new) {
            if !nom.starts_with(suivi) {
                copier(recue, &textes, nom)?;
            }
        }
        Ok(())
    }

    /// La branche sur laquelle est le projet.
    pub(crate) fn branche(&self) -> Result<String, Erreur> {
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
        self.retrouver()?;
        fs::create_dir_all(&self.dossier)?;
        fs::set_permissions(&self.dossier, Permissions::from_mode(0o700))?;
        let verrou = self.tenue().attendre_verrou(&self.nom("verrou"))?;
        self.noter_le_projet()?;
        Ok(verrou)
    }

    fn noter_le_projet(&self) -> io::Result<()> {
        // En octets, un chemin n'étant pas toujours du texte ; d'un seul coup, un chemin coupé
        // passerait pour un projet disparu.
        let provisoire = self.dossier.join("projet.tmp");
        fs::write(&provisoire, self.projet.as_os_str().as_bytes())?;
        fs::rename(&provisoire, self.dossier.join("projet"))
    }

    /// Les copies que le dépôt du projet note sous un autre nom que la sienne. Celle d'un projet
    /// qui n'est plus là est reprise, ses verrous libres. Celle d'un projet encore là lui reste :
    /// un autre worktree du même dépôt n'y touche pas, et d'un projet recopié seule la note est
    /// retirée.
    pub(crate) fn retrouver(&self) -> Result<(), Erreur> {
        let notes = match fs::read_dir(self.depot()?.join("worktrees")) {
            Ok(notes) => notes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        for note in notes {
            let note = note?.path();
            let Some(git) = lire_chemin(&note.join("gitdir"), b"", &note) else {
                continue;
            };
            let est_un_code = |code: &&Path| {
                let mut emplacements = self.emplacements();
                emplacements.any(|c| code.ends_with(c.nom("code")))
            };
            let Some(code) = git.parent().filter(est_un_code) else {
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
            } else if !self.emplacements().any(|c| c.code().exists()) {
                // Aucun emplacement n'est renommé avant d'être libre.
                let ancienne = Self {
                    dossier: ancien.to_path_buf(),
                    ..self.clone()
                };
                let _verrous = ancienne
                    .toutes()
                    .iter()
                    .map(|c| c.tenue().attendre_verrou(&c.nom("verrou")))
                    .collect::<io::Result<Vec<File>>>()?;
                // Il ne reste au plus que les traces d'un essai précédent.
                let restes = self.emplacements().map(|c| c.nom("verrou"));
                for reste in restes.chain(["projet".into(), CHOIX.into()]) {
                    let _ = fs::remove_file(self.dossier.join(reste));
                }
                let _ = fs::remove_dir(&self.dossier);
                fs::rename(ancien, &self.dossier)?;
            }
        }
        Ok(())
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

    /// La copie est là et bien à ce projet, au besoin réparée.
    pub(crate) fn reconnaitre(&self) -> Result<bool, Erreur> {
        let code = self.code();
        if self.admin()?.is_none() && code.exists() {
            // Le projet a été déplacé.
            let _ = tickets::git(&self.projet, &["worktree", "repair", texte(&code)?])?;
        }
        Ok(self.admin()?.is_some())
    }

    /// Crée la copie, ou la recrée si elle n'est plus utilisable.
    fn assurer(&self, commit: &str) -> Result<(), Erreur> {
        if self.reconnaitre()? {
            return Ok(());
        }
        let code = self.code();
        let ou = texte(&code)?;
        effacer(&code)?;
        // Deux `-f` : la note d'une création coupée est verrouillée.
        let ajout = [
            "worktree", "add", "-f", "-f", "--quiet", "--detach", ou, commit,
        ];
        sans_hooks(&self.projet, &ajout)?;
        Ok(())
    }

    /// La copie à l'état exact du commit, sur la branche du ticket ; les fichiers ignorés restent.
    pub(crate) fn remettre_a_neuf(&self, id: u64, commit: &str) -> Result<(), Erreur> {
        self.vider(commit)?;
        let branche = nom_de_branche(id);
        sans_hooks(
            &self.code(),
            &["checkout", "--quiet", "-B", &branche, commit],
        )?;
        Ok(())
    }

    /// La copie à l'état exact du commit, HEAD détachée ; les fichiers ignorés restent.
    fn vider(&self, commit: &str) -> Result<(), Erreur> {
        let code = self.code();
        let admin = self
            .admin()?
            .ok_or_else(|| Erreur::Panne("la copie n'est pas reconnue par git".into()))?;
        // Laissé par un git arrêté net : personne d'autre ne travaille ici sous le verrou.
        effacer(&admin.join("index.lock"))?;
        for commande in [
            &["update-ref", "--no-deref", "HEAD", commit][..],
            &["reset", "--quiet", "--hard", commit],
            // Deux `-f` : un dépôt imbriqué résiste à un seul.
            &["clean", "--quiet", "-ffd"],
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
            Ok(noms(&tickets::git_reussi(dossier, &args)?).collect())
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

/// La note, à côté des copies, du dernier emplacement du ticket.
fn note_de_l_emplacement(id: u64) -> String {
    format!("tickets/{id}/emplacement")
}

fn non_preparee(cause: Erreur) -> Erreur {
    Erreur::Panne(format!(
        "Impossible de préparer la copie de travail : {cause}"
    ))
}

pub(crate) fn nom_de_branche(id: u64) -> String {
    format!("kabiri/ticket-{id}")
}

/// Où sont rangés les fichiers non commités d'un ticket mis de côté.
fn reference(id: u64) -> String {
    format!("refs/kabiri/travail/{id}")
}

/// Signe de Kabiri les commits que fera cette commande.
pub(crate) fn signer_kabiri(git: &mut Command) {
    for qui in ["AUTHOR", "COMMITTER"] {
        git.env(format!("GIT_{qui}_NAME"), "Kabiri")
            .env(format!("GIT_{qui}_EMAIL"), "kabiri@localhost");
    }
}

/// Les chemins d'une sortie de git séparée par des zéros.
pub(crate) fn noms(sortie: &[u8]) -> impl Iterator<Item = PathBuf> {
    let noms = sortie.split(|&octet| octet == 0);
    noms.filter(|nom| !nom.is_empty()).map(chemin)
}

/// `git` sans lancer les hooks du dépôt.
pub(crate) fn sans_hooks(dossier: &Path, args: &[&str]) -> Result<Vec<u8>, Erreur> {
    let args = [&["-c", "core.hooksPath=/dev/null"], args].concat();
    tickets::git_reussi(dossier, &args)
}

/// Comme `sans_hooks`, sur ces chemins pris à la lettre, par lots ; sans aucun, rien n'est lancé.
pub(crate) fn sans_hooks_par_lots(
    dossier: &Path,
    args: &[&str],
    chemins: &[impl AsRef<OsStr>],
) -> Result<(), Erreur> {
    let tete = ["--literal-pathspecs", "-c", "core.hooksPath=/dev/null"];
    let args = [&tete[..], args, &["--"]].concat();
    for lot in chemins.chunks(500) {
        let sortie = tickets::commande_git(dossier, &args).args(lot).output()?;
        tickets::reussie(&args, sortie)?;
    }
    Ok(())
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
pub(crate) fn effacer(chemin: &Path) -> io::Result<()> {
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
pub(crate) fn lister(racine: &Path, dossier: &Path, noms: &mut Vec<PathBuf>) -> io::Result<()> {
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

/// `racine/nom` est un fichier ordinaire, atteint sans lien.
pub(crate) fn ordinaire(racine: &Path, nom: &Path) -> io::Result<bool> {
    let mut chemin = racine.to_path_buf();
    let mut ordinaire = false;
    for partie in nom.components() {
        chemin.push(partie);
        match chemin.symlink_metadata() {
            Ok(infos) if !infos.is_symlink() => ordinaire = infos.is_file(),
            Ok(_) => return Ok(false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        }
    }
    Ok(ordinaire)
}

/// Copie `nom` d'une racine à l'autre, si c'est un fichier ordinaire atteint sans lien et que sa
/// place n'est pas derrière un lien. Dit s'il a été copié.
pub(crate) fn copier(depuis: &Path, vers: &Path, nom: &Path) -> io::Result<bool> {
    if !ordinaire(depuis, nom)? {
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
    // Posée d'un seul coup : une coupure ne laisse pas un fichier à moitié écrit.
    let mut provisoire = cible.clone().into_os_string();
    provisoire.push(".tmp-kabiri");
    let provisoire = PathBuf::from(provisoire);
    // Un lien resté là serait suivi par la copie.
    effacer(&provisoire)?;
    fs::copy(depuis.join(nom), &provisoire)?;
    fs::rename(provisoire, cible)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(non_snake_case)]
    fn REQ092_AC1_un_ancien_depart_se_lit_sans_date() {
        let ancien = r#"{"branche":"master","commit":"abc","memoire":{}}"#;
        let depart: Depart = serde_json::from_str(ancien).expect("ancien départ");
        assert_eq!(depart.date, None);
    }
}
