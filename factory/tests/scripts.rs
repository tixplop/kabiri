//! Tests des scripts bash de la factory : un test par bloc de `run.sh`, sur un faux projet
//! dont le code est à la racine, à côté de `.kabiri/`.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

fn bloc(nom: &str) {
    let racine = Path::new(env!("CARGO_MANIFEST_DIR"));
    let donnees = racine.join(".test-data");
    let tmp = donnees.join("scripts").join(nom);
    std::fs::create_dir_all(&tmp).expect("dossier du test");
    let sortie = Command::new("bash")
        .arg(racine.join("factory/tests/run.sh"))
        .arg(format!("={nom}"))
        .env("TMPDIR", &tmp)
        // git ne doit pas remonter jusqu'au dépôt de Kabiri.
        .env("GIT_CEILING_DIRECTORIES", &donnees)
        // Ni la session ni les transcriptions de Claude Code de ce poste.
        .env("CLAUDE_CONFIG_DIR", tmp.join("claude"))
        .env_remove("CLAUDE_CODE_SESSION_ID")
        // Le programme tout juste compilé ; le Kabiri d'une session, lui, ne doit pas servir.
        .env("KABIRI_TESTE", env!("CARGO_BIN_EXE_kabiri"))
        .env("KABIRI_PROGRAMME", "/nulle/part/kabiri")
        .output()
        .expect("lancement de run.sh");
    let texte = String::from_utf8_lossy(&sortie.stdout);
    let erreurs = String::from_utf8_lossy(&sortie.stderr);
    let bilan = texte.lines().last().unwrap_or_default();
    // Un bloc absent de run.sh donne « 0 réussis » : ce n'est pas un succès.
    assert!(
        sortie.status.success()
            && bilan.ends_with(" réussis, 0 échoués")
            && !bilan.starts_with("0 "),
        "bloc {nom} :\n{texte}\n{erreurs}"
    );
}

macro_rules! blocs {
    ($($test:ident => $nom:literal,)*) => {
        const BLOCS: &[&str] = &[$($nom),*];
        $(
            #[test]
            fn $test() {
                bloc($nom);
            }
        )*
    };
}

blocs! {
    req006_ac2_code_a_la_racine => "racine",
    req006_ac3_commande => "commande",
    req006_ac3_test_tache => "test-tache",
    req006_ac3_verifier_tache => "verifier-tache",
    req006_ac3_contexte => "contexte",
    req006_ac3_commit => "commit",
    req006_ac3_bloquer => "bloquer",
    req006_ac3_compteur => "compteur",
    req006_ac3_suite => "suite",
    req006_ac3_durees => "durees",
    req006_ac3_etat => "etat",
    req006_ac3_verifier_plan => "verifier-plan",
    req006_ac3_archiver => "archiver",
    req006_ac3_bump => "bump",
    req006_ac3_release => "release",
    req006_ac3_perimetre => "perimetre",
    req006_ac3_securite => "securite",
    req006_ac3_premier_commit => "premier-commit",
    req006_ac3_version => "version",
    req006_ac3_version_avance => "version-avance",
    req006_ac3_surveillance => "surveillance",
    req006_ac3_req030_ac1_ac2_ac4_ac13_suivi => "suivi",
    req006_ac3_req030_ac5_couts => "couts",
    req006_ac3_req030_ac8_req031_ac1_historique => "historique",
    req006_ac3_req031_ac6_reprise => "reprise",
    req006_ac3_contrastes => "contrastes",
    req006_ac3_maquette => "maquette",
    req037_ac1_ac5_adopt_depart => "adopt-depart",
    req037_ac2_ac3_ac4_ac5_adopt_tests => "adopt-tests",
    req036_ac2_ac3_ac4_ac5_ac6_req037_ac5_ac6_adopt_verifier => "adopt-verifier",
    req038_ac1_ac2_ac3_ac4_adopt_version => "adopt-version",
}

/// Un bloc ajouté à `run.sh` sans son test ne serait jamais lancé.
#[test]
fn req006_ac3_chaque_bloc_a_son_test() {
    let script = include_str!("run.sh");
    let mut dans_le_script: Vec<&str> = script
        .lines()
        .filter_map(|l| l.strip_prefix("if t "))
        .filter_map(|l| l.split(';').next())
        .collect();
    let mut testes = BLOCS.to_vec();
    dans_le_script.sort_unstable();
    testes.sort_unstable();
    assert_eq!(dans_le_script, testes);
}

/// Chaque fichier texte de `factory/plugin/`, hors les fichiers Node : chemin relatif au plugin,
/// contenu.
fn fichiers_du_plugin() -> Vec<(String, String)> {
    let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("factory/plugin");
    let mut dossiers = vec![plugin.clone()];
    let mut fichiers = Vec::new();
    while let Some(dossier) = dossiers.pop() {
        for entree in std::fs::read_dir(&dossier).expect("dossier du plugin") {
            let chemin = entree.expect("entrée du plugin").path();
            if chemin.is_dir() {
                dossiers.push(chemin);
                continue;
            }
            let nom = chemin.strip_prefix(&plugin).expect("sous le plugin");
            let nom = nom.to_string_lossy().into_owned();
            if !nom.ends_with(".mjs") {
                let texte = std::fs::read_to_string(&chemin).expect("fichier texte");
                fichiers.push((nom, texte));
            }
        }
    }
    fichiers
}

/// Les consignes données à Claude : skills et agents.
fn consigne(nom: &str) -> bool {
    nom.starts_with("skills/") || nom.starts_with("agents/")
}

#[test]
fn req006_ac1_memoire_dans_kabiri() {
    const MEMOIRE: [&str; 3] = ["factory/", "specs/", "reviews/"];
    let fichiers = fichiers_du_plugin();
    let mut fautes = Vec::new();
    for (nom, texte) in &fichiers {
        for (n, ligne) in texte.lines().enumerate() {
            if ligne.contains("project/") {
                fautes.push(format!("{nom}:{} : project/", n + 1));
            }
            if !consigne(nom) {
                continue;
            }
            // Un dossier de la mémoire cité sans « .kabiri/ » devant serait cherché à la racine.
            for dossier in MEMOIRE {
                for (i, _) in ligne.match_indices(dossier) {
                    let avant = &ligne[..i];
                    let debut_de_chemin = !avant.ends_with(|c: char| c.is_alphanumeric());
                    if debut_de_chemin && !avant.ends_with(".kabiri/") {
                        fautes.push(format!("{nom}:{} : {dossier} sans .kabiri/", n + 1));
                    }
                }
            }
        }
    }
    assert!(fautes.is_empty(), "{}", fautes.join("\n"));
    assert!(
        fichiers
            .iter()
            .any(|(nom, texte)| consigne(nom) && texte.contains(".kabiri/factory/plan.md")),
        "aucune consigne ne lit le plan dans .kabiri/"
    );
}

/// Kabiri remplace les commandes à taper, le dépôt dans un sous-dossier, l'adresse de la page,
/// les notifications de l'application Claude et les skills du kanban.
#[test]
fn req006_ac1_consignes_pour_kabiri() {
    const DISPARUS: [&str; 5] = [
        "<slug-projet>",
        "PAGE:",
        "PushNotification",
        "kanban.sh servir",
        "factory:kanban",
    ];
    let fichiers = fichiers_du_plugin();
    let mut fautes = Vec::new();
    for (nom, texte) in &fichiers {
        // Les scripts : seuls leurs messages, pas le format des anciennes transcriptions.
        let commandes =
            consigne(nom) || ["scripts/release.sh", "scripts/securite.sh"].contains(&nom.as_str());
        for (n, ligne) in texte.lines().enumerate() {
            if commandes && ligne.contains("/factory:") {
                fautes.push(format!("{nom}:{} : /factory:", n + 1));
            }
            for mot in DISPARUS {
                if consigne(nom) && ligne.contains(mot) {
                    fautes.push(format!("{nom}:{} : {mot}", n + 1));
                }
            }
        }
    }
    assert!(fautes.is_empty(), "{}", fautes.join("\n"));
    // surveillance.sh ne prend plus que le journal de l'agent.
    assert!(
        fichiers
            .iter()
            .any(|(nom, texte)| nom == "skills/build/SKILL.md"
                && texte.contains("surveillance.sh <output_file>"))
    );
    for retire in ["kanban", "ticket", "ticket-livraison"] {
        let chemin = format!("skills/{retire}/");
        assert!(
            !fichiers.iter().any(|(nom, _)| nom.starts_with(&chemin)),
            "le skill {retire} existe encore"
        );
    }
}

#[test]
#[allow(non_snake_case)]
fn REQ030_AC10_suivi_sh_relaie_vers_kabiri_suivi_depuis_un_sous_dossier() {
    let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("factory/plugin/scripts");
    let projet = Path::new(env!("CARGO_MANIFEST_DIR")).join(".test-data/scripts/relais");
    let sous_dossier = projet.join("src/loin");
    std::fs::create_dir_all(&sous_dossier).expect("sous-dossier");
    std::fs::create_dir_all(projet.join(".kabiri/factory")).expect("mémoire");
    std::fs::write(projet.join(".kabiri/factory/plan.md"), "Produit: demo\n").expect("plan");
    // Un faux Kabiri : son dossier, puis chaque argument reçu entre crochets.
    let faux = projet.join("faux-kabiri");
    std::fs::write(
        &faux,
        "#!/bin/sh\npwd -P\nprintf '[%s]\\n' \"$@\"\necho 'ERREUR: non' >&2\nexit 7\n",
    )
    .expect("faux Kabiri");
    std::fs::set_permissions(&faux, std::fs::Permissions::from_mode(0o755)).expect("droits");
    let lancer = |programme: Option<&Path>, arguments: &[&str]| {
        let mut commande = Command::new(scripts.join("suivi.sh"));
        commande.args(arguments).current_dir(&sous_dossier);
        match programme {
            Some(programme) => commande.env("KABIRI_PROGRAMME", programme),
            None => commande.env_remove("KABIRI_PROGRAMME"),
        };
        commande.output().expect("suivi.sh, exécutable")
    };

    let arguments = [
        "message",
        "info",
        "a \"b\" 'c' $HOME * \\d",
        "",
        "deux\nlignes",
    ];
    let sortie = lancer(Some(&faux), &arguments);
    let racine = projet.canonicalize().expect("racine");
    let recus: String = ["suivi"]
        .iter()
        .chain(&arguments)
        .map(|a| format!("[{a}]\n"))
        .collect();
    assert_eq!(
        String::from_utf8_lossy(&sortie.stdout),
        format!("{}\n{recus}", racine.display())
    );
    assert_eq!(String::from_utf8_lossy(&sortie.stderr), "ERREUR: non\n");
    assert_eq!(sortie.status.code(), Some(7));

    // Hors d'une session de Kabiri : il s'arrête et le dit.
    let sortie = lancer(None, &["début", "build"]);
    assert!(!sortie.status.success());
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert!(
        erreur.contains("suivi.sh se lance depuis une session de Kabiri"),
        "{erreur}"
    );

    let relais = std::fs::read_to_string(scripts.join("suivi.sh")).expect("suivi.sh");
    assert!(
        relais.contains("# Usage : suivi.sh début <build|"),
        "{relais}"
    );
    assert!(!relais.contains("awk"), "{relais}");
    assert!(!scripts.join("importer-historique.sh").exists());
}
