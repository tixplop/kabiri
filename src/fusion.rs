//! La fusion d'un ticket fini avec le projet qui a avancé (DEC-065) : le code et la mémoire du
//! projet réunis dans la copie, puis validés. Le dossier principal n'est que lu. La note
//! `tickets/<id>/fusion.json` fait finir ou annuler une fusion coupée. Le verrou de la copie, qui
//! n'en permet qu'une à la fois, est à l'appelant.

pub(crate) mod demandes;
pub mod memoire;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::copie::{self, Copie, Depart};
use crate::memoire::{Memoire, empreinte};
use crate::retour;
use crate::suivi;
use crate::tickets::{self, Erreur, Fusion};
pub use memoire::Conflit;

/// Ce qu'il reste à réunir avant le retour d'un ticket.
#[derive(Debug, PartialEq)]
pub enum Etat {
    Inchange,
    /// Seule la mémoire est à réunir.
    Memoire,
    Code,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Note {
    /// Le commit du projet de la fusion en cours ; aucun entre deux fusions.
    projet: Option<String>,
    code: bool,
    /// Des fichiers non commités ont été rangés avant la fusion : une annulation les rend.
    ranges: bool,
    /// La réunion est acceptée : il ne reste qu'à en faire le nouveau départ.
    validee: bool,
    /// Une réunion a abouti pour ce ticket, et une d'elles a porté sur le code.
    fusionne: bool,
    code_fusionne: bool,
    /// Le moment où le projet a été lu.
    date: Option<String>,
    /// Les conflits déjà résolus, gardés d'une fusion à la suivante : les `fichiers` premiers
    /// sont du code, les autres de la mémoire.
    conflits: Vec<String>,
    fichiers: usize,
    /// Le commit et la date du premier départ : de là viennent les changements reçus.
    origine: Option<(String, Option<String>)>,
    code_en_conflit: Vec<String>,
    /// Le nom et le fichier de chaque conflit de la mémoire.
    memoire_en_conflit: Vec<(String, String)>,
    /// Les défauts du plan déjà là avant la réunion.
    defauts_connus: BTreeSet<String>,
    corrections: u32,
    /// Le verdict de la session de fusion.
    verdict: Option<String>,
}

/// Le verdict attendu d'une session de fusion, puis donné.
const ATTENDU: &str = "attendu";
const RESOLU: &str = "résolu";

impl Note {
    /// Ajoute les conflits de la fusion qui vient d'aboutir, chacun une fois.
    fn noter_les_resolus(&mut self) {
        for nom in &self.code_en_conflit {
            if !self.conflits.contains(nom) {
                self.conflits.insert(self.fichiers, nom.clone());
                self.fichiers += 1;
            }
        }
        for (nom, _) in &self.memoire_en_conflit {
            if !self.conflits.contains(nom) {
                self.conflits.push(nom.clone());
            }
        }
    }
}

fn fichier_de_note(id: u64) -> String {
    format!("tickets/{id}/fusion.json")
}

fn lire_la_note(copie: &Copie, id: u64) -> Result<Note, Erreur> {
    let note = copie.tenue().lire(&fichier_de_note(id))?;
    let note = note.map(|note| serde_json::from_str(&note).map_err(io::Error::from));
    Ok(note.transpose()?.unwrap_or_default())
}

fn noter(copie: &Copie, id: u64, note: &Note) -> io::Result<()> {
    let note = serde_json::to_string(note)?;
    copie.tenue().ecrire(&fichier_de_note(id), &note, 0o600)
}

/// Le dossier d'une fusion en cours : l'image de la mémoire du projet (`projet/`), la mémoire
/// d'avant du ticket (`ticket/`) et la réunion (`reunie/`).
fn dossier(copie: &Copie, id: u64) -> PathBuf {
    copie.tenue().chemin(&format!("tickets/{id}/fusion"))
}

/// Efface tout ce qu'une fusion a laissé pour ce ticket, conflits nommés compris.
pub(crate) fn oublier(copie: &Copie, id: u64) -> io::Result<()> {
    copie.tenue().supprimer(&fichier_de_note(id))?;
    copie::effacer(&dossier(copie, id))
}

/// Le dernier commit de la branche du ticket.
pub(crate) fn bout(copie: &Copie, id: u64) -> Result<String, Erreur> {
    commit_exige(copie, &copie::nom_de_branche(id))
}

fn commit_exige(copie: &Copie, branche: &str) -> Result<String, Erreur> {
    copie
        .commit_de(&format!("refs/heads/{branche}"))?
        .ok_or_else(|| Erreur::refus(format!("la branche {branche} n'est plus là")))
}

pub fn etat(copie: &Copie, projet: &Path, id: u64) -> Result<Etat, Erreur> {
    let depart = copie.depart(id)?;
    let tete = commit_exige(copie, &depart.branche)?;
    let bout = bout(copie, id)?;
    // Sans commit propre, la branche du ticket reste où elle est.
    let propres = !copie.est_dans(&bout, &depart.commit)?;
    if propres && !copie.est_dans(&tete, &bout)? {
        return Ok(Etat::Code);
    }
    let principale = Memoire::de(projet).chemin("");
    if tete != depart.commit || memoire_changee(&depart, &principale)? {
        return Ok(Etat::Memoire);
    }
    Ok(Etat::Inchange)
}

/// Ce que les fusions abouties de ce ticket ont réglé ; rien sans fusion.
pub(crate) fn resultat(copie: &Copie, id: u64) -> Result<Option<Fusion>, Erreur> {
    let note = lire_la_note(copie, id)?;
    Ok(note.fusionne.then_some(Fusion {
        conflits: note.conflits,
    }))
}

/// Le code du ticket porte une fusion : il n'arrive dans le projet que la suite verte sur lui.
pub(crate) fn a_verifier(copie: &Copie, id: u64) -> Result<bool, Erreur> {
    Ok(lire_la_note(copie, id)?.code_fusionne)
}

/// Où en est la fusion d'un ticket, pour le détail de son étape ; les noms sont ceux des conflits
/// résolus, ou à résoudre.
pub(crate) enum Moment<'a> {
    Inchange,
    /// La fusion de ce ticket est à finir d'abord.
    Attente(u64),
    Reunion,
    Recommence,
    Conflit(&'a [String]),
    Suite(&'a [String]),
    Correction(&'a [String], u32),
    Finie(&'a [String]),
    Echec,
}

/// Le détail de l'étape « Fusion » (V-006).
pub(crate) fn detail(moment: &Moment) -> String {
    let issue = |conflits: &[String]| {
        if conflits.is_empty() {
            "Sans conflit".to_string()
        } else {
            format!("Conflit résolu : {}", retour::cinq(conflits))
        }
    };
    match moment {
        Moment::Inchange => "Le projet n'a pas changé".into(),
        Moment::Attente(autre) => format!("Attend la fin de la fusion de #{autre}"),
        Moment::Reunion => "Réunion avec les changements du projet".into(),
        Moment::Recommence => "Le projet a encore changé : la fusion recommence".into(),
        Moment::Conflit(noms) => format!("Conflit à résoudre : {}", retour::cinq(noms)),
        Moment::Suite(conflits) => format!("{} · suite complète en cours", issue(conflits)),
        Moment::Correction(conflits, rang) => {
            format!("{} · correction {rang} sur 2", issue(conflits))
        }
        Moment::Finie(conflits) => issue(conflits),
        Moment::Echec => "Pas encore dans le projet".into(),
    }
}

fn memoire_changee(depart: &Depart, principale: &Path) -> io::Result<bool> {
    for nom in retour::noms_compares(depart, principale)? {
        let lue = retour::empreinte_de(principale, &nom)?;
        if !retour::libre(&nom) && lue.as_ref() != depart.memoire.get(&nom) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Réunit dans la copie du ticket le code et la mémoire du projet, sans commit ; rend les
/// conflits, ceux du code d'abord. `scripts` est le dossier des scripts de la factory. En échec,
/// rien ne reste de la réunion.
pub fn reunir(
    copie: &Copie,
    projet: &Path,
    id: u64,
    scripts: &Path,
) -> Result<Vec<Conflit>, Erreur> {
    let note = lire_la_note(copie, id)?;
    if note.projet.is_some() {
        return Err(Erreur::refus(format!(
            "une fusion est déjà en cours pour le ticket #{id}"
        )));
    }
    let etat = etat(copie, projet, id)?;
    if etat == Etat::Inchange {
        return Ok(Vec::new());
    }
    let resultat = essayer(copie, projet, id, scripts, etat == Etat::Code, note);
    if resultat.is_err() {
        // La cause d'origine passe avant celle d'une annulation manquée, refaite au lancement.
        let _ = reprendre(copie, id);
    }
    resultat
}

fn essayer(
    copie: &Copie,
    projet: &Path,
    id: u64,
    scripts: &Path,
    code: bool,
    mut note: Note,
) -> Result<Vec<Conflit>, Erreur> {
    if copie.occupant()? != Some(id) {
        return Err(Erreur::refus(format!(
            "la copie de travail n'est pas au ticket #{id}"
        )));
    }
    let depart = copie.depart(id)?;
    let ici = copie.code();
    let memoire_du_ticket = Memoire::de(&ici).chemin("");
    let dossier = dossier(copie, id);
    copie::effacer(&dossier)?;

    // La mémoire et le commit du projet doivent aller ensemble.
    let image = Memoire::de(&dossier.join("projet")).chemin("");
    let commit = loop {
        let avant = commit_exige(copie, &depart.branche)?;
        copie::effacer(&image)?;
        poser_la_memoire(&Memoire::de(projet).chemin(""), &image)?;
        if commit_exige(copie, &depart.branche)? == avant {
            break avant;
        }
    };
    note.date = Some(tickets::maintenant());
    // La mémoire d'avant, là d'un seul coup : une annulation la rend.
    let provisoire = dossier.join("ticket.tmp");
    poser_la_memoire(&memoire_du_ticket, &provisoire)?;
    fs::rename(provisoire, dossier.join("ticket"))?;

    let mut connus = defauts_du_plan(scripts, &ici)?;
    connus.extend(defauts_du_plan(scripts, &dossier.join("projet"))?);

    // Des fichiers restés non commités sont rangés : la copie propre, une annulation n'a qu'à la
    // remettre au commit du ticket.
    let ranges = code && !tickets::non_commites(&ici)?.is_empty();
    if ranges {
        copie.garder_les_fichiers(id)?;
    }
    note = Note {
        projet: Some(commit.clone()),
        code,
        ranges,
        date: note.date,
        conflits: note.conflits,
        fichiers: note.fichiers,
        origine: note
            .origine
            .or_else(|| Some((depart.commit.clone(), depart.date.clone()))),
        defauts_connus: connus,
        fusionne: note.fusionne,
        code_fusionne: note.code_fusionne,
        ..Note::default()
    };
    noter(copie, id, &note)?;

    if code {
        if ranges {
            remettre_au_bout(copie, id)?;
        }
        fusionner(&ici, &commit)?;
        if !non_reunis(&ici)?.is_empty() {
            reussi(script(scripts, "version.sh", &ici).arg("reunir"))?;
        }
        note.code_en_conflit = non_reunis(&ici)?;
    }

    let reunie = dossier.join("reunie");
    fs::create_dir_all(&reunie)?;
    let en_memoire = memoire::reunir(
        &image,
        &memoire_du_ticket,
        &depart.memoire,
        &copie.textes(id),
        &reunie,
    )?;
    poser_la_memoire(&reunie, &memoire_du_ticket)?;

    let mut conflits: Vec<Conflit> = note
        .code_en_conflit
        .iter()
        .map(|nom| Conflit {
            nom: nom.clone(),
            fichier: nom.clone(),
        })
        .collect();
    note.memoire_en_conflit = en_memoire
        .iter()
        .map(|c| (c.nom.clone(), c.fichier.clone()))
        .collect();
    conflits.extend(en_memoire);
    if defaut_nouveau(scripts, &ici, &note)? && conflits.iter().all(|c| c.nom != PLAN) {
        let fichier = "factory/plan.md".to_string();
        note.memoire_en_conflit.push((PLAN.into(), fichier.clone()));
        conflits.push(Conflit {
            nom: PLAN.into(),
            fichier,
        });
    }
    noter(copie, id, &note)?;
    Ok(conflits)
}

/// La copie à l'état exact de la branche du ticket ; les fichiers ignorés restent.
pub(crate) fn remettre_au_bout(copie: &Copie, id: u64) -> Result<(), Erreur> {
    copie.remettre_a_neuf(id, &bout(copie, id)?)
}

/// Remplace les fichiers que la mémoire `cible` peut rendre par ceux de `source` ; les autres ne
/// changent pas.
fn poser_la_memoire(source: &Path, cible: &Path) -> io::Result<()> {
    fs::create_dir_all(cible)?;
    let mut noms: BTreeSet<String> = copie::rendus(source)?.into_iter().collect();
    noms.extend(copie::rendus(cible)?);
    for nom in noms {
        if !copie::copier(source, cible, nom.as_ref())? && !copie::ordinaire(source, nom.as_ref())?
        {
            copie::effacer(&cible.join(nom))?;
        }
    }
    Ok(())
}

/// Un script de la factory, lancé dans `ici`.
fn script(scripts: &Path, nom: &str, ici: &Path) -> Command {
    let mut commande = Command::new("bash");
    commande.arg(scripts.join(nom)).current_dir(ici);
    tickets::sans_git_herite(&mut commande);
    commande
}

fn reussi(commande: &mut Command) -> Result<(), Erreur> {
    let sortie = commande.output()?;
    if sortie.status.success() {
        return Ok(());
    }
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    Err(Erreur::Panne(erreur.trim().to_string()))
}

/// Les défauts que le contrôle du plan signale dans la mémoire de `ici` ; aucun sans plan ni spec.
fn defauts_du_plan(scripts: &Path, ici: &Path) -> Result<BTreeSet<String>, Erreur> {
    let memoire = Memoire::de(ici);
    if !memoire.chemin("factory/plan.md").is_file() || !memoire.chemin("factory/spec.md").is_file()
    {
        return Ok(BTreeSet::new());
    }
    let sortie = script(scripts, "verifier-plan.sh", ici).output()?;
    // 1 : des défauts.
    if !matches!(sortie.status.code(), Some(0 | 1)) {
        let erreur = String::from_utf8_lossy(&sortie.stderr);
        return Err(Erreur::Panne(format!(
            "le contrôle du plan a échoué : {}",
            erreur.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&sortie.stdout)
        .lines()
        .filter(|ligne| ligne.starts_with("DÉFAUT:"))
        .map(String::from)
        .collect())
}

/// Le nom du conflit d'un plan défectueux.
const PLAN: &str = "plan.md";

fn defaut_nouveau(scripts: &Path, ici: &Path, note: &Note) -> Result<bool, Erreur> {
    Ok(!defauts_du_plan(scripts, ici)?.is_subset(&note.defauts_connus))
}

/// Sur un poste sans identité git, les commits sont signés de Kabiri.
fn signer_si_besoin(git: &mut Command, ici: &Path) -> Result<(), Erreur> {
    for cle in ["user.name", "user.email"] {
        let lue = tickets::git(ici, &["config", cle])?;
        if lue.stdout.trim_ascii().is_empty() {
            copie::signer_kabiri(git);
            break;
        }
    }
    Ok(())
}

/// `git` dans la copie, sans les hooks du dépôt ni la signature, qui pourrait attendre une saisie.
fn git_de_fusion(ici: &Path, args: &[&str]) -> Result<std::process::Output, Erreur> {
    let reglages = [
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "rerere.enabled=false",
        "-c",
        "commit.gpgsign=false",
    ];
    let args = [&reglages[..], args].concat();
    let mut git = tickets::commande_git(ici, &args);
    signer_si_besoin(&mut git, ici)?;
    Ok(git.output()?)
}

fn fusionner(ici: &Path, commit: &str) -> Result<(), Erreur> {
    let args = [
        "merge",
        "--quiet",
        "--no-ff",
        "--no-commit",
        "--no-autostash",
        commit,
    ];
    let sortie = git_de_fusion(ici, &args)?;
    // En conflit, git sort en échec, la fusion commencée.
    if en_fusion(ici)? {
        return Ok(());
    }
    tickets::reussie(&args, sortie).map(drop)
}

fn en_fusion(ici: &Path) -> Result<bool, Erreur> {
    let sortie = tickets::git(ici, &["rev-parse", "--quiet", "--verify", "MERGE_HEAD"])?;
    Ok(sortie.status.success())
}

/// Les fichiers que git dit encore en conflit.
fn non_reunis(ici: &Path) -> Result<Vec<String>, Erreur> {
    let args = ["diff", "--name-only", "-z", "--diff-filter=U"];
    let sortie = tickets::git_reussi(ici, &args)?;
    Ok(copie::noms(&sortie)
        .map(|nom| nom.to_string_lossy().into_owned())
        .collect())
}

/// Le fichier a encore une marque de conflit.
fn marque(chemin: &Path) -> io::Result<bool> {
    match fs::read(chemin) {
        Ok(contenu) => Ok(contenu
            .split(|&octet| octet == b'\n')
            .any(|l| l.starts_with(b"<<<<<<< ") || l.starts_with(b">>>>>>> "))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// La branche du ticket est au commit qui fusionne `commit`.
fn commitee(copie: &Copie, id: u64, commit: &str) -> Result<bool, Erreur> {
    let second = format!("refs/heads/{}^2", copie::nom_de_branche(id));
    Ok(copie.commit_de(&second)?.as_deref() == Some(commit))
}

/// Commite la réunion et fait du projet réuni le nouveau départ du ticket. Refusée, en les nommant,
/// tant qu'il reste une marque, un fichier en conflit ou un défaut nouveau du plan. `scripts` est le
/// dossier des scripts de la factory.
pub fn valider(copie: &Copie, id: u64, scripts: &Path) -> Result<(), Erreur> {
    let restent = valider_sans_conflit(copie, id, scripts)?;
    if restent.is_empty() {
        return Ok(());
    }
    Err(Erreur::refus(format!(
        "il reste un conflit après la fusion : {}",
        restent.join(", ")
    )))
}

/// Comme `valider`, mais rend les conflits qui restent, rien n'étant alors commité ; aucun une
/// fois la réunion commitée.
pub(crate) fn valider_sans_conflit(
    copie: &Copie,
    id: u64,
    scripts: &Path,
) -> Result<Vec<String>, Erreur> {
    let mut note = lire_la_note(copie, id)?;
    let Some(commit) = note.projet.clone() else {
        return Err(Erreur::refus(format!(
            "aucune fusion n'est en cours pour le ticket #{id}"
        )));
    };
    let restent = restants(copie, id, scripts)?;
    if !restent.is_empty() {
        return Ok(restent);
    }
    let ici = copie.code();
    if note.code {
        if en_fusion(&ici)? {
            // Ce qui a été contrôlé est sur le disque : c'est lui qui est commité.
            copie::sans_hooks(&ici, &["add", "-A"])?;
            let message = format!("chore: fusionner le projet dans le ticket #{id}");
            commiter(&ici, &message)?;
        }
        if !commitee(copie, id, &commit)? {
            return Err(Erreur::refus("la fusion commencée n'est plus là"));
        }
    }
    note.validee = true;
    noter(copie, id, &note)?;
    finir(copie, id, note)?;
    Ok(Vec::new())
}

fn commiter(ici: &Path, message: &str) -> Result<(), Erreur> {
    let args = ["commit", "--quiet", "--no-verify", "-m", message];
    tickets::reussie(&args, git_de_fusion(ici, &args)?).map(drop)
}

/// Les conflits de la fusion en cours pas encore réglés : une marque, un fichier en conflit ou un
/// défaut nouveau du plan.
fn restants(copie: &Copie, id: u64, scripts: &Path) -> Result<Vec<String>, Erreur> {
    let note = lire_la_note(copie, id)?;
    let ici = copie.code();
    let en_memoire = Memoire::de(&ici);
    let mut restent = Vec::new();
    if note.code {
        restent = non_reunis(&ici)?;
        for nom in &note.code_en_conflit {
            if !restent.contains(nom) && marque(&ici.join(nom))? {
                restent.push(nom.clone());
            }
        }
    }
    for (nom, fichier) in &note.memoire_en_conflit {
        if !restent.contains(nom) && marque(&en_memoire.chemin(fichier))? {
            restent.push(nom.clone());
        }
    }
    if !restent.iter().any(|nom| nom == PLAN) && defaut_nouveau(scripts, &ici, &note)? {
        restent.push(PLAN.into());
    }
    Ok(restent)
}

/// Avant une session de fusion : son verdict est à venir.
pub(crate) fn attendre_le_verdict(copie: &Copie, id: u64) -> Result<(), Erreur> {
    let mut note = lire_la_note(copie, id)?;
    note.verdict = Some(ATTENDU.into());
    Ok(noter(copie, id, &note)?)
}

/// « kanban.sh fait » pendant une session de fusion : la fusion est dite résolue, sans que le
/// ticket bouge. Faux hors d'une telle session.
pub(crate) fn noter_resolu(copie: &Copie, id: u64) -> Result<bool, Erreur> {
    let mut note = lire_la_note(copie, id)?;
    if note.verdict.is_none() {
        return Ok(false);
    }
    note.verdict = Some(RESOLU.into());
    noter(copie, id, &note)?;
    Ok(true)
}

/// La session de fusion s'est dite finie.
pub(crate) fn resolu(copie: &Copie, id: u64) -> Result<bool, Erreur> {
    Ok(lire_la_note(copie, id)?.verdict.as_deref() == Some(RESOLU))
}

/// Les corrections déjà faites à la suite de cette fusion.
pub(crate) fn corrections(copie: &Copie, id: u64) -> Result<u32, Erreur> {
    Ok(lire_la_note(copie, id)?.corrections)
}

/// Commite ce que la session a corrigé et le compte.
pub(crate) fn commiter_la_correction(copie: &Copie, id: u64) -> Result<(), Erreur> {
    let ici = copie.code();
    if !tickets::non_commites(&ici)?.is_empty() {
        copie::sans_hooks(&ici, &["add", "-A"])?;
        commiter(
            &ici,
            &format!("fix: corriger après la fusion du ticket #{id}"),
        )?;
    }
    let mut note = lire_la_note(copie, id)?;
    note.corrections += 1;
    note.verdict = None;
    Ok(noter(copie, id, &note)?)
}

/// La fusion est rendue à l'humain : une réunion pas commitée est annulée, plus aucun verdict
/// n'est attendu et, au prochain « Prêt », les corrections repartent de zéro.
pub(crate) fn abandonner(copie: &Copie, id: u64) -> Result<(), Erreur> {
    reprendre(copie, id)?;
    demandes::effacer(copie)?;
    let mut note = lire_la_note(copie, id)?;
    if note.corrections == 0 && note.verdict.is_none() {
        return Ok(());
    }
    note.corrections = 0;
    note.verdict = None;
    Ok(noter(copie, id, &note)?)
}

/// Fait du projet réuni le départ du ticket. Se rejoue : la note et l'image restent jusqu'au bout.
fn finir(copie: &Copie, id: u64, mut note: Note) -> Result<(), Erreur> {
    let Some(commit) = note.projet.take() else {
        return Ok(());
    };
    let dossier = dossier(copie, id);
    let image = Memoire::de(&dossier.join("projet")).chemin("");
    let ici = Memoire::de(&copie.code()).chemin("");
    let mut depart = copie.depart(id)?;
    let mut empreintes = BTreeMap::new();
    for nom in copie::rendus(&image)? {
        // Jamais reçu par le ticket, un fichier de ce genre passerait pour effacé par lui.
        if retour::libre(&nom)
            && !depart.memoire.contains_key(&nom)
            && copie::lire(&ici, &nom)?.is_none()
        {
            continue;
        }
        if let Some(contenu) = copie::lire(&image, &nom)? {
            empreintes.insert(nom, empreinte(&contenu));
        }
    }
    copie.garder_les_textes(id, &image)?;
    depart.commit = commit;
    depart.memoire = empreintes;
    depart.date = note.date.clone();
    copie.noter_le_depart(id, &depart)?;
    note.validee = false;
    note.verdict = None;
    note.noter_les_resolus();
    note.fusionne = true;
    note.code_fusionne |= note.code;
    noter(copie, id, &note)?;
    copie::effacer(&dossier)?;
    Ok(())
}

/// Après une coupure : finit la fusion commitée, annule celle qui ne l'est pas. Sans fusion en
/// cours, rien.
pub fn reprendre(copie: &Copie, id: u64) -> Result<(), Erreur> {
    let mut note = lire_la_note(copie, id)?;
    let Some(commit) = note.projet.clone() else {
        return Ok(());
    };
    let finie = note.validee || note.code && commitee(copie, id, &commit)?;
    // Finie, la remise au commit du ticket ôte le `MERGE_HEAD` qu'un git tué a pu laisser. Le code
    // d'un autre ticket n'est pas à défaire.
    if note.code && copie.occupant()? == Some(id) && copie.reconnaitre()? {
        remettre_au_bout(copie, id)?;
        if note.ranges && !finie {
            copie.rendre_les_ranges(id)?;
        }
    }
    if finie {
        return finir(copie, id, note);
    }
    let avant = dossier(copie, id).join("ticket");
    if avant.is_dir()
        && let Some(memoire) = copie.memoire_de(id)
    {
        let ici = memoire.chemin("");
        // Le suivi n'est pas réuni : il garde ce que la session de fusion y a écrit.
        for nom in copie::rendus(&ici)? {
            if suivi::est_du_suivi(&nom) && !nom.ends_with("historique.js") {
                copie::copier(&ici, &avant, nom.as_ref())?;
            }
        }
        poser_la_memoire(&avant, &ici)?;
    }
    note.projet = None;
    noter(copie, id, &note)?;
    copie::effacer(&dossier(copie, id))?;
    Ok(())
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[test]
    fn REQ095_AC6_les_conflits_resolus_fichiers_puis_blocs_chacun_une_fois() {
        let paires = |noms: &[&str]| {
            noms.iter()
                .map(|n| (n.to_string(), "factory/spec.md".to_string()))
                .collect::<Vec<_>>()
        };
        let noms = |noms: &[&str]| noms.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let mut note = Note {
            code_en_conflit: noms(&["src/liste.css"]),
            memoire_en_conflit: paires(&["REQ-009", "plan.md", "REQ-009"]),
            ..Note::default()
        };
        note.noter_les_resolus();
        assert_eq!(note.conflits, ["src/liste.css", "REQ-009", "plan.md"]);
        // La fusion recommence : les conflits déjà résolus restent, les fichiers avant les blocs.
        note.code_en_conflit = noms(&["src/liste.css", "src/a.rs", "src/b.rs"]);
        note.memoire_en_conflit = paires(&["REQ-009", "DEC-002"]);
        note.noter_les_resolus();
        assert_eq!(
            note.conflits,
            [
                "src/liste.css",
                "src/a.rs",
                "src/b.rs",
                "REQ-009",
                "plan.md",
                "DEC-002"
            ]
        );
        assert_eq!(
            detail(&Moment::Finie(&note.conflits)),
            "Conflit résolu : src/liste.css, src/a.rs, src/b.rs, REQ-009, plan.md et 1 autre"
        );
    }

    #[test]
    fn REQ095_AC5_chaque_moment_de_la_fusion_a_son_detail() {
        let noms = |noms: &[&str]| noms.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let conflits = noms(&["src/liste.css", "REQ-009"]);
        let sept = noms(&["a", "b", "c", "d", "e", "f", "g", "h"]);
        for (moment, attendu) in [
            (Moment::Inchange, "Le projet n'a pas changé"),
            (Moment::Attente(41), "Attend la fin de la fusion de #41"),
            (Moment::Reunion, "Réunion avec les changements du projet"),
            (
                Moment::Recommence,
                "Le projet a encore changé : la fusion recommence",
            ),
            (
                Moment::Conflit(&conflits),
                "Conflit à résoudre : src/liste.css, REQ-009",
            ),
            (Moment::Suite(&[]), "Sans conflit · suite complète en cours"),
            (
                Moment::Suite(&conflits),
                "Conflit résolu : src/liste.css, REQ-009 · suite complète en cours",
            ),
            (
                Moment::Correction(&[], 1),
                "Sans conflit · correction 1 sur 2",
            ),
            (
                Moment::Correction(&conflits, 2),
                "Conflit résolu : src/liste.css, REQ-009 · correction 2 sur 2",
            ),
            (Moment::Finie(&[]), "Sans conflit"),
            (
                Moment::Finie(&conflits),
                "Conflit résolu : src/liste.css, REQ-009",
            ),
            (
                Moment::Finie(&sept),
                "Conflit résolu : a, b, c, d, e et 3 autres",
            ),
            (Moment::Echec, "Pas encore dans le projet"),
        ] {
            assert_eq!(detail(&moment), attendu);
        }
    }
}
