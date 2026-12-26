// Les noms des tests citent l'exigence et le critère d'acceptation qu'ils prouvent.
#![allow(non_snake_case)]

mod commun;

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::process::Output;

use commun::{Projet, avec_du_code, ecrire, factory_attendue, fichiers, git};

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
fn REQ004_AC2_du_code_avec_un_depot_et_un_commit_ouvre_la_page() {
    let projet = Projet::nouveau();
    avec_du_code(&projet);

    let _kabiri = projet.lancer(&[]);

    assert_eq!(projet.requete_retenue("/", &[]).statut, 200);
}

/// Le lancement refusé avec ce message n'a rien créé ni changé.
fn assert_rien_cree(projet: &Projet, message: &str) {
    let avant = fichiers(&projet.dossier);

    let sortie = projet.executer(&[]);

    assert_refus(&sortie, 1, message);
    assert_eq!(fichiers(&projet.dossier), avant);
    assert!(!projet.memoire("").exists());
    assert!(!projet.cache.exists());
}

const SANS_DEPOT: &str = "Ce dossier contient du code, mais pas de dépôt git à sa racine. Rien n'a été créé.\n\
    Crée le dépôt (git init), fais un premier commit, puis relance kabiri.\n\
    Si le dépôt est dans un dossier parent, lance kabiri depuis ce dossier.";

#[test]
fn REQ004_AC3_AC4_du_code_sans_depot_a_sa_racine_est_refuse_sans_rien_creer() {
    let projet = Projet::nouveau();
    ecrire(&projet, "main.rs", "fn main() {}\n");
    assert_rien_cree(&projet, SANS_DEPOT);
    assert!(!projet.dossier.join(".git").exists());

    // Le dépôt d'un dossier parent ne compte pas.
    let projet = Projet::nouveau_dans("code");
    avec_du_code(&projet);
    let parent = projet.dossier.parent().expect("parent");
    std::fs::rename(projet.dossier.join(".git"), parent.join(".git")).expect("dépôt au-dessus");
    assert_rien_cree(&projet, SANS_DEPOT);
}

#[test]
fn REQ004_AC3_AC5_un_depot_sans_commit_est_refuse_sans_rien_creer() {
    let projet = Projet::nouveau();
    ecrire(&projet, "main.rs", "fn main() {}\n");
    git(&projet, &["init", "--quiet"]);

    assert_rien_cree(
        &projet,
        "Ce dépôt git n'a aucun commit. Rien n'a été créé.\n\
         Fais un premier commit, puis relance kabiri.",
    );
}

#[test]
fn REQ004_AC3_un_depot_que_git_ne_lit_pas_donne_le_message_de_git() {
    let projet = Projet::nouveau();
    ecrire(&projet, "main.rs", "fn main() {}\n");
    ecrire(&projet, ".git", "sans valeur\n");

    let sortie = projet.executer(&[]);

    assert_eq!(sortie.status.code(), Some(1));
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    let debut = "Git ne peut pas lire ce dépôt. Rien n'a été créé.\nfatal: ";
    assert!(erreur.starts_with(debut), "{erreur}");
    assert!(!projet.memoire("").exists());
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
                "Kabiri tourne déjà : {}\n\
                 Pour changer de port ou de mode, arrête-le d'abord (Ctrl+C).\n",
                projet.adresse_a_jeton(projet.base)
            )
        );
    }
}

#[test]
fn la_factory_jointe_est_recopiee_dans_le_cache_et_refaite_si_elle_differe() {
    let projet = Projet::nouveau();
    let version = env!("CARGO_PKG_VERSION");
    let copie = projet.cache.join("kabiri/factory").join(version);
    let attendu = factory_attendue();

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
