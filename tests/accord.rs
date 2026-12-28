// Les noms des tests citent l'exigence et le critère d'acceptation qu'ils prouvent.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::net::{Ipv4Addr, TcpStream};
use std::os::unix::fs::PermissionsExt;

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
- ses tickets « Prêt » et « En cours » reviennent dans « À trier ».\r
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
    let tickets = [
        un_ticket(1, "à-trier"),
        un_ticket(2, "prêt"),
        un_ticket(3, "en-cours"),
        un_ticket(4, "fait"),
        un_ticket(5, "prêt"),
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

    // « Prêt » et « En cours » dans « À trier », à leur place ; les autres intacts.
    let mut attendus = tickets.clone();
    for position in [1, 2, 4] {
        attendus[position]["statut"] = json!("à-trier");
        for champ in ["pret", "pris", "commande"] {
            attendus[position][champ] = Value::Null;
        }
    }
    assert_eq!(kanban(&projet)["tickets"], json!(attendus));

    // La liste, hors du projet, réservée à l'utilisateur.
    let liste = projet.liste();
    assert!(!liste.starts_with(&projet.dossier));
    assert_eq!(fs::read(&liste).expect("liste"), projet.inscription());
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
    assert_eq!(fs::read(&liste).expect("liste"), projet.inscription());
}

#[test]
fn REQ028_AC5_un_dossier_neuf_est_connu_sans_question() {
    let projet = Projet::nouveau();
    projet.oublier();
    for _ in 0..2 {
        let mut terminal = projet.terminal(&[]);
        terminal.attendre(DEMARRE);
        assert_eq!(terminal.texte(), demarrage(&projet));
        assert_eq!(
            fs::read(projet.liste()).expect("liste"),
            projet.inscription()
        );
    }
}

#[test]
fn REQ028_AC7_AC12_un_nettoyage_impossible_arrete_kabiri_et_le_projet_reste_inconnu() {
    let illisible = recu(&[]);
    ecrire(&illisible, &format!(".kabiri/{FICHIER_KANBAN}"), "{");
    let bloque = recu(&[]);
    fs::remove_file(bloque.memoire("acces")).expect("accès");
    fs::create_dir(bloque.memoire("acces")).expect("accès qui ne se retire pas");

    for (projet, cause) in [
        (&illisible, "kanban.json est illisible"),
        (&bloque, "acces ne se retire pas ("),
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
    projet.oublier();
    let rien_n_est_nettoye = || {
        assert_eq!(ticket(&projet, 1)["statut"], "prêt");
        assert_eq!(lu(&projet, "certificat.pem"), certificat);
        assert_eq!(lu(&projet, "cle.pem"), cle);
        assert!(!projet.liste().exists(), "le projet reste inconnu");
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
    assert_eq!(
        fs::read(projet.liste()).expect("liste"),
        projet.inscription()
    );
}
