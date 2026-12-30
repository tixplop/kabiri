//! Le journal d'un ticket en cours : les transcriptions de Claude Code de sa session et de ses
//! sous-agents, lues en lecture seule. Leur format est interne à Claude Code : une ligne
//! illisible ou d'un type inconnu est ignorée.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::Path;

use serde::Serialize;
use serde_json::{Value, json};

use crate::commandes;
use crate::memoire::Memoire;
use crate::suivi::{dossier_de_claude, lire_les_lignes, sous_agents, transcriptions};
use crate::tickets::{self, Erreur};

/// Les entrées montrées à l'ouverture d'un journal.
const DERNIERES: usize = 200;
/// Les caractères montrés d'un texte.
const TEXTE_MAX: usize = 2000;

#[derive(Serialize)]
struct Journal {
    /// Aucun pour la session principale.
    id: Option<String>,
    nom: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    tache: Option<String>,
    fini: bool,
}

#[derive(Serialize)]
struct Entree {
    heure: Option<String>,
    genre: &'static str,
    outil: Option<String>,
    texte: String,
    /// La taille d'origine d'un texte coupé.
    #[serde(skip_serializing_if = "Option::is_none")]
    longueur: Option<usize>,
}

/// Le journal de `session`, qui mène le ticket `id` depuis le dossier `racine`.
pub(crate) fn du_ticket(
    memoire: &Memoire,
    racine: &Path,
    id: u64,
    session: &str,
    agent: Option<&str>,
    depuis: u64,
) -> Result<Value, Erreur> {
    let kanban = tickets::lire(memoire)?;
    let tache = commandes::nom(kanban.trouver(id)?, usize::MAX);
    let claude = dossier_de_claude();
    lire(racine, &claude, session, tache, agent, depuis)
}

/// La liste des journaux, et les entrées de celui d'`agent` après la position `depuis`.
fn lire(
    racine: &Path,
    claude: &str,
    session: &str,
    tache: String,
    agent: Option<&str>,
    depuis: u64,
) -> Result<Value, Erreur> {
    let base = transcriptions(racine, claude, session).into_iter().next();
    let mut journaux = vec![Journal {
        id: None,
        nom: "Session principale".to_string(),
        tache: Some(tache),
        fini: false,
    }];
    // `agent` n'est jamais joint à un chemin : il est comparé aux noms trouvés.
    let mut choisi = match (&base, agent) {
        (Some(base), None) => Some(racine.join(format!("{base}.jsonl"))),
        _ => None,
    };
    let mut departs = Vec::new();
    for chemin in base.iter().flat_map(|base| sous_agents(racine, base)) {
        let fichier = racine.join(&chemin);
        let nom = fichier.file_stem().unwrap_or_default().to_string_lossy();
        let Some(id) = nom.strip_prefix("agent-").map(String::from) else {
            continue;
        };
        if agent == Some(id.as_str()) {
            choisi = Some(fichier.clone());
        }
        departs.push((depart(&fichier), sous_agent(id, &fichier)));
    }
    // Sans heure, un sous-agent vient à la fin.
    departs.sort_by(|(a, _), (b, _)| (a.is_none(), a).cmp(&(b.is_none(), b)));
    journaux.extend(departs.into_iter().map(|(_, journal)| journal));
    if choisi.is_none() && agent.is_some() {
        return Err(Erreur::refus("sous-agent inconnu"));
    }

    let existe = choisi.is_some();
    let mut entrees = VecDeque::new();
    let mut avant = 0;
    let mut position = 0;
    if let Some(fichier) = choisi {
        // Plus court que la position, le fichier a été réécrit : il se rouvre.
        let ouverture = depuis == 0 || fs::metadata(&fichier)?.len() < depuis;
        position = lire_les_lignes(&fichier, depuis, |ligne| {
            entrees.extend(entrees_de(ligne));
            while ouverture && entrees.len() > DERNIERES {
                entrees.pop_front();
                avant += 1;
            }
        })?
        .end;
    }
    Ok(json!({
        "journaux": journaux,
        "entrees": entrees,
        "avant": avant,
        "position": position,
        "existe": existe,
    }))
}

/// Un sous-agent, d'après son `.meta.json` ; absent ou illisible, il est en cours.
fn sous_agent(id: String, fichier: &Path) -> Journal {
    let meta = fs::read(fichier.with_extension("meta.json")).unwrap_or_default();
    let meta: Value = serde_json::from_slice(&meta).unwrap_or_default();
    Journal {
        id: Some(id),
        nom: meta["agentType"]
            .as_str()
            .unwrap_or("Sous-agent")
            .to_string(),
        tache: meta["description"].as_str().map(String::from),
        fini: meta["finished"] == true,
    }
}

/// L'heure de la première ligne datée d'une transcription.
fn depart(fichier: &Path) -> Option<String> {
    let lignes = BufReader::new(File::open(fichier).ok()?).split(b'\n');
    lignes.map_while(io::Result::ok).find_map(|ligne| {
        let ligne: Value = serde_json::from_slice(&ligne).ok()?;
        ligne["timestamp"].as_str().map(String::from)
    })
}

/// Les entrées d'une ligne de transcription ; aucune d'une ligne technique ou illisible.
fn entrees_de(ligne: &[u8]) -> Vec<Entree> {
    let Ok(ligne) = serde_json::from_slice::<Value>(ligne) else {
        return Vec::new();
    };
    let auteur = ligne["type"].as_str().unwrap_or_default();
    if !["assistant", "user"].contains(&auteur) {
        return Vec::new();
    }
    let contenu = &ligne["message"]["content"];
    let seul;
    let blocs = match contenu {
        Value::String(texte) => {
            seul = [json!({"type": "text", "text": texte})];
            &seul[..]
        }
        Value::Array(blocs) => blocs,
        _ => return Vec::new(),
    };
    // Les textes que Claude Code ajoute lui-même, sauf un message envoyé au sous-agent en route.
    let origine = ligne["origin"]["kind"].as_str();
    let ajoute = origine == Some("task-notification")
        || (ligne["isMeta"] == true && origine != Some("coordinator"));
    let entree = |genre, outil: Option<&str>, texte: &str| {
        let coupe = texte.char_indices().nth(TEXTE_MAX).map(|(fin, _)| fin);
        Entree {
            heure: ligne["timestamp"].as_str().map(String::from),
            genre,
            outil: outil.map(String::from),
            texte: texte[..coupe.unwrap_or(texte.len())].to_string(),
            longueur: coupe.map(|_| texte.chars().count()),
        }
    };
    blocs
        .iter()
        .filter_map(|bloc| match (auteur, bloc["type"].as_str()?) {
            ("assistant", "text") => Some(entree("message", None, bloc["text"].as_str()?)),
            ("assistant", "tool_use") => Some(entree(
                "outil",
                bloc["name"].as_str(),
                &appel(&bloc["input"]),
            )),
            ("user", "tool_result") => {
                let genre = if bloc["is_error"] == true {
                    "erreur"
                } else {
                    "resultat"
                };
                Some(entree(genre, None, &resultat(&bloc["content"])))
            }
            ("user", "text") if !ajoute => {
                let texte = bloc["text"].as_str()?;
                let commande = commande(texte);
                Some(entree(
                    "consigne",
                    None,
                    commande.as_deref().unwrap_or(texte),
                ))
            }
            _ => None,
        })
        .collect()
}

/// Ce que l'appel d'un outil vise : sa commande, son fichier, sa description ou sa question.
fn appel(entree: &Value) -> String {
    let champs = [
        "command",
        "file_path",
        "notebook_path",
        "description",
        "question",
    ];
    if let Some(texte) = champs.iter().find_map(|champ| entree[champ].as_str()) {
        return texte.to_string();
    }
    let questions = entree["questions"].as_array().into_iter().flatten();
    let questions: Vec<&str> = questions.filter_map(|q| q["question"].as_str()).collect();
    questions.join("\n")
}

/// Le texte d'un résultat : donné tel quel, ou les blocs de texte joints.
fn resultat(contenu: &Value) -> String {
    if let Some(texte) = contenu.as_str() {
        return texte.to_string();
    }
    let blocs = contenu.as_array().into_iter().flatten();
    let textes: Vec<&str> = blocs.filter_map(|bloc| bloc["text"].as_str()).collect();
    textes.join("\n")
}

/// `/x y`, d'une consigne qui est une commande de Claude Code.
fn commande(texte: &str) -> Option<String> {
    let balise = |nom: &str| {
        let (_, suite) = texte.split_once(&format!("<{nom}>"))?;
        Some(suite.rsplit_once(&format!("</{nom}>"))?.0)
    };
    if !texte.starts_with("<command-message>") {
        return None;
    }
    let commande = balise("command-name")?;
    let arguments = balise("command-args").unwrap_or_default();
    Some(format!("{commande} {arguments}").trim_end().to_string())
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    use super::*;
    use crate::dossier_de_test;

    const SESSION: &str = "s1";

    /// Un projet et son dossier de Claude Code, relatif à sa racine.
    struct Projet(PathBuf);

    impl Projet {
        fn nouveau(cas: &str) -> Self {
            Self(dossier_de_test(&format!("journal-{cas}")))
        }

        /// Écrit un fichier des transcriptions de la session, `""` étant la principale.
        fn ecrire(&self, suffixe: &str, contenu: &str) -> PathBuf {
            let fichier = self
                .0
                .join(format!("claude/projects/-p/{SESSION}{suffixe}"));
            fs::create_dir_all(fichier.parent().expect("parent")).expect("dossier");
            fs::write(&fichier, contenu).expect("transcription");
            fichier
        }

        fn principale(&self, lignes: &[Value]) -> PathBuf {
            self.ecrire(".jsonl", &jsonl(lignes))
        }

        fn lire(&self, agent: Option<&str>, depuis: u64) -> Result<Value, Erreur> {
            let tache = "Export".to_string();
            lire(&self.0, "claude", SESSION, tache, agent, depuis)
        }
    }

    fn jsonl(lignes: &[Value]) -> String {
        lignes.iter().map(|ligne| format!("{ligne}\n")).collect()
    }

    fn ligne(auteur: &str, heure: &str, contenu: Value) -> Value {
        json!({"type": auteur, "timestamp": heure, "message": {"role": auteur, "content": contenu}})
    }

    fn texte(auteur: &str, texte: &str) -> Value {
        ligne(auteur, "2026-01-02T10:00:00.000Z", json!(texte))
    }

    /// Le genre et le texte de chaque entrée.
    fn resume(reponse: &Value) -> Vec<(String, String)> {
        let entrees = reponse["entrees"].as_array().expect("entrées");
        let champ = |e: &Value, nom: &str| e[nom].as_str().expect("texte").to_string();
        entrees
            .iter()
            .map(|e| (champ(e, "genre"), champ(e, "texte")))
            .collect()
    }

    fn couples(attendus: &[(&str, &str)]) -> Vec<(String, String)> {
        let attendus = attendus.iter();
        attendus
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn REQ045_AC2_la_session_et_ses_sous_agents_avec_nom_tache_et_etat() {
        let projet = Projet::nouveau("liste");
        projet.principale(&[texte("user", "consigne principale")]);
        let daté = |heure| jsonl(&[ligne("user", heure, json!(format!("parti à {heure}")))]);
        // Dans l'ordre des départs, pas des noms.
        projet.ecrire("/subagents/agent-a.jsonl", &daté("2026-01-02T10:05:00Z"));
        projet.ecrire(
            "/subagents/agent-a.meta.json",
            r#"{"agentType":"factory:developer","description":"T-001","finished":true}"#,
        );
        projet.ecrire("/subagents/agent-b.jsonl", &daté("2026-01-02T10:01:00Z"));
        projet.ecrire("/subagents/agent-b.meta.json", "illisible");
        projet.ecrire("/subagents/agent-0.jsonl", "");
        // La première ligne datée donne le départ.
        let attente = format!(
            "{}\n{}",
            json!({"type": "mode"}),
            daté("2026-01-02T10:03:00Z")
        );
        projet.ecrire("/subagents/agent-c.jsonl", &attente);

        let reponse = projet.lire(None, 0).expect("journal");
        assert_eq!(
            reponse["journaux"],
            json!([
                {"id": null, "nom": "Session principale", "tache": "Export", "fini": false},
                {"id": "b", "nom": "Sous-agent", "fini": false},
                {"id": "c", "nom": "Sous-agent", "fini": false},
                {"id": "a", "nom": "factory:developer", "tache": "T-001", "fini": true},
                {"id": "0", "nom": "Sous-agent", "fini": false},
            ])
        );
        assert_eq!(
            resume(&reponse),
            couples(&[("consigne", "consigne principale")])
        );
        let choisi = projet.lire(Some("a"), 0).expect("sous-agent");
        assert_eq!(
            resume(&choisi),
            couples(&[("consigne", "parti à 2026-01-02T10:05:00Z")])
        );
        assert_eq!(choisi["journaux"], reponse["journaux"]);
    }

    #[test]
    fn REQ045_AC3_les_messages_outils_et_resultats_dans_l_ordre_sans_les_lignes_techniques() {
        let projet = Projet::nouveau("entrees");
        let outil =
            |nom: &str, entree: Value| json!({"type": "tool_use", "name": nom, "input": entree});
        let rendu = |contenu: Value, erreur: bool| json!({"type": "tool_result", "content": contenu, "is_error": erreur});
        let avec = |mut ligne: Value, champ: &str, valeur: Value| {
            ligne[champ] = valeur;
            ligne
        };
        let commande = "<command-message>factory:improve</command-message>\n<command-name>/factory:improve</command-name>\n<command-args>export en CSV</command-args>";
        let sans_argument = "<command-message>x</command-message>\n<command-name>/x</command-name>";
        projet.principale(&[
            ligne("user", "2026-01-02T10:00:01Z", json!(commande)),
            texte("user", sans_argument),
            avec(texte("user", "ajouté par Claude Code"), "isMeta", json!(true)),
            avec(
                texte("user", "tâche finie"),
                "origin",
                json!({"kind": "task-notification"}),
            ),
            avec(
                avec(texte("user", "en route"), "isMeta", json!(true)),
                "origin",
                json!({"kind": "coordinator"}),
            ),
            texte("api-request-blob", "répété"),
            texte("attachment", "joint"),
            texte("system", "système"),
            json!({"type": "un-type-inconnu"}),
            ligne(
                "assistant",
                "2026-01-02T10:00:02Z",
                json!([
                    {"type": "thinking", "thinking": "réflexion"},
                    {"type": "text", "text": "Je regarde."},
                    outil("Bash", json!({"command": "ls", "description": "liste"})),
                    outil("Read", json!({"file_path": "/a.rs"})),
                    outil("NotebookEdit", json!({"notebook_path": "/n.ipynb"})),
                    outil("Agent", json!({"description": "relire", "prompt": "long"})),
                    outil("demander", json!({"question": "Ok ?"})),
                    outil("AskUserQuestion", json!({"questions": [{"question": "A ?"}, {"question": "B ?"}]})),
                    outil("Autre", json!({"n": 1})),
                ]),
            ),
            ligne(
                "user",
                "2026-01-02T10:00:03Z",
                json!([
                    rendu(json!("a.rs"), false),
                    rendu(json!([{"type": "text", "text": "un"}, {"type": "image"}, {"type": "text", "text": "deux"}]), false),
                    rendu(json!([{"type": "image"}]), false),
                    rendu(json!("refusé"), true),
                    {"type": "text", "text": "continue"},
                ]),
            ),
        ]);

        let reponse = projet.lire(None, 0).expect("journal");
        assert_eq!(
            resume(&reponse),
            couples(&[
                ("consigne", "/factory:improve export en CSV"),
                ("consigne", "/x"),
                ("consigne", "en route"),
                ("message", "Je regarde."),
                ("outil", "ls"),
                ("outil", "/a.rs"),
                ("outil", "/n.ipynb"),
                ("outil", "relire"),
                ("outil", "Ok ?"),
                ("outil", "A ?\nB ?"),
                ("outil", ""),
                ("resultat", "a.rs"),
                ("resultat", "un\ndeux"),
                ("resultat", ""),
                ("erreur", "refusé"),
                ("consigne", "continue"),
            ])
        );
        assert_eq!(
            reponse["entrees"][4],
            json!({"heure": "2026-01-02T10:00:02Z", "genre": "outil", "outil": "Bash", "texte": "ls"})
        );
        assert_eq!(reponse["entrees"][0]["heure"], "2026-01-02T10:00:01Z");
        assert_eq!(reponse["entrees"][10]["outil"], "Autre");
        assert_eq!(reponse["entrees"][11]["outil"], Value::Null);
    }

    #[test]
    fn REQ045_AC3_le_journal_s_ouvre_sur_ses_200_dernieres_entrees_aux_textes_coupes() {
        let projet = Projet::nouveau("coupes");
        let mut lignes: Vec<Value> = (1..=312)
            .map(|n| texte("assistant", &n.to_string()))
            .collect();
        lignes.push(texte("assistant", &"é".repeat(2000)));
        lignes.push(texte("assistant", &"é".repeat(48_213)));
        let fichier = projet.principale(&lignes);

        let reponse = projet.lire(None, 0).expect("journal");
        assert_eq!(reponse["avant"], 114);
        let entrees = reponse["entrees"].as_array().expect("entrées");
        assert_eq!(entrees.len(), 200);
        assert_eq!(entrees[0]["texte"], "115");
        assert_eq!(entrees[198]["texte"], "é".repeat(2000));
        assert_eq!(entrees[198].get("longueur"), None);
        assert_eq!(entrees[199]["texte"], "é".repeat(2000));
        assert_eq!(entrees[199]["longueur"], 48_213);

        // La suite vient entière.
        let position = reponse["position"].as_u64().expect("position");
        let suite: Vec<Value> = (1..=250)
            .map(|n| texte("assistant", &format!("s{n}")))
            .collect();
        let tout = format!("{}{}", jsonl(&lignes), jsonl(&suite));
        fs::write(&fichier, &tout).expect("suite");
        let reponse = projet.lire(None, position).expect("suite");
        assert_eq!(reponse["avant"], 0);
        assert_eq!(resume(&reponse).len(), 250);
        assert_eq!(reponse["entrees"][0]["texte"], "s1");

        // Réécrit plus court que la position : il se rouvre.
        fs::write(&fichier, jsonl(&lignes[..210])).expect("réécrit");
        let reponse = projet.lire(None, position).expect("réécrit");
        assert_eq!(
            (&reponse["avant"], resume(&reponse).len()),
            (&json!(10), 200)
        );
    }

    #[test]
    fn REQ045_AC6_une_ligne_illisible_ou_pas_finie_est_ignoree_et_l_absence_est_dite() {
        let projet = Projet::nouveau("illisible");
        let reponse = projet.lire(None, 0).expect("pas encore de journal");
        assert_eq!(reponse["existe"], false);
        assert_eq!(reponse["entrees"], json!([]));
        assert_eq!(reponse["position"], 0);
        assert_eq!(reponse["journaux"].as_array().map(Vec::len), Some(1));

        let entiere = format!("{}\n", texte("assistant", "un"));
        let finie = texte("assistant", "deux").to_string();
        let (debut, fin) = finie.split_at(20);
        let avant = format!("{entiere}pas du JSON\n[1]\n{entiere}");
        let fichier = projet.ecrire(".jsonl", &format!("{avant}{debut}"));
        let reponse = projet.lire(None, 0).expect("journal");
        assert_eq!(reponse["existe"], true);
        assert_eq!(resume(&reponse), couples(&[("message", "un"); 2]));
        assert_eq!(reponse["position"], avant.len());

        fs::write(&fichier, format!("{avant}{debut}{fin}\n")).expect("ligne finie");
        let reponse = projet.lire(None, avant.len() as u64).expect("suite");
        assert_eq!(resume(&reponse), couples(&[("message", "deux")]));

        let refus = projet.lire(Some("inconnu"), 0).expect_err("refus");
        assert!(matches!(refus, Erreur::Refus(_)), "{refus}");
        fs::set_permissions(&fichier, fs::Permissions::from_mode(0o000)).expect("droits");
        let panne = projet.lire(None, 0).expect_err("panne");
        assert!(matches!(panne, Erreur::Panne(_)), "{panne}");
    }
}
