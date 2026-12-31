//! Les coûts du suivi : l'usage de chaque appel lu des transcriptions de Claude Code, puis
//! chiffré aux tarifs de `prix.tsv`.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{POSITIONS, Suivi, USAGE_LU, ajouter, nom, propre};
use crate::memoire::Memoire;

const TARIFS: &str = include_str!("../../factory/plugin/scripts/prix.tsv");

/// La date du relevé des tarifs.
pub(super) fn releve() -> &'static str {
    let releve = TARIFS.lines().find_map(|l| l.strip_prefix("Relevé: "));
    releve.unwrap_or_default()
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Cout {
    pub(super) appels: u64,
    pub(super) entree: u64,
    pub(super) cache_ecriture: u64,
    pub(super) cache_lecture: u64,
    pub(super) sortie: u64,
    pub(super) usd: f64,
    pub(super) sans_tarif: u64,
}

impl Cout {
    pub(super) fn ajouter(&mut self, appel: &Appel) {
        let [entree, court, long, lecture, sortie] = appel.jetons;
        self.appels += 1;
        self.entree += entree;
        self.cache_ecriture += court + long;
        self.cache_lecture += lecture;
        self.sortie += sortie;
        match appel.usd {
            Some(usd) => self.usd += usd,
            None => self.sans_tarif += 1,
        }
    }

    /// Le total de ses tokens : entrée, écriture et lecture du cache, sortie.
    pub(super) fn tokens(&self) -> u64 {
        self.entree + self.cache_ecriture + self.cache_lecture + self.sortie
    }
}

#[derive(Serialize)]
pub(super) struct Modele {
    pub(super) modele: String,
    pub(super) cout: Cout,
}

/// Un appel à l'API, tel que noté dans `.usage.tsv`.
pub(super) struct Appel {
    pub(super) date: String,
    pub(super) modele: String,
    pub(super) agent: String,
    /// Entrée, cache 5 min, cache 1 h, lecture du cache, sortie.
    jetons: [u64; 5],
    /// Absent : le modèle n'a pas de tarif.
    usd: Option<f64>,
}

/// Le prix en dollars ; `None` sans tarif. L'ordre des calculs fixe les arrondis.
fn prix(modele: &str, vitesse: &str, jetons: [u64; 5]) -> Option<f64> {
    let tarif = TARIFS
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("Relevé: "))
        .filter_map(|l| l.split_once('\t'))
        .rfind(|(connu, _)| *connu == modele)?
        .1;
    let mut colonnes = tarif.split('\t').map(|v| v.parse().unwrap_or(0.0));
    let p: [f64; 8] = std::array::from_fn(|_| colonnes.next().unwrap_or(0.0));
    let [entree, court, long, lecture, sortie] = jetons.map(|j| j as f64);
    let rapide = if vitesse == "fast" { p[5] } else { 1.0 };
    let long_prompt = p[6] > 0.0 && entree + court + long + lecture > p[6];
    let facteur = rapide * if long_prompt { p[7] } else { 1.0 };
    let somme = entree * p[0] + court * p[1] + long * p[2] + lecture * p[3] + sortie * p[4];
    Some(somme * facteur / 1_000_000.0)
}

/// Les appels datés de `depuis` ou après, chacun dans son dernier état noté.
pub(super) fn lire_l_usage(usage: &str, depuis: &str) -> Vec<Appel> {
    let mut lignes: Vec<&str> = Vec::new();
    let mut rangs: HashMap<String, usize> = HashMap::new();
    for (numero, ligne) in usage.lines().enumerate() {
        // Les deux premiers mots : la date et l'identifiant du message.
        let mut mots = ligne.split([' ', '\t']).filter(|m| !m.is_empty());
        if mots.next().unwrap_or_default() < depuis {
            continue;
        }
        let id = mots
            .next()
            .map_or_else(|| format!("l{}", numero + 1), str::to_string);
        let rang = *rangs.entry(id).or_insert(lignes.len());
        if rang == lignes.len() {
            lignes.push(ligne);
        } else {
            lignes[rang] = ligne;
        }
    }
    lignes
        .into_iter()
        .map(|ligne| {
            let champs: Vec<&str> = ligne.split('\t').collect();
            let champ = |i: usize| champs.get(i).copied().unwrap_or_default();
            let jetons = std::array::from_fn(|i| champ(4 + i).parse().unwrap_or(0));
            Appel {
                date: ligne.split_once('\t').map_or("", |(d, _)| d).to_string(),
                modele: champ(2).to_string(),
                agent: champ(9).to_string(),
                jetons,
                usd: prix(champ(2), champ(3), jetons),
            }
        })
        .collect()
}

/// Dans la fenêtre `[debut, fin)` ; `fin` vide : encore ouverte.
pub(super) fn dans(date: &str, debut: &str, fin: &str) -> bool {
    date >= debut && (fin.is_empty() || date < fin)
}

pub(super) fn cumuler(appels: &[Appel], debut: &str, fin: &str) -> Cout {
    let mut cout = Cout::default();
    if !debut.is_empty() {
        for appel in appels.iter().filter(|a| dans(&a.date, debut, fin)) {
            cout.ajouter(appel);
        }
    }
    cout
}

/// Les modèles sans tarif depuis `debut`, « nom (n appels) », séparés par des virgules.
pub(super) fn sans_tarif(appels: &[Appel], debut: &str) -> String {
    let mut modeles: Vec<(&str, u64)> = Vec::new();
    for appel in appels
        .iter()
        .filter(|a| a.usd.is_none() && a.date.as_str() >= debut)
    {
        match modeles.iter_mut().find(|(m, _)| *m == appel.modele) {
            Some((_, n)) => *n += 1,
            None => modeles.push((&appel.modele, 1)),
        }
    }
    let modeles: Vec<String> = modeles
        .iter()
        .map(|(modele, n)| format!("{modele} ({n} appels)"))
        .collect();
    modeles.join(", ")
}

impl Suivi {
    /// Les coûts de la commande, de chaque modèle, de chaque étape et de chaque tâche.
    pub(super) fn chiffrer(&mut self, appels: &[Appel]) {
        self.cout = cumuler(appels, &self.debut, &self.fin);

        let mut modeles: BTreeMap<&str, Cout> = BTreeMap::new();
        for appel in appels
            .iter()
            .filter(|a| dans(&a.date, &self.debut, &self.fin))
        {
            modeles.entry(&appel.modele).or_default().ajouter(appel);
        }
        self.modeles = modeles
            .into_iter()
            .map(|(modele, cout)| Modele {
                modele: propre(modele),
                cout,
            })
            .collect();

        // Un appel compte pour une seule étape : la plus récemment ouverte à son heure.
        for etape in &mut self.etapes {
            etape.suivie.cout = Cout::default();
        }
        for appel in appels {
            let ouverte = self
                .etapes
                .iter_mut()
                .filter(|e| {
                    let debut = &e.suivie.debut;
                    let fin = e.suivie.fin_ou(&self.fin);
                    e.statut != "ignorée" && !debut.is_empty() && dans(&appel.date, debut, fin)
                })
                .max_by(|a, b| a.suivie.debut.cmp(&b.suivie.debut));
            if let Some(etape) = ouverte {
                etape.suivie.cout.ajouter(appel);
            }
        }

        for tache in &mut self.taches {
            let suivie = &mut tache.suivie;
            suivie.cout = cumuler(appels, &suivie.debut, suivie.fin_ou(&self.fin));
        }
    }
}

/// Les entrées d'un dossier, dans l'ordre des noms, sans les cachées ; aucune s'il manque.
pub(super) fn entrees(dossier: &Path) -> Vec<String> {
    let mut noms: Vec<String> = fs::read_dir(dossier)
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.file_name().to_string_lossy().into_owned()))
        .filter(|n| !n.starts_with('.'))
        .collect();
    noms.sort();
    noms
}

/// La transcription de `session`, sans son `.jsonl`, dans chaque projet du dossier de Claude
/// Code `claude` ; un dossier relatif part de `racine`, et le reste dans les chemins rendus.
pub(crate) fn transcriptions(racine: &Path, claude: &str, session: &str) -> Vec<String> {
    entrees(&racine.join(format!("{claude}/projects")))
        .into_iter()
        .map(|projet| format!("{claude}/projects/{projet}/{session}"))
        .filter(|base| racine.join(format!("{base}.jsonl")).is_file())
        .collect()
}

/// Les transcriptions des sous-agents de la session dont `base` vient de `transcriptions`.
pub(crate) fn sous_agents(racine: &Path, base: &str) -> Vec<String> {
    entrees(&racine.join(format!("{base}/subagents")))
        .into_iter()
        .filter(|n| n.ends_with(".jsonl"))
        .map(|n| format!("{base}/subagents/{n}"))
        .collect()
}

/// La note `.meta.json` du sous-agent dont `transcription` est le fichier ; nulle si elle est
/// absente ou illisible.
pub(crate) fn note_de_sous_agent(transcription: &Path) -> Value {
    let note = fs::read(transcription.with_extension("meta.json")).unwrap_or_default();
    serde_json::from_slice(&note).unwrap_or_default()
}

/// Passe à `lire` chaque ligne complète écrite après la position `notee`, sans son saut de ligne.
/// Un fichier plus court que cette position a été réécrit : il est relu en entier. Rend la
/// position d'où la lecture est partie et celle qui suit la dernière ligne lue.
pub(crate) fn lire_les_lignes(
    fichier: &Path,
    notee: u64,
    mut lire: impl FnMut(&[u8]),
) -> io::Result<Range<u64>> {
    let mut transcription = fs::File::open(fichier)?;
    let taille = transcription.metadata()?.len();
    let debut = if taille < notee { 0 } else { notee };
    let mut lue = debut;
    transcription.seek(SeekFrom::Start(debut))?;
    let mut suite = BufReader::new(transcription.take(taille - debut));
    let mut ligne = Vec::new();
    while suite.read_until(b'\n', &mut ligne)? > 0 && ligne.ends_with(b"\n") {
        lue += ligne.len() as u64;
        ligne.pop();
        lire(&ligne);
        ligne.clear();
    }
    Ok(debut..lue)
}

/// Ajoute à `.usage.tsv` l'usage que les transcriptions des sessions ont reçu depuis la
/// dernière lecture, et note jusqu'où chacune est lue.
pub(super) fn extraire(
    memoire: &Memoire,
    racine: &Path,
    sessions: &str,
    claude: &str,
) -> io::Result<()> {
    if sessions.is_empty() {
        return Ok(());
    }
    let notees = memoire.lire(&nom(POSITIONS))?.unwrap_or_default();
    let mut positions = String::new();
    // Un dossier relatif part de la racine, et reste relatif dans les chemins notés.
    for session in sessions.lines() {
        for base in transcriptions(racine, claude, session) {
            let principale = format!("{base}.jsonl");
            let sous_agents = sous_agents(racine, &base);
            for chemin in std::iter::once(principale.clone()).chain(sous_agents) {
                let fichier = racine.join(&chemin);
                if !fichier.is_file() {
                    continue;
                }
                let agent = if chemin == principale {
                    "orchestrateur".to_string()
                } else {
                    agent(&fichier.with_extension("meta.json"))
                };
                let notee = notees
                    .lines()
                    .filter_map(|l| l.rsplit_once('\t'))
                    .rfind(|(connu, _)| *connu == chemin)
                    .and_then(|(_, position)| position.parse().ok())
                    .unwrap_or(0);
                // Illisible : elle sera relue la prochaine fois.
                let (usage, lue) =
                    lire_la_suite(&fichier, notee, &agent).unwrap_or((String::new(), notee));
                ajouter(memoire, USAGE_LU, &usage)?;
                positions.push_str(&format!("{chemin}\t{lue}\n"));
            }
        }
    }
    memoire.ecrire(&nom(POSITIONS), &positions, 0o644)
}

/// Le type du sous-agent, lu dans son fichier `.meta.json`.
pub(super) fn agent(meta: &Path) -> String {
    let texte = fs::read_to_string(meta).unwrap_or_default();
    let type_lu = texte.lines().find_map(|ligne| {
        let (_, suite) = ligne.rsplit_once("\"agentType\":")?;
        let valeur = suite.trim_start_matches(' ').strip_prefix('"')?;
        Some(valeur.split_once('"')?.0)
    });
    let type_lu = type_lu.unwrap_or_default();
    let type_lu = type_lu.strip_prefix("factory:").unwrap_or(type_lu);
    if type_lu.is_empty() {
        "sous-agent".to_string()
    } else {
        type_lu.to_string()
    }
}

/// L'usage des lignes complètes après la position notée, et la nouvelle position.
fn lire_la_suite(fichier: &Path, notee: u64, agent: &str) -> io::Result<(String, u64)> {
    let mut usage = String::new();
    let lue = lire_les_lignes(fichier, notee, |ligne| {
        usage.extend(usage_de(&String::from_utf8_lossy(ligne), agent));
    })?;
    Ok((usage, lue.end))
}

/// La ligne de `.usage.tsv` d'une ligne de transcription qui rapporte un appel.
pub(super) fn usage_de(ligne: &str, agent: &str) -> Option<String> {
    let debut_usage = ligne.find("\"usage\":{\"input_tokens\":")?;
    let debut_message = ligne.find("\"message\":{")?;
    let message = ligne.get(debut_message..debut_usage)?;
    let usage = &ligne[debut_usage..];
    fn apres<'a>(texte: &'a str, cle: &str) -> &'a str {
        texte.split_once(cle).map_or("", |(_, suite)| suite)
    }
    let texte = |dans, cle| apres(dans, cle).split_once('"').map_or("", |(v, _)| v);
    let nombre = |cle| -> u64 {
        let suite = apres(usage, cle);
        let chiffres = suite.split(|c: char| !c.is_ascii_digit()).next();
        chiffres.and_then(|c| c.parse().ok()).unwrap_or(0)
    };
    let (_, suite) = ligne.rsplit_once("\"timestamp\":\"")?;
    let date = suite.split_once('"')?.0;
    let modele = texte(message, "\"model\":\"");
    // « <synthetic> » : un message local de Claude Code, pas un appel.
    if date.is_empty() || modele.starts_with('<') {
        return None;
    }
    let date: String = date.chars().take(19).collect();
    let id = texte(message, "\"id\":\"");
    let vitesse = if texte(usage, "\"speed\":\"") == "fast" {
        "fast"
    } else {
        "standard"
    };
    let long = nombre("\"ephemeral_1h_input_tokens\":");
    let court = nombre("\"cache_creation_input_tokens\":").saturating_sub(long);
    let entree = nombre("\"input_tokens\":");
    let lecture = nombre("\"cache_read_input_tokens\":");
    let sortie = nombre("\"output_tokens\":");
    Some(format!(
        "{date}Z\t{id}\t{modele}\t{vitesse}\t{entree}\t{court}\t{long}\t{lecture}\t{sortie}\t{agent}\n"
    ))
}
