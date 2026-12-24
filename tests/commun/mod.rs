//! Lancement de Kabiri dans un projet temporaire, sous `.test-data/`.
// Chaque binaire de test n'utilise qu'une partie de ce module.
#![allow(dead_code)]

use std::env::{join_paths, split_paths};
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const KABIRI: &str = env!("CARGO_BIN_EXE_kabiri");
const PREMIER_PORT: &str = "KABIRI_PREMIER_PORT";
/// Dossier du faux `claude` des tests.
const FAUX_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/faux-claude");

/// Dossier de projet vide, avec sa propre plage de ports ; effacé à la fin.
pub struct Projet {
    pub dossier: PathBuf,
    pub base: u16,
    /// Cache de l'utilisateur, à côté du projet qui doit rester vide.
    pub cache: PathBuf,
}

impl Projet {
    pub fn nouveau() -> Self {
        static SUIVANT: AtomicU16 = AtomicU16::new(0);
        let numero = SUIVANT.fetch_add(1, Ordering::Relaxed);
        let donnees = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".test-data");
        let dossier = donnees.join(format!("projet-{}-{numero}", std::process::id()));
        let cache = donnees.join(format!("cache-{}-{numero}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dossier);
        let _ = std::fs::remove_dir_all(&cache);
        std::fs::create_dir_all(&dossier).expect("dossier du projet");
        Self {
            dossier,
            base: ports_libres(),
            cache,
        }
    }

    fn preparer(&self, mut commande: Command) -> Command {
        let chemins = std::env::var_os("PATH").unwrap_or_default();
        let chemins = std::iter::once(PathBuf::from(FAUX_CLAUDE)).chain(split_paths(&chemins));
        commande
            .env("PATH", join_paths(chemins).expect("PATH des tests"))
            .env("XDG_CACHE_HOME", &self.cache);
        commande
            .current_dir(&self.dossier)
            .env(PREMIER_PORT, self.base.to_string())
            .stdin(Stdio::null());
        commande
    }

    /// Lance Kabiri sans rien attendre ; sa sortie est à lire par `lire_lignes`.
    pub fn demarrer(&self, args: &[&str]) -> Child {
        let mut commande = self.preparer(Command::new(KABIRI));
        commande.args(args);
        demarrer(commande)
    }

    /// Lance Kabiri et attend qu'il annonce qu'il tourne.
    pub fn lancer(&self, args: &[&str]) -> Kabiri {
        let mut commande = self.preparer(Command::new(KABIRI));
        commande.args(args);
        Kabiri::attendre(commande)
    }

    /// Comme `lancer`, sans la variable d'environnement des tests.
    pub fn lancer_sans_reglage(&self) -> Kabiri {
        let mut commande = self.preparer(Command::new(KABIRI));
        commande.env_remove(PREMIER_PORT);
        Kabiri::attendre(commande)
    }

    /// Lance Kabiri et attend qu'il se termine seul, en 10 s au plus.
    pub fn executer(&self, args: &[&str]) -> Output {
        self.executer_avec(&[], args)
    }

    /// Comme `executer`, avec ces variables d'environnement en plus pour Kabiri.
    pub fn executer_avec(&self, reglages: &[(&str, &str)], args: &[&str]) -> Output {
        // `env` les pose après `timeout` : un PATH sans lui ne le cache pas.
        let mut commande = self.preparer(Command::new("timeout"));
        commande.args(["10", "env"]);
        commande.args(
            reglages
                .iter()
                .map(|(nom, valeur)| format!("{nom}={valeur}")),
        );
        commande.arg(KABIRI).args(args);
        commande.output().expect("lancement de kabiri")
    }

    pub fn memoire(&self, nom: &str) -> PathBuf {
        self.dossier.join(".kabiri").join(nom)
    }

    pub fn port_retenu(&self) -> u16 {
        let texte = std::fs::read_to_string(self.memoire("port")).expect("port retenu");
        texte.trim().parse().expect("port retenu lisible")
    }

    /// La page, demandée en https en ne faisant confiance qu'au certificat du projet.
    pub fn page(&self, port: u16) -> String {
        let sortie = Command::new("curl")
            .args(["--silent", "--show-error", "--fail", "--max-time", "5"])
            .arg("--cacert")
            .arg(self.memoire("certificat.pem"))
            .arg(format!("https://localhost:{port}/"))
            .output()
            .expect("lancement de curl");
        assert!(
            sortie.status.success(),
            "curl : {}",
            String::from_utf8_lossy(&sortie.stderr)
        );
        String::from_utf8(sortie.stdout).expect("page en UTF-8")
    }
}

impl Drop for Projet {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dossier);
        let _ = std::fs::remove_dir_all(&self.cache);
    }
}

/// Un Kabiri qui tourne ; tué à la fin.
pub struct Kabiri {
    processus: Child,
    /// Ce qu'il a écrit jusqu'à « Ctrl+C pour l'arrêter. ».
    pub lignes: Vec<String>,
}

impl Kabiri {
    fn attendre(commande: Command) -> Self {
        let mut processus = demarrer(commande);
        let lignes = lire_lignes(&mut processus);
        let mut kabiri = Self {
            processus,
            lignes: Vec::new(),
        };
        loop {
            let ligne = lignes
                .recv_timeout(Duration::from_secs(10))
                .unwrap_or_else(|_| panic!("Kabiri n'a pas démarré : {:?}", kabiri.lignes));
            let fin = ligne == "Ctrl+C pour l'arrêter.";
            kabiri.lignes.push(ligne);
            if fin {
                return kabiri;
            }
        }
    }
}

fn demarrer(mut commande: Command) -> Child {
    commande
        .stdout(Stdio::piped())
        .spawn()
        .expect("lancement de kabiri")
}

pub fn lire_lignes(processus: &mut Child) -> Receiver<String> {
    let sortie = BufReader::new(processus.stdout.take().expect("sortie de kabiri"));
    let (envoi, reception) = channel();
    std::thread::spawn(move || {
        for ligne in sortie.lines().map_while(Result::ok) {
            if envoi.send(ligne).is_err() {
                break;
            }
        }
    });
    reception
}

impl Drop for Kabiri {
    fn drop(&mut self) {
        let _ = self.processus.kill();
        let _ = self.processus.wait();
    }
}

pub fn est_libre(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok() && TcpListener::bind(("::1", port)).is_ok()
}

/// Premier de trois ports libres de suite, hors des ports éphémères, propres à ce processus.
pub fn ports_libres() -> u16 {
    static DECALAGE: AtomicU16 = AtomicU16::new(0);
    let depart = 20_000
        + (std::process::id() % 1_000) as u16 * 10
        + DECALAGE.fetch_add(3, Ordering::Relaxed);
    (depart..32_000)
        .step_by(3)
        .find(|&p| (p..p + 3).all(est_libre))
        .expect("trois ports libres")
}

/// Un autre programme qui écoute sur ce port, jusqu'à l'abandon de la valeur.
pub fn occuper(port: u16) -> TcpListener {
    TcpListener::bind(("127.0.0.1", port)).expect("port à occuper")
}
