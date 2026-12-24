// Les noms des tests citent l'exigence et le critère d'acceptation qu'ils prouvent.
#![allow(non_snake_case)]

mod commun;

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use commun::{
    AUTRE, Connexion, DEMARRE, Projet, USAGE, acces, adresses_du_poste, attendre_que, convient,
    fixer,
};

const TROP_COURT: &str = "Mot de passe trop court : 8 caractères au moins. Rien n'a changé.";
const ENREGISTRE: &str = "Mot de passe enregistré. Les appareils connectés devront le saisir.";
const RETIRE: &str = "Mot de passe retiré. La page ne s'ouvre plus que sur ce poste.";
const CONSIGNE: &str = "Avant d'accepter le certificat, compare son empreinte SHA-256 à celle-ci :";

/// Les adresses sur lesquelles un programme écoute ce port, d'après le noyau.
fn ecoutes(port: u16) -> Vec<IpAddr> {
    let mut adresses = Vec::new();
    for table in ["/proc/net/tcp", "/proc/net/tcp6"] {
        let texte = std::fs::read_to_string(table).expect("table des connexions");
        for ligne in texte.lines().skip(1) {
            let champs: Vec<&str> = ligne.split_whitespace().collect();
            let (adresse, numero) = champs[1].split_once(':').expect("adresse");
            // « 0A » : en écoute.
            if champs[3] != "0A" || u16::from_str_radix(numero, 16) != Ok(port) {
                continue;
            }
            let octets: Vec<u8> = (0..adresse.len() / 8)
                .flat_map(|i| {
                    u32::from_str_radix(&adresse[i * 8..i * 8 + 8], 16)
                        .expect("adresse en hexadécimal")
                        .to_ne_bytes()
                })
                .collect();
            adresses.push(match <[u8; 4]>::try_from(octets.as_slice()) {
                Ok(v4) => IpAddr::from(v4),
                Err(_) => IpAddr::from(<[u8; 16]>::try_from(octets.as_slice()).expect("IPv6")),
            });
        }
    }
    adresses.sort();
    adresses
}

fn poste_seul() -> [IpAddr; 2] {
    [Ipv4Addr::LOCALHOST.into(), Ipv6Addr::LOCALHOST.into()]
}

fn ouvert_au_reseau(port: u16) -> bool {
    ecoutes(port).iter().any(IpAddr::is_unspecified) && TcpStream::connect((AUTRE, port)).is_ok()
}

/// La ligne du démarrage qui donne l'adresse du poste, vérifiée auprès du système.
fn adresse_annoncee(texte: &str, port: u16) -> String {
    let adresse = texte
        .lines()
        .find_map(|l| l.trim().strip_prefix("Depuis un autre appareil : https://"))
        .and_then(|reste| reste.strip_suffix(&format!(":{port}")))
        .unwrap_or_else(|| panic!("pas d'adresse du poste : {texte}"));
    assert!(
        adresses_du_poste().iter().any(|a| a == adresse),
        "{adresse}"
    );
    adresse.to_string()
}

/// L'empreinte SHA-256 du certificat que le serveur présente sur ce port, d'après openssl.
fn empreinte_presentee(port: u16) -> String {
    let script = format!(
        "openssl s_client -connect localhost:{port} </dev/null 2>/dev/null \
         | openssl x509 -noout -fingerprint -sha256"
    );
    let sortie = Command::new("sh")
        .args(["-c", &script])
        .output()
        .expect("lancement d'openssl");
    let texte = String::from_utf8(sortie.stdout).expect("empreinte");
    let (_, empreinte) = texte.trim().split_once('=').expect("empreinte du serveur");
    empreinte.to_string()
}

/// Vérifie les lignes d'un démarrage avec mot de passe, dans l'ordre ; rend l'empreinte.
fn empreinte_annoncee(lignes: &[&str], port: u16) -> String {
    let [tourne, appareil, consigne, empreinte, fin] = lignes else {
        panic!("cinq lignes attendues : {lignes:?}");
    };
    assert_eq!(*tourne, format!("Kabiri tourne : https://localhost:{port}"));
    adresse_annoncee(appareil, port);
    assert_eq!(*consigne, CONSIGNE);
    assert_eq!(*fin, DEMARRE);
    // Seule sur sa ligne, telle qu'openssl l'écrit pour le certificat reçu du serveur.
    assert_eq!(*empreinte, empreinte_presentee(port));
    empreinte.to_string()
}

fn contient(dossier: &Path, secret: &[u8]) -> Option<String> {
    for entree in std::fs::read_dir(dossier).expect("dossier") {
        let chemin = entree.expect("entrée").path();
        let trouve = if chemin.is_dir() {
            contient(&chemin, secret)
        } else {
            let octets = std::fs::read(&chemin).expect("fichier");
            octets
                .windows(secret.len())
                .any(|w| w == secret)
                .then(|| chemin.display().to_string())
        };
        if trouve.is_some() {
            return trouve;
        }
    }
    None
}

#[test]
fn REQ020_AC1_REQ029_AC3_sans_mot_de_passe_le_poste_seul_et_sans_rien_demander() {
    let projet = Projet::nouveau();

    let kabiri = projet.lancer(&[]);

    assert_eq!(ecoutes(projet.base), poste_seul());
    assert!(TcpStream::connect((AUTRE, projet.base)).is_err());
    assert_eq!(kabiri.lignes.len(), 2, "{:?}", kabiri.lignes);
    // L'adresse affichée suffit : aucune saisie, et ce navigateur est retenu.
    let adresse = projet.adresse_a_jeton(projet.base);
    assert_eq!(kabiri.lignes[0], format!("Kabiri tourne : {adresse}"));
    assert!(projet.page(projet.base).contains("<title>Kabiri</title>"));
}

#[test]
fn REQ020_AC2_AC6_AC7_saisie_cachee_puis_demarrage_ouvert_au_reseau() {
    let projet = Projet::nouveau();
    let secret = "Sésame-très-secret";
    let mut terminal = projet.terminal(&["--mot-de-passe"]);

    terminal.saisir(secret);
    terminal.attendre(DEMARRE);

    let texte = terminal.texte();
    assert!(
        texte.starts_with("Nouveau mot de passe (vide pour le retirer) : "),
        "{texte}"
    );
    assert!(texte.contains(&format!("{ENREGISTRE}\r\n")), "{texte}");
    assert!(!texte.contains(secret), "mot de passe affiché : {texte}");
    let demarrage = format!("Kabiri tourne : https://localhost:{}\r\n", projet.base);
    assert!(texte.find(ENREGISTRE) < texte.find(&demarrage), "{texte}");
    let adresse = adresse_annoncee(&texte, projet.base);
    assert!(ouvert_au_reseau(projet.base));
    let mut distante = Connexion::ouvrir(&projet, &adresse, projet.base);
    assert!(distante.demander("</html>").contains("<title>Connexion · "));

    // AC6 : ni argument, ni fichier ; une valeur en argument est refusée.
    assert_eq!(terminal.arguments()[1..], ["--mot-de-passe"]);
    for dossier in [&projet.dossier, &projet.cache] {
        assert_eq!(contient(dossier, secret.as_bytes()), None);
    }
    let droits = std::fs::metadata(projet.memoire("acces")).expect("accès");
    assert_eq!(droits.permissions().mode() & 0o777, 0o600);
    let (empreinte, _) = acces(&projet);
    assert!(empreinte.starts_with("$argon2id$"), "{empreinte}");
    assert!(convient(secret, &empreinte));
    let refus = projet.executer(&["--mot-de-passe", secret]);
    assert_eq!(refus.status.code(), Some(2));
    assert_eq!(String::from_utf8_lossy(&refus.stderr), USAGE);
}

#[test]
fn REQ029_AC1_AC2_AC6_empreinte_du_certificat_presente_au_demarrage() {
    let projet = Projet::nouveau();
    let port = projet.base;
    let mut terminal = projet.terminal(&["--mot-de-passe"]);
    terminal.saisir("un mot de passe");
    terminal.attendre(&format!("{DEMARRE}\r\n"));
    let texte = terminal.texte();
    let debut = texte.find("Kabiri tourne : ").expect("démarrage");
    let lignes: Vec<&str> = texte[debut..].lines().collect();
    let premiere = empreinte_annoncee(&lignes, port);
    drop(terminal);

    let relance = |projet: &Projet| {
        let kabiri = projet.lancer(&[]);
        let lignes: Vec<&str> = kabiri.lignes.iter().map(String::as_str).collect();
        empreinte_annoncee(&lignes, port)
    };
    assert_eq!(relance(&projet), premiere);

    for nom in ["cle.pem", "certificat.pem"] {
        std::fs::remove_file(projet.memoire(nom)).expect("certificat à recréer");
    }
    assert_ne!(relance(&projet), premiere);
}

#[test]
fn REQ020_AC3_AC7_moins_de_huit_caracteres_refuse_et_rien_ne_change() {
    let projet = Projet::nouveau();
    // Sept caractères, quatorze octets.
    for court in ["abcdefg", "ééééééé"] {
        let (code, texte) = fixer(&projet, court);
        assert_eq!(code, Some(1), "{texte}");
        assert!(texte.contains(&format!("{TROP_COURT}\r\n")), "{texte}");
        assert!(!texte.contains("Kabiri tourne"), "{texte}");
        assert!(!projet.memoire("").exists());
    }

    std::fs::create_dir(projet.memoire("")).expect("mémoire");
    std::fs::write(projet.memoire("acces"), "ancien\njeton\n").expect("accès");
    let (code, texte) = fixer(&projet, "abcdefg");
    assert_eq!(code, Some(1), "{texte}");
    assert_eq!(acces(&projet), ("ancien".into(), "jeton".into()));
}

#[test]
fn REQ020_AC4_AC5_AC7_AC13_reseau_ouvert_puis_ferme_sans_relancer() {
    let projet = Projet::nouveau();
    let port = projet.base;
    let mut kabiri = projet.lancer(&[]);
    let mut locale = Connexion::ouvrir(&projet, "localhost", port);
    locale.demander("</html>");

    // Huit caractères : la longueur minimale.
    let (code, texte) = fixer(&projet, "12345678");
    assert_eq!(code, Some(0), "{texte}");
    assert!(texte.contains(&format!("{ENREGISTRE}\r\n")), "{texte}");
    assert!(!texte.contains("Kabiri tourne"), "{texte}");
    attendre_que("réseau ouvert", || ouvert_au_reseau(port));
    assert!(locale.demander("</html>").contains("200 OK"));
    let (premiere, premier_jeton) = acces(&projet);
    assert!(convient("12345678", &premiere));

    assert_eq!(fixer(&projet, "un autre mot").0, Some(0));
    let (seconde, second_jeton) = acces(&projet);
    assert!(convient("un autre mot", &seconde));
    assert!(!convient("12345678", &seconde));
    assert_ne!(premier_jeton, second_jeton);

    let adresses = adresses_du_poste();
    let adresse = adresses.first().expect("poste en réseau");
    let mut distante = Connexion::ouvrir(&projet, adresse, port);
    assert!(distante.demander("</html>").contains("200 OK"));

    let (code, texte) = fixer(&projet, "");
    assert_eq!(code, Some(0), "{texte}");
    // La confirmation, puis sur la ligne suivante l'adresse à jeton, et rien d'autre.
    let adresse_du_jeton = projet.adresse_a_jeton(port);
    let fin = format!("{RETIRE}\r\nKabiri tourne déjà : {adresse_du_jeton}\r\n");
    assert!(texte.ends_with(&fin), "{texte}");
    assert!(!projet.memoire("acces").exists());
    attendre_que("réseau fermé", || ecoutes(port) == poste_seul());
    assert!(TcpStream::connect((AUTRE, port)).is_err());
    // La connexion venue du réseau, restée ouverte, ne donne plus rien.
    let refus = distante.demander("Accès au réseau fermé.");
    assert!(refus.contains("403 Forbidden"), "{refus}");
    assert!(!refus.contains("<title>"), "{refus}");
    // L'adresse affichée ouvre la page sur le poste.
    let chemin = format!("/?jeton={}", projet.jeton());
    let ouverture = projet.requete("localhost", &chemin, &[]);
    assert_eq!(ouverture.statut, 303);
    assert!(ouverture.entete("set-cookie").is_some());
    // La session du poste continue, et le programme n'a pas été relancé.
    assert!(locale.demander("</html>").contains("200 OK"));
    assert!(projet.page(port).contains("<title>Kabiri</title>"));
    assert!(kabiri.tourne());
}

#[test]
fn REQ020_AC14_REQ001_AC1_AC6_avec_un_mot_de_passe_aucune_ligne_ne_donne_le_jeton() {
    let projet = Projet::nouveau();
    let mut premier = projet.terminal(&["--mot-de-passe"]);
    premier.saisir("un mot de passe");
    premier.attendre(DEMARRE);
    // Tiré quand même : la page s'ouvrira avec lui si le mot de passe est retiré.
    assert_eq!(projet.jeton().len(), 64);

    let demarrage = premier.texte();
    assert!(!demarrage.contains("?jeton="), "{demarrage}");
    let adresse = format!("https://localhost:{}", projet.base);
    assert!(
        demarrage.contains(&format!("Kabiri tourne : {adresse}\r\n")),
        "{demarrage}"
    );
    adresse_annoncee(&demarrage, projet.base);

    let second = projet.executer(&[]);
    assert_eq!(second.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&second.stdout),
        format!("Kabiri tourne déjà : {adresse}\n")
    );
    let (code, texte) = fixer(&projet, "un autre mot");
    assert_eq!(code, Some(0), "{texte}");
    assert!(!texte.contains("?jeton="), "{texte}");
}

#[test]
fn REQ020_AC4_adresse_reseau_prise_la_page_reste_servie_et_l_echec_est_dit() {
    let projet = Projet::nouveau();
    let port = projet.base;
    let mut premier = projet.terminal(&["--mot-de-passe"]);
    premier.saisir("");
    premier.attendre(DEMARRE);
    let autre = TcpListener::bind((AUTRE, port)).expect("adresse à occuper");

    assert_eq!(fixer(&projet, "12345678").0, Some(0));

    premier.attendre("Impossible de changer l'accès au réseau : ");
    assert!(projet.page(port).contains("<title>Connexion · "));

    // L'adresse libérée, un nouveau mot de passe ouvre le réseau.
    drop(autre);
    assert_eq!(fixer(&projet, "un autre mot").0, Some(0));
    attendre_que("réseau ouvert", || ouvert_au_reseau(port));
}

#[test]
fn REQ020_AC2_sans_terminal_la_saisie_est_refusee() {
    let projet = Projet::nouveau();
    // Sans terminal de contrôle : `setsid` détache Kabiri de celui des tests.
    let sortie = projet.executer_detache(&["--mot-de-passe"]);

    assert_eq!(sortie.status.code(), Some(1));
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert!(
        erreur.starts_with("Impossible de demander le mot de passe : "),
        "{erreur}"
    );
    assert!(!projet.memoire("").exists());
}
