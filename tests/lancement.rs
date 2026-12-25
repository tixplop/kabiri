// Les noms des tests citent l'exigence et le critère d'acceptation qu'ils prouvent.
#![allow(non_snake_case)]

mod commun;

use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Output};
use std::thread::sleep;
use std::time::Duration;

use commun::{Projet, USAGE, est_libre, lire_lignes, occuper, ports_libres};

fn texte(octets: &[u8]) -> String {
    String::from_utf8_lossy(octets).into_owned()
}

fn annonce(projet: &Projet, port: u16) -> [String; 2] {
    [
        format!("Kabiri tourne : {}", projet.adresse_a_jeton(port)),
        "Ctrl+C pour l'arrêter.".to_string(),
    ]
}

fn assert_deja_lance(sortie: &Output, attendu: &str) {
    assert_eq!(sortie.status.code(), Some(0), "{}", texte(&sortie.stderr));
    assert_eq!(texte(&sortie.stdout), attendu);
}

fn droits(projet: &Projet, nom: &str) -> u32 {
    let infos = std::fs::metadata(projet.memoire(nom)).expect("fichier de la mémoire");
    infos.permissions().mode() & 0o777
}

fn elargir(projet: &Projet, nom: &str, mode: u32) {
    std::fs::set_permissions(projet.memoire(nom), std::fs::Permissions::from_mode(mode))
        .expect("droits");
}

fn pris(pris: u16, servi: u16) -> String {
    format!("Le port {pris} est pris : page sur {servi} pour cette fois.")
}

#[test]
fn REQ001_AC1_dossier_vide_cree_la_memoire_et_sert_la_page_en_https() {
    let projet = Projet::nouveau();
    assert!(!projet.memoire("").exists());

    let kabiri = projet.lancer(&[]);

    assert!(projet.memoire("").is_dir());
    assert_eq!(kabiri.lignes, annonce(&projet, projet.base));
    assert!(projet.page(projet.base).contains("<title>Kabiri</title>"));
    let en_clair = Command::new("curl")
        .args(["--silent", "--fail", "--max-time", "5"])
        .arg(format!("http://localhost:{}/", projet.base))
        .status()
        .expect("lancement de curl");
    assert!(!en_clair.success(), "la page ne doit pas répondre en http");
    let jeton = projet.jeton();
    assert_eq!(jeton.len(), 64, "{jeton}");
    assert!(jeton.bytes().all(|o| o.is_ascii_hexdigit()), "{jeton}");
}

#[test]
fn REQ001_AC2_certificat_cree_une_fois_et_cle_reservee_a_l_utilisateur() {
    let projet = Projet::nouveau();
    let lire = |nom: &str| std::fs::read(projet.memoire(nom)).expect("fichier de la mémoire");
    assert!(!projet.memoire("certificat.pem").exists());

    let premier = projet.lancer(&[]);
    let (certificat, cle) = (lire("certificat.pem"), lire("cle.pem"));
    assert_eq!(droits(&projet, "cle.pem"), 0o600);
    drop(premier);

    // Des droits élargis entre deux lancements sont resserrés.
    elargir(&projet, "cle.pem", 0o644);
    let _second = projet.lancer(&[]);

    assert_eq!(lire("certificat.pem"), certificat);
    assert_eq!(lire("cle.pem"), cle);
    assert_eq!(droits(&projet, "cle.pem"), 0o600);
    projet.page(projet.base);
}

#[test]
fn REQ001_AC7_dossier_de_la_memoire_reserve_a_l_utilisateur() {
    let projet = Projet::nouveau();
    assert!(!projet.memoire("").exists());

    let premier = projet.lancer(&[]);
    assert_eq!(droits(&projet, ""), 0o700);
    drop(premier);

    // Un dossier ouvert aux autres est refermé au lancement suivant.
    elargir(&projet, "", 0o755);
    let _second = projet.lancer(&[]);
    assert_eq!(droits(&projet, ""), 0o700);
}

#[test]
fn REQ001_AC3_git_ne_voit_rien_de_la_memoire() {
    let projet = Projet::nouveau();
    let git = |args: &[&str]| {
        let sortie = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .current_dir(&projet.dossier)
            .output()
            .expect("lancement de git");
        assert!(sortie.status.success(), "{}", texte(&sortie.stderr));
        texte(&sortie.stdout)
    };
    let fichiers = [
        ("README.md", "# Projet\n"),
        (".gitignore", "cible/\n"),
        ("LICENSE", "libre\n"),
    ];
    for (nom, contenu) in fichiers {
        std::fs::write(projet.dossier.join(nom), contenu).expect("fichier du projet");
    }
    git(&["init", "--quiet"]);
    git(&["add", "-A"]);
    git(&["commit", "--quiet", "-m", "départ"]);

    let _kabiri = projet.lancer(&[]);

    assert_eq!(git(&["status", "--porcelain"]), "");
    git(&["add", "-A"]);
    assert_eq!(git(&["status", "--porcelain"]), "");
    for (nom, contenu) in fichiers {
        let lu = std::fs::read_to_string(projet.dossier.join(nom)).expect("fichier du projet");
        assert_eq!(lu, contenu, "{nom} modifié");
    }
    let ignore = std::fs::read_to_string(projet.memoire(".gitignore")).expect(".gitignore");
    assert_eq!(ignore, "*\n");
}

#[test]
fn REQ001_AC5_second_lancement_donne_l_adresse_sans_second_serveur() {
    let projet = Projet::nouveau();
    // Le premier tourne ailleurs que sur le port retenu : c'est son adresse qui compte.
    std::fs::create_dir(projet.memoire("")).expect("mémoire");
    std::fs::write(projet.memoire("port"), format!("{}\n", projet.base)).expect("port");
    let _autre = occuper(projet.base);
    let _premier = projet.lancer(&[]);
    let servi = projet.base + 1;
    let certificat = std::fs::read(projet.memoire("certificat.pem")).expect("certificat");

    let second = projet.executer(&[]);

    assert_deja_lance(
        &second,
        &format!("Kabiri tourne déjà : {}\n", projet.adresse_a_jeton(servi)),
    );
    assert!(est_libre(projet.base + 2), "un second serveur écoute");
    assert_eq!(projet.port_retenu(), projet.base);
    assert_eq!(
        std::fs::read(projet.memoire("certificat.pem")).expect("certificat"),
        certificat
    );
    projet.page(servi);
}

#[test]
fn REQ001_AC5_deux_lancements_simultanes_donnent_un_seul_serveur() {
    let projet = Projet::nouveau();
    let mut enfants = [projet.demarrer(&[]), projet.demarrer(&[])];
    let premieres = enfants.each_mut().map(|enfant| {
        let lignes = lire_lignes(enfant);
        lignes.recv_timeout(Duration::from_secs(10))
    });

    // Le jeton n'est connu qu'une fois le projet lancé.
    let deja = format!(
        "Kabiri tourne déjà : {}",
        projet.adresse_a_jeton(projet.base)
    );
    let second = usize::from(premieres[1].as_ref() == Ok(&deja));
    let fin_du_second = enfants[second].wait().expect("fin du second");
    let premier_tourne = enfants[1 - second].try_wait().expect("état du premier");
    for enfant in &mut enfants {
        let _ = enfant.kill();
        let _ = enfant.wait();
    }

    assert_eq!(premieres[second], Ok(deja));
    assert_eq!(
        premieres[1 - second],
        Ok(annonce(&projet, projet.base)[0].clone())
    );
    assert_eq!(fin_du_second.code(), Some(0));
    assert_eq!(premier_tourne, None, "le premier s'est arrêté");
}

#[test]
fn REQ001_AC6_le_terminal_affiche_les_messages_de_lancement() {
    let projet = Projet::nouveau();

    let premier = projet.lancer(&[]);
    assert_eq!(premier.lignes, annonce(&projet, projet.base));

    let adresse = projet.adresse_a_jeton(projet.base);
    let deja = format!("Kabiri tourne déjà : {adresse}\n");
    assert_deja_lance(&projet.executer(&[]), &deja);

    let autre_port = (projet.base + 2).to_string();
    assert_deja_lance(
        &projet.executer(&["--port", &autre_port]),
        &format!("{deja}Pour changer de port ou de mode, arrête-le d'abord (Ctrl+C).\n"),
    );
    assert_eq!(projet.port_retenu(), projet.base);

    // Une version d'avant le jeton tourne : adresse sans jeton, et le second n'en tire pas.
    std::fs::remove_file(projet.memoire("jeton")).expect("jeton");
    assert_deja_lance(
        &projet.executer(&[]),
        &format!("Kabiri tourne déjà : https://localhost:{}\n", projet.base),
    );
    assert!(!projet.memoire("jeton").exists());
}

#[test]
fn REQ002_AC1_sans_port_retenu_prend_le_premier_libre_et_le_retient() {
    let libre = Projet::nouveau();
    drop(libre.lancer(&[]));
    assert_eq!(libre.port_retenu(), libre.base);

    let projet = Projet::nouveau();
    let autre = occuper(projet.base);
    let kabiri = projet.lancer(&[]);
    assert_eq!(kabiri.lignes, annonce(&projet, projet.base + 1));
    assert_eq!(projet.port_retenu(), projet.base + 1);
    drop((kabiri, autre));

    // Le port retenu sert aux lancements suivants, même si un plus bas s'est libéré.
    let kabiri = projet.lancer(&[]);
    assert_eq!(kabiri.lignes, annonce(&projet, projet.base + 1));
}

// « serie_ » : ce test tourne seul (.config/nextest.toml).
#[test]
fn serie_REQ002_AC1_le_premier_port_essaye_est_8443() {
    let attendu = (8443..u16::MAX)
        .find(|&p| est_libre(p))
        .expect("port libre");
    let projet = Projet::nouveau();

    let kabiri = projet.lancer_sans_reglage();

    assert_eq!(kabiri.lignes, annonce(&projet, attendu));
    assert_eq!(projet.port_retenu(), attendu);
}

#[test]
fn REQ002_AC2_port_retenu_occupe_prend_le_suivant_pour_cette_fois() {
    let projet = Projet::nouveau();
    drop(projet.lancer(&[]));
    let (retenu, suivant) = (projet.base, projet.base + 1);

    // Occupé en IPv4, puis en IPv6 seul : `localhost` mène aux deux.
    for adresse in ["127.0.0.1", "::1"] {
        let autre = TcpListener::bind((adresse, retenu)).expect("port à occuper");
        let kabiri = projet.lancer(&[]);
        let mut attendu = vec![pris(retenu, suivant)];
        attendu.extend(annonce(&projet, suivant));
        assert_eq!(kabiri.lignes, attendu, "{adresse}");
        projet.page(suivant);
        assert_eq!(projet.port_retenu(), retenu);
        drop(autre);
    }

    let kabiri = projet.lancer(&[]);
    assert_eq!(kabiri.lignes, annonce(&projet, retenu));
}

#[test]
fn port_libre_des_qu_un_kabiri_qui_tournait_est_abandonne() {
    let projet = Projet::nouveau();
    // Chercher `claude` après 10 000 dossiers absents retarde son `exec`, avant lequel l'enfant garde le port.
    let absents: String = (0..10_000).map(|n| format!("/nx{n}:")).collect();
    let poste = std::env::var("PATH").expect("PATH du poste");
    let faux = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/faux-claude");
    let chemin = format!("{absents}{faux}:{poste}");
    let kabiri = projet.lancer_avec(&[("PATH", &chemin)]);
    // Le temps que Kabiri crée le processus de `claude -p /usage`.
    sleep(Duration::from_millis(20));

    drop(kabiri);

    assert!(est_libre(projet.base), "le port {} reste pris", projet.base);
}

#[test]
fn REQ002_AC3_port_demande_sert_et_remplace_le_port_retenu() {
    let projet = Projet::nouveau();
    drop(projet.lancer(&[]));
    let demande = ports_libres();

    let kabiri = projet.lancer(&["--port", &demande.to_string()]);
    assert_eq!(kabiri.lignes, annonce(&projet, demande));
    projet.page(demande);
    assert_eq!(projet.port_retenu(), demande);
    drop(kabiri);

    let kabiri = projet.lancer(&[]);
    assert_eq!(kabiri.lignes, annonce(&projet, demande));
}

#[test]
fn REQ002_AC4_port_demande_occupe_sert_au_dessus_et_le_dit() {
    let projet = Projet::nouveau();
    let demande = ports_libres();
    let autre = occuper(demande);

    let kabiri = projet.lancer(&["--port", &demande.to_string()]);

    let mut attendu = vec![pris(demande, demande + 1)];
    attendu.extend(annonce(&projet, demande + 1));
    assert_eq!(kabiri.lignes, attendu);
    projet.page(demande + 1);
    assert_eq!(projet.port_retenu(), demande);
    drop((kabiri, autre));

    let kabiri = projet.lancer(&[]);
    assert_eq!(kabiri.lignes, annonce(&projet, demande));
}

#[test]
fn REQ002_valeur_de_port_invalide_refusee_sans_rien_creer() {
    let projet = Projet::nouveau();
    for valeur in ["abc", "0", "65536", "-1", ""] {
        let sortie = projet.executer(&["--port", valeur]);
        assert_eq!(sortie.status.code(), Some(2), "{valeur}");
        assert_eq!(
            texte(&sortie.stderr),
            format!("Port invalide : « {valeur} ». Choisis un nombre entre 1 et 65535.\n")
        );
        assert!(sortie.stdout.is_empty());
    }
    let sans_valeur = projet.executer(&["--port"]);
    assert_eq!(sans_valeur.status.code(), Some(2));
    assert_eq!(texte(&sans_valeur.stderr), USAGE);
    assert!(!projet.memoire("").exists());
}

#[test]
fn REQ002_port_retenu_illisible_est_signale() {
    let projet = Projet::nouveau();
    std::fs::create_dir(projet.memoire("")).expect("mémoire");
    std::fs::write(projet.memoire("port"), "abc\n").expect("port");

    let sortie = projet.executer(&[]);

    assert_eq!(sortie.status.code(), Some(1));
    assert_eq!(
        texte(&sortie.stderr),
        "Le fichier .kabiri/port est illisible : corrige-le ou supprime-le.\n"
    );
}
