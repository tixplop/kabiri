//! Prise en charge d'un projet existant : quand la page la propose, et les faits de sa carte.

use serde::Serialize;

use crate::memoire::Memoire;
use crate::tickets::{self, Erreur};
use crate::{activites, import, projet};

/// Pourquoi elle ne peut pas démarrer quand Kabiri est occupé.
const OCCUPE: &str =
    "Une commande est en cours. La prise en charge pourra commencer quand elle sera finie.";

/// Ce que la page montre de la prise en charge.
#[derive(Serialize)]
pub(crate) struct PriseEnCharge {
    etat: &'static str,
    commits: u64,
    fichiers_suivis: usize,
    /// Le plus grand tag `vX.Y.Z` atteignable, s'il y en a un.
    version: Option<String>,
    /// Les fichiers non commités, qui l'empêchent de démarrer.
    fichiers: Vec<String>,
    cause: String,
    raison: Option<&'static str>,
}

/// Du code avec un commit, et rien que Kabiri ou simple-factory y aurait commencé : les mêmes
/// refus que `adopt.sh etat`. `git` n'est lancé qu'en dernier.
pub(crate) fn proposee(memoire: &Memoire) -> Result<bool, Erreur> {
    if memoire.a_un_produit()
        || activites::commence(memoire)
        || memoire.chemin("factory/spec.md").is_file()
        || activites::specs(memoire)?
            .iter()
            .any(|(_, texte)| !texte.is_empty())
        || import::possible(memoire)
    {
        return Ok(false);
    }
    let projet = memoire.projet();
    // Un dépôt que `git` ne lit pas n'est pas proposé : le traitement et le lancement le disent.
    Ok(!projet::sans_code(projet)?
        && tickets::a_un_depot(projet)
        && tickets::a_un_commit(projet).unwrap_or(false))
}

/// `None` si elle n'est pas proposée.
pub(crate) fn vue(memoire: &Memoire, occupe: bool) -> Result<Option<PriseEnCharge>, Erreur> {
    if !proposee(memoire)? {
        return Ok(None);
    }
    let projet = memoire.projet();
    let commits = tickets::git_reussi(projet, &["rev-list", "--count", "HEAD"])?;
    let commits = String::from_utf8_lossy(&commits)
        .trim()
        .parse()
        .map_err(|_| Erreur::Panne("git rev-list : nombre de commits illisible".to_string()))?;
    let suivis = tickets::git_reussi(projet, &["ls-files", "-z"])?;
    Ok(Some(PriseEnCharge {
        etat: "proposee",
        commits,
        fichiers_suivis: suivis.iter().filter(|&&octet| octet == 0).count(),
        version: tickets::plus_grande(tickets::versions(projet)?),
        fichiers: tickets::non_commites(projet)?,
        cause: String::new(),
        raison: occupe.then_some(OCCUPE),
    }))
}
