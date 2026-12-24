use std::process::Command;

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
    assert_eq!(
        String::from_utf8_lossy(&sortie.stderr),
        "Usage : kabiri [--port <port>] [--mode <mode>] | kabiri --mot-de-passe | kabiri --version\n"
    );
}
