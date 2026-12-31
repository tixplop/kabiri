//! Lancement de Kabiri dans un projet temporaire, sous `.test-data/`.
// Chaque binaire de test n'utilise qu'une partie de ce module.
#![allow(dead_code)]

pub mod depot;

use std::collections::BTreeMap;
use std::env::{join_paths, split_paths};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener, TcpStream};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Output, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread::sleep;
use std::time::{Duration, Instant};

use argon2::{Argon2, PasswordVerifier};
use serde_json::{Value, json};

pub const KABIRI: &str = env!("CARGO_BIN_EXE_kabiri");
const SUIVI_SH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/factory/plugin/scripts/suivi.sh"
);
const PREMIER_PORT: &str = "KABIRI_PREMIER_PORT";
/// Le message d'usage, tel que le terminal le donne.
pub const USAGE: &str = "Usage : kabiri [--port <port>] [--mode <mode>] | kabiri --mot-de-passe | kabiri --update | kabiri --version\n";
/// Le type qu'annonce la page quand elle envoie du JSON.
pub const TYPE_JSON: &str = "Content-Type: application/json";
/// Dossier du faux `claude` des tests.
const FAUX_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/faux-claude");

/// Le PATH des tests : le faux `claude`, puis `en_plus`, puis celui du poste.
fn chemins(en_plus: &[&Path]) -> std::ffi::OsString {
    let poste = std::env::var_os("PATH").unwrap_or_default();
    let tous = std::iter::once(PathBuf::from(FAUX_CLAUDE))
        .chain(en_plus.iter().map(|chemin| chemin.to_path_buf()))
        .chain(split_paths(&poste));
    join_paths(tous).expect("PATH des tests")
}

/// Dossier de projet vide, avec sa propre plage de ports ; effacé à la fin.
pub struct Projet {
    pub dossier: PathBuf,
    pub base: u16,
    /// Cache de l'utilisateur, à côté du projet qui doit rester vide.
    pub cache: PathBuf,
    /// Dossier d'état de l'utilisateur : la liste des projets connus, où celui-ci est d'avance.
    etat: PathBuf,
    /// Ce qui est effacé à la fin : le dossier du projet et ce qui l'entoure.
    racine: PathBuf,
    /// Le cookie d'un navigateur qui a ouvert l'adresse à jeton, une fois échangé.
    cookie: OnceLock<String>,
}

impl Projet {
    pub fn nouveau() -> Self {
        Self::nouveau_dans("")
    }

    /// Comme `nouveau`, le dossier du projet nommé `code`, seul dans un dossier à lui : ce que le
    /// test met à côté, comme `../project/`, n'est vu que de lui.
    pub fn nouveau_dans(code: &str) -> Self {
        static SUIVANT: AtomicU16 = AtomicU16::new(0);
        let numero = SUIVANT.fetch_add(1, Ordering::Relaxed);
        let donnees = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".test-data");
        let racine = donnees.join(format!("projet-{}-{numero}", std::process::id()));
        let dossier = racine.join(code);
        let cache = donnees.join(format!("cache-{}-{numero}", std::process::id()));
        let _ = std::fs::remove_dir_all(&racine);
        let _ = std::fs::remove_dir_all(&cache);
        std::fs::create_dir_all(&dossier).expect("dossier du projet");
        let etat = donnees.join(format!("etat-{}-{numero}", std::process::id()));
        let _ = std::fs::remove_dir_all(&etat);
        let projet = Self {
            dossier,
            base: ports_libres(),
            cache,
            etat,
            racine,
            cookie: OnceLock::new(),
        };
        // Beaucoup de tests préparent `.kabiri/` avant le premier lancement.
        let liste = projet.liste();
        fs::create_dir_all(liste.parent().expect("parent")).expect("dossier d'état");
        fs::write(&liste, projet.inscription()).expect("liste des projets connus");
        projet
    }

    /// La liste des projets connus de ce test.
    pub fn liste(&self) -> PathBuf {
        self.etat.join("kabiri/projets")
    }

    /// Ce projet, tel que la liste le retient.
    pub fn inscription(&self) -> Vec<u8> {
        let reel = self.dossier.canonicalize().expect("chemin réel");
        [reel.as_os_str().as_bytes(), b"\0"].concat()
    }

    /// Efface la liste : le `.kabiri/` de ce dossier n'est plus connu.
    pub fn oublier(&self) {
        fs::remove_file(self.liste()).expect("liste des projets connus");
    }

    fn preparer(&self, mut commande: Command) -> Command {
        commande
            .env("PATH", chemins(&[]))
            .env("XDG_CACHE_HOME", &self.cache)
            .env("XDG_STATE_HOME", &self.etat)
            // La suite peut être lancée depuis une session : son projet n'est pas celui du test.
            .env_remove("KABIRI_PROJET");
        commande
            .current_dir(&self.dossier)
            .env(PREMIER_PORT, self.base.to_string())
            .stdin(Stdio::null());
        commande
    }

    /// Comme `lancer`, le programme `kabiri` étant celui que le PATH trouve dans `programmes`.
    pub fn lancer_installe(&self, programmes: &Path) -> Kabiri {
        let mut commande = self.preparer(Command::new("kabiri"));
        commande.env("PATH", chemins(&[programmes]));
        Kabiri::attendre(commande)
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

    /// Comme `lancer`, avec ces variables d'environnement en plus.
    pub fn lancer_avec(&self, reglages: &[(&str, &str)]) -> Kabiri {
        let mut commande = self.preparer(Command::new(KABIRI));
        commande.envs(reglages.iter().copied());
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

    /// Lance Kabiri sans aucun terminal, et attend sa fin.
    pub fn executer_detache(&self, args: &[&str]) -> Output {
        self.executer_detache_avec(args, b"")
    }

    /// Comme `executer_detache`, avec `entree` envoyée par un tube.
    pub fn executer_detache_avec(&self, args: &[&str], entree: &[u8]) -> Output {
        let mut commande = self.preparer(Command::new("timeout"));
        commande
            .args(["10", "setsid", "--wait", KABIRI])
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut processus = commande.spawn().expect("lancement de kabiri");
        let mut tube = processus.stdin.take().expect("entrée de kabiri");
        // Un Kabiri refusé peut finir sans lire son entrée.
        let _ = tube.write_all(entree);
        drop(tube);
        processus.wait_with_output().expect("fin de kabiri")
    }

    /// `kabiri <args>` dans un pseudo-terminal ouvert par `script`. `args` passent par le shell :
    /// une redirection y est permise.
    pub fn terminal(&self, args: &[&str]) -> Terminal {
        static SUIVANT: AtomicU16 = AtomicU16::new(0);
        std::fs::create_dir_all(&self.cache).expect("cache");
        let pid = self
            .cache
            .join(format!("pid-{}", SUIVANT.fetch_add(1, Ordering::Relaxed)));
        let mut commande = self.preparer(Command::new("script"));
        commande
            .args([
                "-qefc",
                &format!("echo $$ > \"$PID\"; exec \"$KABIRI\" {}", args.join(" ")),
            ])
            .arg("/dev/null")
            .env("SHELL", "/bin/sh")
            .env("KABIRI", KABIRI)
            .env("PID", &pid)
            .stdin(Stdio::piped());
        let mut processus = demarrer(commande);
        Terminal {
            entree: processus.stdin.take().expect("entrée du terminal"),
            flux: Flux::de(processus.stdout.take().expect("sortie du terminal")),
            processus,
            pid,
        }
    }

    /// `kabiri kanban …` comme depuis une session, l'entrée standard fournie.
    pub fn kanban(&self, args: &[&str], entree: &str) -> Output {
        self.kanban_avec(&[], args, entree)
    }

    /// Comme `kanban`, avec ces variables d'environnement en plus.
    pub fn kanban_avec(&self, reglages: &[(&str, &str)], args: &[&str], entree: &str) -> Output {
        let mut commande = self.interne(&[KABIRI, "kanban"], reglages, args);
        commande
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut processus = commande.spawn().expect("lancement de kabiri");
        let mut tube = processus.stdin.take().expect("entrée de kabiri");
        // Une commande refusée peut finir sans lire son entrée.
        let _ = tube.write_all(entree.as_bytes());
        drop(tube);
        processus.wait_with_output().expect("fin de kabiri")
    }

    /// La préparation d'une commande interne, `programme` suivi de `args`, comme depuis une
    /// session : ni la session, ni les transcriptions de ce poste, ni le dépôt de Kabiri.
    pub fn interne(&self, programme: &[&str], reglages: &[(&str, &str)], args: &[&str]) -> Command {
        let mut commande = self.preparer(Command::new("timeout"));
        commande
            .arg("10")
            .args(programme)
            .args(args)
            .env_remove("CLAUDE_CODE_SESSION_ID")
            .env_remove("KANBAN_TICKET")
            .env_remove("SUIVI_SOURCE")
            .env("CLAUDE_CONFIG_DIR", self.cache.join("claude"))
            .env("KABIRI_PROGRAMME", KABIRI)
            .env("GIT_CEILING_DIRECTORIES", env!("CARGO_MANIFEST_DIR"))
            .envs(reglages.iter().copied());
        commande
    }

    pub fn memoire(&self, nom: &str) -> PathBuf {
        self.dossier.join(".kabiri").join(nom)
    }

    pub fn port_retenu(&self) -> u16 {
        let texte = std::fs::read_to_string(self.memoire("port")).expect("port retenu");
        texte.trim().parse().expect("port retenu lisible")
    }

    /// Une requête https à `hote`, en ne faisant confiance qu'au certificat du projet.
    pub fn requete(&self, hote: &str, chemin: &str, args: &[&str]) -> Reponse {
        self.curl(self.base, hote, chemin, args)
    }

    fn curl(&self, port: u16, hote: &str, chemin: &str, args: &[&str]) -> Reponse {
        let mut commande = Command::new("curl");
        commande
            .args(["--silent", "--show-error", "--include", "--max-time", "5"])
            .arg("--cacert")
            .arg(self.memoire("certificat.pem"));
        // Le certificat ne nomme que le poste : une autre adresse se fait passer pour lui.
        if hote != "localhost" {
            commande.args(["--connect-to", &format!("localhost:{port}:{hote}:{port}")]);
        }
        let sortie = commande
            .args(args)
            .arg(format!("https://localhost:{port}{chemin}"))
            .output()
            .expect("lancement de curl");
        assert!(
            sortie.status.success(),
            "curl : {}",
            String::from_utf8_lossy(&sortie.stderr)
        );
        let texte = String::from_utf8(sortie.stdout).expect("réponse en UTF-8");
        let (tete, corps) = texte.split_once("\r\n\r\n").expect("en-têtes");
        let statut = tete.split_whitespace().nth(1).expect("statut");
        Reponse {
            statut: statut.parse().expect("statut"),
            entetes: tete.lines().skip(1).map(String::from).collect(),
            corps: corps.to_string(),
        }
    }

    /// Le jeton du projet, tel que Kabiri le garde.
    pub fn jeton(&self) -> String {
        let texte = fs::read_to_string(self.memoire("jeton")).expect("jeton");
        texte.trim().to_string()
    }

    /// L'adresse que le terminal donne sans mot de passe.
    pub fn adresse_a_jeton(&self, port: u16) -> String {
        format!("https://localhost:{port}/?jeton={}", self.jeton())
    }

    /// L'en-tête `Cookie` d'un navigateur qui a ouvert l'adresse à jeton ; aucun avec un mot de
    /// passe, où le jeton n'ouvre rien.
    fn retenu(&self, port: u16) -> Vec<String> {
        if self.memoire("acces").exists() {
            return Vec::new();
        }
        let cookie = self.cookie.get_or_init(|| {
            let chemin = format!("/?jeton={}", self.jeton());
            let reponse = self.curl(port, "localhost", &chemin, &[]);
            assert_eq!(reponse.statut, 303, "{}", reponse.corps);
            let cookie = reponse.entete("set-cookie").expect("cookie");
            cookie.split(';').next().expect("cookie").to_string()
        });
        vec!["-H".to_string(), format!("Cookie: {cookie}")]
    }

    /// `nom=valeur` du cookie d'un navigateur retenu.
    pub fn cookie(&self) -> String {
        let entete = self.retenu(self.base).pop().expect("sans mot de passe");
        entete.replace("Cookie: ", "")
    }

    fn curl_retenu(&self, port: u16, chemin: &str, args: &[&str]) -> Reponse {
        let retenu = self.retenu(port);
        let mut tous: Vec<&str> = retenu.iter().map(String::as_str).collect();
        tous.extend(args);
        self.curl(port, "localhost", chemin, &tous)
    }

    /// Comme `requete` sur `localhost`, d'un navigateur retenu.
    pub fn requete_retenue(&self, chemin: &str, args: &[&str]) -> Reponse {
        self.curl_retenu(self.base, chemin, args)
    }

    /// La page servie sur ce port : le projet sans mot de passe, la saisie avec.
    pub fn page(&self, port: u16) -> String {
        let reponse = self.curl_retenu(port, "/", &[]);
        assert_eq!(reponse.statut, 200);
        reponse.corps
    }
}

pub struct Reponse {
    pub statut: u16,
    entetes: Vec<String>,
    pub corps: String,
}

impl Reponse {
    pub fn entete(&self, nom: &str) -> Option<&str> {
        self.toutes(nom).first().copied()
    }

    /// Les valeurs de chaque en-tête de ce nom.
    pub fn toutes(&self, nom: &str) -> Vec<&str> {
        self.entetes
            .iter()
            .filter_map(|ligne| {
                let (cle, valeur) = ligne.split_once(": ")?;
                cle.eq_ignore_ascii_case(nom).then_some(valeur)
            })
            .collect()
    }
}

impl Drop for Projet {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.racine);
        let _ = std::fs::remove_dir_all(&self.cache);
        let _ = std::fs::remove_dir_all(&self.etat);
    }
}

/// Un Kabiri qui tourne ; tué à la fin.
pub struct Kabiri {
    processus: Child,
    /// Ce qu'il a écrit jusqu'à « Ctrl+C pour l'arrêter. ».
    pub lignes: Vec<String>,
}

impl Kabiri {
    pub fn tourne(&mut self) -> bool {
        self.processus.try_wait().expect("état de kabiri").is_none()
    }

    /// Lui envoie ce signal et attend sa fin : son code de sortie.
    pub fn arreter_par(&mut self, signal: &str) -> Option<i32> {
        let envoi = Command::new("kill")
            .args(["-s", signal, &self.processus.id().to_string()])
            .status()
            .expect("kill");
        assert!(envoi.success(), "signal {signal}");
        let mut fin = None;
        attendre_que("fin de kabiri", || {
            fin = self.processus.try_wait().expect("état de kabiri");
            fin.is_some()
        });
        fin.and_then(|f| f.code())
    }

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
    /// S'il tournait, attend aussi que son port soit libre (5 s au plus) : un enfant pas encore
    /// passé par `exec` le garde un moment. Arrêté d'avance, son port a pu être repris par le test.
    fn drop(&mut self) {
        let tournait = matches!(self.processus.try_wait(), Ok(None));
        arreter(&mut self.processus);
        let servi = self.lignes.iter().find_map(|ligne| {
            let (_, adresse) = ligne.split_once("https://localhost:")?;
            adresse.split('/').next()?.parse().ok()
        });
        if let Some(port) = servi.filter(|_| tournait) {
            let limite = Instant::now() + Duration::from_secs(5);
            while !est_libre(port) && Instant::now() < limite {
                sleep(Duration::from_millis(10));
            }
        }
    }
}

pub fn arreter(processus: &mut Child) {
    let _ = processus.kill();
    let _ = processus.wait();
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

pub const DEMARRE: &str = "Ctrl+C pour l'arrêter.";
/// Une adresse du poste que seul un serveur ouvert à toutes les adresses prend.
pub const AUTRE: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 2);

/// Les adresses du poste sur ses réseaux, d'après le système.
pub fn adresses_du_poste() -> Vec<String> {
    let sortie = Command::new("hostname")
        .arg("-I")
        .output()
        .expect("hostname");
    let texte = String::from_utf8(sortie.stdout).expect("adresses");
    texte.split_whitespace().map(String::from).collect()
}

/// `kabiri --mot-de-passe` jusqu'à sa fin : code de sortie et texte du terminal.
pub fn fixer(projet: &Projet, mot_de_passe: &str) -> (Option<i32>, String) {
    let mut terminal = projet.terminal(&["--mot-de-passe"]);
    terminal.saisir(mot_de_passe);
    terminal.fin()
}

/// Fixe ou retire le mot de passe d'un Kabiri qui tourne, puis attend qu'il ait rouvert ses ports :
/// entre la fermeture des anciens et l'ouverture des nouveaux, une connexion est refusée.
pub fn changer_le_reseau(projet: &Projet, mot_de_passe: &str) {
    assert_eq!(fixer(projet, mot_de_passe).0, Some(0));
    let repond = |hote: IpAddr| TcpStream::connect((hote, projet.base)).is_ok();
    let ouvert = !mot_de_passe.is_empty();
    attendre_que("ports rouverts", || {
        repond(AUTRE.into()) == ouvert
            && repond(Ipv4Addr::LOCALHOST.into())
            && repond(Ipv6Addr::LOCALHOST.into())
    });
}

pub fn origine(projet: &Projet) -> String {
    format!("Origin: https://localhost:{}", projet.base)
}

/// Fixe un mot de passe : sans connexion, `lu` et `ecrit` sont refusés ; connecté, la lecture
/// contient `attendu` et l'envoi de `corps` est pris. `refuse` contrôle le reste avant la
/// connexion.
pub fn exiger_la_connexion(
    projet: &Projet,
    lu: &str,
    ecrit: &str,
    corps: &str,
    attendu: &str,
    refuse: impl FnOnce(),
) {
    changer_le_reseau(projet, "courgette farcie");
    let origine = origine(projet);
    let envoi = ["-H", origine.as_str(), "-H", TYPE_JSON, "--data-raw", corps];
    let lecture = projet.requete("localhost", lu, &[]);
    assert_eq!(lecture.statut, 401);
    assert!(!lecture.corps.contains(attendu), "{}", lecture.corps);
    assert_eq!(projet.requete("localhost", ecrit, &envoi).statut, 401);
    refuse();
    let cookie = format!("Cookie: {}", connecter(projet, "courgette farcie"));
    let connecte = projet.requete("localhost", lu, &["-H", &cookie]);
    assert_eq!(connecte.statut, 200);
    assert!(connecte.corps.contains(attendu), "{}", connecte.corps);
    let envoi = [envoi.as_slice(), &["-H", &cookie]].concat();
    assert_eq!(projet.requete("localhost", ecrit, &envoi).statut, 200);
}

/// Avec un mot de passe, lire `chemin` demande d'être connecté ; le mot de passe est retiré
/// ensuite.
pub fn lire_exige_la_connexion(projet: &Projet, chemin: &str) {
    changer_le_reseau(projet, "courgette farcie");
    let refus = projet.requete("localhost", chemin, &[]);
    assert_eq!(
        (refus.statut, refus.corps.as_str()),
        (401, "Connexion requise.")
    );
    let cookie = format!("Cookie: {}", connecter(projet, "courgette farcie"));
    let admis = projet.requete("localhost", chemin, &["-H", &cookie]);
    assert_eq!(admis.statut, 200, "{}", admis.corps);
    changer_le_reseau(projet, "");
}

pub fn envoyer(projet: &Projet, mot_de_passe: &str) -> Reponse {
    envoyer_avec(projet, mot_de_passe, &[])
}

/// `envoyer`, avec ces options de curl en plus.
pub fn envoyer_avec(projet: &Projet, mot_de_passe: &str, args: &[&str]) -> Reponse {
    let origine = origine(projet);
    let mut tous = vec!["-H", origine.as_str(), "--data-binary", mot_de_passe];
    tous.extend(args);
    projet.requete("localhost", "/connexion", &tous)
}

/// `nom=valeur` du cookie posé par une connexion réussie.
pub fn connecter(projet: &Projet, mot_de_passe: &str) -> String {
    let reponse = envoyer(projet, mot_de_passe);
    assert_eq!(reponse.statut, 204, "{}", reponse.corps);
    let cookie = reponse.entete("set-cookie").expect("cookie");
    cookie.split(';').next().expect("cookie").to_string()
}

/// L'empreinte et le jeton enregistrés.
pub fn acces(projet: &Projet) -> (String, String) {
    let texte = std::fs::read_to_string(projet.memoire("acces")).expect("accès");
    let mut lignes = texte.lines().map(String::from);
    let empreinte = lignes.next().expect("empreinte");
    (empreinte, lignes.next().expect("jeton"))
}

pub fn convient(mot_de_passe: &str, empreinte: &str) -> bool {
    Argon2::default()
        .verify_password(mot_de_passe.as_bytes(), empreinte)
        .is_ok()
}

/// Attend qu'une condition devienne vraie, en 10 s au plus.
pub fn attendre_que(quoi: &str, mut condition: impl FnMut() -> bool) {
    let limite = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < limite, "toujours pas : {quoi}");
        sleep(Duration::from_millis(20));
    }
}

/// La sortie d'un programme, lue au fil de l'eau, même sans fin de ligne.
struct Flux {
    reception: Receiver<Vec<u8>>,
    octets: Vec<u8>,
}

impl Flux {
    fn de(mut sortie: impl Read + Send + 'static) -> Self {
        let (envoi, reception) = channel();
        std::thread::spawn(move || {
            let mut tampon = [0; 4096];
            while let Ok(lus @ 1..) = sortie.read(&mut tampon) {
                if envoi.send(tampon[..lus].to_vec()).is_err() {
                    break;
                }
            }
        });
        Self {
            reception,
            octets: Vec::new(),
        }
    }

    fn texte(&self) -> String {
        String::from_utf8_lossy(&self.octets).into_owned()
    }

    /// Attend que ce motif paraisse au-delà de l'octet `depuis`.
    fn attendre(&mut self, depuis: usize, motif: &str) -> String {
        assert!(
            self.guetter(depuis, motif, Duration::from_secs(10))
                .is_some(),
            "« {motif} » attendu, reçu : {}",
            self.texte()
        );
        String::from_utf8_lossy(&self.octets[depuis..]).into_owned()
    }

    /// L'octet qui suit le premier `motif` au-delà de `depuis`, s'il paraît avant `delai`.
    fn guetter(&mut self, depuis: usize, motif: &str, delai: Duration) -> Option<usize> {
        let limite = Instant::now() + delai;
        loop {
            let suite = &self.octets[depuis..];
            let trouve = suite
                .windows(motif.len())
                .position(|f| f == motif.as_bytes());
            if let Some(position) = trouve {
                return Some(depuis + position + motif.len());
            }
            let reste = limite.saturating_duration_since(Instant::now());
            let morceau = self.reception.recv_timeout(reste).ok()?;
            self.octets.extend(morceau);
        }
    }
}

/// Un Kabiri dans un terminal ; tué à la fermeture de celui-ci.
pub struct Terminal {
    processus: Child,
    entree: ChildStdin,
    flux: Flux,
    pid: PathBuf,
}

impl Terminal {
    pub fn texte(&self) -> String {
        self.flux.texte()
    }

    pub fn attendre(&mut self, motif: &str) {
        self.flux.attendre(0, motif);
    }

    fn pid(&self) -> String {
        let texte = std::fs::read_to_string(&self.pid).expect("pid de kabiri");
        texte.trim().to_string()
    }

    pub fn arguments(&self) -> Vec<String> {
        let texte = std::fs::read_to_string(format!("/proc/{}/cmdline", self.pid()))
            .expect("arguments de kabiri");
        texte.split_terminator('\0').map(String::from).collect()
    }

    /// Tape le mot de passe, une fois la question posée et l'affichage de la saisie coupé.
    pub fn saisir(&mut self, mot_de_passe: &str) {
        self.attendre("Nouveau mot de passe (vide pour le retirer) : ");
        let entree = format!("/proc/{}/fd/0", self.pid());
        attendre_que("saisie cachée", || {
            let reglages = Command::new("stty")
                .args(["-a", "-F", &entree])
                .output()
                .expect("stty");
            String::from_utf8_lossy(&reglages.stdout)
                .split_whitespace()
                .any(|r| r == "-echo")
        });
        writeln!(self.entree, "{mot_de_passe}").expect("saisie");
    }

    /// Tape la réponse à la question d'accord, puis Entrée.
    pub fn repondre(&mut self, reponse: &[u8]) {
        self.taper(&[reponse, b"\n"].concat());
    }

    /// Tape ces octets, une fois la question d'accord posée.
    pub fn taper(&mut self, octets: &[u8]) {
        self.attendre("(oui/non) : ");
        self.entree.write_all(octets).expect("réponse");
    }

    /// Attend la fin de Kabiri : son code de sortie et tout ce que le terminal a montré.
    pub fn fin(mut self) -> (Option<i32>, String) {
        let mut code = None;
        attendre_que("fin de kabiri", || {
            code = self.processus.try_wait().expect("état du terminal");
            code.is_some()
        });
        while let Ok(morceau) = self.flux.reception.recv_timeout(Duration::from_secs(10)) {
            self.flux.octets.extend(morceau);
        }
        (code.and_then(|c| c.code()), self.texte())
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        arreter(&mut self.processus);
        // Kabiri finit après `script` : un lancement suivant le trouverait encore là. Sans
        // panique ici, qui interromprait le test pendant un autre échec.
        let pid = fs::read_to_string(&self.pid).unwrap_or_default();
        let limite = Instant::now() + Duration::from_secs(10);
        while !pid.is_empty() && vit(pid.trim()) && Instant::now() < limite {
            sleep(Duration::from_millis(5));
        }
    }
}

/// Une connexion https gardée ouverte d'une requête à l'autre, par `openssl s_client`.
pub struct Connexion {
    processus: Child,
    entree: ChildStdin,
    flux: Flux,
    /// Jusqu'où les messages du flux des changements sont vus.
    lu: usize,
}

/// Un message du flux des changements.
const MESSAGE: &str = "data: changement\n\n";

impl Connexion {
    pub fn ouvrir(projet: &Projet, hote: &str, port: u16) -> Self {
        let mut processus = Command::new("openssl")
            .args(["s_client", "-quiet", "-connect", &format!("{hote}:{port}")])
            .arg("-CAfile")
            .arg(projet.memoire("certificat.pem"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("lancement d'openssl");
        Self {
            entree: processus.stdin.take().expect("entrée d'openssl"),
            flux: Flux::de(processus.stdout.take().expect("sortie d'openssl")),
            processus,
            lu: 0,
        }
    }

    /// Ouvre le flux des changements avec ce cookie, et attend son premier message.
    pub fn suivre(projet: &Projet, cookie: &str) -> Self {
        let mut connexion = Self::ouvrir(projet, "localhost", projet.base);
        let requete = format!(
            "GET /donnees/changements HTTP/1.1\r\nHost: localhost\r\nCookie: {cookie}\r\n\r\n"
        );
        assert!(connexion.envoyer(&requete), "requête");
        let tete = connexion.flux.attendre(0, "\r\n\r\n");
        assert!(tete.starts_with("HTTP/1.1 200"), "{tete}");
        assert!(tete.contains("content-type: text/event-stream"), "{tete}");
        assert!(connexion.message(Duration::from_secs(5)), "premier message");
        connexion
    }

    /// Vrai si un message de changement pas encore vu arrive avant `delai`.
    pub fn message(&mut self, delai: Duration) -> bool {
        let suivant = self.flux.guetter(self.lu, MESSAGE, delai);
        self.lu = suivant.unwrap_or(self.lu);
        suivant.is_some()
    }

    /// Attend que plus aucun changement ne soit annoncé pendant `silence`.
    pub fn calme(&mut self, silence: Duration) {
        let limite = Instant::now() + Duration::from_secs(10);
        while self.message(silence) {
            assert!(Instant::now() < limite, "des messages sans fin");
        }
    }

    /// Attend la fin du flux, sans aucun autre message.
    pub fn flux_ferme(&mut self) {
        self.flux.attendre(self.lu, "\r\n0\r\n\r\n");
        assert!(!self.message(Duration::ZERO), "{}", self.flux.texte());
    }

    /// Tout ce qui a été reçu.
    pub fn recu(&self) -> String {
        self.flux.texte()
    }

    /// Demande la page sur cette connexion ; la réponse, lue jusqu'à `fin`.
    pub fn demander(&mut self, fin: &str) -> String {
        let depuis = self.flux.octets.len();
        assert!(
            self.envoyer("GET / HTTP/1.1\r\nHost: localhost\r\n\r\n"),
            "requête"
        );
        self.flux.attendre(depuis, fin)
    }

    /// Envoie ce texte, même inachevé ; faux si la connexion ne l'accepte plus.
    pub fn envoyer(&mut self, texte: &str) -> bool {
        self.entree.write_all(texte.as_bytes()).is_ok()
    }

    /// Vrai une fois la connexion fermée par Kabiri : openssl s'arrête alors.
    pub fn fermee(&mut self) -> bool {
        self.processus.try_wait().expect("openssl").is_some()
    }
}

impl Drop for Connexion {
    fn drop(&mut self) {
        arreter(&mut self.processus);
    }
}

/// Ce qu'a noté le faux claude, une fois la session en cours.
pub struct Appel(pub PathBuf);

impl Appel {
    pub fn attendre(dossier: PathBuf) -> Self {
        attendre_que("claude en cours", || dossier.join("pid").exists());
        Self(dossier)
    }

    pub fn lire(&self, nom: &str) -> String {
        fs::read_to_string(self.0.join(nom)).expect("noté par le faux claude")
    }

    pub fn arguments(&self) -> Vec<String> {
        let texte = self.lire("arguments");
        texte.split_terminator('\0').map(String::from).collect()
    }

    /// Les réglages passés à la session.
    pub fn reglages(&self) -> Value {
        serde_json::from_str(&self.option("--settings")).expect("JSON")
    }

    /// La valeur qui suit cette option.
    pub fn option(&self, nom: &str) -> String {
        let arguments = self.arguments();
        let position = arguments.iter().position(|a| a == nom);
        arguments[position.unwrap_or_else(|| panic!("{nom} absent")) + 1].clone()
    }

    pub fn variable(&self, nom: &str) -> Option<String> {
        self.lire("environnement")
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{nom}=")).map(String::from))
    }

    /// Ajoute ce texte à la sortie de la session, avant sa fin.
    pub fn ecrire_au_flux(&self, texte: &str) {
        let flux = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(self.0.join("flux"));
        flux.and_then(|mut flux| flux.write_all(texte.as_bytes()))
            .expect("flux");
    }

    /// Laisse la session finir avec cette sortie.
    pub fn finir(&self, sortie: &str) {
        fs::write(self.0.join("fin.tmp"), sortie).expect("fin");
        fs::rename(self.0.join("fin.tmp"), self.0.join("fin")).expect("fin");
    }

    /// Le faux claude et son processus enfant.
    pub fn processus(&self) -> [String; 2] {
        ["pid", "enfant"].map(|nom| self.lire(nom).trim().to_string())
    }
}

/// `kabiri mcp`, lancé et interrogé comme Claude Code le fait.
pub struct Relais {
    processus: Child,
    entree: ChildStdin,
    lignes: Receiver<String>,
}

impl Relais {
    pub fn lancer(dossier: &Path, programme: &str, arguments: &[&str]) -> Self {
        let mut commande = Command::new(programme);
        commande.args(arguments).current_dir(dossier);
        Self::de(commande)
    }

    fn de(mut commande: Command) -> Self {
        let mut processus = commande
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("lancement du relais");
        Self {
            entree: processus.stdin.take().expect("entrée du relais"),
            lignes: lire_lignes(&mut processus),
            processus,
        }
    }

    /// Celui que la session en cours a reçu dans `--mcp-config`.
    pub fn de_la_session(appel: &Appel) -> Self {
        let conf: Value = serde_json::from_str(&appel.option("--mcp-config")).expect("JSON");
        let serveur = &conf["mcpServers"]["kabiri"];
        let arguments = serveur["args"].as_array().expect("arguments");
        let arguments: Vec<&str> = arguments.iter().filter_map(Value::as_str).collect();
        let programme = serveur["command"].as_str().expect("programme");
        // Comme Claude Code le lance : là où la session travaille, avec ses variables.
        let mut commande = Command::new(programme);
        commande.args(&arguments);
        dans_la_session(&mut commande, appel);
        Self::de(commande)
    }

    pub fn envoyer(&mut self, message: Value) {
        writeln!(self.entree, "{message}").expect("écriture au relais");
    }

    pub fn recevoir(&mut self) -> Value {
        let ligne = self.lignes.recv_timeout(Duration::from_secs(10));
        serde_json::from_str(&ligne.expect("réponse du relais")).expect("JSON")
    }

    pub fn appeler(&mut self, id: u64, outil: &str, entree: Value) {
        let arguments = json!({"tool_name": outil, "input": entree});
        self.appel_de_l_agent(id, "demander", arguments);
    }

    /// L'appel de l'outil `nom` du relais.
    pub fn appel_de_l_agent(&mut self, id: u64, nom: &str, arguments: Value) {
        self.envoyer(json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": {"name": nom, "arguments": arguments}}));
    }

    /// Appelle `proposer` : le texte rendu à l'agent, et si c'est une erreur.
    pub fn proposer(&mut self, arguments: Value) -> (String, bool) {
        self.appel_de_l_agent(9, "proposer", arguments);
        let reponse = self.recevoir();
        assert_eq!(reponse["id"], 9, "{reponse}");
        let resultat = &reponse["result"];
        let texte = resultat["content"][0]["text"].as_str().expect("texte");
        (texte.to_string(), resultat["isError"] == true)
    }

    /// La décision rendue à l'appel `id`.
    pub fn decision(&mut self, id: u64) -> Value {
        let reponse = self.recevoir();
        assert_eq!(reponse["id"], id, "{reponse}");
        let texte = reponse["result"]["content"][0]["text"].as_str();
        serde_json::from_str(texte.expect("texte")).expect("décision")
    }
}

impl Drop for Relais {
    fn drop(&mut self) {
        let _ = self.processus.kill();
        let _ = self.processus.wait();
    }
}

/// Une lecture de la page dans `/donnees/`.
pub fn donnees(projet: &Projet, nom: &str) -> Value {
    let reponse = projet.requete_retenue(&format!("/donnees/{nom}.json"), &[]);
    assert_eq!(reponse.statut, 200, "{}", reponse.corps);
    serde_json::from_str(&reponse.corps).expect("JSON")
}

/// Ce qui retient les tickets, d'après la page.
pub fn attente(projet: &Projet) -> Value {
    donnees(projet, "traitement")["attente"].clone()
}

/// L'avis, sans son début en gras, quand le kanban est illisible.
pub const KANBAN_ILLISIBLE: &str = "Le fichier .kabiri/factory/suivis/kanban.json est illisible. Corrige-le ou restaure-le\u{a0}: la page se mettra à jour seule.";

/// Les choix de MCP du projet.
pub const CHOIX_MCP: &str = ".kabiri/mcp.json";
/// Ce que dit Kabiri de choix de MCP illisibles.
pub const MCP_ILLISIBLE: &str = "Le fichier .kabiri/mcp.json est illisible. Corrige-le ou supprime-le : sans lui, tous les MCP sont actifs dans les sessions et aucun n'est donné aux agents.";

/// La réponse de ce que la page lit du traitement, refus compris.
pub fn lire_traitement(projet: &Projet) -> (u16, Value) {
    let reponse = projet.requete_retenue("/donnees/traitement.json", &[]);
    let valeur = serde_json::from_str(&reponse.corps).expect("JSON");
    (reponse.statut, valeur)
}

/// Écrit un fichier du projet, dossiers compris.
pub fn ecrire(projet: &Projet, nom: &str, contenu: &str) {
    let fichier = projet.dossier.join(nom);
    fs::create_dir_all(fichier.parent().expect("parent")).expect("dossier");
    fs::write(fichier, contenu).expect("fichier");
}

/// `suivi.sh …` de la factory, comme un script d'une session le lance.
pub fn suivi_sh(projet: &Projet, arguments: &[&str], session: Option<&str>) {
    // Sans mémoire, le script remonterait jusqu'à celle du dépôt de Kabiri.
    fs::create_dir_all(projet.memoire("factory")).expect("mémoire");
    let mut commande = Command::new("bash");
    commande
        .env_remove("KABIRI_PROJET")
        .arg(SUIVI_SH)
        .args(arguments)
        .current_dir(&projet.dossier)
        .env("CLAUDE_CONFIG_DIR", projet.cache.join("claude"))
        .env("KABIRI_PROGRAMME", KABIRI);
    if let Some(session) = session {
        commande.env("CLAUDE_CODE_SESSION_ID", session);
    }
    reussie(commande.output().expect("suivi.sh"));
}

/// Le suivi de la commande en cours.
pub fn suivi(projet: &Projet) -> Value {
    let texte = fs::read_to_string(projet.memoire("factory/suivis/suivi.json")).expect("suivi");
    serde_json::from_str(&texte).expect("JSON")
}

/// Un appel au modèle dans la transcription de la session, puis une étape, comme la session
/// l'écrit : le suivi en tire le coût.
pub fn depenser(projet: &Projet, session: &Appel, etape: &str) {
    let id = session.option("--session-id");
    let date = suivi(projet)["debut"].as_str().expect("début").to_string();
    transcrire(projet, &id, &date);
    suivi_sh(projet, &["étape", etape, "en-cours"], Some(&id));
}

/// La transcription de la session `id`, avec un appel au modèle à cette date.
pub fn transcrire(projet: &Projet, id: &str, date: &str) {
    let dossier = projet.cache.join("claude/projects/p");
    fs::create_dir_all(&dossier).expect("transcriptions");
    let ligne = format!(
        r#"{{"timestamp":"{date}","message":{{"id":"m1","model":"claude-opus-4-8","usage":{{"input_tokens":100000,"output_tokens":10000}}}}}}"#
    );
    fs::write(dossier.join(format!("{id}.jsonl")), ligne + "\n").expect("transcription");
}

/// Ajoute un message à un fichier des transcriptions de cette session, `""` étant la principale.
pub fn ecrire_message(projet: &Projet, session: &Appel, suffixe: &str, message: &str) -> PathBuf {
    let ligne = json!({"type": "assistant", "timestamp": "2026-01-02T10:00:00Z",
        "message": {"content": [{"type": "text", "text": message}]}});
    ajouter_a_la_transcription(projet, session, suffixe, &ligne)
}

/// Écrit dans la conversation principale la limite de 5 h, qui finit à `retour`, en secondes
/// Unix : les champs utiles d'une vraie ligne (DEC-073).
pub fn ecrire_limite(projet: &Projet, session: &Appel, retour: i64) {
    let ligne = json!({"isSidechain": false, "type": "assistant", "apiError": "usage_limit_reached",
        "quotaLimits": {"status": "rejected", "resetsAt": retour, "rateLimitType": "five_hour"},
        "error": "rate_limit", "isApiErrorMessage": true});
    ajouter_a_la_transcription(projet, session, ".jsonl", &ligne);
}

/// Écrit dans la conversation principale une erreur d'API, autre qu'une limite.
pub fn ecrire_erreur(projet: &Projet, session: &Appel, texte: &str) {
    let ligne = json!({"isSidechain": false, "type": "assistant", "isApiErrorMessage": true,
        "message": {"content": [{"type": "text", "text": texte}]}});
    ajouter_a_la_transcription(projet, session, ".jsonl", &ligne);
}

/// Écrit dans la conversation principale un tour que Claude a fini.
pub fn ecrire_fin_de_tour(projet: &Projet, session: &Appel) {
    let ligne = json!({"isSidechain": false, "type": "assistant",
        "message": {"stop_reason": "end_turn", "content": [{"type": "text", "text": "Fini."}]}});
    ajouter_a_la_transcription(projet, session, ".jsonl", &ligne);
}

fn ajouter_a_la_transcription(
    projet: &Projet,
    session: &Appel,
    suffixe: &str,
    ligne: &Value,
) -> PathBuf {
    // Relancée, la session garde sa conversation.
    let reprise = session.arguments().iter().any(|a| a == "--resume");
    let id = session.option(if reprise { "--resume" } else { "--session-id" });
    let fichier = projet
        .cache
        .join(format!("claude/projects/p/{id}{suffixe}"));
    fs::create_dir_all(fichier.parent().expect("parent")).expect("dossier");
    let avant = fs::read_to_string(&fichier).unwrap_or_default();
    fs::write(&fichier, format!("{avant}{ligne}\n")).expect("transcription");
    fichier
}

/// Le retour d'une limite, loin dans l'avenir : le 2100-01-01 à 00:00:00 UTC.
pub const RETOUR_LOINTAIN: i64 = 4_102_444_800;

/// Le retour d'une limite dans ces secondes : en secondes Unix, et tel que la pause l'écrit.
pub fn retour_dans(secondes: u64) -> (i64, String) {
    let retour = time::OffsetDateTime::now_utc() + Duration::from_secs(secondes);
    let date = Command::new("date")
        .args(["-u", "-d", &format!("@{}", retour.unix_timestamp())])
        .arg("+%Y-%m-%dT%H:%M:%SZ")
        .output();
    let date = reussie(date.expect("date")).trim().to_string();
    (retour.unix_timestamp(), date)
}

/// La marge de reprise d'une limite, réduite à une milliseconde.
pub const SANS_MARGE: &[(&str, &str)] = &[("KABIRI_MARGE_DE_REPRISE", "1")];

/// Coupe cette session par la limite de 5 h, qui finit dans moins de 3 s : la limite telle que
/// la page la donne, et son retour en secondes Unix.
pub fn couper_a_la_limite(projet: &Projet, session: &Appel) -> (Value, i64) {
    let (retour, fin) = retour_dans(3);
    ecrire_limite(projet, session, retour);
    (json!({"nom": "Limite de 5 h atteinte", "fin": fin}), retour)
}

/// Laisse passer l'heure de retour : la session de ce rang n'est pas lancée.
pub fn rien_apres_le_retour(projet: &Projet, retour: i64, rang: usize) {
    while time::OffsetDateTime::now_utc().unix_timestamp() <= retour {
        sleep(Duration::from_millis(50));
    }
    aucune_session(projet, rang);
}

/// Fait lancer à cette session une commande, dans son propre groupe : ses trois processus.
pub fn avec_une_commande(appel: &Appel) -> Vec<String> {
    fs::write(appel.0.join("commande"), "").expect("commande demandée");
    let lancee = appel.0.join("commande.pid");
    attendre_que("commande lancée", || lancee.exists());
    let mut processus = appel.processus().to_vec();
    processus.push(appel.lire("commande.pid").trim().to_string());
    assert!(processus.iter().all(|p| vit(p)), "{processus:?}");
    processus
}

/// Le processus tourne encore.
pub fn vit(pid: &str) -> bool {
    // Un processus mort pas encore recueilli est à l'état Z.
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|etat| !etat.rsplit(')').next().unwrap_or("").starts_with(" Z"))
}

/// Un rapport de revue, avec ses constats critiques puis majeurs, et un mineur.
pub fn revue(projet: &Projet, fichier: &str, verdict: &str, critiques: &[&str], majeurs: &[&str]) {
    let table = |ids: &[&str]| {
        let lignes: String = ids
            .iter()
            .map(|id| {
                format!(
                    "| {id} | Sécurité | **Défaut {id}.** Avec `a \\| b` et <b>$HOME</b>. | \
                     `x.js:1` | Corriger {id}. | S |\n"
                )
            })
            .collect();
        format!(
            "| ID | Aspect | Constat | Preuve | Évolution recommandée | Effort (S/M/L) |\n\
             |---|---|---|---|---|---|\n{lignes}"
        )
    };
    let md = format!(
        "# Revue — Essai (v0.1.0)\nDate: 2026-01-02 · Produit: demo · Commit: abc · \
         Périmètre: dépôt entier\nVerdict: {verdict}\n\n## Synthèse\nBref.\n\n\
         | Aspect | Critique |\n|---|---|\n\n## Constats\n### Critique\n{}### Majeure\n{}\
         ### Mineure\n{}### Info\nAucun constat.\n\n## Points solides\nTout.\n",
        table(critiques),
        table(majeurs),
        table(&["M-01"])
    );
    let dossier = projet.memoire("reviews");
    fs::create_dir_all(&dossier).expect("reviews");
    fs::write(dossier.join(fichier), md).expect("rapport");
}

/// `git` à la racine du projet, qui doit réussir.
pub fn git(projet: &Projet, args: &[&str]) {
    let statut = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .current_dir(&projet.dossier)
        .status()
        .expect("git");
    assert!(statut.success(), "git {args:?}");
}

/// Un fichier de code, dans un dépôt à la racine du projet avec un premier commit.
pub fn avec_du_code(projet: &Projet) {
    ecrire(projet, "main.rs", "fn main() {}\n");
    git(projet, &["init", "--quiet"]);
    git(projet, &["add", "main.rs"]);
    git(projet, &["commit", "--quiet", "-m", "socle"]);
}

/// Contenu et droit d'exécution de chaque fichier sous `racine`.
pub fn fichiers(racine: &Path) -> BTreeMap<String, (Vec<u8>, bool)> {
    let mut trouves = BTreeMap::new();
    let mut a_lire = vec![racine.to_path_buf()];
    while let Some(dossier) = a_lire.pop() {
        for entree in std::fs::read_dir(&dossier).expect("dossier") {
            let chemin = entree.expect("entrée").path();
            if chemin.is_dir() {
                a_lire.push(chemin);
                continue;
            }
            let nom = chemin.strip_prefix(racine).expect("sous la racine");
            let droits = std::fs::metadata(&chemin).expect("droits").permissions();
            trouves.insert(
                nom.to_string_lossy().into_owned(),
                (
                    std::fs::read(&chemin).expect("contenu"),
                    droits.mode() & 0o100 != 0,
                ),
            );
        }
    }
    trouves
}

/// Les fichiers que doit avoir la copie de la factory jointe : ceux du plugin, le manifeste à la
/// version de Kabiri.
pub fn factory_attendue() -> BTreeMap<String, (Vec<u8>, bool)> {
    const MANIFESTE: &str = ".claude-plugin/plugin.json";
    let mut attendu = fichiers(&Path::new(env!("CARGO_MANIFEST_DIR")).join("factory/plugin"));
    let manifeste = attendu.get_mut(MANIFESTE).expect("manifeste");
    let texte = String::from_utf8(manifeste.0.clone()).expect("manifeste en UTF-8");
    let avant = texte
        .lines()
        .find(|ligne| ligne.trim_start().starts_with("\"version\""))
        .expect("version du plugin");
    let version = env!("CARGO_PKG_VERSION");
    manifeste.0 = texte
        .replace(avant, &format!("  \"version\": \"{version}\","))
        .into_bytes();
    attendu
}

/// Ce que la page lit de l'atelier.
pub fn atelier(projet: &Projet) -> Value {
    donnees(projet, "atelier")
}

/// Une action de la page refusée avec ce message.
pub fn refus((statut, corps): (u16, Value), message: &str) {
    assert_eq!((statut, &corps["erreur"]), (400, &json!(message)));
}

/// Un plan dont l'évolution a encore une tâche à faire.
pub const PLAN_A_FAIRE: &str = "Produit: demo\n\n## Tâches\n\n### T-001 — socle\nStatut: fait\n\n### T-002 — tri par durée\nStatut: à-faire\n";
pub const PLAN_FAIT: &str = "Produit: demo\n\n### T-001 — socle\nStatut: fait\n";

/// Une version taguée.
pub fn version(projet: &Projet, tag: &str) {
    git(projet, &["commit", "--quiet", "--allow-empty", "-m", tag]);
    git(projet, &["tag", tag]);
}

/// La livraison, comme la session la fait : le plan, un commit et son tag.
pub fn livrer(projet: &Projet) {
    ecrire(projet, ".kabiri/factory/plan.md", PLAN_FAIT);
    version(projet, "v0.1.0");
}

pub const FICHIER_KANBAN: &str = "factory/suivis/kanban.json";

/// Une action de la page : statut et réponse.
pub fn page(projet: &Projet, corps: &str) -> (u16, Value) {
    poster(projet, "/api/kanban", corps)
}

/// Sans le type JSON, même un corps valable n'est pas lu.
pub fn refuser_sans_type(projet: &Projet, chemin: &str, corps: &str) {
    let origine = origine(projet);
    let sans_type = ["-H", origine.as_str(), "--data-raw", corps];
    let reponse = projet.requete_retenue(chemin, &sans_type);
    assert_eq!(reponse.statut, 400, "{}", reponse.corps);
    assert!(
        reponse.corps.contains("requête illisible"),
        "{}",
        reponse.corps
    );
}

/// Un envoi de la page dont le corps, trop long pour la ligne de commande, part d'un fichier.
pub fn poster_gros(projet: &Projet, chemin: &str, corps: &str) -> Reponse {
    ecrire(projet, "corps.json", corps);
    let fichier = format!("@{}", projet.dossier.join("corps.json").display());
    let origine = origine(projet);
    // Sans « Expect », curl ne reçoit qu'une réponse, et non d'abord « 100 Continue ».
    let args = ["-H", &origine, "-H", TYPE_JSON, "-H", "Expect:"];
    let args = [args.as_slice(), &["--data-binary", &fichier]].concat();
    projet.requete_retenue(chemin, &args)
}

/// Active « Accepter automatiquement les recommandations ».
pub fn accepter_les_recommandations(projet: &Projet) {
    let active = r#"{"accepterRecommandations":true}"#;
    assert_eq!(poster(projet, "/api/reglages", active).0, 200);
}

/// Un envoi de la page à `chemin` : statut et réponse.
pub fn poster(projet: &Projet, chemin: &str, corps: &str) -> (u16, Value) {
    let origine = origine(projet);
    let reponse = projet.requete_retenue(
        chemin,
        &["-H", &origine, "-H", TYPE_JSON, "--data-raw", corps],
    );
    let valeur = serde_json::from_str(&reponse.corps).unwrap_or(Value::Null);
    (reponse.statut, valeur)
}

pub fn texte(projet: &Projet) -> String {
    fs::read_to_string(projet.memoire(FICHIER_KANBAN)).expect("kanban.json")
}

pub fn kanban(projet: &Projet) -> Value {
    serde_json::from_str(&texte(projet)).expect("kanban.json lisible")
}

pub fn ticket(projet: &Projet, id: u64) -> Value {
    let kanban = kanban(projet);
    let tickets = kanban["tickets"].as_array().expect("tickets");
    let trouve = tickets.iter().find(|t| t["id"] == id);
    trouve.expect("ticket").clone()
}

/// La sortie d'une commande réussie.
pub fn reussie(sortie: Output) -> String {
    let erreurs = String::from_utf8_lossy(&sortie.stderr);
    assert!(sortie.status.success(), "{erreurs}");
    String::from_utf8(sortie.stdout).expect("sortie en UTF-8")
}

/// Le message d'une commande refusée.
pub fn refusee(sortie: Output) -> String {
    assert_eq!(sortie.status.code(), Some(2), "{sortie:?}");
    String::from_utf8(sortie.stderr).expect("erreur en UTF-8")
}

/// Le `kanban.sh` que la consigne donne à la session.
pub fn script(appel: &Appel) -> PathBuf {
    let consigne = appel.option("--append-system-prompt");
    let (_, suite) = consigne.split_once("bash \"").expect("kanban.sh cité");
    PathBuf::from(suite.split_once('"').expect("fin du chemin").0)
}

/// Le dossier où la session travaille : le projet, ou sa copie.
pub fn courant(appel: &Appel) -> PathBuf {
    PathBuf::from(appel.lire("courant").trim_end())
}

/// Lance la commande là où la session travaille, avec son environnement.
pub fn dans_la_session<'a>(commande: &'a mut Command, appel: &Appel) -> &'a mut Command {
    let environnement = appel.lire("environnement");
    commande
        .current_dir(courant(appel))
        .env_clear()
        .envs(environnement.lines().filter_map(|l| l.split_once('=')))
}

/// `kanban.sh …` comme la session le lance : son environnement, à la racine de là où elle
/// travaille.
pub fn kanban_sh(appel: &Appel, arguments: &[&str]) -> String {
    let mut commande = Command::new("bash");
    commande.arg(script(appel)).args(arguments);
    let sortie = dans_la_session(&mut commande, appel).output();
    reussie(sortie.expect("kanban.sh"))
}

/// Le verdict de la session, puis sa fin.
pub fn verdict(appel: &Appel, arguments: &[&str]) {
    kanban_sh(appel, arguments);
    appel.finir(REUSSIE);
}

/// Ce qu'une session du faux claude répond quand elle réussit.
pub const REUSSIE: &str = r#"{"is_error": false, "result": "fini"}"#;
/// Plusieurs relectures du kanban : assez pour voir partir une session qui ne doit pas.
pub const CALME: Duration = Duration::from_millis(700);

pub fn projet() -> Projet {
    let projet = Projet::nouveau();
    fs::create_dir_all(projet.memoire("sessions")).expect("sessions");
    projet
}

/// Lance Kabiri ; `delai` : les secondes qu'un ticket passe dans « Prêt ».
pub fn lancer(projet: &Projet, delai: &str) -> Kabiri {
    lancer_et(projet, delai, &[])
}

/// Comme `lancer`, avec ces variables d'environnement en plus.
pub fn lancer_et(projet: &Projet, delai: &str, reglages: &[(&str, &str)]) -> Kabiri {
    let claude = projet.cache.join("claude");
    let mut tous = vec![
        ("KABIRI_DELAI", delai),
        // Ni les transcriptions de ce poste, ni le dépôt de Kabiri.
        ("CLAUDE_CONFIG_DIR", claude.to_str().expect("chemin")),
        ("GIT_CEILING_DIRECTORIES", env!("CARGO_MANIFEST_DIR")),
    ];
    tous.extend_from_slice(reglages);
    projet.lancer_avec(&tous)
}

/// La « minute » de la veille du Kabiri de `lancer_surveille`.
pub const MINUTE_DE_VEILLE: Duration = Duration::from_secs(1);

/// Comme `lancer`, sans délai, les délais d'un blocage raccourcis.
pub fn lancer_surveille(projet: &Projet) -> Kabiri {
    let minute = MINUTE_DE_VEILLE.as_millis().to_string();
    lancer_et(projet, "0", &[("KABIRI_MINUTE_DE_VEILLE", &minute)])
}

/// Les messages en alerte que montre « Développement ».
pub fn alertes(projet: &Projet) -> Vec<String> {
    let suivi = donnees(projet, "suivi");
    let messages = suivi["messages"].as_array().expect("messages");
    let alertes = messages.iter().filter(|m| m["niveau"] == "alerte");
    let texte = |m: &Value| m["texte"].as_str().expect("texte").to_string();
    alertes.map(texte).collect()
}

/// La cause d'un tour fini.
pub const TOUR_FINI: &str = "Claude s'est arrêté avant la fin";
/// Les messages d'un blocage, à sa relance puis à son arrêt.
pub const RELANCEE: &str = "Session bloquée : Claude s'est arrêté avant la fin. Kabiri la relance.";
pub const ARRETEE: &str = "Session bloquée : Claude s'est arrêté avant la fin, même après une relance. Kabiri l'a arrêtée.";

/// Ceux d'une session bloquée : le suivi a aussi ses propres alertes.
pub fn blocages(projet: &Projet) -> Vec<String> {
    let mut alertes = alertes(projet);
    alertes.retain(|texte| texte.starts_with("Session bloquée"));
    alertes
}

/// Bloque la session de ce rang, qui n'est pas celle d'un ticket, puis sa relance : la même
/// conversation, avec ce qui a été vu.
pub fn bloquer_deux_fois(projet: &Projet, rang: usize) {
    let premiere = session(projet, rang);
    ecrire_fin_de_tour(projet, &premiere);
    let relance = session(projet, rang + 1);
    assert_eq!(relance.option("--resume"), premiere.option("--session-id"));
    assert_eq!(
        relance.lire("entree"),
        "Kabiri a arrêté cette session, bloquée : Claude s'est arrêté avant la fin. Les commandes et les sous-agents en cours ont été arrêtés. Reprends là où tu en étais et finis."
    );
    ecrire_fin_de_tour(projet, &relance);
}

/// La session finit son tour, le travail fait, sans se fermer : arrêtée avec ses
/// processus.
pub fn bloquer_le_travail_fini(projet: &Projet, appel: &Appel) {
    let processus = avec_une_commande(appel);
    ecrire_fin_de_tour(projet, appel);
    attendre_que("session arrêtée", || !processus.iter().any(|p| vit(p)));
}

/// Un programme lancé à côté de Claude Code avec la marque des commandes de la session `id`.
pub fn marque(id: &str, programme: &str, arguments: &[&str]) -> Child {
    let mut commande = Command::new(programme);
    commande.args(arguments).env("KABIRI_COMMANDE", id);
    commande.stdout(Stdio::null()).stderr(Stdio::null());
    commande.spawn().expect("commande marquée")
}

/// Une action de la page, qui doit réussir.
pub fn agir(projet: &Projet, action: Value) {
    let (statut, corps) = page(projet, &action.to_string());
    assert_eq!(statut, 200, "{corps}");
}

pub fn attendre_statut(projet: &Projet, id: u64, statut: &str) {
    attendre_que(&format!("#{id} {statut}"), || {
        ticket(projet, id)["statut"] == statut
    });
}

/// La pause du traitement, `null` sans pause.
pub fn pause(projet: &Projet) -> Value {
    donnees(projet, "traitement")["pauses"][0].clone()
}

pub fn remettre_dans_pret(projet: &Projet, id: u64) {
    agir(
        projet,
        json!({"action": "deplacer", "id": id, "statut": "prêt"}),
    );
}

pub fn attendre_la_fin(kabiri: &mut Kabiri) {
    attendre_que("Kabiri tué", || !kabiri.tourne());
}

/// Un nouveau ticket à la fin de « Prêt ».
pub fn pret(projet: &Projet, champs: Value) {
    let mut action = champs;
    action["action"] = json!("creer");
    action["statut"] = json!("prêt");
    agir(projet, action);
}

pub fn demande(projet: &Projet, texte: &str) {
    pret(projet, json!({"texte": texte}));
}

pub fn continuer(projet: &Projet) -> (u16, Value) {
    page(projet, r#"{"action":"continuer"}"#)
}

/// Lève la pause dès qu'elle est là.
pub fn lever_la_pause(projet: &Projet) {
    attendre_que("pause levée", || continuer(projet).0 == 200);
}

pub fn dossier_de_session(projet: &Projet, rang: usize) -> PathBuf {
    projet.memoire(&format!("sessions/{rang}"))
}

/// La session de ce rang, une fois en cours.
pub fn session(projet: &Projet, rang: usize) -> Appel {
    Appel::attendre(dossier_de_session(projet, rang))
}

pub fn pas_de_session(projet: &Projet, rang: usize) {
    assert!(!dossier_de_session(projet, rang).exists(), "session {rang}");
}

/// Pour les cas où rien d'observable ne prouve que la session ne partira pas.
pub fn aucune_session(projet: &Projet, rang: usize) {
    sleep(CALME);
    pas_de_session(projet, rang);
}

/// Un projet où le faux claude tient les analyses en cours, à part des sessions.
pub fn projet_avec_analyses() -> Projet {
    let projet = projet();
    fs::create_dir_all(projet.memoire("faux-analyses")).expect("faux claude");
    projet
}

pub fn dossier_d_analyse(projet: &Projet, rang: usize) -> PathBuf {
    projet.memoire(&format!("faux-analyses/{rang}"))
}

/// L'analyse de ce rang, une fois en cours.
pub fn analyse(projet: &Projet, rang: usize) -> Appel {
    Appel::attendre(dossier_d_analyse(projet, rang))
}

/// Finit cette analyse, la demande dépendant de `depend_de`.
pub fn conclure_l_analyse(appel: &Appel, depend_de: &str) {
    let reponse = format!("Fait.\nDépend de: {depend_de}");
    appel.finir(&json!({"is_error": false, "result": reponse}).to_string());
}

/// Attend le résultat de l'analyse du ticket.
pub fn attendre_analyse(projet: &Projet, id: u64, etat: &str) {
    attendre_que(&format!("analyse de #{id} {etat}"), || {
        ticket(projet, id)["analyse"]["etat"] == etat
    });
}

/// Un plan avec une tâche à faire, et l'évolution « Trier par durée » dans l'historique.
pub fn evolution_inachevee(projet: &Projet) {
    ecrire(projet, ".kabiri/factory/plan.md", PLAN_A_FAIRE);
    ecrire(
        projet,
        ".kabiri/factory/suivis/historique.js",
        "demande({\"commande\": \"improve\", \"arguments\": \"Noter les plats\"});\n\
         demande({\"commande\": \"improve\", \"arguments\": \"Trier par durée\"});\n\
         demande({\"commande\": \"review\", \"arguments\": \"dépôt entier\"});\n",
    );
}

/// Règle « Développements en même temps » sur 1, pour les tests qui n'en mènent qu'un à la fois.
pub fn un_seul_developpement(projet: &Projet) {
    regler_les_developpements(projet, 1);
}

/// Écrit ce réglage de « Développements en même temps » dans le fichier du projet.
pub fn regler_les_developpements(projet: &Projet, places: u8) {
    let reglages = json!({"accepterRecommandations": false, "developpements": places});
    ecrire(projet, ".kabiri/reglages.json", &format!("{reglages}\n"));
}
