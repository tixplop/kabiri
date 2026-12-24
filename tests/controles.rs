// Les noms des tests citent l'exigence et le critère d'acceptation qu'ils prouvent.
#![allow(non_snake_case)]

mod commun;

use std::collections::BTreeMap;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::process::Output;

use commun::Projet;

fn assert_refus(sortie: &Output, code: i32, message: &str) {
    assert_eq!(sortie.status.code(), Some(code));
    assert_eq!(
        String::from_utf8_lossy(&sortie.stderr),
        format!("{message}\n")
    );
    assert!(sortie.stdout.is_empty());
}

#[test]
fn REQ003_AC1_claude_introuvable_dit_de_l_installer_et_s_arrete() {
    let projet = Projet::nouveau();
    // Un PATH où il n'y a aucun `claude`.
    let vide = projet.cache.join("aucun-programme");
    std::fs::create_dir_all(&vide).expect("dossier vide");

    let sortie = projet.executer_avec(&[("PATH", vide.to_str().expect("chemin"))], &[]);

    assert_refus(
        &sortie,
        1,
        "Claude Code est introuvable. Installe-le, puis relance kabiri.",
    );
    assert!(!projet.memoire("").exists());
}

#[test]
fn REQ003_AC2_claude_non_connecte_dit_comment_se_connecter_et_s_arrete() {
    let projet = Projet::nouveau();

    let sortie = projet.executer_avec(&[("FAUX_CLAUDE_DECONNECTE", "1")], &[]);

    assert_refus(
        &sortie,
        1,
        "Claude Code n'est pas connecté. Lance claude, connecte-toi, puis relance kabiri.",
    );
    assert!(!projet.memoire("").exists());
}

#[test]
fn REQ004_AC2_code_sans_memoire_est_refuse_sans_rien_creer() {
    let projet = Projet::nouveau();
    let code = projet.dossier.join("main.rs");
    std::fs::write(&code, "fn main() {}\n").expect("code");

    let sortie = projet.executer(&[]);

    assert_refus(
        &sortie,
        1,
        "Ce dossier contient du code que Kabiri ne sait pas reprendre. Rien n'a été créé.",
    );
    assert!(!projet.memoire("").exists());
    let entrees = std::fs::read_dir(&projet.dossier).expect("projet").count();
    assert_eq!(entrees, 1);
    assert_eq!(
        std::fs::read_to_string(code).expect("code"),
        "fn main() {}\n"
    );
    assert!(!projet.cache.exists());
}

#[test]
fn REQ005_AC2_mode_inconnu_refuse_avec_les_modes_possibles() {
    let projet = Projet::nouveau();
    for valeur in ["x", "", "AUTO", "plan", "bypassPermissions"] {
        let sortie = projet.executer(&["--mode", valeur]);
        assert_refus(
            &sortie,
            2,
            &format!("Mode inconnu : « {valeur} ». Modes possibles : auto, acceptEdits, manual."),
        );
    }
    assert!(!projet.memoire("").exists());
}

#[test]
fn les_modes_possibles_sont_acceptes_et_ne_changent_pas_une_instance_lancee() {
    let projet = Projet::nouveau();
    let _premier = projet.lancer(&["--mode", "acceptEdits"]);

    for mode in ["auto", "acceptEdits", "manual"] {
        let sortie = projet.executer(&["--mode", mode]);
        assert_eq!(sortie.status.code(), Some(0), "{mode}");
        assert_eq!(
            String::from_utf8_lossy(&sortie.stdout),
            format!(
                "Kabiri tourne déjà : https://localhost:{}\n\
                 Pour changer de port ou de mode, arrête-le d'abord (Ctrl+C).\n",
                projet.base
            )
        );
    }
}

/// Contenu et droit d'exécution de chaque fichier sous `racine`.
fn fichiers(racine: &Path) -> BTreeMap<String, (Vec<u8>, bool)> {
    let mut trouves = BTreeMap::new();
    let mut a_lire = vec![racine.to_path_buf()];
    while let Some(dossier) = a_lire.pop() {
        for entree in std::fs::read_dir(&dossier).expect("dossier") {
            let chemin = entree.expect("entrée").path();
            if chemin.is_dir() {
                a_lire.push(chemin);
                continue;
            }
            let nom = chemin.strip_prefix(racine).expect("sous la racine");
            let droits = std::fs::metadata(&chemin).expect("droits").permissions();
            trouves.insert(
                nom.to_string_lossy().into_owned(),
                (
                    std::fs::read(&chemin).expect("contenu"),
                    droits.mode() & 0o100 != 0,
                ),
            );
        }
    }
    trouves
}

#[test]
fn la_factory_jointe_est_recopiee_dans_le_cache_et_refaite_si_elle_differe() {
    const MANIFESTE: &str = ".claude-plugin/plugin.json";
    let projet = Projet::nouveau();
    let version = env!("CARGO_PKG_VERSION");
    let copie = projet.cache.join("kabiri/factory").join(version);

    let mut attendu = fichiers(&Path::new(env!("CARGO_MANIFEST_DIR")).join("factory/plugin"));
    let manifeste = attendu.get_mut(MANIFESTE).expect("manifeste");
    let texte = String::from_utf8(manifeste.0.clone()).expect("manifeste en UTF-8");
    let avant = texte
        .lines()
        .find(|ligne| ligne.trim_start().starts_with("\"version\""))
        .expect("version du plugin");
    manifeste.0 = texte
        .replace(avant, &format!("  \"version\": \"{version}\","))
        .into_bytes();

    drop(projet.lancer(&[]));
    assert_eq!(fichiers(&copie), attendu);

    // Une copie conforme est laissée telle quelle.
    let repere = copie.join("scripts/lib.sh");
    let inode = || std::fs::metadata(&repere).expect("copie").ino();
    let premiere = inode();
    drop(projet.lancer(&[]));
    assert_eq!(inode(), premiere);

    // Contenu changé, droit perdu, fichier en trop : chacun fait refaire la copie.
    let abimer: [&dyn Fn(); 3] = [
        &|| std::fs::write(&repere, "autre").expect("contenu changé"),
        &|| {
            std::fs::set_permissions(&repere, std::fs::Permissions::from_mode(0o644))
                .expect("droits")
        },
        &|| std::fs::write(copie.join("en-trop"), "x").expect("fichier en trop"),
    ];
    for (cas, abimer) in abimer.iter().enumerate() {
        abimer();
        drop(projet.lancer(&[]));
        assert_eq!(fichiers(&copie), attendu, "cas {cas}");
    }
    let voisins = std::fs::read_dir(projet.cache.join("kabiri/factory"))
        .expect("cache")
        .count();
    assert_eq!(voisins, 1, "dossier provisoire resté");
}
