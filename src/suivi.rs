//! La commande interne `kabiri suivi` : le suivi de la commande en cours, tenu dans les
//! fichiers de `.kabiri/factory/suivis/`.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::ser::{Formatter, Serializer};

use crate::copie;
use crate::memoire::{self, Memoire};
use crate::tickets::{self, Erreur, composer};

mod couts;
mod historique;
mod reprise;

use couts::{Appel, Cout, Modele};
pub(crate) use couts::{lire_les_lignes, note_de_sous_agent, sous_agents, transcriptions};
pub(crate) use historique::fusionner as fusionner_les_historiques;

const FICHIER: &str = "suivi.json";
const DOUBLE: &str = "suivi.js";
const PRECEDENT: &str = "suivi-precedent.json";
const VERROU: &str = ".lock";
const USAGE_LU: &str = ".usage.tsv";
const POSITIONS: &str = ".usage-offsets";
const SESSIONS: &str = ".sessions";
const PHASES: &str = ".phases.tsv";
const PLAN: &str = "factory/plan.md";
const SCHEMA: &str =
    "https://raw.githubusercontent.com/tixplop/simple-factory/master/schemas/suivi.schema.json";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const MESSAGES_GARDES: usize = 1000;
const STATUTS_D_ETAPE: [&str; 5] = ["en-cours", "fait", "ignorée", "bloquée", "échec"];
const PHASES_DE_TACHE: [&str; 4] = ["développement", "contrôles", "relecture", "correction"];
const STATUTS_DE_FIN: [&str; 3] = ["terminé", "échec", "arrêté"];

/// Le total des tokens du champ `cout` d'un suivi ; `None` s'il n'en donne pas les quatre nombres.
pub(crate) fn tokens_de(cout: &Value) -> Option<u64> {
    Cout::deserialize(cout).ok().map(|cout| cout.tokens())
}

/// Les étapes de chaque commande : identifiant, poids dans la progression, titre.
type Catalogue = &'static [(&'static str, u64, &'static str)];

fn etapes_de(commande: &str) -> Option<Catalogue> {
    Some(match commande {
        "build" => &[
            ("specifier", 15, "Spécifier et proposer la stack"),
            ("stack", 5, "Validation de la stack"),
            ("design", 10, "Design UX/UI"),
            ("plan", 10, "Plan des tâches"),
            ("boucle", 45, "Réalisation des tâches"),
            ("suite", 10, "Suite complète"),
            ("livraison", 5, "Livraison"),
        ],
        "improve" => &[
            ("verifications", 5, "Pré-vérifications"),
            ("specifier", 15, "Spécifier et planifier"),
            ("design", 10, "Approbation du design"),
            ("boucle", 55, "Réalisation des tâches"),
            ("validation", 10, "Version et suite complète"),
            ("fusion", 5, "Fusion"),
        ],
        "release" => &[
            ("controles", 20, "Contrôles avant livraison"),
            ("suite", 40, "Suite complète"),
            ("livraison", 40, "Tag et push"),
        ],
        "review" => &[
            ("perimetre", 10, "Périmètre et version"),
            ("revue", 80, "Revue du projet"),
            ("rapport", 10, "Rapport"),
        ],
        "security" => &[
            ("bases", 15, "Bases de vulnérabilités"),
            ("analyse", 75, "Analyse des composants et du code"),
            ("rapport", 10, "Rapport"),
        ],
        "ideate" => &[
            ("probleme", 15, "Problème et survie"),
            ("perimetre", 15, "Périmètre"),
            ("comportements", 25, "Comportements"),
            ("contraintes", 10, "Contraintes"),
            ("interface", 20, "Interface"),
            ("relecture", 10, "Relecture"),
            ("cloture", 5, "Clôture"),
        ],
        "adopt" => &[
            ("reperage", 20, "Repérage"),
            ("tests", 30, "Tests"),
            ("exigences", 40, "Exigences"),
            ("version", 5, "Version"),
            ("cloture", 5, "Clôture"),
        ],
        _ => return None,
    })
}

/// Ce que le suivi tient de son appelant.
pub(crate) struct Contexte {
    date: String,
    source: String,
    /// La session Claude Code qui demande ; vide, aucune.
    pub(crate) session: String,
    /// Le dossier de Claude Code, où sont ses transcriptions.
    claude: String,
}

impl Contexte {
    /// `SUIVI_MAINTENANT`, `SUIVI_SOURCE`, `CLAUDE_CODE_SESSION_ID`, et le dossier de Claude
    /// Code.
    pub(crate) fn de_l_environnement() -> Self {
        Self {
            date: tickets::maintenant(),
            source: propre(
                &variable("SUIVI_SOURCE").unwrap_or_else(|| "orchestrateur".to_string()),
            ),
            session: variable("CLAUDE_CODE_SESSION_ID").unwrap_or_default(),
            claude: dossier_de_claude(),
        }
    }
}

/// Le dossier de Claude Code : `CLAUDE_CONFIG_DIR`, sinon `~/.claude`.
pub(crate) fn dossier_de_claude() -> String {
    variable("CLAUDE_CONFIG_DIR")
        .unwrap_or_else(|| format!("{}/.claude", variable("HOME").unwrap_or_default()))
}

/// Une demande lue dans les arguments. Les textes libres n'ont plus de caractère de contrôle.
enum Action {
    Resume,
    Debut {
        commande: String,
        arguments: String,
        catalogue: Catalogue,
        /// La même commande est en cours : elle continue.
        reprise: bool,
    },
    Etape {
        id: String,
        statut: String,
        detail: String,
    },
    Avancement {
        id: String,
        faits: u64,
        total: u64,
        detail: String,
    },
    Tache {
        id: String,
        phase: String,
        detail: String,
    },
    Message {
        niveau: String,
        texte: String,
    },
    Attente(String),
    Activite(String),
    Fin {
        statut: String,
        resume: String,
    },
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Suivi {
    commande: String,
    arguments: String,
    produit: String,
    factory: Vec<String>,
    statut: String,
    debut: String,
    mise_a_jour: String,
    #[serde(with = "nul")]
    fin: String,
    progression: u64,
    #[serde(with = "nul")]
    etape_courante: String,
    activite: Option<Activite>,
    #[serde(skip)]
    cout: Cout,
    #[serde(skip)]
    modeles: Vec<Modele>,
    etapes: Vec<Etape>,
    taches: Vec<Tache>,
    messages: Vec<Message>,
}

#[derive(Serialize, Deserialize)]
struct Activite {
    date: String,
    texte: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Etape {
    id: String,
    titre: String,
    poids: u64,
    statut: String,
    progression: u64,
    faits: Option<u64>,
    total: Option<u64>,
    #[serde(flatten)]
    suivie: Suivie,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Tache {
    id: String,
    titre: String,
    statut: String,
    #[serde(with = "nul")]
    phase: String,
    progression: u64,
    corrections: u64,
    relances: u64,
    #[serde(flatten)]
    suivie: Suivie,
}

/// Ce qu'une étape et une tâche notent de leur déroulement, à la fin de leur ligne.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Suivie {
    detail: String,
    #[serde(with = "nul")]
    debut: String,
    #[serde(with = "nul")]
    fin: String,
    #[serde(skip_deserializing)]
    cout: Cout,
}

impl Suivie {
    /// Sa fin, ou `defaut` tant qu'elle est ouverte.
    fn fin_ou<'a>(&'a self, defaut: &'a str) -> &'a str {
        if self.fin.is_empty() {
            defaut
        } else {
            &self.fin
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Message {
    date: String,
    niveau: String,
    #[serde(with = "nul")]
    etape: String,
    source: String,
    texte: String,
}

#[derive(Serialize)]
struct Compteurs {
    info: usize,
    alerte: usize,
    erreur: usize,
}

/// Une date ou un nom absent : vide ici, `null` dans le fichier.
mod nul {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(valeur: &str, s: S) -> Result<S::Ok, S::Error> {
        if valeur.is_empty() {
            s.serialize_none()
        } else {
            s.serialize_some(valeur)
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
        Ok(Option::deserialize(d)?.unwrap_or_default())
    }
}

/// Le JSON sur une ligne : « : », « , » et montants à 4 décimales.
struct EnLigne;

impl Formatter for EnLigne {
    fn begin_array_value<W: ?Sized + io::Write>(
        &mut self,
        w: &mut W,
        first: bool,
    ) -> io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }

    fn begin_object_key<W: ?Sized + io::Write>(
        &mut self,
        w: &mut W,
        first: bool,
    ) -> io::Result<()> {
        self.begin_array_value(w, first)
    }

    fn begin_object_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        w.write_all(b": ")
    }

    fn write_f64<W: ?Sized + io::Write>(&mut self, w: &mut W, valeur: f64) -> io::Result<()> {
        write!(w, "{valeur:.4}")
    }
}

fn en_ligne(valeur: &impl Serialize) -> Result<String, Erreur> {
    let mut octets = Vec::new();
    valeur
        .serialize(&mut Serializer::with_formatter(&mut octets, EnLigne))
        .map_err(|e| panne(e.into()))?;
    String::from_utf8(octets).map_err(|e| panne(io::Error::other(e)))
}

/// Les éléments d'une liste, un par ligne.
fn liste(nom: &str, elements: &[impl Serialize]) -> Result<String, Erreur> {
    let lignes = elements
        .iter()
        .map(|element| Ok(format!("\n    {}", en_ligne(element)?)))
        .collect::<Result<Vec<_>, Erreur>>()?;
    Ok(format!("  \"{nom}\": [{}\n  ]", lignes.join(",")))
}

/// Jamais de `?` direct sur une erreur d'entrée-sortie : elle parlerait des tickets.
fn panne(e: io::Error) -> Erreur {
    Erreur::Panne(format!("Impossible de tenir le suivi : {e}"))
}

/// Un texte tel que le suivi le garde : chaque caractère de contrôle devient une espace.
fn propre(texte: &str) -> String {
    texte
        .chars()
        .map(|c| if c < ' ' { ' ' } else { c })
        .collect()
}

/// Une variable d'environnement ; vide, elle vaut absente.
fn variable(nom: &str) -> Option<String> {
    let valeur = std::env::var_os(nom)?;
    Some(valeur.to_string_lossy().into_owned()).filter(|v| !v.is_empty())
}

/// La racine du projet, comme la trouve la factory : depuis un sous-dossier, le premier dossier
/// parent qui a un plan, sans passer un `.git` ou un `.kabiri/` sans plan.
pub(crate) fn racine() -> io::Result<PathBuf> {
    let ici = std::env::current_dir()?;
    for dossier in ici.ancestors().filter(|d| d.parent().is_some()) {
        let memoire = dossier.join(memoire::DOSSIER);
        if memoire.join(PLAN).is_file() {
            return Ok(dossier.to_path_buf());
        }
        if dossier.join(".git").exists() || memoire.exists() {
            break;
        }
    }
    Ok(ici)
}

fn nom(fichier: &str) -> String {
    format!("{}/{fichier}", tickets::DOSSIER)
}

/// Le texte reçu s'il est l'un des mots-clés ; sinon le refus, qui les énumère.
fn mot_cle(recu: &str, inconnu: &str, attendus: &[&str]) -> Result<String, Erreur> {
    let mot = composer(recu);
    if attendus.contains(&mot.as_str()) {
        return Ok(mot);
    }
    let recu = if recu.is_empty() { "rien" } else { recu };
    Err(Erreur::refus(format!(
        "{inconnu} : {recu} ({})",
        attendus.join(", ")
    )))
}

fn entier(texte: &str) -> Result<u64, Erreur> {
    texte
        .parse()
        .ok()
        .filter(|_| texte.bytes().all(|o| o.is_ascii_digit()))
        .ok_or_else(|| Erreur::refus(format!("nombre attendu : {texte}")))
}

/// Lit la demande. L'ordre des contrôles fixe le refus donné : sauf `début` et une action inconnue,
/// l'absence de suivi se dit avant tout.
fn lire_action(arguments: &[String], suivi_present: bool) -> Result<Action, Erreur> {
    // L'argument de rang `i`, vide s'il manque.
    let argument = |i: usize| arguments.get(i).map_or("", String::as_str);
    let texte = |i: usize| propre(argument(i));
    let exiger_suivi = || {
        if suivi_present {
            Ok(())
        } else {
            Err(Erreur::refus(format!(
                "pas de suivi en cours ({}/{}) : lance d'abord suivi.sh début <commande>",
                memoire::DOSSIER,
                nom(FICHIER)
            )))
        }
    };
    let action = composer(argument(0));
    Ok(match action.as_str() {
        "" => {
            exiger_suivi()?;
            Action::Resume
        }
        "début" | "debut" => {
            let commande = argument(1);
            let catalogue = etapes_de(commande).ok_or_else(|| {
                let recue = if commande.is_empty() {
                    "rien"
                } else {
                    commande
                };
                Erreur::refus(format!(
                    "commande inconnue : {recue} (build, improve, release, review, security, ideate, adopt)"
                ))
            })?;
            Action::Debut {
                commande: commande.to_string(),
                arguments: propre(&arguments.get(2..).unwrap_or_default().join(" ")),
                catalogue,
                reprise: false,
            }
        }
        "étape" | "etape" => {
            exiger_suivi()?;
            if argument(1).is_empty() {
                return Err(Erreur::refus(
                    "usage : suivi.sh étape <id> <statut> [\"<détail>\"]",
                ));
            }
            Action::Etape {
                id: argument(1).to_string(),
                statut: mot_cle(argument(2), "statut d'étape inconnu", &STATUTS_D_ETAPE)?,
                detail: texte(3),
            }
        }
        "avancement" => {
            exiger_suivi()?;
            Action::Avancement {
                id: argument(1).to_string(),
                faits: entier(argument(2))?,
                total: entier(argument(3))?,
                detail: texte(4),
            }
        }
        "tâche" | "tache" => {
            exiger_suivi()?;
            let id = argument(1);
            if !id
                .strip_prefix("T-")
                .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
            {
                return Err(Erreur::refus(
                    "usage : suivi.sh tâche T-nnn <phase> [\"<détail>\"]",
                ));
            }
            Action::Tache {
                id: id.to_string(),
                phase: mot_cle(argument(2), "phase inconnue", &PHASES_DE_TACHE)?,
                detail: texte(3),
            }
        }
        "message" => {
            exiger_suivi()?;
            let niveau = mot_cle(argument(1), "niveau inconnu", &["info", "alerte", "erreur"])?;
            if argument(2).is_empty() {
                return Err(Erreur::refus("texte du message manquant"));
            }
            Action::Message {
                niveau,
                texte: texte(2),
            }
        }
        "attente" => {
            exiger_suivi()?;
            if argument(1).is_empty() {
                return Err(Erreur::refus("question manquante"));
            }
            Action::Attente(texte(1))
        }
        "activité" | "activite" => {
            exiger_suivi()?;
            Action::Activite(texte(1))
        }
        "fin" => {
            exiger_suivi()?;
            Action::Fin {
                statut: mot_cle(argument(1), "statut de fin inconnu", &STATUTS_DE_FIN)?,
                resume: texte(2),
            }
        }
        _ => {
            return Err(Erreur::refus(format!(
                "action inconnue : {} (début, étape, tâche, avancement, message, attente, activité, fin)",
                argument(0)
            )));
        }
    })
}

/// Une tâche telle que `plan.md` la décrit.
struct Planifiee {
    id: String,
    titre: String,
    statut: String,
    corrections: u64,
    relances: u64,
}

fn taches_du_plan(plan: &str) -> Vec<Planifiee> {
    let mut taches: Vec<Planifiee> = Vec::new();
    let mut dans_une_tache = false;
    for ligne in plan.split('\n') {
        let mut mots = ligne.split([' ', '\t']).filter(|mot| !mot.is_empty());
        if let Some((numero, titre)) = ligne
            .strip_prefix("### T-")
            .and_then(|suite| suite.split_once(' '))
            && !numero.is_empty()
            && numero.bytes().all(|o| o.is_ascii_digit())
        {
            let titre = titre
                .trim_start_matches(' ')
                .trim_start_matches(['—', '-'])
                .trim_start_matches(' ');
            taches.push(Planifiee {
                id: format!("T-{numero}"),
                titre: propre(titre),
                statut: "à-faire".to_string(),
                corrections: 0,
                relances: 0,
            });
            dans_une_tache = true;
        } else if ligne.starts_with("##") {
            dans_une_tache = false;
        } else if dans_une_tache && let Some(tache) = taches.last_mut() {
            let (champ, valeur) = (mots.next(), mots.next().unwrap_or_default());
            // « 1/2 » compte pour 1.
            let nombre = || {
                let fin = valeur.find(|c: char| !c.is_ascii_digit());
                valeur[..fin.unwrap_or(valeur.len())].parse().unwrap_or(0)
            };
            match champ {
                Some("Statut:") if ligne.starts_with("Statut: ") => {
                    tache.statut = valeur.to_string();
                }
                Some("Corrections:") if ligne.starts_with("Corrections: ") => {
                    tache.corrections = nombre();
                }
                Some("Relances:") if ligne.starts_with("Relances: ") => tache.relances = nombre(),
                _ => {}
            }
        }
    }
    taches
}

/// Le nom du produit : la première ligne `Produit:` du plan.
fn produit(plan: &str) -> Option<String> {
    let suite = plan.lines().find_map(|l| l.strip_prefix("Produit:"))?;
    let nom: String = suite
        .trim_start_matches(' ')
        .chars()
        .take_while(|&c| c.is_ascii_alphanumeric() || "._-".contains(c))
        .collect();
    Some(nom).filter(|n| !n.is_empty())
}

impl Suivi {
    fn noter(&mut self, date: &str, source: &str, niveau: &str, texte: String) {
        self.messages.push(Message {
            date: date.to_string(),
            niveau: niveau.to_string(),
            etape: self.etape_courante.clone(),
            source: source.to_string(),
            texte,
        });
    }

    fn nouveau(commande: &str, arguments: &str, catalogue: Catalogue, date: &str) -> Self {
        Self {
            commande: commande.to_string(),
            arguments: arguments.to_string(),
            statut: "en-cours".to_string(),
            debut: date.to_string(),
            etapes: catalogue
                .iter()
                .map(|&(id, poids, titre)| Etape {
                    id: id.to_string(),
                    titre: titre.to_string(),
                    poids,
                    statut: "à-faire".to_string(),
                    ..Etape::default()
                })
                .collect(),
            ..Self::default()
        }
    }

    /// Pas encore finie.
    fn en_cours(&self) -> bool {
        ["en-cours", "en-attente"].contains(&self.statut.as_str())
    }

    fn reprendre(&mut self) {
        if self.statut != "en-cours" {
            self.statut = "en-cours".to_string();
            self.fin.clear();
        }
    }

    fn etape(&mut self, id: &str) -> Result<usize, Erreur> {
        self.etapes.iter().position(|e| e.id == id).ok_or_else(|| {
            let ids: Vec<&str> = self.etapes.iter().map(|e| e.id.as_str()).collect();
            Erreur::refus(format!(
                "étape inconnue : {id} (étapes : {})",
                ids.join(", ")
            ))
        })
    }

    /// Applique la demande, à cette date, au nom de cette source.
    fn appliquer(
        &mut self,
        action: &Action,
        date: &str,
        source: &str,
        appels: &[Appel],
    ) -> Result<(), Erreur> {
        match action {
            Action::Resume => {}
            // `nouveau` a déjà fait le reste d'un début.
            Action::Debut {
                arguments, reprise, ..
            } => {
                let (verbe, lien) = if *reprise {
                    self.reprendre();
                    ("Reprise de", " : ")
                } else {
                    ("Début de", " ")
                };
                let mut texte = format!("{verbe} {}", self.commande);
                if !arguments.is_empty() {
                    texte = format!("{texte}{lien}{arguments}");
                }
                self.noter(date, source, "info", texte);
            }
            Action::Etape { id, statut, detail } => {
                let i = self.etape(id)?;
                self.reprendre();
                let etape = &mut self.etapes[i];
                etape.statut.clone_from(statut);
                if !detail.is_empty() {
                    etape.suivie.detail.clone_from(detail);
                }
                if etape.suivie.debut.is_empty() {
                    etape.suivie.debut = date.to_string();
                }
                if statut == "en-cours" {
                    etape.suivie.fin.clear();
                    self.etape_courante.clone_from(id);
                } else if statut != "ignorée" {
                    etape.suivie.fin = date.to_string();
                } else if etape.suivie.fin.is_empty() {
                    etape.suivie.debut.clear();
                }
                let niveau = match statut.as_str() {
                    "bloquée" => "alerte",
                    "échec" => "erreur",
                    _ => return Ok(()),
                };
                let mut texte = format!("{} : {statut}", self.etapes[i].titre);
                if !detail.is_empty() {
                    texte = format!("{texte} : {detail}");
                }
                self.noter(date, source, niveau, texte);
            }
            Action::Avancement {
                id,
                faits,
                total,
                detail,
            } => {
                let i = self.etape(id)?;
                self.reprendre();
                let etape = &mut self.etapes[i];
                etape.faits = Some(*faits);
                etape.total = Some(*total);
                if !detail.is_empty() {
                    etape.suivie.detail.clone_from(detail);
                }
                if etape.statut == "à-faire" {
                    etape.statut = "en-cours".to_string();
                    etape.suivie.debut = date.to_string();
                    self.etape_courante.clone_from(id);
                }
            }
            Action::Tache { .. } => self.reprendre(),
            Action::Message { niveau, texte } => self.noter(date, source, niveau, texte.clone()),
            Action::Attente(question) => {
                self.statut = "en-attente".to_string();
                let texte = format!("En attente de ta réponse : {question}");
                self.noter(date, source, "info", texte);
            }
            Action::Activite(texte) => {
                self.activite = Some(Activite {
                    date: date.to_string(),
                    texte: texte.clone(),
                });
            }
            Action::Fin { statut, resume } => {
                for etape in &mut self.etapes {
                    if statut == "terminé" && etape.statut == "à-faire" {
                        etape.statut = "ignorée".to_string();
                    }
                    if etape.statut == "en-cours" && statut != "arrêté" {
                        let fin = if statut == "terminé" {
                            "fait"
                        } else {
                            "échec"
                        };
                        etape.statut = fin.to_string();
                        etape.suivie.fin = date.to_string();
                    }
                }
                self.statut.clone_from(statut);
                self.fin = date.to_string();
                let inconnus = couts::sans_tarif(appels, &self.debut);
                if !inconnus.is_empty() {
                    let alerte =
                        format!("Coût incomplet : modèle sans tarif dans prix.tsv : {inconnus}");
                    self.noter(date, source, "alerte", propre(&alerte));
                }
                let niveau = match statut.as_str() {
                    "terminé" => "info",
                    "échec" => "erreur",
                    _ => "alerte",
                };
                let mut texte = format!("Fin de {} : {statut}", self.commande);
                if !resume.is_empty() {
                    texte = format!("{texte} : {resume}");
                }
                self.noter(date, source, niveau, texte);
            }
        }
        Ok(())
    }

    /// Reprend les tâches de `plan.md`, avec la phase, le détail et les dates gardés du suivi,
    /// puis recompte la progression.
    fn recompter(&mut self, plan: &str, action: &Action, date: &str) -> Result<(), Erreur> {
        let mut gardees: HashMap<String, Tache> = std::mem::take(&mut self.taches)
            .into_iter()
            .map(|t| (t.id.clone(), t))
            .collect();
        let mut demandee_vue = false;
        for planifiee in taches_du_plan(plan) {
            let gardee = gardees.remove(&planifiee.id).unwrap_or_default();
            let mut tache = Tache {
                id: planifiee.id,
                titre: planifiee.titre,
                corrections: planifiee.corrections,
                relances: planifiee.relances,
                statut: String::new(),
                ..gardee
            };
            if let Action::Tache { id, phase, detail } = action
                && *id == tache.id
            {
                demandee_vue = true;
                tache.phase.clone_from(phase);
                tache.suivie.detail.clone_from(detail);
                tache.suivie.fin.clear();
                if tache.suivie.debut.is_empty() {
                    tache.suivie.debut = date.to_string();
                }
            }
            if planifiee.statut == "fait" || planifiee.statut == "bloquée" {
                if tache.suivie.fin.is_empty() && !tache.suivie.debut.is_empty() {
                    tache.suivie.fin = date.to_string();
                }
                if planifiee.statut == "fait" {
                    tache.phase.clear();
                    tache.progression = 100;
                }
                tache.statut = planifiee.statut;
            } else if tache.phase.is_empty() {
                tache.statut = "à-faire".to_string();
                tache.progression = 0;
            } else {
                tache.statut = "en-cours".to_string();
                tache.progression = match tache.phase.as_str() {
                    "développement" => 25,
                    "correction" => 40,
                    "contrôles" => 60,
                    "relecture" => 80,
                    _ => 0,
                };
            }
            self.taches.push(tache);
        }
        if let Action::Tache { id, .. } = action
            && !demandee_vue
        {
            return Err(Erreur::refus(format!("tâche {id} absente de plan.md")));
        }
        if let Some(produit) = produit(plan) {
            self.produit = produit;
        }

        let finies = self
            .taches
            .iter()
            .filter(|t| t.statut == "fait" || t.statut == "bloquée")
            .count();
        let (mut somme, mut poids) = (0, 0);
        for etape in &mut self.etapes {
            // La boucle suit les tâches du plan dès qu'elle a commencé.
            if etape.id == "boucle"
                && etape.statut != "à-faire"
                && etape.statut != "ignorée"
                && !self.taches.is_empty()
            {
                etape.faits = Some(finies as u64);
                etape.total = Some(self.taches.len() as u64);
            }
            let total = u128::from(etape.total.unwrap_or(0));
            let faits = u128::from(etape.faits.unwrap_or(0));
            etape.progression = match (faits * 100).checked_div(total) {
                Some(part) => part.min(100) as u64,
                None if etape.statut == "fait" => 100,
                None => 0,
            };
            if etape.statut != "ignorée" {
                somme += etape.progression * etape.poids;
                poids += etape.poids;
            }
        }
        self.progression = somme.checked_div(poids).unwrap_or(0);
        if self.statut == "terminé" {
            self.progression = 100;
        }
        Ok(())
    }

    /// Les messages gardés : les derniers.
    fn derniers_messages(&self) -> &[Message] {
        &self.messages[self.messages.len().saturating_sub(MESSAGES_GARDES)..]
    }

    fn compteurs(&self) -> Compteurs {
        let compter = |niveau| {
            let messages = self.derniers_messages().iter();
            messages.filter(|m| m.niveau == niveau).count()
        };
        Compteurs {
            info: compter("info"),
            alerte: compter("alerte"),
            erreur: compter("erreur"),
        }
    }

    /// Le fichier : un champ par ligne, puis un élément de liste par ligne.
    fn ecrit(&self) -> Result<String, Erreur> {
        let champs = [
            ("$schema", en_ligne(&SCHEMA)?),
            ("format", "1".to_string()),
            ("commande", en_ligne(&self.commande)?),
            ("arguments", en_ligne(&self.arguments)?),
            ("produit", en_ligne(&self.produit)?),
            ("factory", en_ligne(&self.factory)?),
            ("statut", en_ligne(&self.statut)?),
            ("debut", en_ligne(&self.debut)?),
            ("mise_a_jour", en_ligne(&self.mise_a_jour)?),
            ("fin", en_ligne(&Some(&self.fin).filter(|f| !f.is_empty()))?),
            ("progression", self.progression.to_string()),
            (
                "etape_courante",
                en_ligne(&Some(&self.etape_courante).filter(|e| !e.is_empty()))?,
            ),
            ("activite", en_ligne(&self.activite)?),
            ("compteurs", en_ligne(&self.compteurs())?),
            ("cout", en_ligne(&self.cout)?),
            ("tarifs", en_ligne(&couts::releve())?),
            ("modeles", en_ligne(&self.modeles)?),
        ];
        let tete: String = champs
            .iter()
            .map(|(champ, valeur)| format!("  \"{champ}\": {valeur},\n"))
            .collect();
        Ok(format!(
            "{{\n{tete}{},\n{},\n{}\n}}\n",
            liste("etapes", &self.etapes)?,
            liste("taches", &self.taches)?,
            liste("messages", self.derniers_messages())?
        ))
    }

    fn resumer(&self) -> String {
        let mut lignes = Vec::new();
        let ou = |texte: &str, defaut: &str| {
            if texte.is_empty() {
                defaut.to_string()
            } else {
                texte.to_string()
            }
        };
        let detail = |texte: &str| {
            if texte.is_empty() {
                String::new()
            } else {
                format!(" · {texte}")
            }
        };
        lignes.push(format!(
            "SUIVI: {} · {} · {} % · étape : {} · mis à jour {}",
            self.commande,
            self.statut,
            self.progression,
            ou(&self.etape_courante, "aucune"),
            self.mise_a_jour
        ));
        for e in &self.etapes {
            let avancement = e.total.map_or_else(String::new, |total| {
                let faits = e.faits.map(|f| f.to_string()).unwrap_or_default();
                format!(" ({faits}/{total})")
            });
            lignes.push(format!(
                "ÉTAPE: {} {} {} %{avancement}{}",
                e.id,
                e.statut,
                e.progression,
                detail(&e.suivie.detail)
            ));
        }
        for t in self.taches.iter().filter(|t| t.statut == "en-cours") {
            let corrections = if t.corrections > 0 {
                format!(" · corrections {}", t.corrections)
            } else {
                String::new()
            };
            lignes.push(format!(
                "TÂCHE: {} {} {} %{corrections}{}",
                t.id,
                t.phase,
                t.progression,
                detail(&t.suivie.detail)
            ));
        }
        if !self.taches.is_empty() {
            let n = |statut| self.taches.iter().filter(|t| t.statut == statut).count();
            lignes.push(format!(
                "TÂCHES: {} faites · {} en cours · {} bloquées · {} à faire",
                n("fait"),
                n("en-cours"),
                n("bloquée"),
                n("à-faire")
            ));
        }
        let cout = &self.cout;
        let jetons = cout.tokens();
        let sans_tarif = match cout.sans_tarif {
            0 => String::new(),
            n => format!(" · {n} sans tarif"),
        };
        lignes.push(format!(
            "COÛT: {:.2} $ estimés · {jetons} tokens · {} appels{sans_tarif}",
            cout.usd, cout.appels
        ));
        if !self.modeles.is_empty() {
            let modeles: Vec<String> = self
                .modeles
                .iter()
                .map(|m| {
                    let montant = if m.cout.sans_tarif > 0 {
                        "sans tarif".to_string()
                    } else {
                        format!("{:.2} $", m.cout.usd)
                    };
                    format!("{} {montant} ({} appels)", m.modele, m.cout.appels)
                })
                .collect();
            lignes.push(format!("MODÈLES: {}", modeles.join(" · ")));
        }
        let c = self.compteurs();
        lignes.push(format!(
            "MESSAGES: {} info · {} alertes · {} erreurs",
            c.info, c.alerte, c.erreur
        ));
        let graves: Vec<&Message> = self
            .derniers_messages()
            .iter()
            .filter(|m| m.niveau != "info")
            .collect();
        for m in &graves[graves.len().saturating_sub(5)..] {
            lignes.push(format!(
                "{}: {} {}",
                m.niveau.to_uppercase(),
                m.date,
                m.texte
            ));
        }
        lignes.iter().map(|ligne| format!("{ligne}\n")).collect()
    }
}

/// Le suivi du fichier ; `None` s'il n'y en a pas, une erreur `InvalidData` s'il est illisible.
fn lire(memoire: &Memoire) -> io::Result<Option<Suivi>> {
    let Some(texte) = memoire.lire(&nom(FICHIER))? else {
        return Ok(None);
    };
    serde_json::from_str(&texte)
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Ajoute au fichier, en le créant au besoin.
fn ajouter(memoire: &Memoire, fichier: &str, suite: &str) -> io::Result<()> {
    use io::Write;

    fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(memoire.chemin(&nom(fichier)))?
        .write_all(suite.as_bytes())
}

/// Le texte d'un fichier, même mal encodé ; vide s'il manque.
fn texte_lu(memoire: &Memoire, fichier: &str) -> io::Result<String> {
    match fs::read(memoire.chemin(fichier)) {
        Ok(octets) => Ok(String::from_utf8_lossy(&octets).into_owned()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}

/// Note la session Claude Code de la commande, une fois ; une nouvelle commande repart des siennes.
/// Donne les sessions notées.
fn noter_la_session(memoire: &Memoire, nouvelle: bool, session: &str) -> io::Result<String> {
    let sessions = nom(SESSIONS);
    if nouvelle {
        memoire.ecrire(&sessions, "", 0o644)?;
    }
    let mut notees = memoire.lire(&sessions)?.unwrap_or_default();
    if !session.is_empty() && !notees.split('\n').any(|s| s == session) {
        let ligne = format!("{session}\n");
        ajouter(memoire, SESSIONS, &ligne)?;
        notees.push_str(&ligne);
    }
    Ok(notees)
}

/// Une nouvelle commande écarte l'usage antérieur à son début.
fn ecarter_l_usage(memoire: &Memoire, debut: &str) -> io::Result<()> {
    let fichier = nom(USAGE_LU);
    let gardees: String = texte_lu(memoire, &fichier)?
        .lines()
        .filter(|l| l.split('\t').next().is_some_and(|date| date >= debut))
        .map(|l| format!("{l}\n"))
        .collect();
    memoire.ecrire(&fichier, &gardees, 0o644)
}

/// Le suivi et l'historique, qu'un retour reporte à sa façon.
pub(crate) fn est_du_suivi(memoire_nom: &str) -> bool {
    [PRECEDENT, DOUBLE, FICHIER, historique::FICHIER]
        .iter()
        .any(|fichier| nom(fichier) == memoire_nom)
}

/// Porte dans la mémoire `principale` le suivi de `source`, sauf si le sien est plus récent, et
/// les commandes de son historique.
pub(crate) fn reporter(source: &Memoire, principale: &Memoire) -> io::Result<()> {
    principale.preparer()?;
    fs::create_dir_all(principale.chemin(tickets::DOSSIER))?;
    let _verrou = principale.attendre_verrou(&nom(VERROU))?;
    let (depuis, vers) = (source.chemin(""), principale.chemin(""));
    let mise_a_jour = |memoire: &Memoire| {
        let suivi = memoire.lire(&nom(FICHIER)).ok().flatten()?;
        let suivi: serde_json::Value = serde_json::from_str(&suivi).ok()?;
        Some(suivi.get("mise_a_jour")?.as_str()?.to_string())
    };
    let present = copie::ordinaire(&depuis, nom(FICHIER).as_ref())?;
    if present && mise_a_jour(principale) <= mise_a_jour(source) {
        // Le suivi en dernier : sa date fait refaire un report coupé.
        for fichier in [PRECEDENT, DOUBLE, FICHIER] {
            copie::copier(&depuis, &vers, nom(fichier).as_ref())?;
        }
    }
    let historique = nom(historique::FICHIER);
    if copie::ordinaire(&depuis, historique.as_ref())? {
        let avant = principale.lire(&historique)?.unwrap_or_default();
        let autre = source.lire(&historique)?.unwrap_or_default();
        let apres = historique::fusionner(&avant, &autre);
        if apres != avant {
            principale.ecrire(&historique, &apres, 0o644)?;
        }
    }
    Ok(())
}

pub fn executer(arguments: &[String]) -> Result<(), Erreur> {
    let racine = racine().map_err(panne)?;
    let texte = tenir(
        &Memoire::de(&racine),
        &Contexte::de_l_environnement(),
        arguments,
    )?;
    print!("{texte}");
    Ok(())
}

/// Fait ce que demandent ces arguments au suivi de la mémoire ; rend le texte à afficher.
pub(crate) fn tenir(
    memoire: &Memoire,
    contexte: &Contexte,
    arguments: &[String],
) -> Result<String, Erreur> {
    let present = memoire.chemin(&nom(FICHIER)).is_file();
    let mut action = lire_action(arguments, present)?;
    // Un refus ne crée rien : la mémoire n'est créée qu'après la lecture de la demande.
    memoire.preparer().map_err(panne)?;
    let racine = memoire.projet();
    let Contexte {
        date,
        source,
        session,
        claude,
    } = contexte;
    let mut texte = String::new();
    fs::create_dir_all(memoire.chemin(tickets::DOSSIER)).map_err(panne)?;
    let resume = matches!(action, Action::Resume);
    let _verrou = if resume {
        None
    } else {
        Some(memoire.attendre_verrou(&nom(VERROU)).map_err(panne)?)
    };

    // Avant de regarder si la commande en reprend ou en remplace une autre.
    if matches!(action, Action::Debut { .. })
        && !memoire.chemin(&nom(historique::FICHIER)).is_file()
    {
        texte = reprise::importer(memoire, contexte)?;
    }
    let lu = lire(memoire);
    let mut suivi = match &mut action {
        Action::Debut {
            commande,
            arguments,
            catalogue,
            reprise,
        } => match lu {
            Ok(Some(suivi)) if suivi.commande == *commande && suivi.en_cours() => {
                *reprise = true;
                suivi
            }
            // Un suivi remplacé est rangé puis gardé à part ; illisible, seulement gardé.
            lu => {
                let remplace = match lu {
                    Ok(None) => false,
                    Ok(Some(mut ancien)) => {
                        historique::ranger_si_absente(memoire, &mut ancien)?;
                        true
                    }
                    Err(e) if e.kind() != io::ErrorKind::InvalidData => return Err(panne(e)),
                    Err(_) => true,
                };
                if remplace {
                    fs::rename(
                        memoire.chemin(&nom(FICHIER)),
                        memoire.chemin(&nom(PRECEDENT)),
                    )
                    .map_err(panne)?;
                }
                Suivi::nouveau(commande, arguments, catalogue, date)
            }
        },
        _ => match lu {
            Ok(suivi) => suivi.unwrap_or_default(),
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                return Err(Erreur::refus(format!(
                    "suivi illisible ({}/{}) : répare-le, ou repars de zéro avec suivi.sh début <commande>",
                    memoire::DOSSIER,
                    nom(FICHIER)
                )));
            }
            Err(e) => return Err(panne(e)),
        },
    };

    let nouvelle = matches!(action, Action::Debut { reprise: false, .. });
    ajouter(memoire, USAGE_LU, "").map_err(panne)?;
    // Avant la demande : la session reste notée même si celle-ci est refusée.
    if !resume {
        let sessions = noter_la_session(memoire, nouvelle, session).map_err(panne)?;
        couts::extraire(memoire, racine, &sessions, claude).map_err(panne)?;
    }
    let usage = texte_lu(memoire, &nom(USAGE_LU)).map_err(panne)?;
    let depuis = if nouvelle { date.as_str() } else { "" };
    let appels = couts::lire_l_usage(&usage, depuis);
    let plan = texte_lu(memoire, PLAN).map_err(panne)?;
    suivi.appliquer(&action, date, source, &appels)?;
    if !suivi.factory.iter().any(|v| v == VERSION) {
        suivi.factory.push(VERSION.to_string());
    }
    suivi.recompter(&plan, &action, date)?;
    suivi.chiffrer(&appels);
    if resume {
        return Ok(suivi.resumer());
    }
    suivi.mise_a_jour.clone_from(date);

    if nouvelle {
        memoire.ecrire(&nom(PHASES), "", 0o644).map_err(panne)?;
        ecarter_l_usage(memoire, date).map_err(panne)?;
    }
    if let Action::Tache { id, phase, .. } = &action {
        ajouter(memoire, PHASES, &format!("{date}\t{id}\t{phase}\n")).map_err(panne)?;
    }
    let fichier = suivi.ecrit()?;
    memoire
        .ecrire(&nom(FICHIER), &fichier, 0o644)
        .map_err(panne)?;
    let double = format!("suiviRecu({fichier});\n");
    memoire
        .ecrire(&nom(DOUBLE), &double, 0o644)
        .map_err(panne)?;
    if matches!(action, Action::Fin { .. }) {
        historique::ranger(memoire, &mut suivi)?;
    }
    Ok(format!(
        "{texte}SUIVI: {} · {} %\n",
        suivi.statut, suivi.progression
    ))
}

#[cfg(test)]
mod tests;
