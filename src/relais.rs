//! La commande interne `kabiri mcp <ticket | analyse-<ticket> | atelier | construction |
//! prise-en-charge>`, ou
//! `kabiri mcp discussion <identifiant>` : le serveur MCP que Claude Code appelle
//! (`--permission-prompt-tool`) pour les questions et les demandes d'autorisation d'une session.
//! L'outil reçoit `{ tool_name, input }` et rend `{ behavior, … }`. La discussion a un second outil,
//! `proposer`, pour ses tickets.

use std::io::{self, BufRead, Write};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::copie;
use crate::discussion;
use crate::memoire::Memoire;
use crate::proposition;
use crate::questions::{self, Activite, DEMANDER, Reponse, Sujet};
use crate::reglages;
use crate::tickets::Erreur;

/// Nom du serveur et de son outil, tels que la session les désigne.
pub const SERVEUR: &str = "kabiri";
pub const OUTIL: &str = "demander";
/// L'outil qui propose des tickets, donné à la seule discussion.
pub const PROPOSER: &str = "proposer";
/// Intervalle de lecture de la réponse.
const ATTENTE: Duration = Duration::from_millis(100);
/// Intervalle des signes de vie envoyés tant que la réponse n'est pas là.
const SIGNE_DE_VIE: Duration = Duration::from_secs(60);
const DISCUSSION: Sujet = Sujet::Activite(Activite::Discussion);

/// Sert la session du dossier courant, jusqu'à la fin de son entrée.
pub fn executer(arguments: &[String]) -> Result<(), Erreur> {
    let usage = "usage : kabiri mcp <ticket | analyse-<ticket> | atelier | construction | \
                 prise-en-charge>, ou kabiri mcp discussion <identifiant>";
    // La discussion seule a un identifiant, vide pour les autres sujets.
    let lus = match arguments {
        [texte] => Sujet::lire(texte)
            .filter(|&sujet| sujet != DISCUSSION)
            .map(|sujet| (sujet, String::new())),
        [texte, id] => Sujet::lire(texte)
            .filter(|&sujet| sujet == DISCUSSION && discussion::admis(id))
            .map(|sujet| (sujet, id.clone())),
        _ => None,
    };
    let (sujet, discussion) = lus.ok_or_else(|| Erreur::refus(usage))?;
    // Lancé dans la copie d'un ticket, le relais parle au dossier principal.
    let principale = copie::memoire_principale(&std::env::current_dir()?);
    let memoire = Arc::new(Memoire::ouvrir(principale.projet())?);
    for ligne in io::stdin().lock().lines() {
        // Une ligne illisible ou une notification n'attend pas de réponse.
        let Ok(message) = serde_json::from_str::<Value>(&ligne?) else {
            continue;
        };
        let Some(id) = message.get("id").cloned() else {
            continue;
        };
        let parametres = &message["params"];
        let mut reponse = match message["method"].as_str() {
            Some("initialize") => json!({"result": {
                "protocolVersion": parametres["protocolVersion"],
                "capabilities": {"tools": {}},
                "serverInfo": {"name": SERVEUR, "version": env!("CARGO_PKG_VERSION")},
            }}),
            Some("tools/list") => {
                let mut outils = vec![description()];
                if sujet == DISCUSSION {
                    outils.push(description_de_proposer());
                }
                json!({"result": {"tools": outils}})
            }
            Some("tools/call") => {
                let memoire = memoire.clone();
                let parametres = parametres.clone();
                let discussion = discussion.clone();
                // La réponse de l'humain peut tarder : l'entrée reste lue pendant ce temps.
                thread::spawn(move || {
                    let resultat = if parametres["name"] == PROPOSER {
                        proposer(&memoire, sujet, &discussion, &parametres["arguments"])
                    } else {
                        let decision = decider(&memoire, sujet, &discussion, &parametres);
                        json!({"content": [{"type": "text", "text": decision.to_string()}]})
                    };
                    envoyer(json!({"id": id, "result": resultat}));
                });
                continue;
            }
            Some("ping") => json!({"result": {}}),
            _ => json!({"error": {"code": -32601, "message": "méthode inconnue"}}),
        };
        reponse["id"] = id;
        envoyer(reponse);
    }
    Ok(())
}

fn description() -> Value {
    json!({
        "name": OUTIL,
        "description": "Transmet une question ou une demande d'autorisation à l'humain. \
            Réservé à Claude Code : ne l'appelle pas.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "tool_name": {"type": "string"},
                "input": {"type": "object"},
                "tool_use_id": {"type": "string"},
            },
            "required": ["tool_name", "input"],
        },
    })
}

fn description_de_proposer() -> Value {
    let textes = json!({"type": "array", "items": {"type": "string"}});
    let texte_max = proposition::texte_max();
    json!({
        "name": PROPOSER,
        "description": "Propose à l'humain une liste ordonnée de tickets, affichée sous le fil. \
            Ne crée aucun ticket. Remplace en entier ta proposition précédente.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "besoin": {"type": "string", "description": "Le besoin, pour la note."},
                "decisions": textes,
                "ecartees": textes,
                "sources": textes,
                "demandes": {
                    "type": "array",
                    "description": "De 1 à 10 demandes, dans l'ordre où les traiter.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "titre": {"type": "string", "description": "80 caractères au plus."},
                            "texte": {
                                "type": "string",
                                "description": format!("{texte_max} caractères au plus."),
                            },
                        },
                        "required": ["titre", "texte"],
                    },
                },
            },
            "required": ["besoin", "demandes"],
        },
    })
}

/// Le résultat de `proposer` : la confirmation, ou le refus à corriger.
fn proposer(memoire: &Memoire, sujet: Sujet, discussion: &str, arguments: &Value) -> Value {
    let recue = if sujet == DISCUSSION {
        discussion::proposer(memoire, discussion, arguments)
    } else {
        Err(Erreur::refus(
            "Seule la discussion peut proposer des tickets.",
        ))
    };
    let (texte, erreur) = match recue {
        Ok(nombre) => {
            let s = if nombre > 1 { "s" } else { "" };
            let texte = format!(
                "Proposition reçue : {nombre} demande{s}, affichée{s} sous le fil. Aucun ticket \
                 n'est créé : l'humain relit, retouche et crée."
            );
            (texte, false)
        }
        Err(e) => (e.to_string(), true),
    };
    json!({"content": [{"type": "text", "text": texte}], "isError": erreur})
}

fn envoyer(mut message: Value) {
    message["jsonrpc"] = json!("2.0");
    let mut sortie = io::stdout().lock();
    // La session partie, il n'y a plus personne à prévenir : la fin de l'entrée arrête le relais.
    let _ = writeln!(sortie, "{message}").and_then(|()| sortie.flush());
}

/// Ce que Claude Code doit faire, d'après la réponse de l'humain, ou la recommandation acceptée
/// à sa place.
fn decider(memoire: &Memoire, sujet: Sujet, discussion: &str, parametres: &Value) -> Value {
    let arguments = &parametres["arguments"];
    let outil = arguments["tool_name"].as_str().unwrap_or_default();
    let mut entree = arguments["input"].clone();
    let jeton = &parametres["_meta"]["progressToken"];
    // La discussion et l'analyse ne font que lire : rien à autoriser.
    let lecture_seule = match sujet {
        DISCUSSION => Some("la discussion"),
        Sujet::Analyse(_) => Some("une analyse"),
        _ => None,
    };
    if let Some(ou) = lecture_seule.filter(|_| outil != DEMANDER) {
        let message = format!("Cet outil n'est pas autorisé dans {ou} : continue sans lui.");
        return json!({"behavior": "deny", "message": message});
    }
    // Réglage relu à chaque question ; une demande d'autorisation est toujours posée, et la
    // discussion attend toujours l'humain.
    // Clore un ticket sans développement demande toujours l'accord de l'humain.
    let cloture = matches!(sujet, Sujet::Analyse(_))
        && !questions::proposant_rien_a_developper(&entree).is_empty();
    let automatiques =
        (sujet != DISCUSSION && !cloture && outil == DEMANDER && reglages::accepter(memoire))
            .then(|| questions::recommandees(&entree))
            .flatten();
    let recue = match automatiques {
        Some(reponses) => Ok(Reponse {
            reponses,
            ..Reponse::default()
        }),
        None => attendre(memoire, sujet, discussion, outil, &entree, jeton),
    };
    match recue {
        Ok(reponse) if outil == DEMANDER => {
            entree["answers"] = json!(reponse.reponses);
            json!({"behavior": "allow", "updatedInput": entree})
        }
        Ok(reponse) if reponse.accord == Some(true) => {
            json!({"behavior": "allow", "updatedInput": entree})
        }
        Ok(reponse) => {
            let raison = match reponse.message.as_str() {
                "" => ".".to_string(),
                message => format!(" : {message}"),
            };
            json!({"behavior": "deny", "message": format!("Refusé par l'humain{raison}")})
        }
        Err(e) => json!({"behavior": "deny", "message": format!("Question non transmise : {e}")}),
    }
}

/// Pose la question, dans le fil pour la discussion et dans le kanban sinon, puis attend.
fn attendre(
    memoire: &Memoire,
    sujet: Sujet,
    discussion: &str,
    outil: &str,
    entree: &Value,
    jeton: &Value,
) -> Result<Reponse, Erreur> {
    if sujet == DISCUSSION {
        let id = discussion::poser(memoire, discussion, entree)?;
        return patienter(jeton, || discussion::recevoir(memoire, discussion, &id));
    }
    let montree = if outil == DEMANDER {
        json!({"questions": entree["questions"]})
    } else {
        entree.clone()
    };
    let id = questions::poser(memoire, sujet, outil, montree)?;
    patienter(jeton, || questions::recevoir(memoire, &id))
}

/// Attend la réponse aussi longtemps qu'il le faut, avec des signes de vie.
fn patienter(
    jeton: &Value,
    mut recevoir: impl FnMut() -> Result<Option<Reponse>, Erreur>,
) -> Result<Reponse, Erreur> {
    let mut signe = Instant::now();
    let mut progres = 0;
    loop {
        if let Some(reponse) = recevoir()? {
            return Ok(reponse);
        }
        if !jeton.is_null() && signe.elapsed() >= SIGNE_DE_VIE {
            signe = Instant::now();
            progres += 1;
            let avancee = json!({"progressToken": jeton, "progress": progres});
            envoyer(json!({"method": "notifications/progress", "params": avancee}));
        }
        thread::sleep(ATTENTE);
    }
}
