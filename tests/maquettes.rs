//! Les maquettes citées dans une question : la page les lit, rien d'autre ne sort avec elles.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::os::unix::fs::symlink;

use commun::depot::{self, copie_du_serveur, noter_le_travail, retenir_le_traitement};
use commun::{Projet, Reponse, reussie};
use kabiri::tickets::{EtatTravail, Statut};

const DOSSIER: &str = "factory/maquettes";

fn ecrire(projet: &Projet, nom: &str, contenu: &str) {
    let fichier = projet.memoire(nom);
    fs::create_dir_all(fichier.parent().expect("dossier")).expect("dossier");
    fs::write(fichier, contenu).expect("écriture");
}

fn lire(projet: &Projet, chemin: &str) -> Reponse {
    let adresse = format!("/donnees/maquettes/{chemin}");
    projet.requete_retenue(&adresse, &["--path-as-is"])
}

#[test]
fn REQ007_AC4_une_maquette_est_servie_sans_pouvoir_agir_sur_kabiri() {
    let projet = Projet::nouveau();
    let _kabiri = projet.lancer(&[]);
    for (nom, genre) in [
        ("atelier/recettes/accueil.png", "image/png"),
        ("v.jpg", "image/jpeg"),
        ("v.jpeg", "image/jpeg"),
        ("v.webp", "image/webp"),
    ] {
        ecrire(&projet, &format!("{DOSSIER}/{nom}"), "image");
        let reponse = lire(&projet, nom);
        assert_eq!((reponse.statut, reponse.corps.as_str()), (200, "image"));
        assert_eq!(reponse.entete("content-type"), Some(genre), "{nom}");
        assert_eq!(reponse.entete("x-content-type-options"), Some("nosniff"));
        assert_eq!(reponse.entete("content-security-policy"), Some("sandbox"));
    }
    // Un lien qui reste dans les maquettes est suivi.
    let dossier = projet.memoire(DOSSIER);
    symlink("v.jpg", dossier.join("lien.jpg")).expect("lien");
    assert_eq!(lire(&projet, "lien.jpg").statut, 200);
}

#[test]
fn REQ007_AC4_seules_les_images_des_maquettes_sont_servies_liens_suivis_compris() {
    let projet = Projet::nouveau();
    let _kabiri = projet.lancer(&[]);
    ecrire(&projet, "secret.png", "secret");
    ecrire(&projet, "factory/hors.png", "secret");
    ecrire(
        &projet,
        &format!("{DOSSIER}/page.html"),
        "<script></script>",
    );
    ecrire(&projet, &format!("{DOSSIER}/dessin.svg"), "<svg/>");
    let dossier = projet.memoire(DOSSIER);
    symlink(projet.memoire("secret.png"), dossier.join("fuite.png")).expect("lien");
    symlink("..", dossier.join("parent")).expect("lien");
    symlink("page.html", dossier.join("deguise.png")).expect("lien");
    fs::create_dir(dossier.join("sous.png")).expect("dossier");

    for chemin in [
        "page.html",
        "dessin.svg",
        "deguise.png",
        "fuite.png",
        "parent/hors.png",
        "../hors.png",
        "%2e%2e/hors.png",
        "..%2f..%2fsecret.png",
        "sous.png",
        "absente.png",
    ] {
        let reponse = lire(&projet, chemin);
        assert_eq!(reponse.statut, 404, "{chemin} : {}", reponse.corps);
    }
    let absolu = projet.memoire("secret.png");
    let absolu = absolu.to_str().expect("chemin").replace('/', "%2f");
    assert_eq!(lire(&projet, &absolu).statut, 404);
}

#[test]
fn REQ007_AC4_un_dossier_de_maquettes_qui_est_un_lien_ne_sert_rien() {
    let projet = Projet::nouveau();
    let _kabiri = projet.lancer(&[]);
    ecrire(&projet, "ailleurs/secret.png", "secret");
    fs::create_dir_all(projet.memoire("factory")).expect("dossier");
    symlink("../ailleurs", projet.memoire(DOSSIER)).expect("lien");
    assert_eq!(lire(&projet, "secret.png").statut, 404);
}

#[test]
fn REQ090_AC4_les_maquettes_de_la_copie_sont_servies_dans_les_memes_limites() {
    let projet = depot::projet();
    retenir_le_traitement(&projet);
    reussie(projet.kanban(&["soumettre", "prêt"], "trier"));
    let copie = copie_du_serveur(&projet);
    drop(copie.occuper(1, true, None).expect("préparation"));
    noter_le_travail(&projet, 1, Statut::EnCours, Some(EtatTravail::EnCours));
    let memoire = copie.code().join(".kabiri");
    let dossier = memoire.join(DOSSIER);
    depot::poser(dossier.join("v.png"), "de la copie");
    depot::poser(dossier.join("page.html"), "<script></script>");
    depot::poser(memoire.join("secret.png"), "secret");
    symlink(projet.memoire("secret.png"), dossier.join("dehors.png")).expect("lien");
    symlink("../../secret.png", dossier.join("fuite.png")).expect("lien");
    ecrire(&projet, "secret.png", "secret");
    ecrire(&projet, &format!("{DOSSIER}/principale.png"), "principale");
    let _kabiri = projet.lancer(&[]);

    let reponse = lire(&projet, "v.png?ticket=1");
    assert_eq!(
        (reponse.statut, reponse.corps.as_str()),
        (200, "de la copie")
    );
    assert_eq!(reponse.entete("content-type"), Some("image/png"));
    assert_eq!(reponse.entete("content-security-policy"), Some("sandbox"));
    for chemin in [
        "page.html",
        "dehors.png",
        "fuite.png",
        "../secret.png",
        "%2e%2e/%2e%2e/secret.png",
        "principale.png",
    ] {
        let chemin = format!("{chemin}?ticket=1");
        assert_eq!(lire(&projet, &chemin).statut, 404, "{chemin}");
    }
    // Sans ticket, ou sans un numéro du kanban, c'est le dossier principal.
    for suite in ["", "?ticket=9", "?ticket=../1", "?ticket="] {
        let chemin = format!("principale.png{suite}");
        assert_eq!(lire(&projet, &chemin).corps, "principale", "{chemin}");
        let chemin = format!("v.png{suite}");
        assert_eq!(lire(&projet, &chemin).statut, 404, "{chemin}");
    }

    // Deux développements : chaque ticket a les siennes.
    depot::en_developpement(&projet, 2);
    let (seconde, _verrou) = copie_du_serveur(&projet)
        .reserver(2, true, None)
        .expect("seconde copie");
    let dossier = seconde.code().join(".kabiri").join(DOSSIER);
    depot::poser(dossier.join("v.png"), "de la seconde");
    assert_eq!(lire(&projet, "v.png?ticket=1").corps, "de la copie");
    assert_eq!(lire(&projet, "v.png?ticket=2").corps, "de la seconde");

    // Le ticket parti de « Développement », la page relit le dossier principal.
    noter_le_travail(&projet, 1, Statut::ATrier, Some(EtatTravail::Garde));
    assert_eq!(lire(&projet, "principale.png?ticket=1").corps, "principale");
    assert_eq!(lire(&projet, "v.png?ticket=1").statut, 404);
    assert_eq!(lire(&projet, "v.png?ticket=2").corps, "de la seconde");
}
