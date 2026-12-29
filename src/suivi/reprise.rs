//! La reprise de l'historique : au premier `début` d'un projet sans `historique.js`, ses commandes
//! passées sont cherchées dans les transcriptions de Claude Code.
//!
//! Une commande passée est tapée par l'humain, lancée par l'agent (skill) ou enchaînée dans la même
//! session (`suivi.sh début`). Ses étapes, phases, versions et sa fin sont lues dans les appels à
//! `suivi.sh` ; ses tâches, dans les commits du produit.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use time::OffsetDateTime;

use super::couts::{self, agent, entrees, usage_de};
use super::historique::{self, entete, instant, tache_du_sujet};
use super::{
    Contexte, Etape, PHASES_DE_TACHE, PLAN, PRECEDENT, STATUTS_D_ETAPE, STATUTS_DE_FIN, Suivi,
    Suivie, Tache, etapes_de, lire, nom, panne, propre, taches_du_plan, texte_lu,
};
use crate::memoire::Memoire;
use crate::tickets::{self, Erreur};

const PLAN_ARCHIVE: &str = "factory/plan-archive.md";
/// Le repère d'une ligne qui rapporte un appel à l'API.
const USAGE: &str = "\"usage\":{\"input_tokens\":";
/// Le repère d'une commande tapée.
const TAPEE: &str = "\"content\":\"<command-";
/// Une commande sans fin active depuis moins longtemps est encore en cours, en secondes.
const ACTIVE: i64 = 900;
/// Une commande tapée puis lancée en skill dans ce délai n'en fait qu'une, en secondes.
const MEME_COMMANDE: i64 = 600;

/// Ce qu'une ligne de transcription dit d'une commande.
#[derive(Debug, PartialEq)]
enum Fait {
    Commande(String, String),
    Debut(String),
    Version(String),
    /// Une tâche citée dans un appel Bash.
    Cite(String),
    Fin(String),
    Etape(String, String),
    Phase(String, String),
}

struct Evenement {
    t: i64,
    session: String,
    fait: Fait,
}

/// Ce que les transcriptions ont donné, dans l'ordre de lecture.
#[derive(Default)]
struct Lecture {
    evenements: Vec<Evenement>,
    /// Les lignes de `.usage.tsv`, chacune suivie de sa session.
    usage: Vec<String>,
}

/// Une commande retrouvée.
struct Passee {
    session: String,
    commande: String,
    arguments: String,
    debut: i64,
    /// Le début de la commande suivante de la session.
    suivante: i64,
    /// Un appel à `suivi.sh` l'a suivie.
    suivie: bool,
    fin: Option<(i64, String)>,
    versions: Vec<(i64, String)>,
    citees: HashSet<String>,
    etapes: Vec<(i64, String, String)>,
    phases: Vec<(i64, String, String)>,
}

/// Un appel à l'API : son heure, sa session, sa ligne de `.usage.tsv`.
struct Usage {
    t: i64,
    session: String,
    ligne: String,
}

/// Ce que le produit dit de ses tâches et de ses livraisons.
#[derive(Default)]
struct Produit {
    /// Date et nom des tags `vX.Y.Z`.
    tags: Vec<(i64, String)>,
    /// Tâche, date, commit et titre ; le commit le plus récent de chaque tâche.
    commits: Vec<(String, i64, String, String)>,
    /// Corrections et relances notées au plan.
    reprises: HashMap<String, (u64, u64)>,
}

/// La date `AAAA-MM-JJTHH:MM:SSZ` de ces secondes depuis 1970.
fn iso(t: i64) -> String {
    OffsetDateTime::from_unix_timestamp(t)
        .map(tickets::dater)
        .unwrap_or_default()
}

/// Le texte d'une chaîne JSON à partir de son début, encore échappé.
fn chaine(s: &str) -> &str {
    let fin = s.match_indices('"').map(|(i, _)| i).find(|&i| {
        let barres = s[..i].bytes().rev().take_while(|&o| o == b'\\').count();
        barres % 2 == 0
    });
    &s[..fin.unwrap_or(s.len())]
}

/// Ce qui suit la première occurrence du repère, jusqu'à la fin de sa chaîne.
fn valeur<'a>(texte: &'a str, repere: &str) -> Option<&'a str> {
    Some(chaine(texte.split_once(repere)?.1))
}

/// Des arguments, restés échappés : retours à la ligne et tabulations en espaces, `\/` en `/`.
fn arguments(echappes: &str) -> String {
    let mut texte = String::new();
    let mut lus = echappes.chars();
    while let Some(c) = lus.next() {
        if c != '\\' {
            texte.push(c);
            continue;
        }
        match lus.next() {
            Some('n' | 'r' | 't' | 'b' | 'f') => {
                if !texte.ends_with(' ') {
                    texte.push(' ');
                }
            }
            Some('/') => texte.push('/'),
            autre => {
                texte.push('\\');
                texte.extend(autre);
            }
        }
    }
    propre(texte.trim_matches(' '))
}

/// La commande `/factory:<nom>` tapée, avec ses arguments.
fn commande_tapee(contenu: &str) -> Option<Fait> {
    let commande = contenu.split("<command-name>").skip(1).find_map(|suite| {
        let suite = suite.strip_prefix('/').unwrap_or(suite);
        let (nom, _) = suite
            .strip_prefix("factory:")?
            .split_once("</command-name>")?;
        (!nom.is_empty() && nom.bytes().all(|o| o.is_ascii_lowercase())).then_some(nom)
    })?;
    let saisis = contenu.split_once("<command-args>").map_or("", |(_, a)| a);
    let saisis = saisis.split("</command-args>").next().unwrap_or_default();
    Some(Fait::Commande(commande.to_string(), arguments(saisis)))
}

/// Le mot qui suit au moins une espace, et le reste.
fn mot(s: &str) -> Option<(&str, &str)> {
    let suite = s.strip_prefix(' ')?.trim_start_matches(' ');
    let fin = suite.find([' ', ';', '&', '|', '\\', '"']);
    let (mot, reste) = suite.split_at(fin.unwrap_or(suite.len()));
    (!mot.is_empty()).then_some((mot, reste))
}

fn est_tache(id: &str) -> bool {
    id.strip_prefix("T-")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|o| o.is_ascii_digit()))
}

/// Ce que dit une commande Bash : version de la factory, appels à `suivi.sh`, tâches citées.
fn commande_bash(commande: &str) -> Vec<Fait> {
    let mut faits = Vec::new();
    const FACTORY: &str = "simple-factory/factory/";
    let version = commande.match_indices(FACTORY).find_map(|(i, _)| {
        let suite = &commande[i + FACTORY.len()..];
        let fin = suite.find(|c: char| !c.is_ascii_digit() && c != '.')?;
        (fin > 0 && suite[fin..].starts_with('/')).then(|| &suite[..fin])
    });
    faits.extend(version.map(|v| Fait::Version(v.to_string())));

    let mut reste = commande;
    while let Some((_, appel)) = reste.split_once("suivi.sh") {
        reste = appel;
        let Some((action, suite)) = mot(appel.trim_start_matches(['\\', '"'])) else {
            continue;
        };
        let actions = ["début", "debut", "fin", "étape", "etape", "tâche", "tache"];
        if !actions.contains(&action) {
            continue;
        }
        let Some((premier, suite)) = mot(suite) else {
            continue;
        };
        let (second, suite) = mot(suite).unwrap_or(("", suite));
        reste = suite;
        let (premier_lu, second_lu) = (premier.to_string(), second.to_string());
        faits.extend(match action {
            "début" | "debut" => Some(Fait::Debut(premier_lu)),
            "fin" => STATUTS_DE_FIN
                .contains(&premier)
                .then_some(Fait::Fin(premier_lu)),
            "étape" | "etape" => (premier.bytes().all(|o| o.is_ascii_lowercase())
                && STATUTS_D_ETAPE.contains(&second))
            .then_some(Fait::Etape(premier_lu, second_lu)),
            _ => (est_tache(premier) && PHASES_DE_TACHE.contains(&second))
                .then_some(Fait::Phase(premier_lu, second_lu)),
        });
    }

    for (i, _) in commande.match_indices("T-") {
        let chiffres = commande[i + 2..].bytes().take_while(u8::is_ascii_digit);
        let n = chiffres.count();
        if n > 0 {
            faits.push(Fait::Cite(commande[i..i + 2 + n].to_string()));
        }
    }
    faits
}

/// Ce que dit une ligne de la conversation principale.
fn faits(ligne: &str) -> Vec<Fait> {
    let mut faits = Vec::new();
    if let Some((_, suite)) = ligne.split_once("\"role\":\"user\",\"content\":\"")
        && suite.starts_with("<command-")
    {
        faits.extend(commande_tapee(chaine(suite)));
    }
    for outil in ligne.split("\"type\":\"tool_use\"").skip(1) {
        if outil.contains("\"name\":\"Bash\"")
            && let Some(commande) = valeur(outil, "\"command\":\"")
        {
            faits.extend(commande_bash(commande));
        } else if outil.contains("\"name\":\"Skill\"")
            && let Some(commande) = valeur(outil, "\"skill\":\"factory:")
        {
            let saisis = valeur(outil, "\"args\":\"").map_or_else(String::new, arguments);
            faits.push(Fait::Commande(commande.to_string(), saisis));
        }
    }
    faits
}

impl Lecture {
    /// Retient ce que dit une ligne ; `agent` : le sous-agent qui l'a écrite. Une ligne illisible
    /// (coupée, mal encodée, à caractère nul ou à date invalide) est ignorée.
    fn noter(&mut self, octets: &[u8], session: &str, sous_agent: Option<&str>) {
        let contient = |repere: &str| octets.windows(repere.len()).any(|w| w == repere.as_bytes());
        // Les autres lignes ne disent rien : elles sont écartées avant tout autre travail.
        if !contient(USAGE) && !contient(TAPEE) {
            return;
        }
        let Ok(ligne) = std::str::from_utf8(octets) else {
            return;
        };
        let ligne = ligne.trim_end();
        if !ligne.ends_with('}') || ligne.contains('\0') {
            return;
        }
        let Some((_, suite)) = ligne.rsplit_once("\"timestamp\":\"") else {
            return;
        };
        let Some(date) = suite.get(..19).map(|d| format!("{d}Z")) else {
            return;
        };
        let Some(t) = instant(&date).filter(|&t| iso(t) == date) else {
            return;
        };
        if sous_agent.is_none() {
            let evenements = faits(ligne).into_iter().map(|fait| Evenement {
                t,
                session: session.to_string(),
                fait,
            });
            self.evenements.extend(evenements);
        }
        let agent = sous_agent.unwrap_or("orchestrateur");
        if let Some(usage) = usage_de(ligne, agent) {
            self.usage
                .push(format!("{}\t{session}", usage.trim_end_matches('\n')));
        }
    }

    /// Lit ligne par ligne les transcriptions d'un dossier, dans l'ordre des noms ; `session` :
    /// celle du dossier parcouru, absente à la racine du projet. Un fichier illisible est passé.
    fn parcourir(&mut self, dossier: &Path, session: Option<&str>) {
        for entree in entrees(dossier) {
            let chemin = dossier.join(&entree);
            if fs::symlink_metadata(&chemin).is_ok_and(|m| m.is_dir()) {
                self.parcourir(&chemin, session.or(Some(&entree)));
                continue;
            }
            let Some(nom) = entree.strip_suffix(".jsonl") else {
                continue;
            };
            // Un tube bloquerait la lecture.
            if !chemin.is_file() {
                continue;
            }
            let Ok(fichier) = fs::File::open(&chemin) else {
                continue;
            };
            let sous_agent = session.map(|_| agent(&chemin.with_extension("meta.json")));
            let mut lecteur = BufReader::new(fichier);
            let mut ligne = Vec::new();
            while lecteur.read_until(b'\n', &mut ligne).is_ok_and(|n| n > 0) {
                self.noter(&ligne, session.unwrap_or(nom), sous_agent.as_deref());
                ligne.clear();
            }
        }
    }

    /// Les appels à l'API par date ; d'un message écrit plusieurs fois, le dernier état.
    fn appels(&self) -> Vec<Usage> {
        let mut gardees: Vec<&str> = Vec::new();
        let mut rangs: HashMap<&str, usize> = HashMap::new();
        for ligne in &self.usage {
            let id = ligne.split('\t').nth(1).unwrap_or_default();
            match rangs.get(id) {
                Some(&rang) if !id.is_empty() => gardees[rang] = ligne,
                _ => {
                    rangs.insert(id, gardees.len());
                    gardees.push(ligne);
                }
            }
        }
        gardees.sort_unstable();
        gardees
            .into_iter()
            .filter_map(|gardee| {
                let (ligne, session) = gardee.rsplit_once('\t')?;
                Some(Usage {
                    t: instant(ligne.split('\t').next()?)?,
                    session: session.to_string(),
                    ligne: ligne.to_string(),
                })
            })
            .collect()
    }
}

/// Les commandes que disent les événements, dans l'ordre de leur début.
fn commandes(mut evenements: Vec<Evenement>) -> Vec<Passee> {
    // Tri stable : à la même date, l'ordre de lecture.
    evenements.sort_by_key(|e| e.t);
    let mut passees: Vec<Passee> = Vec::new();
    let mut dernieres: HashMap<String, usize> = HashMap::new();
    for Evenement { t, session, fait } in evenements {
        let derniere = dernieres.get(&session).copied();
        let connue = |nom: &str| etapes_de(nom).is_some();
        let ouverte = match &fait {
            Fait::Commande(nom, saisis) if connue(nom) => {
                let relancee = derniere.map(|c| &passees[c]).is_some_and(|p| {
                    p.commande == *nom
                        && (p.arguments == *saisis || saisis.is_empty())
                        && t - p.debut < MEME_COMMANDE
                });
                (!relancee).then(|| (nom.clone(), saisis.clone()))
            }
            Fait::Debut(nom) if connue(nom) => derniere
                .filter(|&c| passees[c].commande != *nom)
                .map(|_| (nom.clone(), String::new())),
            _ => None,
        };
        if let Some((commande, arguments)) = ouverte {
            if let Some(c) = derniere {
                passees[c].suivante = t;
            }
            dernieres.insert(session.clone(), passees.len());
            passees.push(Passee {
                session,
                commande,
                arguments,
                debut: t,
                suivante: i64::MAX,
                suivie: false,
                fin: None,
                versions: Vec::new(),
                citees: HashSet::new(),
                etapes: Vec::new(),
                phases: Vec::new(),
            });
            continue;
        }
        let Some(c) = derniere else {
            continue;
        };
        let passee = &mut passees[c];
        match fait {
            Fait::Commande(..) => {}
            Fait::Debut(_) => passee.suivie = true,
            Fait::Version(v) => {
                if !passee.versions.iter().any(|(_, connue)| *connue == v) {
                    passee.versions.push((t, v));
                }
            }
            Fait::Cite(tache) => {
                passee.citees.insert(tache);
            }
            Fait::Fin(statut) => {
                passee.suivie = true;
                passee.fin = Some((t + 1, statut));
            }
            Fait::Etape(id, statut) => {
                passee.suivie = true;
                passee.etapes.push((t, id, statut));
            }
            Fait::Phase(tache, phase) => {
                passee.suivie = true;
                passee.phases.push((t, tache, phase));
            }
        }
    }
    passees
}

/// Avant la version 0.19 de la factory, aucune commande n'était suivie.
fn sans_suivi(passee: &Passee) -> bool {
    match passee.versions.first() {
        Some((_, v)) => {
            let mut numeros = v.split('.').map(|n| n.parse::<u64>().unwrap_or(0));
            numeros.next().unwrap_or(0) == 0 && numeros.next().unwrap_or(0) < 19
        }
        None => passee.commande == "release",
    }
}

/// Les étapes telles que le suivi les aurait tenues à la fin `f`.
fn etapes(notees: &[(i64, String, String)], f: i64) -> Vec<Etape> {
    // Identifiant, début, fin.
    let mut tenues: Vec<(&str, Option<i64>, Option<i64>)> = Vec::new();
    for (t, id, statut) in notees.iter().filter(|n| n.0 <= f) {
        let rang = tenues.iter().position(|e| e.0 == id).unwrap_or_else(|| {
            tenues.push((id, None, None));
            tenues.len() - 1
        });
        let (_, debut, fin) = &mut tenues[rang];
        debut.get_or_insert(*t);
        if statut == "en-cours" {
            *fin = None;
        } else if statut != "ignorée" {
            *fin = Some(*t);
        } else if fin.is_none() {
            *debut = None;
        }
    }
    tenues
        .iter()
        .filter_map(|&(id, debut, fin)| {
            let debut = debut?;
            // Restée ouverte : elle s'arrête au début de la suivante.
            let fin = fin.unwrap_or_else(|| {
                let suivantes = tenues.iter().filter_map(|e| e.1);
                suivantes.filter(|&d| d > debut && d < f).min().unwrap_or(f)
            });
            Some(Etape {
                id: id.to_string(),
                statut: "fait".to_string(),
                suivie: Suivie {
                    debut: iso(debut),
                    fin: iso(fin),
                    ..Suivie::default()
                },
                ..Etape::default()
            })
        })
        .collect()
}

/// Les tâches commitées pendant la commande, leurs commits et leurs phases (texte de
/// `.phases.tsv`) ; `seule` : aucune autre session ne tournait, sinon les seules tâches citées.
fn taches(
    passee: &Passee,
    produit: &Produit,
    f: i64,
    seule: bool,
    boucle: Option<i64>,
) -> (Vec<Tache>, HashMap<String, String>, String) {
    let mut faites: Vec<_> = produit
        .commits
        .iter()
        .filter(|(id, t, _, _)| {
            (passee.debut..=f + 60).contains(t) && (seule || passee.citees.contains(id))
        })
        .collect();
    faites.sort_by_key(|c| c.1);
    let (mut taches, mut commits, mut phases) = (Vec::new(), HashMap::new(), String::new());
    let mut precedente = None;
    for (id, t, commit, titre) in faites {
        let mut debut = None;
        for (date, tache, phase) in &passee.phases {
            if tache != id || date >= t {
                continue;
            }
            let ouverte = *debut.get_or_insert(precedente.map_or(*date, |p: i64| p.max(*date)));
            phases.push_str(&format!("{}\t{id}\t{phase}\n", iso(ouverte.max(*date))));
        }
        let debut = debut
            .or(precedente)
            .or(boucle.filter(|b| b < t))
            .unwrap_or(passee.debut);
        let (corrections, relances) = produit.reprises.get(id).copied().unwrap_or_default();
        taches.push(Tache {
            id: id.clone(),
            titre: propre(titre),
            statut: "fait".to_string(),
            corrections,
            relances,
            suivie: Suivie {
                debut: iso(debut),
                fin: iso(*t),
                ..Suivie::default()
            },
            ..Tache::default()
        });
        commits.insert(id.clone(), commit.clone());
        precedente = Some(*t);
    }
    (taches, commits, phases)
}

fn numero(tag: &str) -> Option<[u64; 3]> {
    let mut parties = tag.strip_prefix('v')?.split('.').map(|p| {
        let chiffres = p.bytes().all(|o| o.is_ascii_digit());
        p.parse().ok().filter(|_| chiffres)
    });
    let numero = [parties.next()??, parties.next()??, parties.next()??];
    parties.next().is_none().then_some(numero)
}

/// Tags, commits et reprises des tâches ; sans dépôt ou sans git, aucun tag ni commit.
fn lire_le_produit(memoire: &Memoire) -> Result<Produit, Erreur> {
    let mut produit = Produit::default();
    let projet = memoire.projet();
    let git = |args: &[&str]| {
        let sortie = tickets::a_un_depot(projet).then(|| tickets::git(projet, args));
        let octets = sortie.and_then(Result::ok).map(|s| s.stdout);
        String::from_utf8_lossy(&octets.unwrap_or_default()).into_owned()
    };
    let format = "--format=%(creatordate:unix)%09%(refname:short)";
    for ligne in git(&["for-each-ref", format, "refs/tags"]).lines() {
        if let Some((date, tag)) = ligne.split_once('\t')
            && let Ok(t) = date.parse()
            && numero(tag).is_some()
        {
            produit.tags.push((t, tag.to_string()));
        }
    }
    let mut vues = HashSet::new();
    // Du plus récent au plus ancien : le premier vu reste.
    for ligne in git(&["log", "--format=%at%x09%h%x09%s"]).lines() {
        let mut champs = ligne.split('\t');
        let (Some(date), Some(commit), Some(sujet)) = (champs.next(), champs.next(), champs.next())
        else {
            continue;
        };
        if let Ok(t) = date.parse()
            && !sujet.starts_with('(')
            && let Some((tache, suite)) = tache_du_sujet(sujet)
            && let Some(titre) = suite.strip_prefix(": ")
            && vues.insert(tache.to_string())
        {
            let ligne = (tache.to_string(), t, commit.to_string(), titre.to_string());
            produit.commits.push(ligne);
        }
    }
    let plans: String = [PLAN_ARCHIVE, PLAN]
        .iter()
        .filter_map(|plan| fs::read(memoire.chemin(plan)).ok())
        .map(|octets| String::from_utf8_lossy(&octets).into_owned())
        .collect();
    for tache in taches_du_plan(&plans) {
        produit
            .reprises
            .insert(tache.id, (tache.corrections, tache.relances));
    }
    Ok(produit)
}

/// Les lignes `demande(…)` des commandes finies ou abandonnées.
fn lignes(
    memoire: &Memoire,
    passees: &[Passee],
    appels: &[Usage],
    courante: &str,
) -> Result<Vec<String>, Erreur> {
    let produit = lire_le_produit(memoire)?;
    // La fin et le statut que les suivis encore là gardent d'une commande.
    let mut suivis: Vec<Suivi> = Vec::new();
    suivis.extend(lire(memoire).ok().flatten());
    let precedent = texte_lu(memoire, &nom(PRECEDENT)).map_err(panne)?;
    suivis.extend(serde_json::from_str::<Suivi>(&precedent).ok());
    // « Encore active » se mesure à la vraie heure.
    let maintenant = OffsetDateTime::now_utc().unix_timestamp();
    let premiere = passees.first().map_or(0, |p| p.debut);
    let mut livrees = HashSet::new();
    let mut lignes = Vec::new();
    for passee in passees {
        let depuis = appels.partition_point(|a| a.t < passee.debut);
        let appels = &appels[depuis..];
        let limite = passee.fin.as_ref().map_or(i64::MAX, |f| f.0);
        let Some(dernier) = appels
            .iter()
            .take_while(|a| a.t < passee.suivante && a.t <= limite)
            .filter(|a| a.session == passee.session)
            .map(|a| a.t)
            .last()
        else {
            continue;
        };
        let (mut f, mut statut) = match &passee.fin {
            Some(fin) => fin.clone(),
            None => {
                let demarre = passee.session == courante && passee.suivante == i64::MAX;
                if demarre || maintenant - dernier < ACTIVE {
                    continue;
                }
                let terminee = !passee.suivie && sans_suivi(passee);
                let statut = if terminee { "terminé" } else { "arrêté" };
                (dernier + 1, statut.to_string())
            }
        };
        // Chaque suivi ne sert qu'à une commande.
        suivis.retain(|s| match instant(&s.fin) {
            Some(fin)
                if s.commande == passee.commande
                    && passee.debut <= fin
                    && (fin - f).abs() < ACTIVE =>
            {
                f = fin;
                statut.clone_from(&s.statut);
                false
            }
            _ => true,
        });

        let fenetre = appels.iter().take_while(|a| a.t <= f);
        let (siens, autres): (Vec<_>, Vec<_>) = fenetre.partition(|a| a.session == passee.session);
        let usage: Vec<&str> = siens.iter().map(|a| a.ligne.as_str()).collect();
        let usage = couts::lire_l_usage(&usage.join("\n"), "");
        let etapes = etapes(&passee.etapes, f);
        let boucle = etapes.iter().find(|e| e.id == "boucle");
        let boucle = boucle.and_then(|e| instant(&e.suivie.debut));
        let (taches, commits, phases) = taches(passee, &produit, f, autres.is_empty(), boucle);

        let mut livree = None;
        if ["build", "release"].contains(&passee.commande.as_str()) && statut == "terminé" {
            let tag = produit
                .tags
                .iter()
                .filter(|(t, _)| (premiere..=f).contains(t))
                .map(|(_, tag)| tag.as_str())
                .max_by_key(|tag| numero(tag));
            // Une version n'est livrée qu'une fois.
            livree = tag.filter(|tag| livrees.insert(tag.to_string()));
        }

        let mut suivi = Suivi {
            commande: passee.commande.clone(),
            factory: passee
                .versions
                .iter()
                .filter(|v| v.0 <= f)
                .map(|v| v.1.clone())
                .collect(),
            statut,
            debut: iso(passee.debut),
            mise_a_jour: iso(f),
            fin: iso(f),
            etapes,
            taches,
            ..Suivi::default()
        };
        // Les arguments restent le texte échappé de la transcription.
        let saisis = format!("\"{}\"", passee.arguments);
        lignes.push(historique::ligne(
            &mut suivi, &saisis, &usage, &phases, None, &commits, livree,
        )?);
    }
    Ok(lignes)
}

/// Le nom sous lequel Claude Code range les transcriptions d'un dossier.
pub(super) fn range_sous(dossier: &Path) -> String {
    let octets = dossier.as_os_str().as_encoded_bytes().iter();
    octets
        .map(|&o| {
            if o.is_ascii_alphanumeric() {
                char::from(o)
            } else {
                '-'
            }
        })
        .collect()
}

/// Les dossiers des transcriptions du projet, sous son chemin tel quel (`$PWD`) et réel.
fn dossiers(racine: &Path, claude: &str) -> Vec<PathBuf> {
    let reel = fs::canonicalize(racine).unwrap_or_else(|_| racine.to_path_buf());
    let tel_quel = std::env::var_os("PWD")
        .map(PathBuf::from)
        .filter(|p| fs::canonicalize(p).is_ok_and(|p| p == reel));
    let claude = racine.join(format!("{claude}/projects"));
    let mut dossiers: Vec<PathBuf> = Vec::new();
    for chemin in tel_quel.iter().chain([&reel]) {
        let dossier = claude.join(range_sous(chemin));
        if dossier.is_dir() && !dossiers.contains(&dossier) {
            dossiers.push(dossier);
        }
    }
    dossiers
}

/// Écrit `historique.js` avec les commandes passées du projet ; rend la ligne qui dit combien,
/// vide s'il n'y en a pas.
pub(super) fn importer(memoire: &Memoire, contexte: &Contexte) -> Result<String, Erreur> {
    let mut lecture = Lecture::default();
    for dossier in dossiers(memoire.projet(), &contexte.claude) {
        lecture.parcourir(&dossier, None);
    }
    let appels = lecture.appels();
    let passees = commandes(lecture.evenements);
    let lignes = lignes(memoire, &passees, &appels, &contexte.session)?;
    let suite: String = lignes.iter().map(|l| format!("{l}\n")).collect();
    let texte = format!("{}{suite}", entete(memoire)?);
    memoire
        .ecrire(&nom(historique::FICHIER), &texte, 0o644)
        .map_err(panne)?;
    if lignes.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        "HISTORIQUE: {} commandes passées reprises des transcriptions de ce poste\n",
        lignes.len()
    ))
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    const COMMANDE: &str = r#"{"type":"user","message":{"role":"user","content":"<command-name>/factory:improve</command-name>"},"timestamp":"2026-01-01T09:00:00.000Z"}"#;
    const APPEL: &str = r#"{"message":{"model":"m","id":"a","usage":{"input_tokens":1}},"timestamp":"2026-01-01T09:00:00.000Z"}"#;

    fn notees(octets: &[u8]) -> (usize, usize) {
        let mut lecture = Lecture::default();
        lecture.noter(octets, "s", None);
        (lecture.evenements.len(), lecture.usage.len())
    }

    #[test]
    fn REQ031_AC9_une_ligne_abimee_est_ignoree() {
        assert_eq!(notees(format!("{COMMANDE}\n").as_bytes()), (1, 0));
        assert_eq!(notees(APPEL.as_bytes()), (0, 1));
        for saine in [COMMANDE, APPEL] {
            let abimees = [
                saine[..saine.len() - 3].to_string(),
                String::new(),
                saine.replace("2026-01-01T09:00:00", "2026-13-45T99:99:99"),
                saine.replace("2026-01-01T09:00:00", "2026-02-30T09:00:00"),
                saine.replace("2026-01-01T09:00:00", "hier"),
                // Un caractère de deux octets à cheval sur la fin de la date.
                saine.replace("09:00:00.000Z", "09:00:0é"),
                saine.replace("\"timestamp\"", "\"heure\""),
                saine.replace("\"message\"", "\"\0\":0,\"message\""),
            ];
            for abimee in abimees {
                assert_eq!(notees(abimee.as_bytes()), (0, 0), "{abimee}");
            }
            let mut mal_encodee = saine.as_bytes().to_vec();
            mal_encodee.insert(2, 0xff);
            assert_eq!(notees(&mal_encodee), (0, 0), "{saine}");
        }
    }
}
