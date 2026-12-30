//! Les MCP du projet : la liste que Claude Code en donne et les choix de l'humain, gardés dans
//! `.kabiri/mcp.json` (les MCP désactivés dans les sessions, ceux donnés aux agents, ceux de la
//! discussion).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::marker::PhantomData;
use std::time::Duration;

use serde::de::value::MapAccessDeserializer;
use serde::de::{DeserializeOwned, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::budget::duree_reglee;
use crate::claude::Claude;
use crate::memoire::Memoire;
use crate::relais;
use crate::tickets::Erreur;

pub(crate) const FICHIER: &str = "mcp.json";
/// Tenu de la lecture à l'écriture des choix : deux pages peuvent cliquer en même temps.
const VERROU: &str = "mcp.lock";
/// Le message de tout ce qu'un fichier de choix illisible empêche.
const ILLISIBLE: &str = "Le fichier .kabiri/mcp.json est illisible. Corrige-le ou supprime-le : sans lui, tous les MCP sont actifs dans les sessions et aucun n'est donné aux agents.";
/// Temps laissé à Claude Code pour donner la liste.
const LIMITE: Duration = Duration::from_secs(30);
const REGLAGE_LIMITE: &str = "KABIRI_DELAI_MCP";

/// Les choix enregistrés ; par défaut, aucun.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Choix {
    desactives: BTreeSet<String>,
    agents: BTreeSet<String>,
    /// Absent d'un fichier écrit avant ce choix.
    #[serde(default)]
    discussion: BTreeSet<String>,
}

impl Choix {
    /// Les MCP à refuser aux sessions. Celui de Kabiri, écrit à la main, est ignoré : les
    /// questions de la page passent par lui.
    pub(crate) fn refuses(&self) -> impl Iterator<Item = &str> {
        let noms = self.desactives.iter().map(String::as_str);
        noms.filter(|&nom| nom != relais::SERVEUR)
    }

    /// Les MCP dont les agents ont les outils, sans celui de Kabiri.
    pub(crate) fn donnes(&self) -> impl Iterator<Item = &str> {
        let noms = self.agents.iter().map(String::as_str);
        noms.filter(|&nom| nom != relais::SERVEUR && self.agent(nom))
    }

    /// Les MCP cochés pour la discussion.
    pub(crate) fn discussion(&self) -> impl Iterator<Item = &str> {
        let noms = self.discussion.iter().map(String::as_str);
        noms.filter(|&nom| nom != relais::SERVEUR)
    }

    /// Chargé dans les sessions : tout MCP que l'humain n'a pas désactivé.
    fn sessions(&self, nom: &str) -> bool {
        !self.desactives.contains(nom)
    }

    /// Utilisable par les agents : jamais s'il est désactivé, même écrit ainsi à la main.
    fn agent(&self, nom: &str) -> bool {
        self.sessions(nom) && self.agents.contains(nom)
    }
}

/// L'état voulu pour un MCP.
#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Ligne {
    nom: String,
    sessions: bool,
    agents: bool,
    discussion: bool,
}

/// Ce que la page lit.
#[derive(Debug, Serialize)]
#[serde(tag = "etat", rename_all = "lowercase")]
pub(crate) enum Vue {
    Lu { mcp: Vec<Value> },
    Echec { cause: &'static str },
    Illisible { cause: String },
}

/// Un `T` écrit comme un objet JSON ; serde accepterait aussi un tableau à la place.
pub(crate) struct Objet<T>(pub(crate) T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Objet<T> {
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        struct Champs<T>(PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for Champs<T> {
            type Value = T;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("un objet")
            }

            fn visit_map<A: MapAccess<'de>>(self, champs: A) -> Result<T, A::Error> {
                T::deserialize(MapAccessDeserializer::new(champs))
            }
        }

        source.deserialize_map(Champs(PhantomData)).map(Objet)
    }
}

/// Le nom d'un MCP dans celui de ses outils, comme Claude Code l'écrit ; rien d'autre ne s'ajoute
/// ainsi à une ligne `tools:` ou à un motif.
pub(crate) fn nom_d_outil(nom: &str) -> String {
    let permis = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    nom.replace(|c| !permis(c), "_")
}

/// Le temps laissé à Claude Code pour donner la liste.
pub(crate) fn delai() -> Duration {
    duree_reglee(REGLAGE_LIMITE, LIMITE)
}

/// L'objet JSON d'un fichier de la mémoire, ou sa valeur par défaut s'il n'existe pas ; `None`
/// s'il est là sans pouvoir être compris.
pub(crate) fn lire_objet<T: Default + DeserializeOwned>(memoire: &Memoire, nom: &str) -> Option<T> {
    match memoire.lire(nom) {
        Ok(None) => Some(T::default()),
        Ok(Some(texte)) => serde_json::from_str(&texte).ok().map(|Objet(lu)| lu),
        Err(_) => None,
    }
}

/// Les choix du projet ; refusés si le fichier est là sans pouvoir être compris.
pub(crate) fn lire(memoire: &Memoire) -> Result<Choix, Erreur> {
    lire_objet(memoire, FICHIER).ok_or_else(|| Erreur::refus(ILLISIBLE))
}

/// Enregistre le choix envoyé par la page, et le rend ; celui d'un MCP absent de la liste est
/// gardé.
pub(crate) fn choisir(memoire: &Memoire, ligne: Ligne) -> Result<Ligne, Erreur> {
    let Ligne {
        nom,
        sessions,
        agents,
        discussion,
    } = &ligne;
    if nom.is_empty() || nom.chars().any(char::is_control) {
        return Err(Erreur::refus("nom de MCP invalide"));
    }
    if nom == relais::SERVEUR {
        return Err(Erreur::refus("ce MCP est réservé à Kabiri"));
    }
    if *agents && !sessions {
        return Err(Erreur::refus(
            "un MCP désactivé dans les sessions ne peut pas être donné aux agents",
        ));
    }
    let panne = |e| Erreur::Panne(format!("Impossible d'enregistrer le choix : {e}"));
    let _verrou = memoire.attendre_verrou(VERROU).map_err(panne)?;
    let mut choix = lire(memoire)?;
    retenir(&mut choix.desactives, nom, !sessions);
    retenir(&mut choix.agents, nom, *agents);
    retenir(&mut choix.discussion, nom, *discussion);
    memoire
        .ecrire(FICHIER, &format!("{}\n", json!(choix)), 0o600)
        .map_err(panne)?;
    Ok(ligne)
}

/// Met le nom dans la liste, ou l'en retire.
fn retenir(noms: &mut BTreeSet<String>, nom: &str, dedans: bool) {
    if dedans {
        noms.insert(nom.to_string());
    } else {
        noms.remove(nom);
    }
}

/// La liste des MCP du projet avec les choix, sans celui de Kabiri. Un MCP désactivé n'est pas
/// démarré par la lecture : il n'a pas d'état.
pub(crate) async fn vue(memoire: &Memoire, claude: &Claude) -> Vue {
    let illisible = |e: Erreur| Vue::Illisible {
        cause: e.to_string(),
    };
    // Des choix illisibles se disent sans attendre Claude Code.
    let avant = match lire(memoire) {
        Ok(choix) => choix,
        Err(e) => return illisible(e),
    };
    let refuses: Vec<&str> = avant.refuses().collect();
    let serveurs = match claude.mcp(&refuses, delai(), None).await {
        Ok(serveurs) => serveurs,
        Err(cause) => return Vue::Echec { cause },
    };
    // Relus : un choix a pu être fait pendant la lecture de la liste.
    let choix = match lire(memoire) {
        Ok(choix) => choix,
        Err(e) => return illisible(e),
    };
    let discussion: BTreeSet<&str> = choix.discussion().collect();
    let mut etats: BTreeMap<String, Option<String>> = serveurs
        .into_iter()
        .map(|(nom, etat)| (nom, Some(etat)))
        .collect();
    // Refusés à la lecture ou désactivés depuis, Claude Code ne les a pas donnés.
    for nom in refuses.iter().copied().chain(choix.refuses()) {
        etats.entry(nom.to_string()).or_default();
    }
    let mcp = etats
        .into_iter()
        .filter(|(nom, _)| nom != relais::SERVEUR)
        .map(|(nom, etat)| {
            let (sessions, agents) = (choix.sessions(&nom), choix.agent(&nom));
            let discussion = discussion.contains(nom.as_str());
            json!({
                "nom": nom,
                "etat": etat.filter(|_| sessions),
                "sessions": sessions,
                "agents": agents,
                "discussion": discussion,
            })
        })
        .collect();
    Vue::Lu { mcp }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::fs;
    use std::thread;

    use super::*;
    use crate::memoire_de_test as memoire;

    fn envoyer(memoire: &Memoire, nom: &str, sessions: bool, agents: bool) -> Result<(), String> {
        cocher(memoire, nom, sessions, agents, false)
    }

    fn cocher(
        memoire: &Memoire,
        nom: &str,
        sessions: bool,
        agents: bool,
        discussion: bool,
    ) -> Result<(), String> {
        let demande = json!(
            {"nom": nom, "sessions": sessions, "agents": agents, "discussion": discussion}
        );
        let ligne = serde_json::from_value(demande).expect("ligne");
        choisir(memoire, ligne).map(drop).map_err(|e| e.to_string())
    }

    #[test]
    fn REQ046_AC4_sans_choix_enregistre_tous_les_mcp_sont_actifs() {
        let memoire = memoire("mcp-sans-choix");
        let choix = lire(&memoire).expect("aucun choix");
        assert!(choix.sessions("notion"));
        assert!(!choix.agent("notion"));
        assert!(!memoire.chemin(FICHIER).exists());
    }

    fn coches(memoire: &Memoire) -> Vec<String> {
        let choix = lire(memoire).expect("choix");
        choix.discussion().map(String::from).collect()
    }

    #[test]
    fn REQ073_AC1_le_choix_de_la_discussion_est_decoche_d_office_et_garde() {
        let memoire = memoire("mcp-discussion");
        assert!(coches(&memoire).is_empty());

        // Un fichier écrit avant ce choix reste valable, et se complète.
        let ancien = r#"{"desactives": ["notion"], "agents": ["context7"]}"#;
        memoire.ecrire(FICHIER, ancien, 0o600).expect("fichier");
        assert!(coches(&memoire).is_empty());
        cocher(&memoire, "playwright", true, false, true).expect("choix");
        assert_eq!(coches(&memoire), ["playwright"]);
        let choix = lire(&memoire).expect("choix");
        assert!(!choix.sessions("notion") && choix.agent("context7"));

        cocher(&memoire, "playwright", true, false, false).expect("choix");
        assert!(coches(&memoire).is_empty());

        // Le MCP de Kabiri, écrit à la main, n'est pas coché.
        let main = r#"{"desactives": [], "agents": [], "discussion": ["kabiri", "notion"]}"#;
        memoire.ecrire(FICHIER, main, 0o600).expect("fichier");
        assert_eq!(coches(&memoire), ["notion"]);
    }

    #[test]
    fn REQ073_AC2_le_choix_de_la_discussion_est_independant_des_deux_autres() {
        let memoire = memoire("mcp-independant");
        // Désactivé dans les sessions, coché en discussion : la discussion seule l'a.
        cocher(&memoire, "notion", false, false, true).expect("choix");
        let choix = lire(&memoire).expect("choix");
        assert!(!choix.sessions("notion") && !choix.agent("notion"));
        assert_eq!(coches(&memoire), ["notion"]);
        // Changer les deux autres ne le change pas.
        cocher(&memoire, "notion", true, true, true).expect("choix");
        assert_eq!(coches(&memoire), ["notion"]);
        // Le décocher ne change pas les deux autres.
        cocher(&memoire, "notion", true, true, false).expect("choix");
        let choix = lire(&memoire).expect("choix");
        assert!(choix.sessions("notion") && choix.agent("notion"));
        assert!(coches(&memoire).is_empty());
    }

    #[test]
    fn REQ046_AC19_un_fichier_de_choix_illisible_est_refuse_et_reste_tel_quel() {
        let memoire = memoire("mcp-illisible");
        let fichier = memoire.chemin(FICHIER);
        let formes: [&[u8]; 10] = [
            b"",
            b"{",
            b"null",
            b"[[], []]",
            br#"{"desactives": []}"#,
            br#"{"agents": []}"#,
            br#"{"desactives": "notion", "agents": []}"#,
            br#"{"desactives": [], "agents": [], "actifs": []}"#,
            br#"{"desactives": [], "agents": [], "discussion": "notion"}"#,
            b"\xff\xfe",
        ];
        for forme in formes {
            fs::write(&fichier, forme).expect("fichier");
            assert_eq!(lire(&memoire).expect_err("lu").to_string(), ILLISIBLE);
            assert_eq!(
                envoyer(&memoire, "notion", false, false),
                Err(ILLISIBLE.to_string())
            );
            assert_eq!(fs::read(&fichier).expect("fichier"), forme);
        }
        // Une lecture en échec : un dossier à la place du fichier.
        fs::remove_file(&fichier).expect("fichier");
        fs::create_dir(&fichier).expect("dossier");
        assert_eq!(lire(&memoire).expect_err("lu").to_string(), ILLISIBLE);
    }

    #[test]
    fn REQ047_AC4_un_mcp_desactive_dans_les_sessions_n_est_pas_donne_aux_agents() {
        let memoire = memoire("mcp-agents");
        let refus = "un MCP désactivé dans les sessions ne peut pas être donné aux agents";
        assert_eq!(
            envoyer(&memoire, "notion", false, true),
            Err(refus.to_string())
        );
        assert!(!memoire.chemin(FICHIER).exists());

        envoyer(&memoire, "notion", true, true).expect("choix");
        assert!(lire(&memoire).expect("choix").agent("notion"));
        envoyer(&memoire, "notion", false, false).expect("choix");
        let choix = lire(&memoire).expect("choix");
        assert!(!choix.sessions("notion") && !choix.agents.contains("notion"));
        // Réactivé, il n'est pas rendu aux agents.
        envoyer(&memoire, "notion", true, false).expect("choix");
        assert!(!lire(&memoire).expect("choix").agent("notion"));

        // Écrit à la main dans les deux listes : les agents ne l'ont pas.
        let deux = r#"{"desactives": ["notion"], "agents": ["notion"]}"#;
        memoire.ecrire(FICHIER, deux, 0o600).expect("fichier");
        assert!(!lire(&memoire).expect("choix").agent("notion"));
    }

    #[test]
    fn REQ046_AC2_des_choix_faits_en_meme_temps_sont_tous_gardes() {
        let memoire = memoire("mcp-ensemble");
        thread::scope(|portee| {
            for n in 0..8 {
                let memoire = &memoire;
                portee.spawn(move || {
                    envoyer(memoire, &format!("mcp{n}"), false, false).expect("choix")
                });
            }
        });
        assert_eq!(lire(&memoire).expect("choix").desactives.len(), 8);
    }
}
