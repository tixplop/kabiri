// Les noms des tests citent l'exigence et le critère d'acceptation qu'ils prouvent.
#![allow(non_snake_case)]

mod commun;

use std::process::Command;

use commun::{Projet, USAGE};

#[test]
fn version_affiche_la_version_du_manifeste() {
    let sortie = Command::new(env!("CARGO_BIN_EXE_kabiri"))
        .arg("--version")
        .output()
        .expect("lancement de kabiri");
    assert!(sortie.status.success());
    assert_eq!(
        String::from_utf8_lossy(&sortie.stdout),
        concat!("kabiri ", env!("CARGO_PKG_VERSION"), "\n")
    );
}

#[test]
fn option_inconnue_est_refusee() {
    let sortie = Command::new(env!("CARGO_BIN_EXE_kabiri"))
        .arg("--inconnue")
        .output()
        .expect("lancement de kabiri");
    assert_eq!(sortie.status.code(), Some(2));
    assert!(sortie.stdout.is_empty());
    assert_eq!(String::from_utf8_lossy(&sortie.stderr), USAGE);
}

#[test]
fn REQ025_AC5_update_melee_a_une_autre_option_est_refusee_avec_l_usage() {
    let sortie = Command::new(env!("CARGO_BIN_EXE_kabiri"))
        .args(["--update", "--port", "9000"])
        .output()
        .expect("lancement de kabiri");
    assert_eq!(sortie.status.code(), Some(2));
    assert!(sortie.stdout.is_empty());
    assert_eq!(String::from_utf8_lossy(&sortie.stderr), USAGE);
}

#[test]
fn REQ024_AC1_AC2_la_page_servie_donne_la_version_du_manifeste() {
    let sortie = Command::new(env!("CARGO_BIN_EXE_kabiri"))
        .arg("--version")
        .output()
        .expect("lancement de kabiri");
    let annoncee = String::from_utf8(sortie.stdout).expect("version en UTF-8");
    let version = annoncee.trim().strip_prefix("kabiri ").expect("version");
    assert_eq!(version, env!("CARGO_PKG_VERSION"));

    let projet = Projet::nouveau();
    let _kabiri = projet.lancer(&[]);
    let page = projet.page(projet.base);
    let pied = format!("<footer class=\"pied\">Kabiri {version}</footer>");
    assert!(page.contains(&format!("</main>\n{pied}\n")), "{page}");

    // La page du dépôt ne porte pas le numéro : il y est mis d'après le manifeste.
    let source = include_str!("../page/index.html");
    assert!(source.contains("<footer class=\"pied\">Kabiri {{version}}</footer>"));
    assert!(!source.contains(version));
}
