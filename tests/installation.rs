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

/// Une fausse version livrée dans `livraison` : un `kabiri` qui ne sait dire que `version`.
fn livrer(livraison: &Path, version: &str) {
    let script = format!(
        "set -e; mkdir -p '{0}'; cd '{0}'; printf '#!/bin/sh\necho kabiri {version}\n' > kabiri
         chmod +x kabiri; tar -czf kabiri-linux-x86_64.tar.gz kabiri; rm kabiri
         sha256sum kabiri-linux-x86_64.tar.gz > kabiri-linux-x86_64.tar.gz.sha256",
        livraison.display()
    );
    let etat = Command::new("sh").args(["-c", &script]).status();
    assert!(etat.expect("lancement de sh").success());
}

#[test]
fn REQ022_AC1_le_script_installe_met_a_jour_et_refuse_une_archive_abimee() {
    let projet = Projet::nouveau();
    // Une espace dans les chemins : ils doivent être protégés dans le script.
    let livraison = projet.cache.join("version livree");
    let dossier = projet.cache.join("mes programmes");
    let installer = || {
        let sortie = Command::new("sh")
            .arg(Path::new(DEPOT).join("installer-kabiri.sh"))
            .env(
                "KABIRI_ADRESSE",
                format!("file://{}", livraison.display()).replace(' ', "%20"),
            )
            .env("KABIRI_DOSSIER", &dossier)
            .output()
            .expect("lancement du script");
        let texte = [sortie.stdout, sortie.stderr].concat();
        (
            sortie.status.success(),
            String::from_utf8(texte).expect("UTF-8"),
        )
    };
    let version = || {
        let sortie = Command::new(dossier.join("kabiri")).output();
        String::from_utf8(sortie.expect("kabiri installé").stdout).expect("UTF-8")
    };

    for numero in ["0.2.0", "0.3.0"] {
        livrer(&livraison, numero);
        let (reussi, texte) = installer();
        assert!(reussi, "{texte}");
        assert!(texte.contains(&format!("Installé : kabiri {numero}")));
        assert!(texte.contains("PATH"), "{texte}");
        assert_eq!(version(), format!("kabiri {numero}\n"));
    }

    // Archive abîmée, puis absente : la version installée reste en place, sans reste de copie.
    livrer(&livraison, "0.4.0");
    let archive = livraison.join("kabiri-linux-x86_64.tar.gz");
    std::fs::write(&archive, "abîmée").expect("archive");
    let (reussi, texte) = installer();
    assert!(!reussi && texte.contains("empreinte"), "{texte}");
    std::fs::remove_file(&archive).expect("archive");
    let (reussi, texte) = installer();
    assert!(
        !reussi && texte.contains("téléchargement impossible"),
        "{texte}"
    );
    assert_eq!(version(), "kabiri 0.3.0\n");
    assert_eq!(std::fs::read_dir(&dossier).expect("dossier").count(), 1);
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
        (
            "Installation",
            &[
                "releases/latest/download/installer-kabiri.sh | sh\n",
                "\ncargo install --path .\n",
                rust,
            ],
        ),
        ("Prérequis", &["Claude Code", "connecté", "git"]),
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
