//! Reconnaître une session bloquée (REQ-104, DEC-074). La décision est pure : ni fichier, ni
//! processus, ni horloge lue ici.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use serde_json::Value;
use time::OffsetDateTime;

use super::limite_de;
use crate::budget::duree_reglee;

const REGLAGE_MINUTE: &str = "KABIRI_MINUTE_DE_VEILLE";
const LONGUEUR_DE_L_ERREUR: usize = 200;

/// Les délais et le nombre d'appels identiques qui font un blocage.
#[derive(Debug, Clone, Copy)]
pub struct Seuils {
    /// La durée d'une « minute » des délais qui suivent, que les tests raccourcissent.
    pub minute: Duration,
    pub erreur: u32,
    pub tour_fini: u32,
    pub silence: u32,
    pub silence_sous_agent: u32,
    /// Avant de dire la surveillance impossible.
    pub surveillance: u32,
    pub appels: u32,
    /// L'écart de l'horloge réelle entre deux passages qui dit une mise en veille.
    pub trou: Duration,
}

impl Seuils {
    pub fn comptes_en(minute: Duration) -> Self {
        Self {
            minute,
            erreur: 1,
            tour_fini: 1,
            silence: 15,
            silence_sous_agent: 25,
            surveillance: 1,
            appels: 6,
            trou: Duration::from_secs(30),
        }
    }

    /// Ceux de Kabiri, à la minute réglée.
    pub fn regles() -> Self {
        Self::comptes_en(duree_reglee(REGLAGE_MINUTE, Duration::from_secs(60)))
    }
}

/// Ce qu'un passage de la veille a vu, hors des lignes de la transcription principale.
#[derive(Debug, Clone, Copy)]
pub struct Constat {
    /// La transcription principale est trouvée.
    pub trouvee: bool,
    /// Du nouveau chez les sous-agents depuis le passage précédent.
    pub sous_agents_ont_ecrit: bool,
    pub sous_agent_ouvert: bool,
    /// Une commande de tests de la session est en cours.
    pub commande: bool,
    /// Une question ou une autorisation de la session attend l'humain.
    pub question: bool,
    /// L'horloge monotone, pour les durées.
    pub horloge: Instant,
    /// L'horloge réelle, pour voir une mise en veille.
    pub heure: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Blocage {
    /// La première ligne de l'erreur, raccourcie ; vide sans texte.
    Erreur(String),
    TourFini,
    /// Le délai appliqué, en minutes.
    Silence(u32),
    /// Le nombre d'appels identiques qui fait la boucle, même si la suite est plus longue.
    Boucle(u32),
}

impl Blocage {
    /// La cause telle qu'elle s'affiche, sans majuscule ni point.
    pub fn cause(&self) -> String {
        match self {
            Self::Erreur(texte) if texte.is_empty() => "erreur de Claude".to_string(),
            Self::Erreur(texte) => format!("erreur de Claude ({texte})"),
            Self::TourFini => "Claude s'est arrêté avant la fin".to_string(),
            Self::Silence(minutes) => format!("aucune activité depuis {minutes} min"),
            Self::Boucle(appels) => format!("même action répétée {appels} fois de suite"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Impossible {
    Introuvable,
    FormatInconnu,
}

impl Impossible {
    /// Ce que Kabiri en dit.
    pub fn message(self) -> String {
        let raison = match self {
            Self::Introuvable => "son journal est introuvable",
            Self::FormatInconnu => "le format de son journal est inconnu",
        };
        format!("Kabiri ne peut pas surveiller cette session : {raison}.")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    Blocage(Blocage),
    /// La surveillance est impossible : dit une seule fois.
    Impossible(Impossible),
}

/// Ce que dit le dernier message de la conversation principale.
enum Message {
    Autre,
    Erreur(String),
    TourFini,
}

/// Ce que la veille retient d'une session, depuis son lancement.
pub struct Etat {
    seuils: Seuils,
    depart: Instant,
    /// Le moment d'où se comptent les délais d'un blocage.
    dernier: Instant,
    heure: OffsetDateTime,
    /// Des lignes reçues depuis le dernier passage.
    du_nouveau: bool,
    recue: bool,
    reconnue: bool,
    message: Message,
    /// Les appels reçus depuis le dernier passage, chacun avec son nom et son entrée.
    appels: Vec<(Value, Value)>,
    vus: HashSet<String>,
    dernier_appel: Option<(Value, Value)>,
    repetitions: u32,
    sous_agent_ouvert: bool,
    commande: bool,
    question: bool,
    impossible_dite: bool,
}

impl Etat {
    pub fn nouveau(seuils: Seuils, horloge: Instant, heure: OffsetDateTime) -> Self {
        Self {
            seuils,
            depart: horloge,
            dernier: horloge,
            heure,
            du_nouveau: false,
            recue: false,
            reconnue: false,
            message: Message::Autre,
            appels: Vec::new(),
            vus: HashSet::new(),
            dernier_appel: None,
            repetitions: 0,
            sous_agent_ouvert: false,
            commande: false,
            question: false,
            impossible_dite: false,
        }
    }

    /// Une nouvelle ligne de la transcription principale.
    pub fn ligne(&mut self, octets: &[u8]) {
        self.du_nouveau = true;
        self.recue = true;
        let Ok(ligne) = serde_json::from_slice::<Value>(octets) else {
            return;
        };
        let assistant = match ligne["type"].as_str() {
            Some("assistant") => true,
            Some("user") => false,
            _ => return,
        };
        self.reconnue = true;
        if ligne["isSidechain"] == true {
            return;
        }
        let contenu = &ligne["message"]["content"];
        // L'heure ne sert qu'au retour d'une limite, qui ne compte pas ici.
        self.message = if ligne["isApiErrorMessage"] == true
            && limite_de(octets, OffsetDateTime::UNIX_EPOCH).is_none()
        {
            Message::Erreur(premiere_ligne(contenu))
        } else if assistant && ligne["message"]["stop_reason"] == "end_turn" {
            Message::TourFini
        } else {
            Message::Autre
        };
        for bloc in contenu.as_array().into_iter().flatten() {
            if bloc["type"] == "tool_use"
                && let Some(id) = bloc["id"].as_str()
                && self.vus.insert(id.to_string())
            {
                self.appels
                    .push((bloc["name"].clone(), bloc["input"].clone()));
            }
        }
    }

    /// Un passage de la veille, après les lignes qu'il a lues.
    pub fn passage(&mut self, constat: &Constat) -> Option<Signal> {
        let maintenant = constat.horloge;
        if constat.heure - self.heure > self.seuils.trou {
            self.depart = maintenant;
            self.dernier = maintenant;
        }
        self.heure = constat.heure;

        let occupe = constat.commande || constat.sous_agent_ouvert;
        for appel in std::mem::take(&mut self.appels) {
            if occupe {
                continue;
            }
            if self.dernier_appel.as_ref() == Some(&appel) {
                self.repetitions += 1;
            } else {
                self.dernier_appel = Some(appel);
                self.repetitions = 1;
            }
        }

        // Les délais partent de la dernière nouveauté, ou de la fin de ce qui travaillait ou
        // attendait au passage précédent.
        let du_nouveau = std::mem::take(&mut self.du_nouveau) || constat.sous_agents_ont_ecrit;
        let sous_agent_fini = self.sous_agent_ouvert && !constat.sous_agent_ouvert;
        let retenue = self.commande || constat.commande || self.question || constat.question;
        if du_nouveau || sous_agent_fini || retenue {
            self.dernier = maintenant;
        }
        self.sous_agent_ouvert = constat.sous_agent_ouvert;
        self.commande = constat.commande;
        self.question = constat.question;

        let impossible = if !constat.trouvee {
            self.dernier = maintenant;
            Some(Impossible::Introuvable)
        } else {
            (self.recue && !self.reconnue).then_some(Impossible::FormatInconnu)
        };
        if let Some(impossible) = impossible {
            let attente = self.seuils.minute * self.seuils.surveillance;
            let a_dire = !self.impossible_dite && maintenant - self.depart >= attente;
            self.impossible_dite |= a_dire;
            return a_dire.then_some(Signal::Impossible(impossible));
        }
        self.blocage(constat).map(Signal::Blocage)
    }

    fn blocage(&self, constat: &Constat) -> Option<Blocage> {
        if constat.question {
            return None;
        }
        if self.repetitions >= self.seuils.appels {
            return Some(Blocage::Boucle(self.seuils.appels));
        }
        if constat.commande {
            return None;
        }
        let immobile = constat.horloge - self.dernier;
        let passe = |minutes: u32| immobile >= self.seuils.minute * minutes;
        if !constat.sous_agent_ouvert {
            match &self.message {
                Message::Erreur(texte) if passe(self.seuils.erreur) => {
                    return Some(Blocage::Erreur(texte.clone()));
                }
                Message::TourFini if passe(self.seuils.tour_fini) => {
                    return Some(Blocage::TourFini);
                }
                _ => {}
            }
        }
        let silence = if constat.sous_agent_ouvert {
            self.seuils.silence_sous_agent
        } else {
            self.seuils.silence
        };
        passe(silence).then_some(Blocage::Silence(silence))
    }
}

/// La première ligne d'un texte d'erreur, coupée à 200 caractères ; vide sans texte.
fn premiere_ligne(contenu: &Value) -> String {
    let texte = contenu.as_str().or_else(|| {
        let mut blocs = contenu.as_array()?.iter();
        blocs.find_map(|bloc| bloc["text"].as_str())
    });
    let ligne = texte.unwrap_or_default().trim().lines().next();
    let ligne = ligne.unwrap_or_default().trim_end();
    match ligne.char_indices().nth(LONGUEUR_DE_L_ERREUR) {
        Some((fin, _)) => format!("{}…", &ligne[..fin]),
        None => ligne.to_string(),
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use serde_json::json;

    use super::*;

    const MINUTE: u64 = 60;
    const HEURES: u64 = 3 * 3600;

    /// Une session veillée à un passage par seconde.
    struct Banc {
        etat: Etat,
        constat: Constat,
        appels: u32,
    }

    impl Banc {
        fn avec(seuils: Seuils) -> Self {
            let (horloge, heure) = (Instant::now(), OffsetDateTime::UNIX_EPOCH);
            Self {
                etat: Etat::nouveau(seuils, horloge, heure),
                constat: Constat {
                    trouvee: true,
                    sous_agents_ont_ecrit: false,
                    sous_agent_ouvert: false,
                    commande: false,
                    question: false,
                    horloge,
                    heure,
                },
                appels: 0,
            }
        }

        fn nouveau() -> Self {
            Self::avec(Seuils::comptes_en(Duration::from_secs(MINUTE)))
        }

        fn ligne(&mut self, ligne: Value) {
            self.etat.ligne(ligne.to_string().as_bytes());
        }

        fn passer(&mut self, pas: Duration) -> Option<Signal> {
            self.constat.horloge += pas;
            self.constat.heure += pas;
            let signal = self.etat.passage(&self.constat);
            self.constat.sous_agents_ont_ecrit = false;
            signal
        }

        /// Le premier signal des `secondes` qui viennent.
        fn attendre(&mut self, secondes: u64) -> Option<Signal> {
            (0..secondes).find_map(|_| self.passer(Duration::from_secs(1)))
        }

        /// La cause du blocage qui vient à la `secondes`-ième seconde, et pas avant.
        fn bloque_a(&mut self, secondes: u64) -> String {
            assert_eq!(self.attendre(secondes - 1), None, "trop tôt");
            match self.attendre(1) {
                Some(Signal::Blocage(blocage)) => blocage.cause(),
                autre => panic!("blocage attendu à {secondes} s, vu {autre:?}"),
            }
        }

        /// Un appel d'outil neuf, lu au passage qui suit.
        fn appeler(&mut self, nom: &str, entree: Value) -> Option<Signal> {
            self.appels += 1;
            let id = format!("toolu_{}", self.appels);
            self.ligne(appel(&id, nom, entree));
            self.attendre(1)
        }

        /// Des appels identiques, dont aucun ne bloque.
        fn repeter(&mut self, fois: u32) {
            for n in 1..=fois {
                assert_eq!(self.appeler("Bash", ls()), None, "appel {n}");
            }
        }
    }

    const BOUCLE: &str = "même action répétée 6 fois de suite";
    const TOUR_FINI: &str = "Claude s'est arrêté avant la fin";
    const SILENCE: &str = "aucune activité depuis 15 min";

    fn ls() -> Value {
        json!({"command": "ls", "timeout": 1000})
    }

    fn assistant(stop_reason: Value, contenu: Value) -> Value {
        json!({"type": "assistant", "isSidechain": false,
            "message": {"stop_reason": stop_reason, "content": contenu}})
    }

    fn fin_de_tour() -> Value {
        assistant(
            json!("end_turn"),
            json!([{"type": "text", "text": "Fini."}]),
        )
    }

    fn appel(id: &str, nom: &str, entree: Value) -> Value {
        let bloc = json!([{"type": "tool_use", "id": id, "name": nom, "input": entree}]);
        assistant(json!("tool_use"), bloc)
    }

    fn resultat() -> Value {
        json!({"type": "user", "isSidechain": false,
            "message": {"content": [{"type": "tool_result", "content": "ok"}]}})
    }

    fn erreur(contenu: Value) -> Value {
        let mut ligne = assistant(json!("stop_sequence"), contenu);
        ligne["isApiErrorMessage"] = json!(true);
        ligne
    }

    fn surchargee() -> Value {
        erreur(json!([{"type": "text", "text": "API Error: 529 Overloaded"}]))
    }

    const ERREUR: &str = "erreur de Claude (API Error: 529 Overloaded)";

    fn de_sous_agent(mut ligne: Value) -> Value {
        ligne["isSidechain"] = json!(true);
        ligne
    }

    #[test]
    fn REQ104_AC2_une_erreur_d_api_sans_suite_bloque_en_une_minute() {
        let mut banc = Banc::nouveau();
        banc.ligne(surchargee());
        assert_eq!(banc.bloque_a(MINUTE + 1), ERREUR);

        for (cas, suite) in [("résultat", resultat()), ("message", fin_de_tour())] {
            let mut banc = Banc::nouveau();
            banc.ligne(surchargee());
            banc.ligne(suite);
            let attendu = if cas == "message" { TOUR_FINI } else { SILENCE };
            let delai = if cas == "message" { 1 } else { 15 };
            assert_eq!(banc.bloque_a(delai * MINUTE + 1), attendu, "{cas}");
        }

        let mut limite = surchargee();
        limite["apiError"] = json!("usage_limit_reached");
        for (cas, ligne) in [
            ("limite d'usage", limite),
            ("erreur d'un sous-agent", de_sous_agent(surchargee())),
        ] {
            let mut banc = Banc::nouveau();
            banc.ligne(ligne);
            assert_eq!(banc.bloque_a(15 * MINUTE + 1), SILENCE, "{cas}");
        }

        let mut banc = Banc::nouveau();
        banc.constat.commande = true;
        banc.ligne(surchargee());
        assert_eq!(banc.attendre(HEURES), None, "commande en cours");
        banc.constat.commande = false;
        assert_eq!(banc.bloque_a(MINUTE + 1), ERREUR);

        let mut banc = Banc::nouveau();
        banc.constat.sous_agent_ouvert = true;
        banc.ligne(surchargee());
        assert_eq!(banc.attendre(2 * MINUTE), None, "sous-agent au travail");
        banc.constat.sous_agent_ouvert = false;
        assert_eq!(banc.bloque_a(MINUTE + 1), ERREUR);
    }

    #[test]
    fn REQ104_AC3_un_tour_fini_sans_rien_qui_travaille_bloque_en_une_minute() {
        let mut banc = Banc::nouveau();
        banc.ligne(fin_de_tour());
        assert_eq!(banc.bloque_a(MINUTE + 1), TOUR_FINI);

        // La réflexion porte `end_turn` avant le texte : le délai repart à chaque ligne.
        let mut banc = Banc::nouveau();
        banc.ligne(assistant(
            json!("end_turn"),
            json!([{"type": "thinking", "thinking": "…"}]),
        ));
        assert_eq!(banc.attendre(55), None);
        banc.ligne(fin_de_tour());
        assert_eq!(banc.bloque_a(MINUTE + 1), TOUR_FINI);

        let mut sans = fin_de_tour();
        sans["message"]
            .as_object_mut()
            .expect("message")
            .remove("stop_reason");
        for (cas, lignes) in [
            ("sans stop_reason", vec![sans]),
            ("stop_reason nul", vec![assistant(Value::Null, json!([]))]),
            ("appel d'outil", vec![appel("a", "Bash", ls())]),
            ("tour repris", vec![fin_de_tour(), resultat()]),
            ("tour d'un sous-agent", vec![de_sous_agent(fin_de_tour())]),
        ] {
            let mut banc = Banc::nouveau();
            lignes.into_iter().for_each(|ligne| banc.ligne(ligne));
            assert_eq!(banc.bloque_a(15 * MINUTE + 1), SILENCE, "{cas}");
        }

        // Une ligne qui n'est pas un message ne reprend pas le tour.
        let mut banc = Banc::nouveau();
        banc.ligne(fin_de_tour());
        banc.ligne(json!({"type": "system"}));
        assert_eq!(banc.bloque_a(MINUTE + 1), TOUR_FINI);

        for commande in [true, false] {
            let mut banc = Banc::nouveau();
            banc.constat.commande = commande;
            banc.constat.sous_agent_ouvert = !commande;
            banc.ligne(fin_de_tour());
            assert_eq!(banc.attendre(20 * MINUTE), None, "commande : {commande}");
            banc.constat.commande = false;
            banc.constat.sous_agent_ouvert = false;
            assert_eq!(banc.bloque_a(MINUTE + 1), TOUR_FINI);
        }
    }

    #[test]
    fn REQ104_AC4_le_silence_bloque_en_15_minutes_ou_25_avec_un_sous_agent() {
        assert_eq!(Banc::nouveau().bloque_a(15 * MINUTE), SILENCE);

        let mut banc = Banc::nouveau();
        banc.constat.sous_agent_ouvert = true;
        assert_eq!(banc.bloque_a(25 * MINUTE), "aucune activité depuis 25 min");

        // Toute nouveauté, de la transcription principale ou d'un sous-agent, fait repartir.
        for sous_agent in [false, true] {
            let mut banc = Banc::nouveau();
            banc.constat.sous_agent_ouvert = sous_agent;
            let delai = if sous_agent { 25 } else { 15 };
            assert_eq!(banc.attendre(10 * MINUTE), None);
            if sous_agent {
                banc.constat.sous_agents_ont_ecrit = true;
            } else {
                banc.ligne(json!({"type": "system"}));
                banc.ligne(resultat());
            }
            let cause = banc.bloque_a(delai * MINUTE + 1);
            assert_eq!(cause, format!("aucune activité depuis {delai} min"));
        }

        let mut banc = Banc::nouveau();
        banc.constat.commande = true;
        assert_eq!(banc.attendre(HEURES), None, "commande en cours");
        banc.constat.commande = false;
        assert_eq!(banc.bloque_a(15 * MINUTE + 1), SILENCE);

        // Le sous-agent fini, le délai de 15 minutes part de sa fin.
        let mut banc = Banc::nouveau();
        banc.constat.sous_agent_ouvert = true;
        assert_eq!(banc.attendre(20 * MINUTE), None);
        banc.constat.sous_agent_ouvert = false;
        assert_eq!(banc.bloque_a(15 * MINUTE + 1), SILENCE);
    }

    #[test]
    fn REQ104_AC5_six_appels_identiques_de_suite_bloquent() {
        let sixieme = |banc: &mut Banc| match banc.appeler("Bash", ls()) {
            Some(Signal::Blocage(blocage)) => blocage.cause(),
            autre => panic!("blocage attendu, vu {autre:?}"),
        };
        let mut banc = Banc::nouveau();
        banc.repeter(5);
        assert_eq!(sixieme(&mut banc), BOUCLE);

        // Un résultat ou un texte entre deux appels ne casse pas la suite.
        let mut banc = Banc::nouveau();
        for _ in 0..5 {
            banc.repeter(1);
            banc.ligne(resultat());
            banc.ligne(assistant(
                Value::Null,
                json!([{"type": "text", "text": "x"}]),
            ));
        }
        assert_eq!(sixieme(&mut banc), BOUCLE);

        // La même ligne relue, ou l'appel d'un sous-agent, ne compte pas.
        let mut banc = Banc::nouveau();
        for _ in 0..6 {
            banc.ligne(appel("meme", "Bash", ls()));
            banc.ligne(de_sous_agent(appel("autre", "Bash", ls())));
            assert_eq!(banc.attendre(1), None);
        }
        banc.repeter(4);
        assert_eq!(sixieme(&mut banc), BOUCLE);

        for (cas, nom, entree) in [
            ("autre nom", "Read", ls()),
            (
                "autre entrée",
                "Bash",
                json!({"command": "ls", "timeout": 2}),
            ),
        ] {
            let mut banc = Banc::nouveau();
            banc.repeter(5);
            assert_eq!(banc.appeler(nom, entree), None, "{cas}");
            banc.repeter(5);
            assert_eq!(sixieme(&mut banc), BOUCLE, "{cas}");
        }

        // Pendant qu'un autre travaille : ni compté, ni cassé.
        for commande in [true, false] {
            let mut banc = Banc::nouveau();
            banc.repeter(5);
            banc.constat.commande = commande;
            banc.constat.sous_agent_ouvert = !commande;
            banc.repeter(3);
            assert_eq!(banc.appeler("Read", ls()), None);
            banc.constat.commande = false;
            banc.constat.sous_agent_ouvert = false;
            assert_eq!(sixieme(&mut banc), BOUCLE, "commande : {commande}");
        }
    }

    #[test]
    fn REQ104_AC6_rien_n_est_dit_pendant_qu_une_question_attend() {
        let cas = [
            (vec![surchargee()], MINUTE, ERREUR),
            (vec![fin_de_tour()], MINUTE, TOUR_FINI),
            (vec![resultat()], 15 * MINUTE, SILENCE),
        ];
        for (lignes, delai, attendu) in cas {
            let mut banc = Banc::nouveau();
            lignes.into_iter().for_each(|ligne| banc.ligne(ligne));
            assert_eq!(banc.attendre(delai - 5), None);
            banc.constat.question = true;
            assert_eq!(banc.attendre(HEURES), None, "{attendu}");
            banc.constat.question = false;
            assert_eq!(banc.bloque_a(delai + 1), attendu);
        }

        let mut banc = Banc::nouveau();
        banc.constat.question = true;
        banc.repeter(7);
        banc.constat.question = false;
        assert_eq!(banc.bloque_a(1), BOUCLE);
    }

    #[test]
    fn REQ104_AC7_au_reveil_tous_les_delais_repartent_de_zero() {
        // Poste en veille : seule l'horloge réelle avance. Kabiri suspendu : les deux.
        for monotone in [false, true] {
            let mut banc = Banc::nouveau();
            banc.ligne(fin_de_tour());
            assert_eq!(banc.attendre(MINUTE - 5), None);
            let sommeil = Duration::from_secs(HEURES);
            banc.constat.heure += sommeil;
            if monotone {
                banc.constat.horloge += sommeil;
            }
            assert_eq!(
                banc.bloque_a(MINUTE + 1),
                TOUR_FINI,
                "monotone : {monotone}"
            );
        }

        // Un passage en retard de 30 s au plus n'est pas une veille.
        let mut banc = Banc::nouveau();
        banc.ligne(fin_de_tour());
        assert_eq!(banc.attendre(40), None);
        assert_eq!(
            banc.passer(Duration::from_secs(30)),
            Some(Signal::Blocage(Blocage::TourFini))
        );

        // La surveillance impossible attend elle aussi.
        let mut banc = Banc::nouveau();
        banc.constat.trouvee = false;
        assert_eq!(banc.attendre(MINUTE - 5), None);
        banc.constat.heure += Duration::from_secs(HEURES);
        assert_eq!(banc.attendre(MINUTE), None);
        assert_eq!(
            banc.attendre(1),
            Some(Signal::Impossible(Impossible::Introuvable))
        );
    }

    #[test]
    fn REQ104_AC10_une_session_relancee_ne_garde_rien_de_la_precedente() {
        let mut avant = Banc::nouveau();
        avant.repeter(5);
        avant.ligne(surchargee());
        assert_eq!(avant.bloque_a(MINUTE + 1), ERREUR);

        // La veille de la relance ne reçoit que les lignes écrites depuis son départ.
        let mut apres = Banc::nouveau();
        apres.ligne(json!({"type": "user", "message": {"content": "Reprends."}}));
        apres.repeter(5);
        assert_eq!(apres.attendre(2 * MINUTE), None);
    }

    #[test]
    fn REQ104_AC17_une_surveillance_impossible_est_dite_une_fois_puis_reprend() {
        let dite = |banc: &mut Banc, attendu| {
            assert_eq!(banc.attendre(MINUTE - 1), None, "trop tôt");
            assert_eq!(banc.attendre(1), Some(Signal::Impossible(attendu)));
            assert_eq!(banc.attendre(HEURES), None, "une fois, et aucun blocage");
        };
        let mut banc = Banc::nouveau();
        banc.constat.trouvee = false;
        dite(&mut banc, Impossible::Introuvable);
        banc.constat.trouvee = true;
        assert_eq!(banc.bloque_a(15 * MINUTE), SILENCE);

        let mut banc = Banc::nouveau();
        banc.etat.ligne(b"pas du JSON");
        banc.ligne(json!({"type": "inconnu"}));
        dite(&mut banc, Impossible::FormatInconnu);
        banc.ligne(fin_de_tour());
        assert_eq!(banc.bloque_a(MINUTE + 1), TOUR_FINI);
    }

    #[test]
    fn REQ104_AC19_les_seuils_reunis_se_changent() {
        let seuils = Seuils::regles();
        assert_eq!(seuils.minute, Duration::from_secs(MINUTE));
        let minutes = (seuils.erreur, seuils.tour_fini, seuils.silence);
        assert_eq!(minutes, (1, 1, 15));
        assert_eq!((seuils.silence_sous_agent, seuils.appels), (25, 6));
        assert_eq!(seuils.trou, Duration::from_secs(30));

        let mut banc = Banc::avec(Seuils::comptes_en(Duration::from_secs(2)));
        assert_eq!(banc.bloque_a(30), SILENCE);

        let mut banc = Banc::avec(Seuils {
            appels: 2,
            ..seuils
        });
        banc.repeter(1);
        let attendu = Some(Signal::Blocage(Blocage::Boucle(2)));
        assert_eq!(banc.appeler("Bash", ls()), attendu);
    }

    #[test]
    fn REQ104_AC20_la_cause_d_une_erreur_en_donne_la_premiere_ligne_raccourcie() {
        let cause = |contenu: Value| {
            let mut banc = Banc::nouveau();
            banc.ligne(erreur(contenu));
            banc.bloque_a(MINUTE + 1)
        };
        let texte = |texte: &str| json!([{"type": "text", "text": texte}]);
        let exacte = "é".repeat(200);
        for (contenu, attendu) in [
            (
                texte("\n API Error: 500 \ndétail"),
                "API Error: 500".to_string(),
            ),
            (json!("Connection error."), "Connection error.".to_string()),
            (texte(&exacte), exacte.clone()),
            (texte(&format!("{exacte}é")), format!("{exacte}…")),
        ] {
            assert_eq!(cause(contenu), format!("erreur de Claude ({attendu})"));
        }
        for contenu in [texte(" \n "), json!([]), Value::Null] {
            assert_eq!(cause(contenu), "erreur de Claude");
        }
        for (blocage, attendu) in [
            (Blocage::Silence(25), "aucune activité depuis 25 min"),
            (Blocage::TourFini, TOUR_FINI),
            (Blocage::Boucle(6), BOUCLE),
        ] {
            assert_eq!(blocage.cause(), attendu);
        }
    }
}
