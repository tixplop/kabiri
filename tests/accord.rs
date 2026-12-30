// Les noms des tests citent l'exigence et le critère d'acceptation qu'ils prouvent.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::net::{Ipv4Addr, TcpStream};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::Command;

use commun::{
    DEMARRE, FICHIER_KANBAN, Projet, acces, convient, demande, ecrire, est_libre, fichiers, kanban,
    lancer, texte, ticket,
};
use serde_json::{Value, json};

/// Le texte « Projet inconnu » de `design.md`, tel que le terminal le montre.
const QUESTION: &str = "Kabiri ne connaît pas encore le .kabiri/ de ce dossier sur ce poste.\r
S'il vient d'un tiers, il peut faire agir Claude Code à ta place.\r
Ne l'ouvre que si tu fais confiance à tout le projet.\r
\r
Si tu l'ouvres :\r
- son mot de passe et son certificat sont retirés ;\r
- sans nouveau mot de passe, la page ne s'ouvre que sur ce poste ;\r
- ses tickets « Prêt », « Analyse » et « Développement » reviennent\r
  dans « À trier ».\r
Kabiri ne te le demandera plus pour ce projet.\r
\r
Ouvrir ce projet ? (oui/non) : ";
const REFUS: &str = "Projet non ouvert. Rien n'a changé. Pour l'ouvrir, relance kabiri et \
                     réponds « oui ».\n";
const SANS_TERMINAL: &str = "Kabiri ne connaît pas le .kabiri/ de ce dossier et doit te demander \
                             ton accord. Rien n'a changé. Lance kabiri dans un terminal.\n";
const TROP_COURT: &str = "Mot de passe trop court : 8 caractères au moins. Rien n'a changé.";
const ENREGISTRE: &str = "Mot de passe enregistré. Les appareils connectés devront le saisir.";

/// Un ticket titré : aucune session n'est lancée pour lui trouver un titre.
fn un_ticket(id: u64, statut: &str) -> Value {
    let pris = (statut == "en-cours" || statut == "fait").then_some("2026-12-02T10:00:00Z");
    json!({"id": id, "type": "demande", "titre": format!("Ticket {id}"), "titre_auto": false,
        "texte": "Ajoute un export.", "statut": statut, "version": null, "local": false,
        "cree": "2026-12-01T10:00:00Z", "pret": (statut != "à-trier").then_some("2026-12-02T09:00:00Z"),
        "pris": pris, "fini": null, "commande": pris, "session": null, "cause": null,
        "bloque": null})
}

fn ecrire_kanban(projet: &Projet, tickets: &[Value]) {
    let contenu = json!({"$schema": "s", "format": 1, "suivant": 9, "tickets": tickets});
    ecrire(
        projet,
        &format!(".kabiri/{FICHIER_KANBAN}"),
        &contenu.to_string(),
    );
}

/// Un dossier reçu d'un tiers : son mot de passe, son certificat, ses tickets.
fn recu(tickets: &[Value]) -> Projet {
    let projet = Projet::nouveau();
    for nom in ["acces", "jeton", "cle.pem", "certificat.pem"] {
        ecrire(&projet, &format!(".kabiri/{nom}"), "d'un tiers\n");
    }
    ecrire_kanban(&projet, tickets);
    projet.oublier();
    projet
}

/// Ce que le terminal montre d'un démarrage sans rien d'autre.
fn demarrage(projet: &Projet) -> String {
    format!(
        "Kabiri tourne : {}\r\n{DEMARRE}\r\n",
        projet.adresse_a_jeton(projet.base)
    )
}

fn lu(projet: &Projet, nom: &str) -> Vec<u8> {
    fs::read(projet.memoire(nom)).expect(nom)
}

/// La marque du projet : 32 octets en hexadécimal, réservés à l'utilisateur.
fn marque(projet: &Projet) -> String {
    let fichier = projet.memoire("marque");
    let droits = fs::metadata(&fichier).expect("marque").permissions();
    assert_eq!(droits.mode() & 0o777, 0o600);
    let marque = String::from_utf8(lu(projet, "marque")).expect("marque lisible");
    let marque = marque.trim_end().to_string();
    assert_eq!(marque.len(), 64, "{marque}");
    assert!(marque.bytes().all(|o| o.is_ascii_hexdigit()), "{marque}");
    marque
}

/// L'entrée de la liste qui retient ce projet avec cette marque.
fn entree_marquee(projet: &Projet, marque: &str) -> Vec<u8> {
    let mut entree = projet.inscription();
    assert_eq!(entree.pop(), Some(0));
    [&entree[..], b"//", marque.as_bytes(), b"\0"].concat()
}

fn liste(projet: &Projet) -> Vec<u8> {
    fs::read(projet.liste()).expect("liste")
}

/// Un lancement qui sert la page sans rien demander.
fn lancement_sans_question(projet: &Projet) {
    let mut terminal = projet.terminal(&[]);
    terminal.attendre(DEMARRE);
    let montre = terminal.texte();
    assert!(montre.starts_with("Kabiri tourne : "), "{montre}");
}

/// La question est posée, aucun port n'est ouvert ; la réponse « non » ne retient rien.
fn question_refusee(projet: &Projet) {
    let avant = liste(projet);
    let mut terminal = projet.terminal(&[]);
    terminal.attendre("(oui/non) : ");
    assert_eq!(terminal.texte(), QUESTION);
    assert!(est_libre(projet.base));
    terminal.taper(b"non\n");
    let (code, montre) = terminal.fin();
    assert_eq!(code, Some(1), "{montre}");
    assert_eq!(liste(projet), avant);
}

#[test]
fn REQ028_AC1_AC2_AC8_AC9_AC10_AC11_AC13_sans_accord_rien_ne_s_ouvre_ni_ne_change() {
    let projet = recu(&[un_ticket(7, "prêt")]);
    let avant = fichiers(&projet.dossier);
    let rien_n_a_change = || {
        assert_eq!(fichiers(&projet.dossier), avant);
        assert!(!projet.liste().exists(), "le projet reste inconnu");
        assert!(est_libre(projet.base));
    };
    let erreurs = projet.cache.join("erreurs");
    let redirection = format!("2>'{}'", erreurs.display());

    // Ni « oui », ni « o » : une saisie vide, un autre mot, des octets quelconques, Ctrl+D.
    let reponses: [&[u8]; 6] = [b"\n", b"non\n", b"yes\n", b"ouii\n", b"\xff\n", b"\x04"];
    for (arguments, reponse) in [""; 6]
        .into_iter()
        .zip(reponses)
        .chain([("--mot-de-passe", &b"non\n"[..])])
    {
        let mut terminal = projet.terminal(&[arguments, &redirection]);
        terminal.attendre("(oui/non) : ");
        // Pendant la question : le texte exact, sans couleur, le curseur sur sa dernière ligne.
        assert_eq!(terminal.texte(), QUESTION);
        rien_n_a_change();

        terminal.taper(reponse);
        let (code, montre) = terminal.fin();

        assert_eq!(code, Some(1), "{reponse:?} {montre}");
        assert_eq!(montre.matches("(oui/non)").count(), 1, "{montre}");
        assert!(!montre.contains("mot de passe :"), "{montre}");
        assert_eq!(fs::read_to_string(&erreurs).expect("erreurs"), REFUS);
        rien_n_a_change();
    }

    // Sans terminal, un « oui » dans un tube ne compte pas.
    for arguments in [&[][..], &["--mot-de-passe"]] {
        let sortie = projet.executer_detache_avec(arguments, b"oui\n");
        assert_eq!(sortie.status.code(), Some(1), "{sortie:?}");
        assert_eq!(String::from_utf8_lossy(&sortie.stderr), SANS_TERMINAL);
        assert_eq!(String::from_utf8_lossy(&sortie.stdout), "");
        rien_n_a_change();
    }

    // L'accord vient avant le mot de passe ; trop court, il ne change rien.
    let mut terminal = projet.terminal(&["--mot-de-passe"]);
    terminal.repondre(b"oui");
    terminal.saisir("court");
    let (code, montre) = terminal.fin();
    assert_eq!(code, Some(1), "{montre}");
    assert!(montre.starts_with(QUESTION), "{montre}");
    assert!(montre.contains(TROP_COURT), "{montre}");
    rien_n_a_change();
}

#[test]
fn REQ028_AC3_AC4_AC5_AC6_l_accord_nettoie_une_fois_puis_le_projet_est_connu() {
    let analyse = |id: u64, etat: &str| {
        let mut ticket = un_ticket(id, "analyse");
        ticket["analyse"] = json!({"etat": etat, "cause": null, "cout": null});
        ticket
    };
    let tickets = [
        un_ticket(1, "à-trier"),
        un_ticket(2, "prêt"),
        un_ticket(3, "en-cours"),
        un_ticket(4, "fait"),
        un_ticket(5, "prêt"),
        analyse(6, "terminée"),
        analyse(7, "en-cours"),
    ];
    let projet = recu(&tickets);
    let mut terminal = projet.terminal(&[]);

    terminal.repondre(b"oui");
    terminal.attendre(DEMARRE);

    // Après « oui », la suite habituelle, sans message de plus ni annonce du réseau.
    assert_eq!(
        terminal.texte(),
        format!("{QUESTION}oui\r\n{}", demarrage(&projet))
    );
    assert!(!projet.memoire("acces").exists());
    assert!(TcpStream::connect((Ipv4Addr::new(127, 0, 0, 2), projet.base)).is_err());
    let certificat = lu(&projet, "certificat.pem");
    assert_ne!(certificat, b"d'un tiers\n");
    assert_ne!(lu(&projet, "cle.pem"), b"d'un tiers\n");
    // Un nouveau jeton : celui du tiers ne donne aucun cookie.
    assert_ne!(projet.jeton(), "d'un tiers");
    let du_tiers = projet.requete("localhost", "/?jeton=d'un%20tiers", &[]);
    assert_eq!(du_tiers.entete("set-cookie"), None);
    let jeton = projet.jeton();
    // Le serveur répond avec le nouveau certificat.
    assert!(projet.page(projet.base).contains("<title>Kabiri</title>"));

    // « Prêt », « Analyse » et « Développement » dans « À trier », à leur place ; les autres
    // intacts. Seule une analyse terminée reste.
    let mut attendus = tickets.clone();
    attendus[6]
        .as_object_mut()
        .expect("ticket")
        .remove("analyse");
    for position in [1, 2, 4, 5, 6] {
        attendus[position]["statut"] = json!("à-trier");
        for champ in ["pret", "pris", "commande"] {
            attendus[position][champ] = Value::Null;
        }
    }
    assert_eq!(kanban(&projet)["tickets"], json!(attendus));

    // La liste, hors du projet, réservée à l'utilisateur.
    let liste = projet.liste();
    assert!(!liste.starts_with(&projet.dossier));
    let premiere = marque(&projet);
    let retenue = entree_marquee(&projet, &premiere);
    assert_eq!(fs::read(&liste).expect("liste"), retenue);
    let droits = fs::metadata(&liste).expect("liste").permissions();
    assert_eq!(droits.mode() & 0o777, 0o600);

    // Le lancement suivant ne demande rien et ne retire rien.
    drop(terminal);
    ecrire(&projet, ".kabiri/acces", "gardé\ngardé\n");
    // Son délai n'est jamais passé : le démarrage ne le prend pas avant la comparaison.
    let mut en_attente = un_ticket(2, "prêt");
    en_attente["pret"] = json!("2999-01-01T00:00:00Z");
    ecrire_kanban(&projet, &[en_attente]);
    let avant = texte(&projet);
    let mut terminal = projet.terminal(&[]);
    terminal.attendre(DEMARRE);
    let montre = terminal.texte();
    assert!(montre.starts_with("Kabiri tourne : "), "{montre}");
    assert_eq!(lu(&projet, "acces"), "gardé\ngardé\n".as_bytes());
    assert_eq!(lu(&projet, "certificat.pem"), certificat);
    assert_eq!(projet.jeton(), jeton);
    assert_eq!(texte(&projet), avant);
    assert_eq!(marque(&projet), premiere);
    assert_eq!(fs::read(&liste).expect("liste"), retenue);
    drop(terminal);

    // Avec `--mot-de-passe`, le mot de passe saisi après l'accord est gardé.
    projet.oublier();
    let mut terminal = projet.terminal(&["--mot-de-passe"]);
    terminal.repondre(b" O ");
    terminal.saisir("un mot de passe");
    terminal.attendre(DEMARRE);
    assert!(terminal.texte().contains(ENREGISTRE));
    assert!(convient("un mot de passe", &acces(&projet).0));
    assert_ne!(lu(&projet, "certificat.pem"), certificat);
    assert_eq!(ticket(&projet, 2)["statut"], "à-trier");
    let seconde = marque(&projet);
    assert_ne!(seconde, premiere);
    assert_eq!(
        fs::read(&liste).expect("liste"),
        entree_marquee(&projet, &seconde)
    );
}

#[test]
fn REQ028_AC5_un_dossier_neuf_est_connu_sans_question() {
    let projet = Projet::nouveau();
    projet.oublier();
    let mut retenue = Vec::new();
    for _ in 0..2 {
        let mut terminal = projet.terminal(&[]);
        terminal.attendre(DEMARRE);
        assert_eq!(terminal.texte(), demarrage(&projet));
        let entree = entree_marquee(&projet, &marque(&projet));
        let attendue = [projet.inscription(), entree].concat();
        if retenue.is_empty() {
            retenue = attendue.clone();
        }
        // La marque posée au premier lancement reste au second.
        assert_eq!(attendue, retenue);
        assert_eq!(liste(&projet), retenue);
    }
}

#[test]
fn REQ028_AC7_AC12_un_nettoyage_impossible_arrete_kabiri_et_le_projet_reste_inconnu() {
    let illisible = recu(&[]);
    ecrire(&illisible, &format!(".kabiri/{FICHIER_KANBAN}"), "{");
    let bloque = recu(&[]);
    fs::remove_file(bloque.memoire("acces")).expect("accès");
    fs::create_dir(bloque.memoire("acces")).expect("accès qui ne se retire pas");

    let sans_marque = recu(&[]);
    fs::create_dir(sans_marque.memoire("marque")).expect("marque qui ne se pose pas");

    for (projet, cause) in [
        (&illisible, "kanban.json est illisible"),
        (&bloque, "acces ne se retire pas ("),
        (&sans_marque, ".kabiri/marque ne s'écrit pas ("),
    ] {
        let erreurs = projet.cache.join("erreurs");
        fs::create_dir_all(&projet.cache).expect("cache");
        let mut terminal = projet.terminal(&[&format!("2>'{}'", erreurs.display())]);

        terminal.repondre(b"oui");
        let (code, montre) = terminal.fin();

        assert_eq!(code, Some(1), "{montre}");
        assert!(!montre.contains("Kabiri tourne"), "{montre}");
        let erreur = fs::read_to_string(&erreurs).expect("erreurs");
        let debut = format!("Impossible de préparer ce projet : {cause}");
        assert!(erreur.starts_with(&debut), "{erreur}");
        let fin = ". La page n'est pas ouverte. Corrige la cause, puis relance kabiri.\n";
        assert!(erreur.ends_with(fin), "{erreur}");
        assert!(est_libre(projet.base));
        assert!(!projet.liste().exists());
        assert!(!projet.memoire("marque").is_file());
    }
    for projet in [&illisible, &bloque] {
        assert_eq!(lu(projet, "certificat.pem"), b"d'un tiers\n");
    }
    // Un kanban illisible : rien n'est retiré.
    assert_eq!(lu(&illisible, "acces"), b"d'un tiers\n");
    assert_eq!(lu(&illisible, "jeton"), b"d'un tiers\n");
    assert_eq!(lu(&illisible, "cle.pem"), b"d'un tiers\n");
}

#[test]
fn REQ028_AC14_un_kabiri_qui_tourne_deja_le_nettoyage_attend_son_arret() {
    let projet = Projet::nouveau();
    let premier = lancer(&projet, "3600");
    demande(&projet, "Ajoute un export.");
    ecrire(&projet, ".kabiri/acces", "gardé\ngardé\n");
    let certificat = lu(&projet, "certificat.pem");
    let cle = lu(&projet, "cle.pem");
    let posee = marque(&projet);
    projet.oublier();
    let rien_n_est_nettoye = || {
        assert_eq!(ticket(&projet, 1)["statut"], "prêt");
        assert_eq!(lu(&projet, "certificat.pem"), certificat);
        assert_eq!(lu(&projet, "cle.pem"), cle);
        assert!(!projet.liste().exists(), "le projet reste inconnu");
        assert_eq!(marque(&projet), posee);
    };

    let mut terminal = projet.terminal(&[]);
    terminal.repondre(b"oui");
    let (code, montre) = terminal.fin();
    assert_eq!(code, Some(0), "{montre}");
    let deja = format!("Kabiri tourne déjà : https://localhost:{}", projet.base);
    // Un mot de passe est fixé : l'adresse finit la ligne, sans jeton.
    assert!(montre.contains(&format!("{deja}\r\n")), "{montre}");
    assert_eq!(lu(&projet, "acces"), "gardé\ngardé\n".as_bytes());
    rien_n_est_nettoye();

    // Avec `--mot-de-passe`, comme pour un projet connu : seul le mot de passe est enregistré.
    let mut terminal = projet.terminal(&["--mot-de-passe"]);
    terminal.repondre(b"oui");
    terminal.saisir("un autre secret");
    let (code, montre) = terminal.fin();
    assert_eq!(code, Some(0), "{montre}");
    assert!(montre.contains(ENREGISTRE), "{montre}");
    assert!(convient("un autre secret", &acces(&projet).0));
    rien_n_est_nettoye();

    drop(premier);
    let mut terminal = projet.terminal(&[]);
    terminal.repondre(b"oui");
    terminal.attendre(DEMARRE);
    assert!(terminal.texte().starts_with(QUESTION));
    assert_eq!(ticket(&projet, 1)["statut"], "à-trier");
    assert!(!projet.memoire("acces").exists());
    assert_ne!(lu(&projet, "certificat.pem"), certificat);
    let nouvelle = marque(&projet);
    assert_ne!(nouvelle, posee);
    assert_eq!(liste(&projet), entree_marquee(&projet, &nouvelle));
}

#[test]
fn REQ028_AC5_AC15_un_kabiri_sans_la_marque_retenue_est_inconnu() {
    let projet = Projet::nouveau();
    projet.oublier();
    lancement_sans_question(&projet);
    let premiere = marque(&projet);

    // `.kabiri/` supprimé : Kabiri le recrée sans question, avec une autre marque.
    fs::remove_dir_all(projet.memoire("")).expect("mémoire supprimée");
    lancement_sans_question(&projet);
    let seconde = marque(&projet);
    assert_ne!(seconde, premiere);
    let retenue = liste(&projet);
    assert!(retenue.ends_with(&entree_marquee(&projet, &seconde)));

    // Une sauvegarde remise en place garde sa marque et reste connue.
    let fichier = projet.memoire("marque");
    fs::write(&fichier, format!("{premiere}\n")).expect("sauvegarde");
    lancement_sans_question(&projet);
    assert_eq!(marque(&projet), premiere);
    assert_eq!(liste(&projet), retenue);

    // Marque absente, différente, ou qui n'est pas un fichier ordinaire : inconnu, sans blocage.
    fs::remove_file(&fichier).expect("marque");
    question_refusee(&projet);
    fs::write(&fichier, format!("{}\n", "0".repeat(64))).expect("autre marque");
    question_refusee(&projet);
    fs::remove_file(&fichier).expect("marque");
    fs::create_dir(&fichier).expect("dossier");
    question_refusee(&projet);
    fs::remove_dir(&fichier).expect("dossier");
    let tube = Command::new("mkfifo").arg(&fichier).status();
    assert!(tube.expect("mkfifo").success());
    question_refusee(&projet);
    fs::remove_file(&fichier).expect("tube");
    let ailleurs = projet.cache.join("marque");
    fs::write(&ailleurs, format!("{seconde}\n")).expect("marque ailleurs");
    symlink(&ailleurs, &fichier).expect("lien");
    question_refusee(&projet);
    fs::remove_file(&fichier).expect("lien");

    // Un autre `.kabiri/` au même chemin : la question, puis le nettoyage de l'accord.
    fs::remove_dir_all(projet.memoire("")).expect("mémoire supprimée");
    for nom in ["acces", "jeton", "cle.pem", "certificat.pem", "marque"] {
        ecrire(&projet, &format!(".kabiri/{nom}"), "d'un tiers\n");
    }
    ecrire_kanban(&projet, &[un_ticket(1, "prêt"), un_ticket(2, "en-cours")]);
    question_refusee(&projet);
    let mut terminal = projet.terminal(&[]);
    terminal.repondre(b"oui");
    terminal.attendre(DEMARRE);
    assert!(!projet.memoire("acces").exists());
    for nom in ["jeton", "cle.pem", "certificat.pem"] {
        assert_ne!(lu(&projet, nom), b"d'un tiers\n", "{nom}");
    }
    assert_eq!(ticket(&projet, 1)["statut"], "à-trier");
    assert_eq!(ticket(&projet, 2)["statut"], "à-trier");
    let nouvelle = marque(&projet);
    assert!(nouvelle != premiere && nouvelle != seconde);
    assert_eq!(
        liste(&projet),
        [retenue, entree_marquee(&projet, &nouvelle)].concat()
    );
}

#[test]
fn REQ028_AC16_un_projet_connu_avant_recoit_la_marque_sans_question() {
    // Inscrit d'avance, sans marque : un projet d'avant cette version.
    let projet = Projet::nouveau();
    ecrire(&projet, ".kabiri/acces", "gardé\ngardé\n");
    let mut en_attente = un_ticket(2, "prêt");
    en_attente["pret"] = json!("2999-01-01T00:00:00Z");
    ecrire_kanban(&projet, &[en_attente]);
    let kanban_avant = texte(&projet);

    lancement_sans_question(&projet);
    let posee = marque(&projet);
    let retenue = [projet.inscription(), entree_marquee(&projet, &posee)].concat();
    assert_eq!(liste(&projet), retenue);
    assert_eq!(lu(&projet, "acces"), "gardé\ngardé\n".as_bytes());
    assert_eq!(texte(&projet), kanban_avant);

    // Ensuite l'entrée sans marque ne vaut plus rien.
    fs::remove_file(projet.memoire("marque")).expect("marque");
    question_refusee(&projet);

    // Seule l'instance qui sert la page pose la marque.
    fs::write(projet.liste(), projet.inscription()).expect("liste d'avant");
    let premier = lancer(&projet, "3600");
    fs::write(projet.liste(), projet.inscription()).expect("liste d'avant");
    fs::remove_file(projet.memoire("marque")).expect("marque");
    let (code, montre) = projet.terminal(&[]).fin();
    assert_eq!(code, Some(0), "{montre}");
    assert!(montre.contains("Kabiri tourne déjà : "), "{montre}");
    assert!(!projet.memoire("marque").exists());
    assert_eq!(liste(&projet), projet.inscription());
    drop(premier);
}

#[test]
fn REQ028_AC17_deux_premiers_lancements_simultanes_sans_question() {
    let projet = Projet::nouveau();
    projet.oublier();

    let mut terminaux = [projet.terminal(&[]), projet.terminal(&[])];
    for terminal in &mut terminaux {
        // « Kabiri tourne : » pour l'un, « Kabiri tourne déjà : » pour l'autre.
        terminal.attendre("Kabiri tourne");
        let montre = terminal.texte();
        assert!(!montre.contains("(oui/non)"), "{montre}");
    }

    let entree = entree_marquee(&projet, &marque(&projet));
    let retenue = liste(&projet);
    let avec_marque: Vec<_> = retenue
        .split_inclusive(|&o| o == 0)
        .filter(|e| e.windows(2).any(|paire| paire == b"//"))
        .collect();
    assert_eq!(avec_marque, [&entree[..]]);
}
