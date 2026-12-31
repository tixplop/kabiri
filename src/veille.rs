//! La veille d'une session : les lignes qui s'ajoutent à sa transcription principale, la
//! limite d'usage que l'une d'elles peut dire, et le blocage que leur suite peut montrer.

pub mod blocage;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;

use crate::suivi::{lire_les_lignes, transcriptions};
use crate::tickets::dater;

/// La limite d'usage qui a coupé une session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Limite {
    pub nom: String,
    /// L'heure de retour, si elle est connue et à venir, au format des dates des tickets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fin: Option<String>,
}

impl Limite {
    /// La forme qu'une note de construction ou de prise en charge garde à la place de la cause
    /// (DEC-073).
    pub(crate) fn notee(&self) -> String {
        json!(self).to_string()
    }
}

/// Pourquoi un travail s'est interrompu, tel que la page le lit.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct Interruption {
    pub(crate) cause: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) limite: Option<Limite>,
}

impl Interruption {
    /// Lit la cause d'une note : une limite, ou un texte.
    pub(crate) fn lue(cause: String) -> Self {
        match serde_json::from_str::<Limite>(&cause) {
            Ok(limite) => Self {
                cause: limite.nom.clone(),
                limite: Some(limite),
            },
            Err(_) => Self {
                cause,
                limite: None,
            },
        }
    }
}

/// La limite que dit cette ligne de transcription, lue `maintenant`. Seuls ses champs d'erreur
/// comptent, et ceux de la conversation principale.
pub fn limite_de(ligne: &[u8], maintenant: OffsetDateTime) -> Option<Limite> {
    let ligne: Value = serde_json::from_slice(ligne).ok()?;
    // `error: "rate_limit"` seul peut être un ralentissement passager.
    if ligne["isSidechain"] == true
        || ligne["isApiErrorMessage"] != true
        || ligne["apiError"] != "usage_limit_reached"
    {
        return None;
    }
    let quota = &ligne["quotaLimits"];
    let nom = match quota["rateLimitType"].as_str() {
        Some("five_hour") => "Limite de 5 h atteinte",
        Some("seven_day") => "Limite de la semaine atteinte",
        _ => "Limite d'usage atteinte",
    };
    let fin = (quota["resetsAt"].as_i64())
        .and_then(|secondes| OffsetDateTime::from_unix_timestamp(secondes).ok())
        .filter(|&fin| fin > maintenant);
    Some(Limite {
        nom: nom.to_string(),
        fin: fin.map(dater),
    })
}

/// La suite de la transcription principale d'une session.
pub struct Suite {
    /// Le dossier de travail de la session, d'où part un dossier de Claude Code relatif.
    racine: PathBuf,
    claude: String,
    session: String,
    /// La transcription, une fois trouvée.
    fichier: Option<PathBuf>,
    position: u64,
}

impl Suite {
    /// Une transcription déjà là se lit depuis sa fin : une session relancée garde la sienne.
    pub fn nouvelle(racine: &Path, claude: &str, session: &str) -> Self {
        let mut suite = Self {
            racine: racine.to_path_buf(),
            claude: claude.to_string(),
            session: session.to_string(),
            fichier: None,
            position: 0,
        };
        suite.fichier = suite.trouver();
        let taille = suite.fichier.as_ref().and_then(|f| fs::metadata(f).ok());
        suite.position = taille.map_or(0, |taille| taille.len());
        suite
    }

    fn trouver(&self) -> Option<PathBuf> {
        let base = transcriptions(&self.racine, &self.claude, &self.session);
        let base = base.into_iter().next()?;
        Some(self.racine.join(format!("{base}.jsonl")))
    }

    /// Passe à `lire` les lignes complètes ajoutées depuis le dernier passage.
    pub fn nouvelles(&mut self, lire: impl FnMut(&[u8])) -> io::Result<()> {
        if self.fichier.is_none() {
            self.fichier = self.trouver();
        }
        if let Some(fichier) = &self.fichier {
            self.position = lire_les_lignes(fichier, self.position, lire)?.end;
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::io::Write;

    use serde_json::json;

    use super::*;
    use crate::dossier_de_test;

    const RETOUR: i64 = 1_798_657_200;

    /// Les champs utiles d'une vraie ligne (DEC-073).
    fn vraie() -> Value {
        json!({"isSidechain": false, "type": "assistant", "apiError": "usage_limit_reached",
            "quotaLimits": {"status": "rejected", "resetsAt": RETOUR, "rateLimitType": "five_hour"},
            "error": "rate_limit", "isApiErrorMessage": true})
    }

    fn avec(champ: &str, valeur: Value) -> Value {
        let mut ligne = vraie();
        ligne[champ] = valeur;
        ligne
    }

    fn lue(ligne: &Value, maintenant: i64) -> Option<Limite> {
        let maintenant = OffsetDateTime::from_unix_timestamp(maintenant).expect("heure");
        limite_de(ligne.to_string().as_bytes(), maintenant)
    }

    #[test]
    fn REQ014_AC20_seuls_les_champs_d_erreur_de_la_conversation_principale_comptent() {
        let avant = RETOUR - 60;
        let limite = lue(&vraie(), avant).expect("la vraie ligne");
        assert_eq!(limite.nom, "Limite de 5 h atteinte");

        let citee = json!({"type": "assistant", "isSidechain": false,
            "message": {"content": [{"type": "text", "text": vraie().to_string()}]}});
        for (cas, ligne) in [
            ("texte qui cite le message", citee),
            ("sous-agent", avec("isSidechain", json!(true))),
            (
                "sans message d'erreur",
                avec("isApiErrorMessage", Value::Null),
            ),
            (
                "message d'erreur faux",
                avec("isApiErrorMessage", json!(false)),
            ),
            ("autre erreur", avec("apiError", json!("overloaded"))),
            ("rate_limit seul", avec("apiError", Value::Null)),
            ("format inconnu", json!(["usage_limit_reached"])),
        ] {
            assert_eq!(lue(&ligne, avant), None, "{cas}");
        }
        let maintenant = OffsetDateTime::now_utc();
        let coupee = vraie().to_string();
        let coupee = &coupee.as_bytes()[..coupee.len() - 1];
        assert_eq!(limite_de(coupee, maintenant), None);
        assert_eq!(limite_de(b"usage_limit_reached", maintenant), None);
    }

    #[test]
    fn REQ014_la_limite_a_son_nom_et_son_heure_seulement_a_venir() {
        let quota = |quota: Value| avec("quotaLimits", quota);
        for (genre, nom) in [
            (json!("five_hour"), "Limite de 5 h atteinte"),
            (json!("seven_day"), "Limite de la semaine atteinte"),
            (json!("autre"), "Limite d'usage atteinte"),
            (Value::Null, "Limite d'usage atteinte"),
        ] {
            let ligne = quota(json!({"resetsAt": RETOUR, "rateLimitType": genre}));
            assert_eq!(lue(&ligne, RETOUR - 1).expect(nom).nom, nom);
        }

        let limite = lue(&vraie(), RETOUR - 1).expect("limite");
        assert_eq!(limite.fin.as_deref(), Some("2026-12-30T19:00:00Z"));
        assert_eq!(
            serde_json::to_value(&limite).expect("JSON"),
            json!({"nom": "Limite de 5 h atteinte", "fin": "2026-12-30T19:00:00Z"})
        );
        for (cas, ligne, maintenant) in [
            ("passée", vraie(), RETOUR),
            ("absente", quota(json!({})), 0),
            ("sans quota", quota(Value::Null), 0),
            ("illisible", quota(json!({"resetsAt": "20:00"})), 0),
            ("hors bornes", quota(json!({"resetsAt": i64::MAX})), 0),
        ] {
            let limite = lue(&ligne, maintenant).expect(cas);
            assert_eq!(limite.fin, None, "{cas}");
            let json = serde_json::to_value(&limite).expect("JSON");
            assert_eq!(json.get("fin"), None, "{cas}");
        }
    }

    #[test]
    fn REQ014_AC20_seules_les_lignes_finies_ecrites_apres_le_depart_sont_rendues() {
        let racine = dossier_de_test("veille-suite");
        let dossier = racine.join("claude/projects/-p");
        fs::create_dir_all(&dossier).expect("dossier");
        let ajouter = |session: &str, texte: &str| {
            let fichier = dossier.join(format!("{session}.jsonl"));
            let ouvert = fs::File::options().create(true).append(true).open(fichier);
            ouvert
                .expect("transcription")
                .write_all(texte.as_bytes())
                .expect("écriture");
        };
        let nouvelles = |suite: &mut Suite| {
            let mut lignes = Vec::new();
            suite
                .nouvelles(|ligne| lignes.push(String::from_utf8_lossy(ligne).into_owned()))
                .expect("lecture");
            lignes
        };
        // Déjà là au départ : depuis sa fin.
        ajouter("relancee", "ancienne limite\n");
        let mut relancee = Suite::nouvelle(&racine, "claude", "relancee");
        // Pas encore là : depuis son début, une fois apparue.
        let mut neuve = Suite::nouvelle(&racine, "claude", "neuve");
        assert_eq!(nouvelles(&mut neuve), Vec::<String>::new());
        assert_eq!(nouvelles(&mut relancee), Vec::<String>::new());

        ajouter("neuve", "une\ndeux, pas fi");
        ajouter("relancee", "après\n");
        assert_eq!(nouvelles(&mut neuve), ["une"]);
        assert_eq!(nouvelles(&mut relancee), ["après"]);
        ajouter("neuve", "nie\n");
        assert_eq!(nouvelles(&mut neuve), ["deux, pas finie"]);
        assert_eq!(nouvelles(&mut neuve), Vec::<String>::new());
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ014_AC29_une_note_rend_la_limite_avec_ou_sans_heure_et_tout_autre_texte_tel_quel() {
        for fin in [Some("2100-01-01T00:00:00Z".to_string()), None] {
            let limite = Limite {
                nom: "Limite de 5 h atteinte".to_string(),
                fin,
            };
            let lue = Interruption::lue(limite.notee());
            assert_eq!(lue.cause, "Limite de 5 h atteinte");
            assert_eq!(lue.limite, Some(limite));
        }
        // Une ancienne note, et une session en cours.
        for texte in ["La session s'est coupée : limite.", ""] {
            let lue = Interruption::lue(texte.to_string());
            assert_eq!((lue.cause.as_str(), lue.limite), (texte, None));
        }
    }
}
