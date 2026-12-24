//! Le budget restant de Claude Code : lu au lancement puis toutes les 5 minutes, gardé en mémoire
//! pour la page.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde::Serialize;
use tokio::time::MissedTickBehavior;

use crate::claude::Claude;

/// Entre deux lectures ; la variable d'environnement, en millisecondes, la remplace dans les tests.
const PERIODE: Duration = Duration::from_secs(300);
const REGLAGE_PERIODE: &str = "KABIRI_PERIODE_BUDGET";
/// Temps laissé à une lecture.
const LIMITE: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Etat {
    /// La première lecture n'est pas finie.
    #[default]
    Lecture,
    Lu,
    Indisponible,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Limite {
    nom: String,
    /// La part qui reste, en pourcentage.
    reste: u8,
}

#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct Vue {
    etat: Etat,
    limites: Vec<Limite>,
}

/// La dernière lecture, partagée entre la boucle et la page.
#[derive(Default)]
pub(crate) struct Budget(Mutex<Vue>);

impl Budget {
    pub(crate) fn vue(&self) -> Vue {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Lit le budget jusqu'à l'arrêt de Kabiri, une lecture à la fois.
    pub(crate) async fn suivre(&self, claude: &Claude) {
        let mut relecture = tokio::time::interval(duree_reglee(REGLAGE_PERIODE, PERIODE));
        // Une lecture peut être longue : pas de rafale de relectures ensuite.
        relecture.set_missed_tick_behavior(MissedTickBehavior::Delay);
        while !claude.arrete() {
            relecture.tick().await;
            let vue = lire(claude, LIMITE).await;
            *self.0.lock().unwrap_or_else(PoisonError::into_inner) = vue;
        }
    }
}

/// La durée `defaut`, que la variable d'environnement, en millisecondes, remplace dans les tests.
pub(crate) fn duree_reglee(variable: &str, defaut: Duration) -> Duration {
    duree(std::env::var(variable).ok().as_deref(), defaut)
}

fn duree(reglage: Option<&str>, defaut: Duration) -> Duration {
    reglage
        .and_then(|millisecondes| millisecondes.parse().ok())
        // Un intervalle nul est refusé par tokio.
        .filter(|&millisecondes| millisecondes > 0)
        .map_or(defaut, Duration::from_millis)
}

/// Une lecture : sans aucune limite, le budget est indisponible.
async fn lire(claude: &Claude, limite: Duration) -> Vue {
    let limites = claude
        .usage(limite)
        .await
        .map(|texte| limites(&texte))
        .unwrap_or_default();
    let etat = if limites.is_empty() {
        Etat::Indisponible
    } else {
        Etat::Lu
    };
    Vue { etat, limites }
}

/// Les limites des lignes `Current <limite>: <n>% used` : la session, la semaine tous modèles,
/// puis celles d'un modèle hors Fable, dans l'ordre donné.
fn limites(texte: &str) -> Vec<Limite> {
    let mut trouvees: Vec<(u8, Limite)> = texte.lines().filter_map(limite).collect();
    // Tri stable : les modèles gardent leur ordre.
    trouvees.sort_by_key(|&(rang, _)| rang);
    trouvees.into_iter().map(|(_, limite)| limite).collect()
}

/// La limite d'une ligne, avec son rang ; rien pour toute autre ligne.
fn limite(ligne: &str) -> Option<(u8, Limite)> {
    let (quoi, suite) = ligne.strip_prefix("Current ")?.split_once(": ")?;
    let (rang, nom) = match quoi {
        "session" => (0, "Session".to_string()),
        "week (all models)" => (1, "Semaine, tous les modèles".to_string()),
        _ => {
            let modele = quoi.strip_prefix("week (")?.strip_suffix(')')?;
            // La limite de Fable n'est pas montrée, avec ou sans version.
            if modele.is_empty() || modele.split_whitespace().next() == Some("Fable") {
                return None;
            }
            (2, format!("Semaine, {modele}"))
        }
    };
    let (utilise, _) = suite.split_once("% used")?;
    let utilise: f64 = utilise.parse().ok().filter(|n: &f64| n.is_finite())?;
    // La conversion est sans perte : la valeur est un entier entre 0 et 100.
    let reste = (100.0 - utilise).floor().clamp(0.0, 100.0) as u8;
    Some((rang, Limite { nom, reste }))
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::sync::Arc;

    use super::*;
    use crate::memoire::Memoire;

    fn lue(nom: &str, reste: u8) -> Limite {
        Limite {
            nom: nom.to_string(),
            reste,
        }
    }

    #[test]
    fn REQ026_AC1_la_part_qui_reste_de_chaque_limite() {
        let texte = "You are currently using your subscription.\n\n\
            Current session: 5% used · 28m of 5h · resets Dec 24, 8pm (Europe/Paris)\n\
            Current week (all models): 20% used · day 3 of 7 · resets Dec 28\n\
            Current week (Opus): 0% used · resets Dec 28\n\n\
            What's contributing to your limits usage?\n  91% of your usage was at >150k context\n  \
            Current session: 99% used\n\
            Top skills: 40% used\n";
        assert_eq!(
            limites(texte),
            [
                lue("Session", 95),
                lue("Semaine, tous les modèles", 80),
                lue("Semaine, Opus", 100),
            ]
        );
    }

    #[test]
    fn REQ026_AC2_noms_en_francais_tout_modele_et_limite_absente() {
        assert_eq!(
            limites("Current week (Opus 5): 10% used"),
            [lue("Semaine, Opus 5", 90)]
        );
        assert_eq!(
            limites("Current session: 10% used\nCurrent week (Sonnet): 1% used"),
            [lue("Session", 90), lue("Semaine, Sonnet", 99)]
        );
        for illisible in [
            "",
            "Current month: 3% used",
            "Current week (): 3% used",
            "Current week (Opus: 3% used",
            "Current session: beaucoup% used",
            "Current session: NaN% used",
            "Current session: 3% left",
            "Current session 3% used",
        ] {
            assert_eq!(limites(illisible), [], "{illisible}");
        }
    }

    #[test]
    fn REQ026_AC8_ordre_et_part_arrondie_a_l_entier_inferieur() {
        let texte = "Current week (Sonnet): 37.5% used\nCurrent week (Opus): 99.9% used\n\
            Current week (all models): 120% used\nCurrent session: -5% used";
        assert_eq!(
            limites(texte),
            [
                lue("Session", 100),
                lue("Semaine, tous les modèles", 0),
                lue("Semaine, Sonnet", 62),
                lue("Semaine, Opus", 0),
            ]
        );
    }

    #[test]
    fn REQ026_AC12_la_limite_de_fable_n_est_jamais_montree() {
        let texte = "Current week (Fable): 1% used\nCurrent week (Fable 5): 2% used\n\
            Current week (Fabled): 3% used\nCurrent week (Opus): 4% used\n\
            Current session: 5% used";
        assert_eq!(
            limites(texte),
            [
                lue("Session", 95),
                lue("Semaine, Fabled", 97),
                lue("Semaine, Opus", 96),
            ]
        );
    }

    /// Un lanceur dont `claude` est ce script bash, dans un dossier à lui sous `.test-data/`.
    fn claude(cas: &str, script: &str) -> (Claude, PathBuf) {
        let dossier = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(".test-data")
            .join(format!("budget-{}-{cas}", std::process::id()));
        let _ = fs::remove_dir_all(&dossier);
        fs::create_dir_all(&dossier).expect("dossier du cas");
        let programme = dossier.join("claude");
        let script = format!("#!/usr/bin/env bash\n{script}\n");
        fs::write(&programme, script).expect("faux claude");
        fs::set_permissions(&programme, fs::Permissions::from_mode(0o755)).expect("droits");
        let memoire = Arc::new(Memoire::ouvrir(&dossier).expect("mémoire"));
        let claude = Claude::new(programme, "kabiri".into(), dossier.clone(), memoire, None);
        (claude, dossier)
    }

    #[tokio::test]
    async fn REQ026_AC5_sans_limite_lisible_le_budget_est_indisponible() {
        const LIMITE_LUE: &str = r#""Current session: 5% used""#;
        let cas = [
            (
                "echec",
                format!("echo '{{\"result\": {LIMITE_LUE}}}'; exit 1"),
            ),
            (
                "erreur",
                format!("echo '{{\"is_error\": true, \"result\": {LIMITE_LUE}}}'"),
            ),
            ("illisible", "echo 'Current session: 5% used'".to_string()),
            (
                "sans-limite",
                r#"echo '{"is_error": false, "result": "clé API"}'"#.to_string(),
            ),
            (
                "fable-seule",
                r#"echo '{"result": "Current week (Fable): 12% used"}'"#.to_string(),
            ),
        ];
        for (nom, script) in cas {
            let (claude, _) = claude(nom, &script);
            let vue = lire(&claude, LIMITE).await;
            assert_eq!(
                (vue.etat, vue.limites),
                (Etat::Indisponible, vec![]),
                "{nom}"
            );
        }
        // Le même lanceur lit bien une réponse valable.
        let (claude, _) = claude("lu", &format!("echo '{{\"result\": {LIMITE_LUE}}}'"));
        let vue = lire(&claude, LIMITE).await;
        assert_eq!(
            (vue.etat, vue.limites),
            (Etat::Lu, vec![lue("Session", 95)])
        );
    }

    #[tokio::test]
    async fn REQ026_AC5_une_lecture_trop_longue_est_arretee_et_indisponible() {
        assert_eq!(LIMITE, Duration::from_secs(60));
        let (claude, dossier) = claude("lente", "echo $$ > \"${0%/*}/pid\"; exec sleep 30");
        let vue = lire(&claude, Duration::from_millis(500)).await;
        assert_eq!((vue.etat, vue.limites), (Etat::Indisponible, vec![]));
        let pid = fs::read_to_string(dossier.join("pid")).expect("lancé");
        let stat = format!("/proc/{}/stat", pid.trim());
        // Un processus mort pas encore recueilli est à l'état Z.
        let vit = || fs::read_to_string(&stat).is_ok_and(|etat| !etat.contains(") Z"));
        // Le signal met un instant à agir.
        tokio::time::timeout(Duration::from_secs(5), async {
            while vit() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("lecture arrêtée");
    }

    #[test]
    fn REQ026_AC3_une_lecture_toutes_les_5_minutes() {
        for reglage in [None, Some(""), Some("0"), Some("-1"), Some("vite")] {
            assert_eq!(
                duree(reglage, PERIODE),
                Duration::from_secs(300),
                "{reglage:?}"
            );
        }
        assert_eq!(duree(Some("200"), PERIODE), Duration::from_millis(200));
    }
}
