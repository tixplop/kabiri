//! Arguments de la commande `kabiri`.

use std::ffi::OsString;

const USAGE: &str = "Usage : kabiri [--port <port>] [--mode <mode>] | kabiri --mot-de-passe | kabiri --update | kabiri --version";
/// Modes d'autorisation des sessions Claude Code.
const MODES: [&str; 3] = [MODE_PAR_DEFAUT, "acceptEdits", "manual"];
pub(crate) const MODE_PAR_DEFAUT: &str = "auto";

#[derive(Debug, PartialEq)]
pub enum Demande {
    Version,
    /// Fixer ou retirer le mot de passe, puis lancer Kabiri s'il ne tourne pas.
    MotDePasse,
    /// Remplacer le programme lancé par la dernière version publiée.
    MiseAJour,
    Lancer {
        port: Option<u16>,
        mode: Option<&'static str>,
    },
    /// Commande interne sur les tickets, appelée par les scripts et les sessions.
    Kanban(Vec<String>),
    /// Commande interne sur le suivi de la commande en cours.
    /// Après `kabiri --update`, une session ouverte garde ses anciens scripts mais appelle le
    /// nouveau programme : ces arguments peuvent être étendus, jamais changés ni retirés.
    Suivi(Vec<String>),
    /// Commande interne sur les numéros de la factory, relayée par `numeros.sh`.
    Numeros(Vec<String>),
    /// Commande interne lancée par Claude Code : le relais des questions d'une session.
    Mcp(Vec<String>),
}

/// Lit les arguments, sans le nom du programme ; l'erreur est le message à afficher.
pub fn lire(arguments: impl Iterator<Item = OsString>) -> Result<Demande, String> {
    let arguments: Vec<OsString> = arguments.collect();
    if arguments.as_slice() == ["--version"] {
        return Ok(Demande::Version);
    }
    if arguments.as_slice() == ["--mot-de-passe"] {
        return Ok(Demande::MotDePasse);
    }
    if arguments.as_slice() == ["--update"] {
        return Ok(Demande::MiseAJour);
    }
    if let [premier, suite @ ..] = arguments.as_slice() {
        let interne: Option<fn(Vec<String>) -> Demande> = match premier.to_str() {
            Some("kanban") => Some(Demande::Kanban),
            Some("mcp") => Some(Demande::Mcp),
            Some("suivi") => Some(Demande::Suivi),
            Some("numeros") => Some(Demande::Numeros),
            _ => None,
        };
        if let Some(interne) = interne {
            let suite = suite.iter().map(|a| a.to_string_lossy().into_owned());
            return Ok(interne(suite.collect()));
        }
    }
    let (mut port_demande, mut mode_demande) = (None, None);
    for paire in arguments.chunks(2) {
        match paire {
            [option, valeur] if option == "--port" && port_demande.is_none() => {
                port_demande = Some(port(&valeur.to_string_lossy())?);
            }
            [option, valeur] if option == "--mode" && mode_demande.is_none() => {
                mode_demande = Some(mode(&valeur.to_string_lossy())?);
            }
            _ => return Err(USAGE.to_string()),
        }
    }
    Ok(Demande::Lancer {
        port: port_demande,
        mode: mode_demande,
    })
}

fn mode(valeur: &str) -> Result<&'static str, String> {
    MODES.into_iter().find(|&m| m == valeur).ok_or_else(|| {
        format!(
            "Mode inconnu : « {valeur} ». Modes possibles : {}.",
            MODES.join(", ")
        )
    })
}

/// Un numéro de port, de 1 à 65535.
pub fn port(valeur: &str) -> Result<u16, String> {
    valeur
        .parse()
        .ok()
        .filter(|&port| port > 0)
        .ok_or_else(|| format!("Port invalide : « {valeur} ». Choisis un nombre entre 1 et 65535."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lire_mots(mots: &[&str]) -> Result<Demande, String> {
        lire(mots.iter().map(OsString::from))
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ025_AC5_update_se_lit_seule_et_se_refuse_melee() {
        assert_eq!(lire_mots(&["--update"]), Ok(Demande::MiseAJour));
        for mots in [
            &["--update", "--version"][..],
            &["--update", "--mot-de-passe"],
            &["--port", "9000", "--update"],
            &["--update", "--update"],
        ] {
            assert_eq!(lire_mots(mots), Err(USAGE.to_string()), "{mots:?}");
        }
        assert!(USAGE.contains("kabiri --update"));
    }

    #[test]
    fn port_et_mode_se_lisent_dans_les_deux_ordres() {
        let attendu = Ok(Demande::Lancer {
            port: Some(9000),
            mode: Some("manual"),
        });
        assert_eq!(lire_mots(&["--port", "9000", "--mode", "manual"]), attendu);
        assert_eq!(lire_mots(&["--mode", "manual", "--port", "9000"]), attendu);
    }

    #[test]
    fn option_repetee_sans_valeur_ou_melee_a_version_est_refusee() {
        for mots in [
            &["--mode"][..],
            &["--mode", "auto", "--mode", "manual"],
            &["--port", "1", "--port", "2"],
            &["--version", "--mode", "auto"],
        ] {
            assert_eq!(lire_mots(mots), Err(USAGE.to_string()), "{mots:?}");
        }
    }
}
