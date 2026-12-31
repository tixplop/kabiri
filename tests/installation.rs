// Les noms des tests citent l'exigence et le critère d'acceptation qu'ils prouvent.
#![allow(non_snake_case)]

mod commun;

use std::os::unix::fs::PermissionsExt;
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
            format!("Kabiri tourne : {}", projet.adresse_a_jeton(projet.base))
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
            .env("KABIRI_ADRESSE", adresse(&livraison))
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

/// L'adresse `file://` d'une version livrée, donnée au script par `KABIRI_ADRESSE`.
fn adresse(livraison: &Path) -> String {
    format!("file://{}", livraison.display()).replace(' ', "%20")
}

#[test]
fn REQ025_AC1_AC2_AC3_AC4_update_remplace_le_programme_lance_ou_dit_pourquoi_il_reste() {
    let projet = Projet::nouveau();
    let livraison = projet.cache.join("version livree");
    let dossier = projet.cache.join("mes programmes");
    // Une copie du programme compilé, hors du PATH, lancée depuis un dossier vide.
    let programme = dossier.join("kabiri");
    std::fs::create_dir_all(&dossier).expect("dossier du programme");
    std::fs::copy(env!("CARGO_BIN_EXE_kabiri"), &programme).expect("copie de kabiri");
    let origine = std::fs::read(&programme).expect("programme");
    // Sans Claude Code : le PATH ne contient que les outils du système.
    let systeme = "/usr/bin:/bin";
    assert!(std::env::split_paths(systeme).all(|d| !d.join("claude").exists()));
    let mettre_a_jour = |reglages: &[(&str, String)]| {
        let sortie = Command::new(&programme)
            .arg("--update")
            .current_dir(&projet.dossier)
            .env_clear()
            .env("PATH", systeme)
            .env("HOME", &projet.cache)
            // Remplacé par le dossier du programme lancé.
            .env("KABIRI_DOSSIER", projet.cache.join("ailleurs"))
            .envs(reglages.iter().map(|(nom, valeur)| (nom, valeur)))
            .output()
            .expect("lancement de kabiri");
        (
            sortie.status.code(),
            String::from_utf8(sortie.stdout).expect("UTF-8"),
            String::from_utf8(sortie.stderr).expect("UTF-8"),
        )
    };
    let livree = [("KABIRI_ADRESSE", adresse(&livraison))];
    let echec = |reglages: &[(&str, String)], raison: &str| {
        let (code, sortie, erreurs) = mettre_a_jour(reglages);
        assert_eq!(code, Some(1), "{sortie}{erreurs}");
        assert!(erreurs.contains(raison), "{erreurs}");
        assert!(erreurs.contains("Rien n'a été changé."), "{erreurs}");
        assert!(erreurs.contains("La mise à jour a échoué."), "{erreurs}");
        assert!(!sortie.contains("relance-le"), "{sortie}");
        assert_eq!(std::fs::read(&programme).expect("programme"), origine);
        assert_eq!(std::fs::read_dir(&dossier).expect("dossier").count(), 1);
        erreurs
    };

    // La dernière version publiée, même avec une version fixée dans l'environnement. Le faux
    // `curl` échoue : rien n'est demandé à GitHub.
    let outils = projet.cache.join("outils");
    std::fs::create_dir_all(&outils).expect("outils");
    std::os::unix::fs::symlink("/bin/false", outils.join("curl")).expect("faux curl");
    echec(
        &[
            ("PATH", format!("{}:{systeme}", outils.display())),
            ("KABIRI_VERSION", "v0.0.1".to_string()),
        ],
        "téléchargement impossible : https://github.com/tixplop/kabiri/releases/latest/download/",
    );

    livrer(&livraison, "9.9.9");
    let archive = livraison.join("kabiri-linux-x86_64.tar.gz");
    let intacte = std::fs::read(&archive).expect("archive");
    std::fs::write(&archive, "abîmée").expect("archive");
    echec(&livree, "ne correspond pas à son empreinte");
    std::fs::remove_file(&archive).expect("archive");
    echec(&livree, "téléchargement impossible");

    std::fs::write(&archive, intacte).expect("archive");
    let droits = |mode| {
        std::fs::set_permissions(&dossier, std::fs::Permissions::from_mode(mode)).expect("droits")
    };
    droits(0o555);
    let protege = format!("impossible d'écrire dans le dossier {}", dossier.display());
    let erreurs = echec(&livree, &protege);
    droits(0o755);
    // Le message est celui du script, pas celui, en anglais, de l'outil.
    assert!(!erreurs.contains("mktemp"), "{erreurs}");

    let (code, sortie, erreurs) = mettre_a_jour(&livree);
    assert_eq!(code, Some(0), "{sortie}{erreurs}");
    let installe = format!("Installé : kabiri 9.9.9, dans {}", programme.display());
    assert!(sortie.contains(&installe), "{sortie}");
    assert!(
        sortie.contains("Si Kabiri tourne déjà, arrête-le (Ctrl+C) puis relance-le."),
        "{sortie}"
    );
    let remplace = Command::new(&programme).output().expect("nouveau kabiri");
    assert_eq!(String::from_utf8_lossy(&remplace.stdout), "kabiri 9.9.9\n");
    assert!(!projet.cache.join("ailleurs").exists());
    // Ni `.kabiri/` ni rien d'autre dans le dossier courant.
    assert_eq!(
        std::fs::read_dir(&projet.dossier).expect("projet").count(),
        0
    );
}

#[test]
fn REQ025_AC5_le_readme_donne_la_commande_de_mise_a_jour() {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    let installation = section(&readme, "Installation");
    assert!(installation.contains("\nkabiri --update\n"));
    assert!(installation.contains("puis relance Kabiri"));
    assert!(!installation.contains("relance la même commande"));
}

#[test]
fn REQ022_AC3_la_presentation_montre_le_logo_avec_un_texte_de_remplacement() {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    let presentation = readme.split("\n## ").next().expect("présentation");
    let logo = presentation
        .split("<img ")
        .skip(1)
        .filter_map(|balise| balise.split('>').next())
        .find(|balise| balise.contains("src=\"page/logo.svg\""))
        .expect("logo dans la présentation");
    let alt = logo
        .split_once("alt=\"")
        .and_then(|(_, reste)| reste.split('"').next())
        .expect("texte de remplacement");
    assert!(!alt.trim().is_empty());
    assert!(Path::new(DEPOT).join("page/logo.svg").is_file());
}

#[test]
fn REQ022_AC4_AC5_le_readme_montre_trois_captures_legendees_de_la_page() {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    // Entre la présentation et les prérequis.
    let titres: Vec<&str> = readme
        .lines()
        .filter(|ligne| ligne.starts_with("## "))
        .collect();
    assert_eq!(titres[..2], ["## Aperçu", "## Prérequis"]);
    // Chaque capture : sa légende, puis son image.
    let blocs: Vec<&str> = section(&readme, "Aperçu")
        .split("\n\n")
        .map(str::trim)
        .filter(|bloc| !bloc.is_empty())
        .collect();
    assert_eq!(blocs.len(), 6, "{blocs:?}");
    for (paire, nom) in blocs.chunks(2).zip(["atelier", "kanban", "statistiques"]) {
        let (legende, image) = (paire[0], paire[1]);
        assert!(
            !legende.starts_with('!') && legende.ends_with('.'),
            "{legende}"
        );
        let chemin = format!("docs/captures/{nom}.png");
        let alt = image
            .strip_prefix("![")
            .and_then(|reste| reste.strip_suffix(&format!("]({chemin})")))
            .unwrap_or_else(|| panic!("image attendue : {chemin}, lu : {image}"));
        assert!(!alt.trim().is_empty(), "{chemin}");
        verifier_capture(&chemin);
    }
}

/// Lisible dans un README : un PNG d'au plus 1 200 px de page en double densité, et 300 Ko. Ce que
/// montre l'image (cadrage, projet d'exemple, rien de personnel) se relit à l'œil.
fn verifier_capture(chemin: &str) -> Vec<u8> {
    let octets = std::fs::read(Path::new(DEPOT).join(chemin)).expect("capture dans le dépôt");
    assert!(octets.starts_with(b"\x89PNG\r\n\x1a\n"), "{chemin}");
    let largeur = u32::from_be_bytes(octets[16..20].try_into().expect("largeur du PNG"));
    assert!(largeur <= 2400, "{chemin} : {largeur} px");
    assert!(
        octets.len() <= 300 * 1024,
        "{chemin} : {} octets",
        octets.len()
    );
    octets
}

#[test]
fn REQ034_AC4_les_captures_du_guide_ne_portent_aucun_texte_cache() {
    // Ce que montre l'image se relit à l'œil ; ici, ce que le fichier porte sans le montrer.
    for nom in ["atelier", "kanban", "question", "statistiques"] {
        let chemin = format!("docs/captures/{nom}.png");
        let octets = verifier_capture(&chemin);
        // Les blocs d'un PNG : longueur, type, données, contrôle.
        let mut reste = &octets[8..];
        while reste.len() >= 12 {
            let longueur = u32::from_be_bytes(reste[..4].try_into().expect("longueur")) as usize;
            let genre = &reste[4..8];
            assert!(
                ![b"tEXt", b"zTXt", b"iTXt", b"eXIf"]
                    .iter()
                    .any(|texte| genre == *texte),
                "{chemin} : bloc {}",
                String::from_utf8_lossy(genre)
            );
            reste = &reste[longueur + 12..];
        }
    }
}

#[test]
fn REQ022_AC6_le_readme_presente_le_guide_et_son_bouton() {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    let lancement = section(&readme, "Premier lancement")
        .split("\n### ")
        .next()
        .expect("premier lancement");
    let lancement = une_ligne(lancement);
    for attendu in [
        "guide utilisateur",
        "bouton « ? »",
        "en haut à droite de la page",
        "juste avant celui du thème",
    ] {
        assert!(lancement.contains(attendu), "{attendu} : {lancement}");
    }
}

#[test]
fn REQ022_AC14_REQ034_AC22_AC35_AC37_AC39_AC41_AC44_AC47_AC51_AC53_AC55_AC56_le_readme_dit_comment_demander_un_changement()
 {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    let blocs: Vec<String> = section(&readme, "Premier lancement")
        .split("\n\n")
        .map(une_ligne)
        .collect();
    let guide = blocs
        .iter()
        .position(|bloc| bloc.starts_with("Le guide utilisateur"))
        .expect("le paragraphe du guide");
    let attendus = [
        "### Demander un changement",
        "Pour changer un produit déjà livré, tu as trois façons de commencer.",
        "**Discussion.** Pour une décision qui donne plusieurs tickets. L'agent te conseille, puis \
         te propose les tickets. Tu les relis avant de les créer.",
        "**Atelier.** Pour une évolution à spécifier en détail. Kabiri te pose des questions, puis \
         prépare un ticket complet.",
        "**Nouveau ticket.** Pour une demande simple, que tu peux décrire en quelques phrases.",
        "La discussion marche aussi pendant qu'un ticket est en cours. Elle consomme alors le \
         budget Claude en même temps que lui.",
        "**Retrouver une discussion.** Dans « Discussion », la liste « Historique » garde toutes \
         tes discussions, la plus récente en haut. Sur un petit écran, elle s'ouvre avec le bouton \
         « Historique ». Clique sur une discussion pour la relire. Pour la continuer, écris un \
         message : l'agent se souvient de ce que vous avez dit.",
        "L'agent ne répond qu'à un message à la fois. Pendant ce temps, tu peux relire les autres \
         discussions ou préparer un message, puis l'envoyer après sa réponse.",
        "**Analyse.** Pendant un développement, Kabiri analyse les demandes \
         suivantes, une à une. Si rien n'est en développement et qu'aucune analyse n'attend, la \
         demande démarre sans analyse. Une session lit le code et prépare le travail, sans rien \
         modifier. Elle peut te poser des questions. Les livraisons, les revues et les audits ne \
         sont pas analysés.",
        "Pour suivre une analyse, ouvre l'onglet « Analyse » : il montre le travail en cours. Une \
         fois l'analyse terminée, clique sur le ticket, puis sur « Lire l'analyse ». « Arrêter et \
         remettre à trier » arrête l'analyse sans mettre Kabiri en pause.",
        "L'analyse dit aussi de quelles demandes le ticket dépend. Tant qu'elles ne sont pas dans \
         « Fait », sa carte écrit « Attend #41 », et les demandes qui n'attendent rien passent \
         devant. Pour corriger la liste, ouvre le ticket, coche ou décoche des demandes sous \
         « Dépend de », puis clique sur « Enregistrer ».",
        "Une analyse échouée ne bloque rien : le ticket est développé sans elle, après toutes les \
         demandes qui le précédaient. L'analyse consomme le budget Claude en même temps que le \
         développement.",
        "Si l'analyse montre qu'il n'y a rien à développer, Kabiri te le demande. Réponds « Rien à \
         développer » : le ticket passe dans « Fait » sans développement. Ouvre-le pour lire \
         l'analyse et ce qu'il te reste à faire.",
        "**Voie directe.** Pour un ticket simple, Kabiri choisit seul une voie plus courte. Un seul \
         agent fait tout le travail, puis un autre le relit. Tu n'as pas de maquette à approuver.",
        "Pour demander le cycle complet, écris `cycle complet` dans le ticket. Tu peux alors \
         approuver les changements d'écran avant qu'ils soient faits.",
        "**Copie de travail.** Kabiri développe chaque demande dans une copie de ton projet, à \
         part. Ton projet ne change qu'une fois la demande finie. Sans dépôt git, Kabiri travaille \
         directement dans ton projet.",
        "Les fichiers ignorés par git, comme `.env`, ne sont pas dans la copie. Si les tests en ont \
         besoin, écris leurs noms dans un fichier `.worktreeinclude`, à la racine du projet. Kabiri \
         les copie quand il commence un ticket neuf.",
        "**Fusion.** Si ton projet a reçu un commit pendant le travail, Kabiri réunit les deux et \
         relance tous les tests, avant de toucher à ton projet. Si deux demandes se contredisent, \
         il te pose la question. Ensuite, le ticket dit s'il y a eu un conflit, et où.",
        "**Deux demandes en même temps.** Kabiri développe ensemble deux demandes qui ne \
         dépendent pas l'une de l'autre. Une demande qui en attend une autre ne démarre qu'après \
         elle. Si tu arrêtes l'une, ou si elle échoue, l'autre continue.",
        "Les tests des deux passent l'un après l'autre. Deux développements consomment le budget \
         Claude plus vite. Pour revenir à un seul, ouvre « Configuration ». Sous « Développements \
         en même temps », choisis « 1 développement ».",
        // Les coûts et leurs tokens (AC-034-63), qui finissent la section.
        "**Coûts et tokens.** Les coûts sont des estimations, en euros. À côté, la page montre le \
         total des tokens. Avec un abonnement, rien n'est facturé à l'appel. Pour changer le taux \
         qui convertit les dollars en euros, ouvre « Configuration », puis va à « Taux de l'euro ».",
        "### Reprendre un travail arrêté",
    ];
    assert_eq!(
        blocs.get(guide + 1..guide + 1 + attendus.len()),
        Some(&attendus.map(String::from)[..])
    );
    assert!(!une_ligne(&readme).contains("un ticket à la fois"));
}

#[test]
fn REQ022_AC12_le_readme_explique_le_travail_garde_et_ou_est_la_copie() {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    let lancement = section(&readme, "Premier lancement");
    let travail = une_ligne(
        lancement
            .split("\n### ")
            .find_map(|bloc| bloc.strip_prefix("Reprendre un travail arrêté\n"))
            .expect("la sous-section du travail gardé"),
    );
    for attendu in [
        "Une demande arrêtée ou bloquée garde son travail.",
        "« Mettre dans Prêt » la reprend là où elle en était",
        "« Repartir de zéro » efface ce travail et la refait depuis le projet à jour.",
        "Les copies de travail sont dans `~/.local/state/kabiri/copies/`",
        "deux au plus",
        "Chacune a ses propres dépendances et fichiers de compilation",
        "prend de la place sur le disque",
    ] {
        assert!(travail.contains(attendu), "{attendu} : {travail}");
    }
    // Le deuxième paragraphe, en entier : un ticket fini qui n'est pas entré dans le projet.
    let paragraphes: Vec<String> = lancement
        .split("\n### Reprendre un travail arrêté\n\n")
        .nth(1)
        .expect("la sous-section du travail gardé")
        .split("\n\n")
        .map(une_ligne)
        .collect();
    assert_eq!(
        paragraphes[1],
        "Un ticket fini peut ne pas entrer dans le projet : il dit alors ce qui bloque. Si des \
         fichiers ne sont pas commités, commite-les, ou mets-les de côté avec `git stash -u` et \
         reprends-les plus tard avec `git stash pop`. Si des tests échouent encore après la \
         fusion, Kabiri peut réessayer. Dans les deux cas, clique ensuite sur « Mettre dans Prêt »."
    );
}

#[test]
fn REQ034_AC47_le_readme_cite_les_colonnes_et_les_tickets_en_analyse() {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    assert!(section(&readme, "Aperçu").contains(
        "\n![Les six colonnes du kanban, avec un ticket en cours et sa barre d'avancement]\
         (docs/captures/kanban.png)\n"
    ));
    // Le dossier inconnu, puis l'import.
    for (titre, attendu) in [
        (
            "Premier lancement",
            "ramène les tickets « Prêt », « Analyse » et « Développement » dans « À trier »",
        ),
        (
            "Importer un projet simple-factory",
            "Les tickets « Prêt », « Analyse » et « Développement » arrivent dans « À trier »",
        ),
    ] {
        let texte = une_ligne(section(&readme, titre));
        assert!(texte.contains(attendu), "{attendu} : {texte}");
    }
}

#[test]
fn REQ022_AC7_le_readme_explique_la_prise_en_charge_d_un_projet_existant() {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    let texte = une_ligne(section(&readme, "Un projet qui a déjà du code"));
    for attendu in [
        // Ce qu'il faut.
        "un dépôt git à la racine du dossier, avec au moins un commit et aucun fichier non commité",
        // Ce que Kabiri fait.
        "Kabiri lit le code, lance l'installation et les tests du projet",
        "pose un tag de version local s'il n'y en a pas",
        "crée dans « À trier » le ticket « Préparer le projet »",
        // Ce qu'il ne change pas.
        "Il ne modifie ni les fichiers du projet ni `.gitignore`, et ne commite ni ne pousse rien.",
        "« Reprendre la prise en charge »",
    ] {
        assert!(texte.contains(attendu), "{attendu} : {texte}");
    }
    assert!(!une_ligne(&readme).contains("ne reprend pas un code existant"));
}

#[test]
fn REQ022_AC8_la_presentation_cite_la_discussion_avec_un_agent() {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    let presentation = readme.split("\n## ").next().expect("présentation");
    let presentation = une_ligne(presentation);
    assert!(
        presentation.contains("discussion avec un agent"),
        "{presentation}"
    );
}

#[test]
fn REQ022_AC9_le_readme_cite_les_reglages_du_projet() {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    let lancement = section(&readme, "Premier lancement");
    let reglages = lancement
        .split("\n\n")
        .map(une_ligne)
        .find(|bloc| bloc.contains("« Configuration »"))
        .expect("le paragraphe de Configuration");
    for attendu in [
        "propres au projet",
        "réponses automatiques aux questions qui ont une recommandation",
        "modèles de tickets",
        "choix des MCP",
        "taux de l'euro",
        "guide",
    ] {
        assert!(reglages.contains(attendu), "{attendu} : {reglages}");
    }
}

#[test]
fn REQ022_AC13_le_readme_dit_que_les_couts_sont_des_estimations_en_euros() {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    let texte = une_ligne(section(&readme, "Premier lancement"));
    let attendu = "Les coûts sont des estimations en euros, avec le taux de Kabiri ou celui \
                   choisi dans « Configuration ».";
    assert!(texte.contains(attendu), "{texte}");
}

#[test]
fn REQ022_AC10_le_readme_explique_chaque_option_du_message_d_usage() {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    let usage = kabiri::cli::lire(["--inconnue".into()].into_iter()).expect_err("usage");
    let options: Vec<&str> = usage
        .split(|c: char| !(c.is_ascii_lowercase() || c == '-'))
        .filter(|mot| mot.starts_with("--"))
        .collect();
    assert_eq!(options.len(), 5, "{usage}");
    for option in options {
        assert!(readme.contains(&format!("kabiri {option}")), "{option}");
    }
    assert!(
        une_ligne(&readme).contains("`kabiri --version` affiche la version installée"),
        "--version n'est pas expliquée"
    );
}

/// Les retours à la ligne du Markdown ne coupent pas une phrase.
fn une_ligne(texte: &str) -> String {
    texte.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Le texte d'une section `## <titre>` du README, sous-sections comprises.
fn section<'a>(readme: &'a str, titre: &str) -> &'a str {
    readme
        .split("\n## ")
        .find_map(|bloc| bloc.strip_prefix(titre)?.strip_prefix('\n'))
        .unwrap_or_else(|| panic!("section absente : {titre}"))
}

#[test]
fn REQ022_AC2_REQ029_AC4_AC5_AC7_le_readme_explique_de_l_installation_au_telephone() {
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
            &[
                "\nkabiri\n",
                "Kabiri tourne : https://localhost:8443/?jeton=<jeton>",
                "Ouvre cette adresse complète une fois",
                "ce navigateur est ensuite retenu",
                "Ne la partage pas",
            ],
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
                "l'adresse à jeton",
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
            &[
                "notifications sur Chrome Android",
                "ramené à 0.1.0",
                "aux autres comptes du poste",
                "supprime `.kabiri/jeton`",
            ],
        ),
    ];
    for (titre, textes) in attendus {
        let texte = section(&readme, titre);
        for attendu in textes {
            assert!(texte.contains(attendu), "{titre} : {attendu:?}");
        }
    }
    // Des phrases entières : leurs retours à la ligne ne comptent pas.
    let phrases: [(&str, &[&str]); 2] = [
        (
            "Accès depuis un téléphone",
            &[
                "Avant de saisir le mot de passe, compare l'empreinte du certificat : \
                 voir [Avertissement du navigateur](#avertissement-du-navigateur).",
                "relance-le pour voir l'adresse et l'empreinte.",
            ],
        ),
        (
            "Avertissement du navigateur",
            &[
                "Sur le poste, vérifie que l'adresse est bien celle affichée par Kabiri",
                "Depuis un autre appareil, avant d'accepter et de saisir le mot de passe :",
                "1. Ouvre les détails du certificat dans le navigateur.",
                "2. Compare son empreinte SHA-256 avec celle du terminal.",
                "Prends celle du certificat, pas celle de la clé publique.",
                "Les majuscules, les espaces et les « : » ne comptent pas.",
                "3. Accepte seulement si elle est identique. Si elle diffère, refuse.",
                "Si le navigateur ne la montre pas, refuse et essaies-en un autre.",
                "Si l'avertissement revient plus tard, refuse, sauf si l'empreinte, \
                 comparée de nouveau, est identique à celle du terminal.",
                "Si tu as fixé le mot de passe pendant que Kabiri tournait, \
                 arrête-le et relance-le pour la voir.",
            ],
        ),
    ];
    for (titre, attendues) in phrases {
        let texte = une_ligne(section(&readme, titre));
        for attendue in attendues {
            assert!(texte.contains(attendue), "{titre} : {attendue:?}");
        }
    }
}

/// Le texte d'un job du workflow, de son nom au job suivant.
fn job<'a>(workflow: &'a str, nom: &str) -> &'a str {
    let debut = workflow
        .split_once(&format!("\n  {nom}:\n"))
        .unwrap_or_else(|| panic!("job absent : {nom}"))
        .1;
    let fin = debut
        .match_indices("\n  ")
        .find(|(i, _)| !debut[i + 3..].starts_with(' '))
        .map_or(debut.len(), |(i, _)| i);
    &debut[..fin]
}

#[test]
fn REQ027_AC1_AC2_AC3_AC4_seul_un_tag_publie_une_release() {
    let workflow =
        std::fs::read_to_string(Path::new(DEPOT).join(".github/workflows/livraison.yml"))
            .expect("livraison.yml");
    let publier = job(&workflow, "publier");
    let construire = job(&workflow, "construire");

    // AC-027-1 : un tag `v…`, après les tests et la construction, publie les trois fichiers.
    assert!(workflow.contains("\n    tags: [\"v*\"]\n"));
    assert!(publier.contains("    if: github.event_name == 'push' && github.ref_type == 'tag'\n"));
    assert!(publier.contains("    needs: [tester, construire]\n"));
    for fichier in [
        "tar -czf livraison/kabiri-linux-x86_64.tar.gz ",
        "cp installer-kabiri.sh livraison/\n",
        "sha256sum kabiri-linux-x86_64.tar.gz > kabiri-linux-x86_64.tar.gz.sha256\n",
        "          path: livraison/\n",
    ] {
        assert!(construire.contains(fichier), "{fichier:?}");
    }
    assert!(publier.contains("          path: livraison\n"));
    // AC-027-1 et AC-027-2 : la release porte le nom du tag et devient la « Latest ».
    assert!(publier.contains(
        "gh release create \"$GITHUB_REF_NAME\" livraison/* --verify-tag --generate-notes --latest\n"
    ));

    // AC-027-3 : `master` et les pull requests testent et construisent ; rien d'autre que
    // cette commande, réservée aux tags, ne peut toucher à une release.
    assert!(workflow.contains("\n    branches: [master]\n"));
    assert!(workflow.contains("\n  pull_request:\n"));
    for nom in ["tester", "construire"] {
        assert!(!job(&workflow, nom).contains("\n    if:"), "{nom}");
    }
    assert_eq!(workflow.matches("gh release").count(), 1);
    assert!(!workflow.contains("gh api"));
    assert_eq!(workflow.matches(": write").count(), 1);
    assert!(publier.contains("      contents: write\n"));
    assert!(!workflow.contains("dernier"));

    // AC-027-4 : le contrôle de `construire`, lancé tel quel, arrête tout sur un autre tag.
    let controle = construire
        .split_once("        if: github.ref_type == 'tag'\n        run: |\n")
        .expect("contrôle du tag")
        .1
        .split("\n\n")
        .next()
        .expect("script du contrôle");
    let accepte = |tag: &str| {
        Command::new("bash")
            .args(["-ec", controle])
            .env("GITHUB_REF_NAME", tag)
            .current_dir(DEPOT)
            .output()
            .expect("lancement de bash")
            .status
            .success()
    };
    assert!(accepte(concat!("v", env!("CARGO_PKG_VERSION"))));
    assert!(!accepte("v0.0.0"));
    assert!(!accepte(env!("CARGO_PKG_VERSION")));
}

#[test]
fn REQ027_AC6_le_programme_livre_est_construit_avec_rust_1_101_0() {
    let workflow =
        std::fs::read_to_string(Path::new(DEPOT).join(".github/workflows/livraison.yml"))
            .expect("livraison.yml");
    let tester = job(&workflow, "tester");
    let construire = job(&workflow, "construire");

    // La version installée est celle qu'utilise la suite du job, et la seule.
    for (nom, texte) in [("tester", tester), ("construire", construire)] {
        assert!(
            texte.contains("rustup toolchain install \"$rust\" "),
            "{nom}"
        );
        assert!(
            texte.contains("echo \"RUSTUP_TOOLCHAIN=$rust\" >> \"$GITHUB_ENV\"\n"),
            "{nom}"
        );
        assert_eq!(
            texte.matches("rustup toolchain install").count(),
            1,
            "{nom}"
        );
        assert_eq!(texte.matches("RUSTUP_TOOLCHAIN").count(), 1, "{nom}");
        assert_eq!(texte.matches(" rust=").count(), 1, "{nom}");
    }

    // Le programme livré : Rust 1.101.0, sans lire la version minimale.
    assert!(construire.contains("\n          rust=1.101.0\n"));
    assert!(!construire.contains("rust-version"));

    // Les tests : la version minimale de `Cargo.toml`, qui reste 1.89.
    assert!(tester.contains(
        "\n          rust=$(sed -n 's/^rust-version = \"\\(.*\\)\"$/\\1/p' Cargo.toml)\n"
    ));
    assert_eq!(env!("CARGO_PKG_RUST_VERSION"), "1.89");
}

#[test]
fn REQ027_AC5_le_readme_dit_quelle_version_est_prise_et_ou_est_leur_liste() {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    let installation = section(&readme, "Installation");
    for attendu in [
        "Le script télécharge la dernière version publiée",
        "La commande télécharge la dernière version publiée",
        "<https://github.com/tixplop/kabiri/releases>",
    ] {
        assert!(installation.contains(attendu), "{attendu:?}");
    }
    assert!(!readme.contains("dernier envoi"));
}

#[test]
fn REQ022_AC11_les_limites_connues_disent_le_risque_des_autres_ports() {
    let readme = std::fs::read_to_string(Path::new(DEPOT).join("README.md")).expect("README.md");
    let limites = une_ligne(section(&readme, "Limites connues"));
    for attendue in [
        "Un autre service https ouvert à la même adresse que Kabiri, sur un autre port, \
         peut recevoir la preuve de connexion de ton navigateur, et donc agir dans Kabiri.",
        "N'ouvre à cette adresse que des services de confiance.",
        "En cas de doute, change le mot de passe ; s'il n'y en a pas, \
         supprime `.kabiri/jeton` puis relance Kabiri.",
    ] {
        assert!(limites.contains(attendue), "{attendue:?}");
    }
}
