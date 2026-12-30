//! Les projets connus de l'utilisateur : un `.kabiri/` venu d'ailleurs n'est ouvert qu'avec son
//! accord.

use std::ffi::OsString;
use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::memoire::{self, DOSSIER, Memoire};
use crate::serveur::tls;
use crate::{acces, factory, tickets};

/// Rien ici ne vient du dossier : il pourrait contenir des codes de contrôle du terminal.
const QUESTION: &str = "\
Kabiri ne connaît pas encore le .kabiri/ de ce dossier sur ce poste.
S'il vient d'un tiers, il peut faire agir Claude Code à ta place.
Ne l'ouvre que si tu fais confiance à tout le projet.

Si tu l'ouvres :
- son mot de passe et son certificat sont retirés ;
- sans nouveau mot de passe, la page ne s'ouvre que sur ce poste ;
- ses tickets « Prêt », « Analyse » et « Développement » reviennent
  dans « À trier ».
Kabiri ne te le demandera plus pour ce projet.

Ouvrir ce projet ? (oui/non) : ";
/// La marque d'un projet connu, dans `.kabiri/` ; la liste la retient.
const MARQUE: &str = "marque";
const REFUS: &str =
    "Projet non ouvert. Rien n'a changé. Pour l'ouvrir, relance kabiri et réponds « oui ».";
const SANS_TERMINAL: &str = "Kabiri ne connaît pas le .kabiri/ de ce dossier et doit te demander \
                             ton accord. Rien n'a changé. Lance kabiri dans un terminal.";

/// Ce que la liste dit d'un projet avant son ouverture.
#[derive(Clone, Copy, PartialEq)]
pub enum Accueil {
    Connu,
    /// Sans `.kabiri/` : celui que Kabiri va créer est connu sans question.
    Nouveau,
    /// Un `.kabiri/` venu d'ailleurs : l'accord est à demander.
    Inconnu,
}

/// La place d'un projet dans la liste.
pub struct Inscription {
    liste: PathBuf,
    /// Le chemin réel du projet.
    chemin: Vec<u8>,
    dossier: PathBuf,
}

impl Inscription {
    pub fn de(dossier: &Path) -> Result<Self, String> {
        let (xdg, maison) = (std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"));
        let chemin = dossier
            .canonicalize()
            .map_err(|e| format!("Impossible de lire ce dossier : {e}"))?
            .into_os_string()
            .into_vec();
        Ok(Self {
            liste: liste(xdg, maison)?,
            chemin,
            dossier: dossier.to_path_buf(),
        })
    }

    pub fn accueil(&self) -> Result<Accueil, String> {
        // `.kabiri/` d'abord, la liste ensuite : un projet que crée un lancement simultané est
        // dans la liste avant d'avoir son `.kabiri/`. Un lien cassé compte comme présent.
        let present = match self.dossier.join(DOSSIER).symlink_metadata() {
            Ok(_) => true,
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => return Err(format!("Impossible de lire .kabiri/ : {e}")),
        };
        let connu = self.connu()?;
        Ok(match (present, connu) {
            (false, _) => Accueil::Nouveau,
            (true, true) => Accueil::Connu,
            (true, false) => Accueil::Inconnu,
        })
    }

    /// La liste d'abord, la marque ensuite : elle est posée avant son entrée.
    fn connu(&self) -> Result<bool, String> {
        let liste = match fs::read(&self.liste) {
            Ok(contenu) => contenu,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(format!("{} est illisible ({e})", self.liste.display())),
        };
        let marque = lire_marque(&self.dossier.join(DOSSIER).join(MARQUE));
        Ok(reconnait(&liste, &self.chemin, marque.as_deref()))
    }

    /// Retient le projet sans marque : avant que Kabiri crée son `.kabiri/`.
    pub fn ajouter(&self) -> Result<(), String> {
        self.inscrire(&[&self.chemin[..], b"\0"].concat())
    }

    /// Instance prise : pose une nouvelle marque, sauf si la liste retient déjà celle du projet.
    /// Le fichier d'abord, la liste ensuite.
    pub fn marquer(&self, memoire: &Memoire) -> Result<(), String> {
        let marque = lire_marque(&memoire.chemin(MARQUE));
        let liste = fs::read(&self.liste).unwrap_or_default();
        if marque.is_some_and(|m| contient(&liste, &entree_marquee(&self.chemin, &m))) {
            return Ok(());
        }
        self.poser_la_marque(memoire)
    }

    fn poser_la_marque(&self, memoire: &Memoire) -> Result<(), String> {
        let marque = memoire::alea().map_err(|e| format!("aucune marque n'est tirée ({e})"))?;
        memoire
            .ecrire(MARQUE, &format!("{marque}\n"), 0o600)
            .map_err(|e| format!(".kabiri/{MARQUE} ne s'écrit pas ({e})"))?;
        self.inscrire(&entree_marquee(&self.chemin, marque.as_bytes()))
    }

    /// Ajoute une entrée en une seule écriture en fin de fichier : deux lancements simultanés
    /// ne se perdent pas.
    fn inscrire(&self, entree: &[u8]) -> Result<(), String> {
        let ecrire = || -> io::Result<()> {
            if let Some(parent) = self.liste.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut fichier = OpenOptions::new()
                .append(true)
                .create(true)
                .mode(0o600)
                .open(&self.liste)?;
            fichier.set_permissions(Permissions::from_mode(0o600))?;
            fichier.write_all(entree)
        };
        ecrire().map_err(|e| format!("{} ne s'écrit pas ({e})", self.liste.display()))
    }

    /// Après l'accord, instance prise : retire ce qui ferait agir ou ouvrirait le réseau, puis
    /// retient le projet. Un échec le laisse inconnu.
    pub fn preparer(&self, memoire: &Memoire) -> Result<(), String> {
        let nettoyer = || -> Result<(), String> {
            // Un lancement simultané a pu le faire.
            if self.connu()? {
                return Ok(());
            }
            // Le kanban d'abord : illisible, rien n'est retiré.
            tickets::tout_remettre_a_trier(memoire)?;
            acces::retirer(memoire).map_err(|e| format!("acces ne se retire pas ({e})"))?;
            acces::retirer_jeton(memoire).map_err(|e| format!("jeton ne se retire pas ({e})"))?;
            tls::retirer(memoire)?;
            self.poser_la_marque(memoire)
        };
        nettoyer().map_err(|cause| {
            format!(
                "Impossible de préparer ce projet : {cause}. La page n'est pas ouverte. Corrige \
                 la cause, puis relance kabiri."
            )
        })
    }
}

/// La liste, dans le dossier d'état de l'utilisateur : `$XDG_STATE_HOME`, sinon `~/.local/state`.
fn liste(xdg: Option<OsString>, maison: Option<OsString>) -> Result<PathBuf, String> {
    factory::dossier_xdg(xdg, maison, ".local/state")
        .map(|etat| etat.join("kabiri/projets"))
        .ok_or_else(|| "Aucun dossier d'état : définis la variable HOME.".to_string())
}

/// Le chemin entier, et terminé : une écriture coupée ne fait rien connaître.
fn contient(liste: &[u8], entree: &[u8]) -> bool {
    liste.split_inclusive(|&o| o == 0).any(|e| e == entree)
}

/// Dès que le chemin a une entrée avec marque, ses entrées simples ne valent plus rien.
fn reconnait(liste: &[u8], chemin: &[u8], marque: Option<&[u8]>) -> bool {
    let marquees = [chemin, b"//"].concat();
    if liste
        .split_inclusive(|&o| o == 0)
        .any(|e| e.starts_with(&marquees))
    {
        marque.is_some_and(|m| contient(liste, &entree_marquee(chemin, m)))
    } else {
        contient(liste, &[chemin, b"\0"].concat())
    }
}

/// Un chemin réel ne contient jamais `//` : aucune confusion avec une entrée simple.
fn entree_marquee(chemin: &[u8], marque: &[u8]) -> Vec<u8> {
    [chemin, b"//", marque, b"\0"].concat()
}

/// La marque lue dans `fichier`. Elle vient peut-être d'ailleurs : ce qui n'est pas un fichier
/// ordinaire (tube, lien, dossier) n'est pas ouvert, et un fichier énorme n'est pas lu en entier.
fn lire_marque(fichier: &Path) -> Option<Vec<u8>> {
    if !fichier.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut marque = Vec::new();
    // Bien plus que les 64 caractères d'une marque.
    let lu = fs::File::open(fichier).ok()?;
    lu.take(128).read_to_end(&mut marque).ok()?;
    if marque.ends_with(b"\n") {
        marque.pop();
    }
    Some(marque)
}

/// Pose la question dans le terminal, jamais par l'entrée standard : un tube ne répond pas.
pub fn demander_accord() -> Result<(), String> {
    let sans_terminal = |_| SANS_TERMINAL.to_string();
    let mut terminal = OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
        .map_err(sans_terminal)?;
    terminal
        .write_all(QUESTION.as_bytes())
        .map_err(sans_terminal)?;
    let mut reponse = Vec::new();
    let lue = BufReader::new(&terminal).read_until(b'\n', &mut reponse);
    // Ctrl+D laisse le curseur sur la ligne de la question.
    if !reponse.ends_with(b"\n") {
        // Sans effet sur la suite s'il échoue.
        let _ = terminal.write_all(b"\n");
    }
    if lue.is_ok() && vaut_accord(&reponse) {
        Ok(())
    } else {
        Err(REFUS.to_string())
    }
}

/// « oui » ou « o », sans tenir compte des majuscules ni des espaces autour.
fn vaut_accord(reponse: &[u8]) -> bool {
    let reponse = reponse.trim_ascii();
    reponse.eq_ignore_ascii_case(b"oui") || reponse.eq_ignore_ascii_case(b"o")
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[test]
    fn REQ028_AC2_seuls_oui_et_o_valent_accord() {
        for oui in ["oui\n", "o\n", "OUI\n", "Oui", "O", "  oui \r\n", "\to\n"] {
            assert!(vaut_accord(oui.as_bytes()), "{oui:?}");
        }
        for non in [
            "", "\n", " ", "non", "n", "y", "yes", "ouii", "ou", "oui oui", "o.",
        ] {
            assert!(!vaut_accord(non.as_bytes()), "{non:?}");
        }
        assert!(!vaut_accord(b"o\xff\n"));
    }

    #[test]
    fn REQ028_AC6_la_liste_est_dans_xdg_state_home_sinon_local_state() {
        let valeur = |v: &str| Some(OsString::from(v));
        assert_eq!(
            liste(valeur("/e"), valeur("/m")),
            Ok("/e/kabiri/projets".into())
        );
        for xdg in [None, valeur(""), valeur("relatif")] {
            assert_eq!(
                liste(xdg, valeur("/m")),
                Ok("/m/.local/state/kabiri/projets".into())
            );
        }
        assert!(liste(None, None).is_err());
    }

    #[test]
    fn REQ028_AC15_une_entree_avec_marque_annule_les_entrees_simples() {
        let simple = b"/a\0";
        let marquee = b"/a\0/a//m1\0/a//m2\0/b\0/a/c//m3\0";
        // Sans entrée avec marque, l'entrée simple vaut « connu ».
        for marque in [None, Some(&b"m1"[..])] {
            assert!(reconnait(simple, b"/a", marque), "{marque:?}");
            assert!(!reconnait(simple, b"/b", marque), "{marque:?}");
        }
        // Avec, seule une marque retenue pour ce chemin compte.
        for marque in [&b"m1"[..], b"m2"] {
            assert!(reconnait(marquee, b"/a", Some(marque)), "{marque:?}");
        }
        for marque in [None, Some(&b"m3"[..]), Some(b"m"), Some(b""), Some(b"m1\0")] {
            assert!(!reconnait(marquee, b"/a", marque), "{marque:?}");
        }
        // Les marques d'un autre chemin ne changent rien à une entrée simple.
        assert!(reconnait(marquee, b"/b", None));
        // Une écriture coupée ne fait rien connaître.
        assert!(!reconnait(b"/a//m1", b"/a", Some(b"m1")));
    }

    #[test]
    fn REQ028_AC5_la_liste_ne_reconnait_que_le_chemin_entier() {
        let contenu = b"/a\n/b\0/c/d\0/e";
        for connu in [&b"/a\n/b\0"[..], b"/c/d\0"] {
            assert!(contient(contenu, connu), "{connu:?}");
        }
        for inconnu in [&b"/a\0"[..], b"/b\0", b"/c\0", b"/e\0"] {
            assert!(!contient(contenu, inconnu), "{inconnu:?}");
        }
    }
}
