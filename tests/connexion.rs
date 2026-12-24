// Les noms des tests citent l'exigence et le critère d'acceptation qu'ils prouvent.
#![allow(non_snake_case)]

mod commun;

use std::fs::Permissions;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

use commun::{
    AUTRE, Connexion, DEMARRE, FICHIER_KANBAN, Projet, Reponse, Terminal, adresses_du_poste,
    attendre_que, ecrire, fixer,
};

const MOT_DE_PASSE: &str = "courgette farcie";
/// Les réglages du cookie d'un appareil retenu.
const REGLAGES: &str = "Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age=34560000";

/// Un Kabiri protégé par `MOT_DE_PASSE`, qui tourne jusqu'à l'abandon du terminal.
fn kabiri_protege(projet: &Projet) -> Terminal {
    let mut terminal = projet.terminal(&["--mot-de-passe"]);
    terminal.saisir(MOT_DE_PASSE);
    terminal.attendre(DEMARRE);
    terminal
}

/// Fixe ou retire le mot de passe d'un Kabiri qui tourne, puis attend qu'il ait rouvert ses ports :
/// entre la fermeture des anciens et l'ouverture des nouveaux, une connexion est refusée.
fn changer_le_reseau(projet: &Projet, mot_de_passe: &str) {
    assert_eq!(fixer(projet, mot_de_passe).0, Some(0));
    let repond = |hote: IpAddr| TcpStream::connect((hote, projet.base)).is_ok();
    let ouvert = !mot_de_passe.is_empty();
    attendre_que("ports rouverts", || {
        repond(AUTRE.into()) == ouvert
            && repond(Ipv4Addr::LOCALHOST.into())
            && repond(Ipv6Addr::LOCALHOST.into())
    });
}

fn origine(projet: &Projet) -> String {
    format!("Origin: https://localhost:{}", projet.base)
}

fn envoyer(projet: &Projet, mot_de_passe: &str) -> Reponse {
    envoyer_avec(projet, mot_de_passe, &[])
}

/// `envoyer`, avec ces options de curl en plus.
fn envoyer_avec(projet: &Projet, mot_de_passe: &str, args: &[&str]) -> Reponse {
    let origine = origine(projet);
    let mut tous = vec!["-H", origine.as_str(), "--data-binary", mot_de_passe];
    tous.extend(args);
    projet.requete("localhost", "/connexion", &tous)
}

/// `nom=valeur` du cookie posé par une connexion réussie.
fn connecter(projet: &Projet, mot_de_passe: &str) -> String {
    let reponse = envoyer(projet, mot_de_passe);
    assert_eq!(reponse.statut, 204, "{}", reponse.corps);
    let cookie = reponse.entete("set-cookie").expect("cookie");
    cookie.split(';').next().expect("cookie").to_string()
}

/// La page `/`, demandée avec ce cookie.
fn accueil(projet: &Projet, cookie: &str) -> Reponse {
    let cookie = format!("Cookie: {cookie}");
    projet.requete("localhost", "/", &["-H", &cookie])
}

fn est_la_saisie(reponse: &Reponse) -> bool {
    reponse.statut == 200
        && reponse.corps.contains("<title>Connexion · ")
        && !reponse.corps.contains("<title>Kabiri</title>")
}

fn est_le_projet(reponse: &Reponse) -> bool {
    reponse.statut == 200 && reponse.corps.contains("<title>Kabiri</title>")
}

/// La page sans mot de passe, qui renvoie au terminal.
fn est_l_aide(reponse: &Reponse) -> bool {
    est_la_saisie(reponse)
        && reponse
            .corps
            .contains("l'adresse affichée dans le terminal")
        && reponse.corps.contains("data-attente=\"\"")
}

/// Vérifie qu'avec ces en-têtes, aucune donnée n'est lue et aucun ticket n'est créé.
fn rien_n_est_ouvert(projet: &Projet, args: &[&str]) {
    let avant = std::fs::read(projet.memoire(FICHIER_KANBAN)).ok();
    let origine = origine(projet);
    let lecture = projet.requete("localhost", "/donnees/projet.json", args);
    let mut envoi = vec!["-H", origine.as_str(), "--data-raw", CREER];
    envoi.extend(args);
    let ecriture = projet.requete("localhost", "/api/kanban", &envoi);
    for refus in [lecture, ecriture] {
        assert_eq!(
            (refus.statut, refus.corps.as_str()),
            (401, "Connexion requise."),
            "{args:?}"
        );
    }
    assert_eq!(std::fs::read(projet.memoire(FICHIER_KANBAN)).ok(), avant);
}

const CREER: &str = r#"{"action":"creer","texte":"trier la liste"}"#;

#[test]
fn REQ020_AC9_l_adresse_a_jeton_pose_le_cookie_et_mene_a_l_accueil() {
    let projet = Projet::nouveau();
    let _kabiri = projet.lancer(&[]);
    let jeton = projet.jeton();
    let chemin = format!("/?jeton={jeton}");

    let reponse = projet.requete("localhost", &chemin, &[]);

    assert_eq!(reponse.statut, 303, "{}", reponse.corps);
    assert_eq!(reponse.entete("location"), Some("/"));
    let cookie = reponse.entete("set-cookie").expect("cookie");
    let (paire, reglages) = cookie.split_once("; ").expect("réglages");
    let (nom, valeur) = paire.split_once('=').expect("cookie");
    assert!(nom.starts_with("kabiri-"), "{nom}");
    assert_eq!(valeur, jeton);
    assert_eq!(reglages, REGLAGES);
    assert!(est_le_projet(&accueil(&projet, paire)));

    // Un jeton faux, coupé ou vide ne pose rien.
    for faux in [&jeton[1..], "", &"0".repeat(64)] {
        let reponse = projet.requete("localhost", &format!("/?jeton={faux}"), &[]);
        assert_eq!(reponse.entete("set-cookie"), None, "{faux}");
        assert_ne!(reponse.statut, 303, "{faux}");
    }
    // Les contrôles d'hôte et d'origine passent avant l'échange.
    for entete in ["Host: site.example", "Origin: https://site.example"] {
        let refus = projet.requete("localhost", &chemin, &["-H", entete]);
        assert_eq!(refus.statut, 403, "{entete}");
        assert_eq!(refus.entete("set-cookie"), None);
        assert!(!refus.corps.contains(&jeton), "{}", refus.corps);
    }
    // Avec un mot de passe, le jeton n'ouvre rien.
    changer_le_reseau(&projet, MOT_DE_PASSE);
    let saisie = projet.requete("localhost", &chemin, &[]);
    assert!(est_la_saisie(&saisie), "{}", saisie.corps);
    assert_eq!(saisie.entete("set-cookie"), None);
}

#[test]
fn REQ020_AC8_sans_jeton_valable_rien_n_est_lu_ni_change() {
    let projet = Projet::nouveau();
    let _kabiri = projet.lancer(&[]);
    let jeton = projet.jeton();
    let retenu = projet.requete("localhost", &format!("/?jeton={jeton}"), &[]);
    let cookie = retenu.entete("set-cookie").expect("cookie");
    let paire = cookie.split(';').next().expect("cookie");
    let (nom, _) = paire.split_once('=').expect("cookie");

    // Sans cookie, puis avec un jeton faux : comme une absence de jeton.
    let faux = format!("Cookie: {nom}={}", "0".repeat(64));
    for args in [&[][..], &["-H", faux.as_str()]] {
        rien_n_est_ouvert(&projet, args);
        let page = projet.requete("localhost", "/", args);
        assert!(est_l_aide(&page), "{}", page.corps);
        assert!(!page.corps.contains(&*projet.dossier.to_string_lossy()));
    }
    // Le jeton dans l'adresse d'une donnée n'ouvre rien.
    let chemin = format!("/donnees/projet.json?jeton={jeton}");
    assert_eq!(projet.requete("localhost", &chemin, &[]).statut, 401);

    // Le navigateur retenu, lui, lit et écrit.
    let entete = format!("Cookie: {paire}");
    let lecture = projet.requete("localhost", "/donnees/projet.json", &["-H", &entete]);
    assert_eq!(lecture.statut, 200, "{}", lecture.corps);
    let origine = origine(&projet);
    let ecriture = projet.requete(
        "localhost",
        "/api/kanban",
        &["-H", &entete, "-H", &origine, "--data-raw", CREER],
    );
    assert_eq!(ecriture.statut, 200, "{}", ecriture.corps);

    // Jeton absent, vide ou illisible : fermé.
    let fichier = projet.memoire("jeton");
    let vide = format!("Cookie: {nom}=");
    std::fs::remove_file(&fichier).expect("jeton");
    rien_n_est_ouvert(&projet, &["-H", &entete]);
    std::fs::write(&fichier, "\n").expect("jeton");
    rien_n_est_ouvert(&projet, &["-H", &vide]);
    std::fs::remove_file(&fichier).expect("jeton");
    std::fs::create_dir(&fichier).expect("jeton illisible");
    rien_n_est_ouvert(&projet, &["-H", &entete]);
}

#[test]
fn REQ020_AC11_avec_un_mot_de_passe_le_jeton_n_ouvre_rien() {
    let projet = Projet::nouveau();
    let _kabiri = projet.lancer(&[]);
    let chemin = format!("/?jeton={}", projet.jeton());
    let retenu = projet.requete("localhost", &chemin, &[]);
    let cookie = retenu.entete("set-cookie").expect("cookie");
    let du_jeton = cookie.split(';').next().expect("cookie");
    assert!(est_le_projet(&accueil(&projet, du_jeton)));

    changer_le_reseau(&projet, MOT_DE_PASSE);

    let adresse = projet.requete("localhost", &chemin, &[]);
    assert_eq!(adresse.entete("set-cookie"), None);
    for page in [adresse, accueil(&projet, du_jeton)] {
        assert!(est_la_saisie(&page), "{}", page.corps);
        assert!(page.corps.contains("Saisis le mot de passe"));
    }
    let entete = format!("Cookie: {du_jeton}");
    rien_n_est_ouvert(&projet, &["-H", &entete]);
    let du_mot_de_passe = connecter(&projet, MOT_DE_PASSE);
    assert!(est_le_projet(&accueil(&projet, &du_mot_de_passe)));

    // Le mot de passe retiré, le cookie qu'il a donné n'ouvre plus rien.
    changer_le_reseau(&projet, "");
    assert!(est_l_aide(&accueil(&projet, &du_mot_de_passe)));
    let entete = format!("Cookie: {du_mot_de_passe}");
    rien_n_est_ouvert(&projet, &["-H", &entete]);
    assert!(est_le_projet(&accueil(&projet, du_jeton)));
}

#[test]
fn REQ020_AC12_sans_jeton_ou_avec_un_jeton_faux_la_meme_page_d_aide() {
    let projet = Projet::nouveau();
    let _kabiri = projet.lancer(&[]);
    let jeton = projet.jeton();
    let nom = projet.dossier.file_name().expect("nom").to_string_lossy();

    let page = projet.requete("localhost", "/", &[]);

    assert_eq!(page.statut, 200);
    for attendu in [
        format!("<title>Connexion · {nom}</title>"),
        format!("<h1>{nom}</h1>"),
        "<p class=\"doux\">Pour ouvrir ce projet, utilise l'adresse affichée dans le terminal. \
         Copie-la jusqu'au bout. Ce navigateur sera ensuite retenu.</p>"
            .to_string(),
        "<p class=\"note\">Adresse introuvable\u{a0}? Lance <code>kabiri</code> dans le dossier du \
         projet\u{a0}: elle s'affichera de nouveau.</p>"
            .to_string(),
    ] {
        assert!(page.corps.contains(&attendu), "{attendu} : {}", page.corps);
    }
    for absent in [
        "<input",
        "<button",
        "<a ",
        "data-attente=\"0",
        "mot de passe",
        &jeton,
    ] {
        assert!(!page.corps.contains(absent), "{absent} : {}", page.corps);
    }
    for faux in [&jeton[1..], "", &"0".repeat(64)] {
        let autre = projet.requete("localhost", &format!("/?jeton={faux}"), &[]);
        assert_eq!((autre.statut, &autre.corps), (200, &page.corps), "{faux}");
    }
}

#[test]
fn REQ020_AC10_jeton_tire_au_hasard_garde_en_600_le_meme_apres_redemarrage() {
    let projet = Projet::nouveau();
    let droits = || {
        let fichier = std::fs::metadata(projet.memoire("jeton")).expect("jeton");
        fichier.permissions().mode() & 0o777
    };
    let premier = projet.lancer(&[]);
    let jeton = projet.jeton();
    assert_eq!(droits(), 0o600);
    let retenu = projet.requete("localhost", &format!("/?jeton={jeton}"), &[]);
    let cookie = retenu.entete("set-cookie").expect("cookie");
    let paire = cookie.split(';').next().expect("cookie");
    drop(premier);

    // Des droits élargis entre deux lancements sont resserrés.
    std::fs::set_permissions(projet.memoire("jeton"), Permissions::from_mode(0o644))
        .expect("droits");
    let second = projet.lancer(&[]);
    assert_eq!(projet.jeton(), jeton);
    assert_eq!(droits(), 0o600);
    assert!(est_le_projet(&accueil(&projet, paire)));
    drop(second);

    // Vide, il est tiré de nouveau, comme s'il manquait.
    std::fs::write(projet.memoire("jeton"), "\n").expect("jeton");
    let _troisieme = projet.lancer(&[]);
    assert_eq!(projet.jeton().len(), 64);
    assert_ne!(projet.jeton(), jeton);
    assert_eq!(droits(), 0o600);
    assert!(est_l_aide(&accueil(&projet, paire)));

    let autre = Projet::nouveau();
    let _voisin = autre.lancer(&[]);
    assert_ne!(autre.jeton(), projet.jeton());
}

#[test]
fn REQ021_AC1_sans_connexion_la_page_de_saisie_seulement() {
    let projet = Projet::nouveau();
    let _kabiri = kabiri_protege(&projet);
    let nom = projet.dossier.file_name().expect("nom").to_string_lossy();
    let origine = origine(&projet);
    let distante = adresses_du_poste().remove(0);

    for hote in ["localhost", distante.as_str()] {
        let page = projet.requete(hote, "/", &[]);
        assert!(est_la_saisie(&page), "{hote} : {}", page.corps);
        assert!(page.corps.contains(&format!("<h1>{nom}</h1>")));
        assert!(!page.corps.contains(&*projet.dossier.to_string_lossy()));

        let faux = projet.requete(hote, "/", &["-H", "Cookie: kabiri=faux"]);
        assert!(est_la_saisie(&faux), "{}", faux.corps);
        for chemin in ["/inconnu", "/port", "/connexion", "/.kabiri/acces"] {
            let refus = projet.requete(hote, chemin, &[]);
            assert_eq!(
                (refus.statut, refus.corps.as_str()),
                (401, "Connexion requise."),
                "{chemin}"
            );
        }
    }
    for chemin in ["/", "/inconnu"] {
        for methode in ["POST", "PUT", "DELETE"] {
            let refus = projet.requete("localhost", chemin, &["-X", methode, "-H", &origine]);
            assert_eq!(refus.statut, 401, "{methode} {chemin}");
        }
    }
    // Ce qu'il faut à la page de saisie, et rien du projet.
    for (chemin, genre) in [
        ("/connexion.js", "text/javascript"),
        ("/composants.js", "text/javascript"),
        ("/styles/tokens.css", "text/css"),
        ("/styles/composants.css", "text/css"),
    ] {
        let fichier = projet.requete("localhost", chemin, &[]);
        assert_eq!(fichier.statut, 200, "{chemin}");
        let recu = fichier.entete("content-type").expect("type");
        assert!(recu.starts_with(genre), "{chemin} : {recu}");
    }
}

#[test]
fn REQ021_AC2_mot_de_passe_juste_appareil_retenu_apres_redemarrage() {
    let projet = Projet::nouveau();
    let kabiri = kabiri_protege(&projet);

    let reponse = envoyer(&projet, MOT_DE_PASSE);
    assert_eq!(reponse.statut, 204);
    let cookie = reponse.entete("set-cookie").expect("cookie");
    let (paire, reglages) = cookie.split_once("; ").expect("réglages");
    assert_eq!(reglages, REGLAGES);
    assert!(est_le_projet(&accueil(&projet, paire)));
    // Parmi les cookies d'autres programmes du même hôte.
    assert!(est_le_projet(&accueil(
        &projet,
        &format!("a=1; {paire}; b=2")
    )));

    drop(kabiri);
    let _relance = projet.lancer(&[]);
    assert!(est_le_projet(&accueil(&projet, paire)));

    // Le nom du cookie est propre au projet.
    let autre = Projet::nouveau();
    let _voisin = kabiri_protege(&autre);
    let voisin = connecter(&autre, MOT_DE_PASSE);
    assert_ne!(paire.split('=').next(), voisin.split('=').next());
}

#[test]
fn REQ021_AC3_essais_restants_puis_attente_d_une_minute() {
    let projet = Projet::nouveau();
    let _kabiri = kabiri_protege(&projet);
    let connu = connecter(&projet, MOT_DE_PASSE);

    for restants in ["4", "3", "2", "1"] {
        let reponse = envoyer(&projet, "mauvais mot");
        assert_eq!((reponse.statut, reponse.corps.as_str()), (401, restants));
        assert_eq!(reponse.entete("set-cookie"), None);
    }
    let cinquieme = envoyer(&projet, "mauvais mot");
    assert_eq!((cinquieme.statut, cinquieme.corps.as_str()), (429, "60"));
    // Pendant l'attente, même le bon mot de passe est refusé.
    let juste = envoyer(&projet, MOT_DE_PASSE);
    assert_eq!(juste.statut, 429);
    assert_eq!(juste.entete("set-cookie"), None);
    let page = projet.requete("localhost", "/", &[]);
    let dit = |s| page.corps.contains(&format!("data-attente=\"{s}\""));
    assert!((55..=60).any(dit), "{}", page.corps);

    // Une autre adresse garde ses 5 essais, n'attend pas et peut se connecter.
    let autre = AUTRE.to_string();
    let depuis = ["--interface", autre.as_str()];
    let faux = envoyer_avec(&projet, "mauvais mot", &depuis);
    assert_eq!((faux.statut, faux.corps.as_str()), (401, "4"));
    let page = projet.requete("localhost", "/", &depuis);
    assert!(page.corps.contains("data-attente=\"0\""), "{}", page.corps);
    let juste = envoyer_avec(&projet, MOT_DE_PASSE, &depuis);
    assert_eq!(juste.statut, 204, "{}", juste.corps);
    assert!(juste.entete("set-cookie").is_some());
    // La première adresse attend toujours.
    assert_eq!(envoyer(&projet, MOT_DE_PASSE).statut, 429);
    // Les appareils déjà connectés ne sont pas gênés.
    assert!(est_le_projet(&accueil(&projet, &connu)));
}

#[test]
fn REQ021_AC10_une_connexion_sans_requete_complete_est_fermee() {
    let delai = Duration::from_millis(800);
    let projet = Projet::nouveau();
    let millisecondes = delai.as_millis().to_string();
    let _kabiri = projet.lancer_avec(&[("KABIRI_DELAI_CONNEXION", &millisecondes)]);
    let servie = || projet.requete("localhost", "/", &[]).statut;
    let ouvrir = || Connexion::ouvrir(&projet, "localhost", projet.base);

    let debut = Instant::now();
    // Une requête complète et sa réponse, puis une deuxième sans fin.
    let mut reprise = ouvrir();
    reprise.demander("</html>");
    assert!(reprise.envoyer("GET / HTTP/1.1\r\nHost: localhost\r\n"));
    let muette = ouvrir();
    let mut goutte = ouvrir();
    assert!(goutte.envoyer("GET / HTTP/1.1\r\nHost: localhost\r\nX-Lent: "));
    assert_eq!(servie(), 200, "pendant les connexions lentes");

    let mut connexions = [muette, goutte, reprise];
    let mut fermetures = [None; 3];
    attendre_que("connexions lentes fermées", || {
        // Les en-têtes continuent d'arriver, un caractère à la fois.
        connexions[1].envoyer("a");
        for (connexion, fermeture) in connexions.iter_mut().zip(&mut fermetures) {
            if fermeture.is_none() && connexion.fermee() {
                *fermeture = Some(debut.elapsed());
            }
        }
        fermetures.iter().all(Option::is_some)
    });
    // Fermées par le délai, pas par un échec d'openssl ou un refus de la requête.
    for (nom, fermeture) in ["muette", "goutte", "reprise"].iter().zip(fermetures) {
        assert!(fermeture >= Some(delai), "{nom} : {fermeture:?}");
    }
    assert_eq!(servie(), 200, "après les fermetures");
}

#[test]
fn REQ021_AC11_un_envoi_de_plus_de_4096_octets_est_refuse_sans_compter() {
    let projet = Projet::nouveau();
    let _kabiri = kabiri_protege(&projet);

    let limite = envoyer(&projet, &"a".repeat(4096));
    assert_eq!((limite.statut, limite.corps.as_str()), (401, "4"));
    let trop_long = envoyer(&projet, &"a".repeat(4097));
    assert_eq!(trop_long.statut, 413, "{}", trop_long.corps);
    let suivant = envoyer(&projet, "mauvais mot");
    assert_eq!((suivant.statut, suivant.corps.as_str()), (401, "3"));
}

#[test]
fn REQ021_AC4_nouveau_mot_de_passe_tous_les_appareils_deconnectes() {
    let projet = Projet::nouveau();
    let _kabiri = kabiri_protege(&projet);
    let appareils = [
        connecter(&projet, MOT_DE_PASSE),
        connecter(&projet, MOT_DE_PASSE),
    ];

    assert_eq!(fixer(&projet, "un autre mot").0, Some(0));

    for cookie in &appareils {
        assert!(est_la_saisie(&accueil(&projet, cookie)));
    }
    assert_eq!(envoyer(&projet, MOT_DE_PASSE).statut, 401);
    let nouveau = connecter(&projet, "un autre mot");
    assert!(est_le_projet(&accueil(&projet, &nouveau)));
}

#[test]
fn REQ021_AC5_un_autre_site_ne_lit_rien_et_n_agit_pas() {
    let projet = Projet::nouveau();
    let _kabiri = kabiri_protege(&projet);
    let port = projet.base;
    let cookie = format!("Cookie: {}", connecter(&projet, MOT_DE_PASSE));
    let refuse = |args: &[&str]| {
        let mut tous = vec!["-H", cookie.as_str()];
        tous.extend(args);
        let reponse = projet.requete("localhost", "/", &tous);
        assert_eq!(reponse.statut, 403, "{args:?} : {}", reponse.corps);
        assert_eq!(reponse.entete("access-control-allow-origin"), None);
        assert!(!reponse.corps.contains("<h1>"), "{}", reponse.corps);
    };

    // Un nom de domaine d'un autre site qui mène au poste (rebinding DNS).
    for version in ["--http2", "--http1.1"] {
        refuse(&[version, "-H", "Host: site.example"]);
        refuse(&[
            version,
            "-H",
            &format!("Host: localhost.site.example:{port}"),
        ]);
    }
    // Une autre origine, y compris un autre port du poste : ni lecture, ni écriture.
    for origine in [
        "Origin: https://site.example".to_string(),
        format!("Origin: http://localhost:{port}"),
        format!("Origin: https://localhost:{}", port + 1),
        "Origin: null".to_string(),
    ] {
        refuse(&["-H", &origine]);
        refuse(&["-X", "OPTIONS", "-H", &origine]);
        refuse(&["--data-binary", "x", "-H", &origine]);
    }
    refuse(&["--data-binary", "x"]);
    // L'envoi d'un autre site ne consomme aucun essai : il en reste 4 après le premier vrai.
    let envoi = projet.requete(
        "localhost",
        "/connexion",
        &["--data-binary", "x", "-H", "Origin: https://site.example"],
    );
    assert_eq!(envoi.statut, 403);
    assert_eq!(envoyer(&projet, "mauvais mot").corps, "4");

    // Admis : `localhost`, une adresse IP et le nom du poste.
    let nom = std::fs::read_to_string("/proc/sys/kernel/hostname").expect("nom du poste");
    for hote in [
        format!("localhost:{port}"),
        format!("127.0.0.1:{port}"),
        format!("[::1]:{port}"),
        "192.168.1.20".to_string(),
        format!("{}:{port}", nom.trim()),
    ] {
        let hote_demande = format!("Host: {hote}");
        let reponse = projet.requete("localhost", "/", &["-H", &cookie, "-H", &hote_demande]);
        assert!(est_le_projet(&reponse), "{hote} : {}", reponse.statut);
        // Aucun autre site ne peut l'afficher dans un cadre.
        assert_eq!(
            reponse.entete("content-security-policy"),
            Some("frame-ancestors 'none'")
        );
        assert_eq!(reponse.entete("access-control-allow-origin"), None);
    }
}

#[test]
fn REQ021_AC8_toute_reponse_est_refusee_aux_pages_d_une_autre_origine() {
    let projet = Projet::nouveau();
    let _kabiri = kabiri_protege(&projet);
    let cookie = format!("Cookie: {}", connecter(&projet, MOT_DE_PASSE));
    for suivi in ["historique.js", "tests.js"] {
        ecrire(
            &projet,
            &format!(".kabiri/factory/suivis/{suivi}"),
            "const x = 1;",
        );
    }
    // Sans `Origin`, comme la balise script d'une page d'un autre port ; puis les autres sortes.
    for (chemin, args, statut) in [
        ("/donnees/historique.js", &["-H", cookie.as_str()][..], 200),
        ("/donnees/tests.js", &["-H", &cookie], 200),
        ("/", &["-H", &cookie], 200),
        ("/logo.svg", &[], 200),
        ("/donnees/historique.js", &[], 401),
        ("/", &["-H", "Origin: https://site.example"], 403),
        ("/inconnu", &["-H", &cookie], 404),
    ] {
        let reponse = projet.requete("localhost", chemin, args);
        assert_eq!(reponse.statut, statut, "{chemin} {args:?}");
        for (nom, valeur) in [
            ("cross-origin-resource-policy", "same-origin"),
            ("x-content-type-options", "nosniff"),
        ] {
            assert_eq!(reponse.toutes(nom), [valeur], "{chemin} {statut} : {nom}");
        }
    }
}

#[test]
fn REQ026_AC6_le_budget_seulement_pour_un_appareil_connecte() {
    let projet = Projet::nouveau();
    let _kabiri = kabiri_protege(&projet);
    let chemin = "/donnees/budget.json";
    let cookie = format!("Cookie: {}", connecter(&projet, MOT_DE_PASSE));
    let lire = || projet.requete("localhost", chemin, &["-H", &cookie]);
    // Une fois lu : les refus ne tiennent pas à un budget encore absent.
    attendre_que("budget lu", || lire().corps.contains("Opus"));
    // La limite de Fable, donnée par Claude Code, n'est pas envoyée à la page.
    let corps = lire().corps;
    assert!(!corps.contains("Fable"), "{corps}");

    let distante = adresses_du_poste().remove(0);
    for hote in ["localhost", distante.as_str()] {
        let refus = projet.requete(hote, chemin, &[]);
        assert_eq!(
            (refus.statut, refus.corps.as_str()),
            (401, "Connexion requise."),
            "{hote}"
        );
        let saisie = projet.requete(hote, "/", &[]);
        assert!(est_la_saisie(&saisie), "{}", saisie.corps);
        for mot in ["Budget", "budget", "Opus"] {
            assert!(!saisie.corps.contains(mot), "{mot} : {}", saisie.corps);
        }
    }
}

#[test]
fn REQ023_AC2_AC3_icone_de_l_onglet_sans_connexion_et_logo_inclus_dans_le_programme() {
    let projet = Projet::nouveau();
    let _kabiri = kabiri_protege(&projet);
    let lien = r#"<link rel="icon" href="/logo.svg" type="image/svg+xml">"#;

    // Avant toute saisie : la page de saisie désigne l'icône, servie sans connexion.
    let saisie = projet.requete("localhost", "/", &[]);
    assert!(est_la_saisie(&saisie), "{}", saisie.corps);
    let icone = projet.requete("localhost", "/logo.svg", &[]);
    assert_eq!(icone.statut, 200);
    assert_eq!(icone.entete("content-type"), Some("image/svg+xml"));
    assert_eq!(
        icone.corps.trim_end(),
        include_str!("../page/logo.svg").trim_end()
    );
    let accueil = accueil(&projet, &connecter(&projet, MOT_DE_PASSE));
    assert!(est_le_projet(&accueil), "{}", accueil.corps);

    // Les pages ne désignent que des fichiers de Kabiri, et le dessin ne demande rien.
    for page in [&saisie, &accueil] {
        assert!(page.corps.contains(lien), "{}", page.corps);
        for attribut in [" href=\"", " src=\""] {
            for suite in page.corps.split(attribut).skip(1) {
                assert!(
                    suite.starts_with('/') && !suite.starts_with("//"),
                    "{suite}"
                );
            }
        }
    }
    for appel in ["href", "src=", "url(", "@import", "<script", "<image"] {
        assert!(!icone.corps.contains(appel), "{appel} : {}", icone.corps);
    }
    // Le logo de la page est le même dessin, écrit dans un de ses fichiers.
    let composants = projet.requete("localhost", "/composants.js", &[]);
    let traces: Vec<&str> = icone.corps.split(" d=\"").skip(1).collect();
    assert_eq!(traces.len(), 2);
    for trace in traces {
        let trace = trace.split('"').next().expect("tracé");
        assert!(composants.corps.contains(trace), "{trace}");
    }
}
