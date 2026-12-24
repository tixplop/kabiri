// Les noms des tests citent l'exigence et le critère d'acceptation qu'ils prouvent.
#![allow(non_snake_case)]

mod commun;

use std::path::Path;
use std::process::Command;

use commun::{Projet, factory_attendue, fichiers};

const DEPOT: &str = env!("CARGO_MANIFEST_DIR");

#[test]
fn REQ022_AC1_une_commande_installe_kabiri_qui_se_lance_depuis_un_autre_projet() {
    let projet = Projet::nouveau();
    let racine = projet.cache.join("installation");
    // Le dossier `target/` de ces tests, déjà compilé.
    let cible = Path::new(env!("CARGO_BIN_EXE_kabiri"))
        .ancestors()
        .nth(2)
        .expect("dossier de compilation");

    let sortie = Command::new(env!("CARGO"))
        .args(["install", "--path", ".", "--debug", "--locked", "--offline"])
        .arg("--root")
        .arg(&racine)
        .arg("--target-dir")
        .arg(cible)
        .current_dir(DEPOT)
        .output()
        .expect("lancement de cargo");
    assert!(
        sortie.status.success(),
        "{}",
        String::from_utf8_lossy(&sortie.stderr)
    );

    let programmes = racine.join("bin");
    assert!(programmes.join("kabiri").is_file());
    let mut autre = Projet::nouveau();
    // Le même cache : la factory y vient du programme installé.
    autre.cache.clone_from(&projet.cache);
    for projet in [&projet, &autre] {
        let kabiri = projet.lancer_installe(&programmes);
        assert_eq!(
            kabiri.lignes[0],
            format!("Kabiri tourne : https://localhost:{}", projet.base)
        );
        assert!(projet.page(projet.base).contains("<title>Kabiri</title>"));
    }
    let copie = projet
        .cache
        .join("kabiri/factory")
        .join(env!("CARGO_PKG_VERSION"));
    assert_eq!(fichiers(&copie), factory_attendue());
}

/// Le texte d'une section `## <titre>` du README, sous-sections comprises.
fn section<'a>(readme: &'a str, titre: &str) -> &'a str {
    readme
        .split("\n## ")
        .find_map(|bloc| bloc.strip_prefix(titre)?.strip_prefix('\n'))
        .unwrap_or_else(|| panic!("section absente : {titre}"))
}

#[test]
fn REQ022_AC2_le_readme_explique_de_l_installation_au_telephone() {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    let rust = concat!("Rust ", env!("CARGO_PKG_RUST_VERSION"));
    let attendus: [(&str, &[&str]); 7] = [
        ("Installation", &["\ncargo install --path .\n"]),
        ("Prérequis", &[rust, "Claude Code", "connecté", "git"]),
        (
            "Premier lancement",
            &["\nkabiri\n", "Kabiri tourne : https://localhost:8443"],
        ),
        (
            "Importer un projet simple-factory",
            &["../project/", "« Importer »", "« Pas maintenant »"],
        ),
        (
            "Accès depuis un téléphone",
            &[
                "kabiri --mot-de-passe",
                "Depuis un autre appareil : https://",
                "### Avec WSL 2",
                "networkingMode=mirrored",
                "netsh interface portproxy add v4tov4",
                "New-NetFirewallRule",
            ],
        ),
        (
            "Avertissement du navigateur",
            &["certificat", "n'est pas privée", "Continuer vers le site"],
        ),
        (
            "Limites connues",
            &["notifications sur Chrome Android", "ramené à 0.1.0"],
        ),
    ];
    for (titre, textes) in attendus {
        let texte = section(&readme, titre);
        for attendu in textes {
            assert!(texte.contains(attendu), "{titre} : {attendu:?}");
        }
    }
}
