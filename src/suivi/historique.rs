//! L'historique des commandes : `historique.js`, une ligne `projet({…});` puis une ligne
//! `demande({…});` par commande.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;
use time::{Date, Month};

use super::couts::{self, Appel, Cout};
use super::{PHASES, PLAN, Suivi, USAGE_LU, ajouter, en_ligne, nom, panne, produit, texte_lu};
use crate::memoire::Memoire;
use crate::tickets::{self, Erreur};

pub(super) const FICHIER: &str = "historique.js";
const SCHEMA: &str = "https://raw.githubusercontent.com/tixplop/simple-factory/master/schemas/historique.schema.json";
/// Une pause plus longue entre deux appels n'est pas du travail, en secondes.
const PAUSE: i64 = 900;

/// Range la commande dans l'historique ; reprise après sa fin, elle remplace sa ligne.
pub(super) fn ranger(memoire: &Memoire, suivi: &mut Suivi) -> Result<(), Erreur> {
    if suivi.debut.is_empty() {
        return Ok(());
    }
    ajouter(memoire, USAGE_LU, "").map_err(panne)?;
    ajouter(memoire, PHASES, "").map_err(panne)?;
    let usage = texte_lu(memoire, &nom(USAGE_LU)).map_err(panne)?;
    // Trié par octets : l'ordre des appels compte pour le temps de travail.
    let mut triees: Vec<&str> = usage.lines().collect();
    triees.sort_unstable();
    let appels = couts::lire_l_usage(&triees.join("\n"), "");
    let phases = texte_lu(memoire, &nom(PHASES)).map_err(panne)?;

    let historique = texte_lu(memoire, &nom(FICHIER)).map_err(panne)?;
    let repere = repere(&suivi.debut);
    // La version livrée : celle du dernier tag, si aucune autre commande ne l'a déjà.
    let livree = Some(&suivi.commande)
        .filter(|c| ["build", "release"].contains(&c.as_str()) && suivi.statut == "terminé")
        .and_then(|_| dernier_tag(memoire.projet()))
        .filter(|tag| {
            let notee = format!("\"version\": \"{tag}\",");
            let mut autres = historique.lines().filter(|l| !l.starts_with(&repere));
            !autres.any(|l| l.contains(&notee))
        });

    let (nombre, commits) = commits(memoire.projet(), &suivi.debut);
    let ligne = ligne(
        suivi,
        &en_ligne(&suivi.arguments)?,
        &appels,
        &phases,
        nombre,
        &commits,
        livree.as_deref(),
    )?;
    let entete = entete(memoire)?;
    let gardees: String = historique
        .lines()
        .filter(|l| l.starts_with("demande(") && !l.contains(&repere))
        .map(|l| format!("{l}\n"))
        .collect();
    let texte = format!("{entete}{gardees}{ligne}\n");
    memoire.ecrire(&nom(FICHIER), &texte, 0o644).map_err(panne)
}

/// La première ligne du fichier, `projet({…});`.
pub(super) fn entete(memoire: &Memoire) -> Result<String, Erreur> {
    let plan = texte_lu(memoire, PLAN).map_err(panne)?;
    Ok(format!(
        "projet({{\"$schema\": \"{SCHEMA}\", \"format\": 1, \"produit\": \"{}\"}});\n",
        produit(&plan).unwrap_or_default()
    ))
}

/// Range une commande qu'une autre remplace, sauf si elle l'est déjà : même début, ou même fin
/// quand elle a été importée.
pub(super) fn ranger_si_absente(memoire: &Memoire, suivi: &mut Suivi) -> Result<(), Erreur> {
    let historique = texte_lu(memoire, &nom(FICHIER)).map_err(panne)?;
    let rangee = historique.contains(&repere(&suivi.debut)) && !suivi.en_cours();
    let importee = !suivi.fin.is_empty()
        && historique.contains(&format!(", \"fin\": \"{}\", \"commande\"", suivi.fin));
    if rangee || importee {
        return Ok(());
    }
    ranger(memoire, suivi)
}

/// `principal`, plus les commandes de `autre` qu'il n'a pas, d'après leur début ; de deux lignes de
/// même début, la finie la plus tard reste.
pub(crate) fn fusionner(principal: &str, autre: &str) -> String {
    if principal.is_empty() {
        return autre.to_string();
    }
    let champ = |ligne: &str, avant: &str| -> Option<String> {
        let (_, suite) = ligne.split_once(avant)?;
        suite.split('"').next().map(String::from)
    };
    let debut = |ligne: &str| champ(ligne, "demande({\"debut\": \"");
    let fin = |ligne: &str| champ(ligne, ", \"fin\": \"");
    let mut lignes: Vec<&str> = principal.lines().collect();
    for ligne in autre.lines().filter(|l| debut(l).is_some()) {
        match lignes.iter_mut().find(|l| debut(l) == debut(ligne)) {
            Some(la) if fin(ligne) > fin(la) => *la = ligne,
            Some(_) => {}
            None => lignes.push(ligne),
        }
    }
    lignes.iter().map(|l| format!("{l}\n")).collect()
}

/// Le début de la ligne de la commande commencée à cette date.
fn repere(debut: &str) -> String {
    format!("demande({{\"debut\": \"{debut}\",")
}

/// Le dernier tag `vX.Y.Z` atteignable, dans l'ordre des numéros ; aucun sans git.
fn dernier_tag(projet: &Path) -> Option<String> {
    tickets::plus_grande(tickets::tags_atteignables(projet).ok()?)
}

/// Le nombre de commits depuis cette date, avec ou sans tâche, `None` si git ne le dit pas, et le
/// commit de chaque tâche, lu dans les messages « type(T-nnn) », le plus ancien s'il y en a
/// plusieurs. Les commits reçus par une fusion et les commits de fusion ne comptent pas.
fn commits(projet: &Path, debut: &str) -> (Option<usize>, HashMap<String, String>) {
    let depuis = format!("--since={debut}");
    let args = [
        "log",
        &depuis,
        "--first-parent",
        "--no-merges",
        "--format=%h %s",
    ];
    let Ok(sortie) = tickets::git(projet, &args) else {
        return (None, HashMap::new());
    };
    let lignes = String::from_utf8_lossy(&sortie.stdout);
    let nombre = sortie.status.success().then(|| lignes.lines().count());
    // Du plus récent au plus ancien : le dernier inséré reste.
    let par_tache = lignes
        .lines()
        .filter_map(|ligne| {
            let (commit, sujet) = ligne.split_once(' ')?;
            let (tache, _) = tache_du_sujet(sujet)?;
            Some((tache.to_string(), commit.to_string()))
        })
        .collect();
    (nombre, par_tache)
}

/// La tâche d'un sujet de commit « type(T-nnn) », et ce qui suit.
pub(super) fn tache_du_sujet(sujet: &str) -> Option<(&str, &str)> {
    let (genre, suite) = sujet.split_once('(')?;
    let (tache, suite) = suite.split_once(')')?;
    let numero = tache.strip_prefix("T-")?;
    (genre.bytes().all(|o| o.is_ascii_lowercase()) && numero.bytes().all(|o| o.is_ascii_digit()))
        .then_some((tache, suite))
}

#[derive(Serialize)]
struct Agent<'a> {
    agent: &'a str,
    modele: &'a str,
    #[serde(flatten)]
    cout: Cout,
}

#[derive(Serialize)]
struct Etape<'a> {
    id: &'a str,
    actif: i64,
    usd: f64,
    tokens: u64,
}

#[derive(Serialize)]
struct Tache<'a> {
    id: &'a str,
    titre: &'a str,
    statut: &'a str,
    corrections: u64,
    relances: u64,
    commit: Option<&'a str>,
    debut: &'a str,
    fin: &'a str,
    actif: i64,
    agents: Vec<Agent<'a>>,
    phases: Vec<Phase<'a>>,
}

#[derive(Serialize)]
struct Phase<'a> {
    phase: &'a str,
    duree: i64,
    usd: f64,
    tokens: u64,
}

/// La ligne `demande(…)` d'une commande, telle que le suivi la laisse ; sans fin, elle est
/// « arrêtée » à sa dernière mise à jour. `arguments` est déjà écrit en JSON ; `appels` est trié ;
/// `phases` est le texte de `.phases.tsv` ; `nombre`, celui des commits, s'il est connu.
pub(super) fn ligne(
    suivi: &mut Suivi,
    arguments: &str,
    appels: &[Appel],
    phases: &str,
    nombre: Option<usize>,
    commits: &HashMap<String, String>,
    livree: Option<&str>,
) -> Result<String, Erreur> {
    if suivi.fin.is_empty() {
        suivi.statut = "arrêté".to_string();
        suivi.fin.clone_from(&suivi.mise_a_jour);
    }
    suivi.chiffrer(appels);
    let fin = suivi.fin.as_str();

    let etapes: Vec<Etape> = suivi
        .etapes
        .iter()
        .filter(|e| !e.suivie.debut.is_empty() && e.statut != "ignorée")
        .map(|e| Etape {
            id: &e.id,
            actif: actif(appels, &e.suivie.debut, e.suivie.fin_ou(fin)),
            usd: e.suivie.cout.usd,
            tokens: e.suivie.cout.tokens(),
        })
        .collect();
    // Les seules tâches travaillées pendant la commande.
    let taches: Vec<Tache> = suivi
        .taches
        .iter()
        .filter(|t| !t.suivie.debut.is_empty())
        .map(|t| {
            let debut = t.suivie.debut.as_str();
            let fin = t.suivie.fin_ou(fin);
            Tache {
                id: &t.id,
                titre: &t.titre,
                statut: &t.statut,
                corrections: t.corrections,
                relances: t.relances,
                commit: commits.get(&t.id).map(String::as_str),
                debut,
                fin,
                actif: actif(appels, debut, fin),
                agents: agents(appels, debut, fin),
                phases: phases_de(phases, &t.id, fin, appels),
            }
        })
        .collect();

    Ok(format!(
        "demande({{\"debut\": {}, \"fin\": {}, \"commande\": {}, \"arguments\": {arguments}, \
         \"statut\": {}, \"factory\": {}, \"version\": {}, \"actif\": {}, \"commits\": {}, \
         \"agents\": {}, \"etapes\": {}, \"taches\": {}}});",
        en_ligne(&suivi.debut)?,
        en_ligne(&suivi.fin)?,
        en_ligne(&suivi.commande)?,
        en_ligne(&suivi.statut)?,
        en_ligne(&suivi.factory)?,
        en_ligne(&livree)?,
        actif(appels, &suivi.debut, fin),
        en_ligne(&nombre)?,
        en_ligne(&agents(appels, &suivi.debut, fin))?,
        en_ligne(&etapes)?,
        en_ligne(&taches)?,
    ))
}

/// Les appels de la fenêtre `[debut, fin)`.
fn entre<'a>(appels: &'a [Appel], debut: &str, fin: &str) -> impl Iterator<Item = &'a Appel> {
    appels
        .iter()
        .filter(move |a| couts::dans(&a.date, debut, fin))
}

/// Les secondes depuis 1970 d'une date `AAAA-MM-JJTHH:MM:SSZ` ; `None` si elle est invalide.
pub(super) fn instant(date: &str) -> Option<i64> {
    let nombre = |de, a| date.get(de..a).and_then(|s: &str| s.parse::<u8>().ok());
    let lue = || {
        let annee = date.get(0..4)?.parse().ok()?;
        let mois = Month::try_from(nombre(5, 7)?).ok()?;
        let jour = Date::from_calendar_date(annee, mois, nombre(8, 10)?).ok()?;
        let heure = jour
            .with_hms(nombre(11, 13)?, nombre(14, 16)?, nombre(17, 19)?)
            .ok()?;
        Some(heure.assume_utc().unix_timestamp())
    };
    lue()
}

/// Comme `instant`, 0 pour une date invalide.
fn secondes(date: &str) -> i64 {
    instant(date).unwrap_or(0)
}

/// Le temps de travail de la fenêtre, en secondes : sans les pauses trop longues.
fn actif(appels: &[Appel], debut: &str, fin: &str) -> i64 {
    let mut dernier = secondes(debut);
    let mut total = 0;
    let dates = entre(appels, debut, fin).map(|a| a.date.as_str());
    for date in dates.chain([fin]) {
        let suivant = secondes(date);
        if suivant > dernier {
            if suivant - dernier <= PAUSE {
                total += suivant - dernier;
            }
            dernier = suivant;
        }
    }
    total
}

/// L'usage de la fenêtre par agent et par modèle, dans l'ordre de leur premier appel.
fn agents<'a>(appels: &'a [Appel], debut: &str, fin: &str) -> Vec<Agent<'a>> {
    let mut agents: Vec<Agent> = Vec::new();
    for appel in entre(appels, debut, fin) {
        let agent = Some(appel.agent.as_str()).filter(|a| !a.is_empty());
        let agent = agent.unwrap_or("inconnu");
        let connu = agents
            .iter()
            .position(|a| a.agent == agent && a.modele == appel.modele);
        let rang = connu.unwrap_or_else(|| {
            agents.push(Agent {
                agent,
                modele: &appel.modele,
                cout: Cout::default(),
            });
            agents.len() - 1
        });
        agents[rang].cout.ajouter(appel);
    }
    agents
}

/// Les phases de la tâche commencées avant sa fin : chacune dure jusqu'à la suivante.
fn phases_de<'a>(phases: &'a str, tache: &str, fin: &'a str, appels: &[Appel]) -> Vec<Phase<'a>> {
    let notees: Vec<(&str, &str)> = phases
        .lines()
        .filter_map(|ligne| {
            let mut champs = ligne.split('\t');
            let (date, id) = (champs.next()?, champs.next()?);
            (id == tache && date < fin).then(|| (date, champs.next().unwrap_or_default()))
        })
        .collect();
    let fins = notees.iter().skip(1).map(|&(date, _)| date).chain([fin]);
    notees
        .iter()
        .zip(fins)
        .map(|(&(debut, phase), fin)| {
            let cout = couts::cumuler(appels, debut, fin);
            Phase {
                phase,
                duree: secondes(fin) - secondes(debut),
                usd: cout.usd,
                tokens: cout.tokens(),
            }
        })
        .collect()
}
