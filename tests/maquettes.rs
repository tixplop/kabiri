//! Les maquettes citées dans une question : la page les lit, rien d'autre ne sort avec elles.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::os::unix::fs::symlink;

use commun::{Projet, Reponse};

const DOSSIER: &str = "factory/maquettes";

fn ecrire(projet: &Projet, nom: &str, contenu: &str) {
    let fichier = projet.memoire(nom);
    fs::create_dir_all(fichier.parent().expect("dossier")).expect("dossier");
    fs::write(fichier, contenu).expect("écriture");
}

fn lire(projet: &Projet, chemin: &str) -> Reponse {
    let adresse = format!("/donnees/maquettes/{chemin}");
    projet.requete("localhost", &adresse, &["--path-as-is"])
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
