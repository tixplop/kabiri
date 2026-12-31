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
        // Ni le projet d'une session qui lance la suite, ni son verrou des tests.
        .env_remove("KABIRI_PROJET")
        .env_remove("KABIRI_TESTS")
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
    req102_ac1_ac2_ac3_ac4_ac5_ac6_ac7_ac8_ac9_ac10_limite => "test-tache-limite",
    req006_ac3_verifier_tache => "verifier-tache",
    req006_ac3_contexte => "contexte",
    req006_ac3_commit => "commit",
    req006_ac3_bloquer => "bloquer",
    req006_ac3_compteur => "compteur",
    req006_ac3_suite => "suite",
    req067_suite_lots => "suite-lots",
    req098_ac1_ac2_ac3_ac4_ac5_ac6_ac7_tour => "tour",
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
                    // factory/plugin/ est du code du projet, pas la mémoire (REQ-063).
                    let code = ligne[i..].starts_with("factory/plugin/");
                    if debut_de_chemin && !avant.ends_with(".kabiri/") && !code {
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
        commande.env_remove("KABIRI_PROJET");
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

/// Le texte d'une consigne du plugin.
fn texte_de(nom: &str) -> String {
    let chemin = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("factory/plugin")
        .join(nom);
    std::fs::read_to_string(chemin).expect("consigne")
}

fn contient(texte: &str, attendus: &[&str]) {
    for attendu in attendus {
        assert!(texte.contains(attendu), "consigne sans « {attendu} »");
    }
}

/// La section « ## Mode prise en charge » de l'architecte.
fn mode_prise_en_charge() -> String {
    let architecte = texte_de("agents/architect.md");
    let (_, suite) = architecte
        .split_once("\n## Mode prise en charge\n")
        .expect("section de l'architecte");
    suite.split("\n## ").next().unwrap_or_default().to_owned()
}

/// Les étapes que `kabiri suivi début adopt` ouvre, dans l'ordre.
fn etapes_du_suivi() -> Vec<String> {
    let projet = Path::new(env!("CARGO_MANIFEST_DIR")).join(".test-data/scripts/etapes-adopt");
    let memoire = projet.join(".kabiri/factory");
    std::fs::create_dir_all(&memoire).expect("mémoire");
    let sortie = Command::new(env!("CARGO_BIN_EXE_kabiri"))
        .args(["suivi", "début", "adopt"])
        .current_dir(&projet)
        .env("CLAUDE_CONFIG_DIR", projet.join("claude"))
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("KABIRI_PROJET")
        .output()
        .expect("kabiri suivi");
    assert!(sortie.status.success(), "{sortie:?}");
    let json = std::fs::read(memoire.join("suivis/suivi.json")).expect("suivi.json");
    let suivi: serde_json::Value = serde_json::from_slice(&json).expect("JSON");
    let etapes = suivi["etapes"].as_array().expect("étapes");
    etapes
        .iter()
        .map(|e| e["id"].as_str().expect("id").to_owned())
        .collect()
}

#[test]
#[allow(non_snake_case)]
fn REQ036_AC1_la_commande_adopt_suit_ses_etapes_et_n_ecrit_que_la_memoire() {
    let skill = texte_de("skills/adopt/SKILL.md");
    assert!(skill.starts_with("---\nname: adopt\n"), "{skill}");

    // Un titre « ## n. Nom — `id` » par étape, dans l'ordre du suivi.
    let citees: Vec<String> = skill
        .lines()
        .filter(|l| l.starts_with("## "))
        .filter_map(|l| l.split_once(" — `"))
        .map(|(_, id)| id.trim_end_matches('`').to_owned())
        .collect();
    let etapes = etapes_du_suivi();
    assert_eq!(
        etapes,
        ["reperage", "tests", "exigences", "version", "cloture"]
    );
    assert_eq!(citees, etapes);
    contient(&skill, &["adopt.sh etat", "suivi.sh début adopt"]);

    // Les sous-commandes citées sont celles d'adopt.sh.
    let script = texte_de("scripts/adopt.sh");
    let connues: Vec<&str> = script
        .lines()
        .find(|l| l.trim_start().starts_with("1:etat"))
        .expect("aiguillage d'adopt.sh")
        .split(')')
        .next()
        .unwrap_or_default()
        .split('|')
        .filter_map(|cas| cas.trim().split_once(':'))
        .map(|(_, nom)| nom)
        .collect();
    let mode = mode_prise_en_charge();
    let citees: Vec<&str> = [skill.as_str(), mode.as_str()]
        .iter()
        .flat_map(|texte| texte.split("adopt.sh ").skip(1))
        .map(|suite| {
            suite
                .split(|c: char| !c.is_ascii_lowercase())
                .next()
                .unwrap_or_default()
        })
        .collect();
    for citee in &citees {
        assert!(connues.contains(citee), "adopt.sh {citee} n'existe pas");
    }
    for connue in &connues {
        assert!(citees.contains(connue), "adopt.sh {connue} jamais cité");
    }

    // Seule la mémoire est écrite, rien n'est commité ni poussé.
    contient(&mode, &["Tu n'écris que dans `.kabiri/factory/`"]);
    for fichier in [
        "spec.md",
        "decisions.md",
        "plan.md",
        "plan-archive.md",
        "preparation.md",
    ] {
        contient(&mode, &[fichier]);
        contient(&skill, &[fichier]);
    }
    contient(&skill, &["Tu ne commites ni ne pousses rien"]);
    for interdit in ["git commit", "git push", "commit-tache"] {
        assert!(!skill.contains(interdit), "{interdit}");
        assert!(!mode.contains(interdit), "{interdit}");
    }
}

#[test]
#[allow(non_snake_case)]
fn REQ036_AC9_les_consignes_disent_comment_decrire_un_projet_existant() {
    let mode = mode_prise_en_charge();
    contient(
        &mode,
        &[
            "une REQ par fonctionnalité observée",
            "sans inventaire détaillé",
            "Un doute se note en `Hypothèse:`",
            "La stack est constatée, jamais remise en question",
            "Un bug apparent est signalé à part, sous `## Bugs apparents`, jamais changé en exigence",
            "les chiffres réels de `full-test.log`",
            "traiter ce ticket en premier",
        ],
    );
    contient(
        &texte_de("skills/adopt/SKILL.md"),
        &["bugs apparents", "« Préparer le projet »", "en premier"],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ038_AC5_une_seule_question_puis_le_tag() {
    let skill = texte_de("skills/adopt/SKILL.md");
    let questions: Vec<usize> = skill
        .match_indices("AskUserQuestion")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(questions.len(), 1, "{skill}");
    let tag = skill.find("adopt.sh tag").expect("pose du tag");
    assert!(questions[0] < tag);
    contient(
        &skill,
        &[
            "Un seul AskUserQuestion, 4 questions au plus, version comprise",
            "Le tag n'est posé qu'après la réponse de l'humain",
        ],
    );
}

/// Le texte entre deux repères d'une consigne.
fn entre(texte: &str, debut: &str, fin: &str) -> String {
    let (_, suite) = texte.split_once(debut).expect(debut);
    suite.split_once(fin).expect(fin).0.to_owned()
}

/// Le point du mode évolution de l'architecte réservé aux projets pris en charge.
fn point_pris_en_charge() -> String {
    entre(
        &texte_de("agents/architect.md"),
        "\n3. **Projet pris en charge** (seulement si `plan.md` a la ligne `Origine: code existant`, sinon passe ce point)",
        "\n4. **Carte absente**",
    )
}

#[test]
#[allow(non_snake_case)]
fn REQ043_AC1_les_tests_sont_installes_ou_repares_en_premiere_tache() {
    contient(
        &point_pris_en_charge(),
        &[
            "Commande `test` qui écrit « AUCUN TEST », ou `.kabiri/factory/full-test.log` rouge",
            "la première tâche du plan, `REQ: aucune`, avant la carte du code et toute mise en conformité",
            "elle installe l'outil de test de l'écosystème et un premier vrai test d'un comportement existant",
            "elle nomme chacun d'eux et sa cause lue dans le code (environnement ou installation, test faux, bug du produit)",
            "elle corrige cette cause, sans jamais supprimer, désactiver ni assouplir un test",
            "les vraies commandes `test`, `test rapide` et `test ciblé` dans `plan.md`",
            "peut être commitée seule",
            "sans `CARTE.md`, elle en crée le début (en-tête, fichiers qu'elle ajoute), car `verifier-tache.sh` l'exige",
            "la tâche « carte absente » la complète juste après",
            "le lint absent ou déjà rouge n'est pas son affaire",
            "Lint « AUCUN LINT » ou déjà en échec : traité dans la tâche du détecteur de duplication, qui installe aussi le linter",
            "corrigés s'ils tiennent dans la tâche, sinon exclus fichier par fichier",
        ],
    );
}

/// La consigne d'`improve` sur les échecs que la suite avait déjà.
fn echecs_anciens() -> String {
    entre(
        &texte_de("skills/improve/SKILL.md"),
        "\n**Échecs anciens**",
        "\n## 4. ",
    )
}

#[test]
#[allow(non_snake_case)]
fn REQ043_AC4_un_echec_ancien_n_est_pas_une_regression() {
    contient(
        &echecs_anciens(),
        &[
            "`.kabiri/factory/suite-avant.log` existe",
            "compare d'abord les échecs, lint compris, à ce journal",
            "Un échec qui y figure est ancien : pas de passe de régression, pas de `git revert`",
            "un commit n'est annulé que si le rapport du developer prouve, par son diff, qu'il cause l'échec ; dans le doute, rien n'est annulé",
            "S'il ne reste que des échecs anciens : ne relance rien",
            "leurs noms",
            "la livraison attend une suite verte",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ043_AC6_preparer_le_projet_sans_rien_a_faire() {
    contient(
        &point_pris_en_charge(),
        &[
            "Demande « Préparer le projet » (texte de `.kabiri/factory/preparation.md`)",
            "vérifie chaque point dans le dépôt et dans `plan.md`, ne planifie que ce qui manque, `REQ: aucune`",
            "Rien ne manque et la dernière suite est verte : ni tâche, ni REQ, ni bump",
            "le rapport commence par `RIEN À FAIRE:` et dit ce qui a été constaté",
        ],
    );
    let etape = entre(
        &texte_de("skills/improve/SKILL.md"),
        "\n## 1. Spécifier et planifier\n",
        "\n## 1 bis. ",
    );
    contient(
        &etape,
        &[
            "`RIEN À FAIRE:`",
            "pas de `bump.sh`",
            "étapes `design` et `boucle` `ignorée`",
            "pas de `version.sh aligner`",
            "seulement `bash <scripts>/suite.sh` (il ne relance rien si la suite est déjà verte sur HEAD)",
            "Verte : la demande est faite, rapport court",
            "Rouge : règles de l'étape 3",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ043_AC7_sans_plan_prendre_en_charge_ou_construire() {
    contient(
        &entre(
            &texte_de("skills/improve/SKILL.md"),
            "\n## 0. Pré-vérifications\n",
            "\n## 1. ",
        ),
        &[
            "Pas de plan : oriente vers « Prendre en charge » si le dossier a déjà du code, vers « Construire » sinon, dans l'onglet « Atelier »",
            "`DERNIER TAG: aucun` avec un plan : oriente vers « Construire »",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ043_AC8_les_consignes_nouvelles_visent_les_seuls_projets_pris_en_charge() {
    // La condition du point de l'architecte ouvre son titre (repère de `point_pris_en_charge`).
    point_pris_en_charge();
    let improve = texte_de("skills/improve/SKILL.md");
    // Chaque paragraphe qui porte une consigne nouvelle cite la ligne.
    for marque in ["RIEN À FAIRE:", "suite-avant.log"] {
        let paragraphes: Vec<&str> = improve.lines().filter(|l| l.contains(marque)).collect();
        assert!(!paragraphes.is_empty(), "{marque}");
        for p in paragraphes {
            assert!(p.contains("`Origine: code existant`"), "{p}");
        }
    }
}

/// Le paragraphe du designer pour un projet pris en charge qui n'a pas encore de `design.md`.
fn releve_de_l_interface() -> String {
    entre(
        &texte_de("agents/ux-designer.md"),
        "\n**Interface en place d'un projet pris en charge**",
        "\nMets à jour `design.md` (vues, parcours, textes)",
    )
}

#[test]
#[allow(non_snake_case)]
fn REQ044_AC1_le_designer_releve_d_abord_l_interface_en_place() {
    contient(
        &releve_de_l_interface(),
        &[
            "`plan.md` a la ligne `Origine: code existant`, le code a déjà une interface et `design.md` n'existe pas",
            "Ce paragraphe passe avant la phrase « Pas encore de `design.md`",
            "D'abord le relevé, lu dans le code (thème, feuilles de style, composants, vues)",
            "`design.md` (vues et parcours existants, brièvement, textes tels quels)",
            "`design-system.md` (valeurs réelles, noms existants, `Module:` = le dossier réel ; un composant = un composant qui existe)",
            "Interface `cli` : pas de design system, les sections de `design.md` suffisent",
            "Ne rien redessiner, renommer, harmoniser ni traduire",
            "Ensuite seulement, l'évolution demandée, comme d'habitude",
            "Maquettes : les seules vues touchées",
            "leur « Avant » reproduit la vue actuelle d'après le code",
            "Pas de page du design system complet",
            "Rapport : signale le relevé et les écarts constatés",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ044_AC2_un_defaut_de_l_interface_en_place_est_note_sans_etre_corrige() {
    contient(
        &releve_de_l_interface(),
        &[
            "Contraste trop faible ou incohérence : noté dans `## Écarts constatés` de `design.md`, sans AC, ni tâche, ni correction",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ044_AC3_la_proposition_ne_contient_que_l_evolution() {
    contient(
        &releve_de_l_interface(),
        &[
            "`design-proposal.md` ne contient que les changements de l'évolution",
            "sa section `## Design system` ne liste que les ajouts et modifications",
            "Une ligne d'information dit que l'interface en place a été relevée, sans rien demander",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ044_AC4_aucune_tache_ne_realise_le_design_system_releve() {
    contient(
        &texte_de("agents/architect.md"),
        &[
            "\n- Exception, `Origine: code existant` : le design system (ou le système visuel) relevé dans le code y est déjà, donc aucune tâche ne le réalise ; seuls les composants et tokens ajoutés ou modifiés par l'évolution sont à réaliser (« Composants d'une évolution »).\n",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ044_AC5_les_autres_cas_restent_comme_avant() {
    contient(
        &releve_de_l_interface(),
        &["Sans cette ligne, ou si `design.md` existe déjà, ignore ce paragraphe"],
    );
    contient(
        &texte_de("agents/ux-designer.md"),
        &[
            "Pas encore de `design.md` (l'interface arrive avec cette évolution) : crée-le, avec le design system, comme en mode build.",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ051_AC1_le_format_des_taches_prevoit_contrat_puis_detail() {
    let format = entre(
        &texte_de("agents/architect.md"),
        "\n## .kabiri/factory/plan.md\n",
        "\n## Contrôle, puis rapport",
    );
    let exemple = entre(&format, "```\n", "\n```\n");
    let rang = |champ: &str| {
        exemple
            .find(&format!("\n{champ}"))
            .unwrap_or_else(|| panic!("exemple de tâche sans « {champ} »"))
    };
    assert!(rang("Tests:") < rang("Contrat:"), "{exemple}");
    assert!(rang("Contrat:") < rang("Détail:"), "{exemple}");
    contient(
        &format,
        &[
            "**`Contrat:`** (facultatif, après `Tests:`)",
            "**`Détail:`** (facultatif, après `Contrat:`)",
            "ce dont une autre tâche dépend : format de données, route, nom et signature d'une fonction partagée, module commun",
            "Il est imposé, écrit une seule fois, dans la tâche qui le crée",
            "les tâches suivantes citent cette tâche (`Contrat: voir T-nnn`), sans en recopier le contenu",
            "Absent si rien n'est partagé",
            "dont le chemin va dans sa ligne `Fichiers:` et la signature dans son `Contrat:`",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ051_AC2_le_detail_est_indicatif_et_borne() {
    contient(
        &entre(&texte_de("agents/architect.md"), "\n- **`Détail:`**", "\n"),
        &[
            "les pièges, le code existant à réutiliser et ce qu'il ne faut pas toucher",
            "Il est indicatif et fait 250 mots au plus",
            "Ni scénario de test pas à pas, ni rappel des AC ou du design",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ051_AC3_le_developpeur_respecte_le_contrat_et_suit_le_detail_en_guide() {
    contient(
        &texte_de("agents/developer.md"),
        &[
            "le bloc `Contrat:` de la tâche est imposé : respecte-le tel quel, y compris celui d'une tâche citée (`Contrat: voir T-nnn`), sauf écart signalé (« Écarts au plan »)",
            "lis-le dans `plan.md`",
            "par Grep de `### T-nnn` et lecture ciblée",
            "`Détail:` te guide seulement : une solution plus simple est permise si les AC et le contrat tiennent",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ051_AC4_le_relecteur_juge_le_contrat_non_respecte_majeur() {
    contient(
        &texte_de("agents/reviewer.md"),
        &[
            "un bloc `Contrat:` non respecté, celui de la tâche ou d'une tâche qu'elle cite (`Contrat: voir T-nnn`), est un défaut majeur, sauf si une ligne « ÉCART: » reçue dans `Note:` le justifie",
            "par Grep de `### T-nnn` et lecture ciblée",
            "S'écarter de `Détail:` n'est pas un défaut en soi",
        ],
    );
}

/// La règle de l'architecte sur les tests isolés et simultanés.
fn regle_des_tests_simultanes() -> String {
    entre(
        &texte_de("agents/architect.md"),
        "\n- **Tests isolés et simultanés**",
        "\n",
    )
}

#[test]
#[allow(non_snake_case)]
fn REQ066_AC1_les_tests_d_un_meme_fichier_tournent_aussi_en_meme_temps() {
    contient(
        &regle_des_tests_simultanes(),
        &[
            "font tourner un nombre fixe de tests à la fois : la moitié des cœurs de la machine",
            "Ce nombre vaut aussi à l'intérieur d'un même fichier, si l'outil de test le permet",
            "(par exemple `fullyParallel: true` pour Playwright,",
            "`test ciblé` tourne en série",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ066_AC2_un_fichier_qui_depend_de_l_ordre_reste_seul_en_serie() {
    contient(
        &regle_des_tests_simultanes(),
        &[
            "Un fichier dont les tests dépendent de leur ordre reste seul en série, avec la raison en commentaire",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ066_AC3_les_tests_e2e_de_kabiri_se_repartissent_par_test() {
    let racine = Path::new(env!("CARGO_MANIFEST_DIR"));
    let reglages = std::fs::read_to_string(racine.join("playwright.config.mjs"))
        .expect("réglages de Playwright");
    contient(
        &reglages,
        &["\n  fullyParallel: true,\n", "\n  timeout: 60_000,\n"],
    );
    // Le nombre de workers reste celui des commandes de test.
    assert!(!reglages.contains("workers:"), "{reglages}");
}

/// La ligne par laquelle le développeur signale un écart au plan.
const FORMAT_ECART: &str = "`ÉCART: <contrat ou code> — <ce qui change> — <raison>`";

/// L'étape 4 de `build`, la boucle tâche par tâche.
fn boucle_de_build() -> String {
    entre(
        &texte_de("skills/build/SKILL.md"),
        "\n## 4. Boucle, tâche par tâche",
        "\n## 5. ",
    )
}

#[test]
#[allow(non_snake_case)]
fn REQ052_AC1_le_code_livre_fait_foi_et_le_contrat_faux_est_change_au_minimum() {
    contient(
        &texte_de("agents/developer.md"),
        &[
            "le code déjà livré fait foi : si la tâche le contredit, suis le code",
            "Un `Contrat:` faux ou impossible à tenir : fais le plus petit changement qui marche",
            "Un écart ne dispense jamais d'un critère d'acceptation : un critère impossible à tenir reste un blocage",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ052_AC2_le_rapport_a_une_ligne_par_ecart_et_aucune_pour_un_choix_local() {
    let developpeur = texte_de("agents/developer.md");
    contient(
        &developpeur,
        &[
            "Dans ces deux cas, et seulement ceux-là, ton rapport contient une ligne par écart",
            "Un simple choix local n'a pas de ligne",
        ],
    );
    contient(
        &entre(&developpeur, "\n**Rapport** (15 lignes max)", "\n"),
        &[
            "une ligne par écart au plan, même au-delà des 15 lignes",
            FORMAT_ECART,
            "Après une correction, redonne les écarts encore valables",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ052_AC3_build_passe_les_ecarts_au_relecteur() {
    let boucle = boucle_de_build();
    contient(
        &boucle,
        &["passe-les telles quelles dans `Note:`, une ligne par écart"],
    );
    contient(
        &entre(&boucle, "\n3. ", "\n4. "),
        &["`Note:` = les lignes « ÉCART: » du rapport du developer"],
    );
    contient(
        &entre(&boucle, "\n4. ", "\n5. "),
        &[
            "`Corrections faites : vérifie-les.`, suivi des lignes « ÉCART: » apparues pendant la correction",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ052_AC4_apres_le_commit_les_ecarts_suivent_les_taches_restantes() {
    let boucle = boucle_de_build();
    contient(
        &entre(&boucle, "\n5. ", "\n6. "),
        &[
            "Après le commit, passe les lignes « ÉCART: » de la tâche, telles quelles, dans la `Note:` du developer et du reviewer de chaque tâche restante, en plus de ce que `Note:` contient déjà",
        ],
    );
    contient(
        &entre(&boucle, "\n1. ", "\n2. "),
        &["`Note:` = les écarts des tâches déjà commitées"],
    );
    contient(
        &entre(&boucle, "\n3. ", "\n4. "),
        &["et les écarts des tâches déjà commitées"],
    );
    contient(
        &entre(
            &texte_de("agents/developer.md"),
            "Tu es développeur dans la factory.",
            "\n",
        ),
        &["les lignes « ÉCART: » des tâches précédentes"],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ052_AC5_un_ecart_qui_rend_une_tache_irrealisable_la_bloque() {
    contient(
        &entre(&boucle_de_build(), "\n5. ", "\n6. "),
        &[
            "Un écart qui rend une tâche restante irréalisable : traite-la par le point 6, avec l'écart pour cause",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ098_AC2_le_test_cible_du_relecteur_attend_aussi_son_tour() {
    contient(
        &texte_de("agents/reviewer.md"),
        &[
            "prends sa commande par `bash <Outils>/commande.sh \"test ciblé\"`",
            "lance ce qu'elle affiche tel quel",
            "`run_in_background: true`",
            "elle attend seule son tour",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ052_AC6_le_relecteur_juge_la_raison_de_l_ecart() {
    contient(
        &texte_de("agents/reviewer.md"),
        &[
            "sauf si une ligne « ÉCART: » reçue dans `Note:` le justifie",
            "Juge cette raison : si elle ne tient pas, le défaut majeur reste",
            "`Note:` peut aussi contenir des écarts de tâches précédentes",
            "Une tâche qui contredit le code livré, avec un écart justifié, n'est pas un défaut de conformité",
            "Un écart ne dispense jamais d'un AC",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ052_AC7_le_format_de_l_ecart_est_le_meme_partout() {
    for nom in [
        "agents/developer.md",
        "agents/reviewer.md",
        "skills/build/SKILL.md",
    ] {
        contient(&texte_de(nom), &[FORMAT_ECART]);
    }
}

#[test]
#[allow(non_snake_case)]
fn REQ052_AC8_sans_ecart_rien_ne_change_et_improve_suit_build() {
    contient(
        &boucle_de_build(),
        &["Sans écart, les appels aux agents ne changent pas"],
    );
    contient(
        &entre(&texte_de("skills/improve/SKILL.md"), "\n## 2. ", "\n## 3. "),
        &["Identique à `factory:build`, étape 4"],
    );
}

/// Le point 1 des consignes du développeur, « Tests d'abord ».
fn point_tests_d_abord() -> String {
    entre(
        &texte_de("agents/developer.md"),
        "\n1. **Tests d'abord**",
        "\n2. **Code**",
    )
}

/// Le point 5 des consignes du développeur, la relecture de son diff.
fn point_relecture() -> String {
    entre(
        &texte_de("agents/developer.md"),
        "\n5. **Relecture de ton diff**",
        "\n**Corrections**",
    )
}

#[test]
#[allow(non_snake_case)]
fn REQ059_AC1_les_nouveaux_tests_sont_vus_rouges_avant_le_code() {
    contient(
        &point_tests_d_abord(),
        &[
            "les tests écrits, ajoute seulement les signatures vides nécessaires pour qu'ils se chargent, puis lance `test ciblé`",
            "avant d'implémenter",
            "Chaque nouveau test doit échouer sur son assertion, pas parce qu'une classe ou une fonction n'existe pas",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ059_AC2_un_test_deja_vert_ne_prouve_encore_rien() {
    contient(
        &point_tests_d_abord(),
        &[
            "Un test déjà vert avant le code ne prouve encore rien",
            "vérifie par une assertion que la situation de départ est en place",
            "le test porte sur le résultat visible, pas sur une variable interne",
            "Vert à raison (absence, non-régression) : note-le dans le rapport",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ059_AC3_le_code_est_ecrit_sans_affaiblir_les_tests() {
    contient(
        &entre(
            &texte_de("agents/developer.md"),
            "\n2. **Code**",
            "\n   **Contrat et détail**",
        ),
        &["Implémente sans affaiblir les tests du point 1"],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ059_AC4_les_anciens_tests_d_une_regle_modifiee_sont_relus() {
    contient(
        &point_tests_d_abord(),
        &[
            "Règle existante que la tâche modifie : relis ses anciens tests et adapte ceux qui passeraient maintenant pour une autre raison",
            "un bouclier encaisse désormais les tirs, et « la coque reste à 150 » est toujours vrai",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ059_AC5_le_code_casse_est_un_secours_borne() {
    contient(
        &point_relecture(),
        &[
            "**Preuve par le code cassé**, un secours pour les seuls tests qui n'ont pas été vus rouges sur leur assertion",
            "3 casses au plus pour toute la tâche",
            "en un seul passage de `test ciblé`",
            "Ne le refais pas non plus après une retouche ou une correction",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ059_AC6_le_rapport_a_toujours_la_ligne_rouge() {
    let developpeur = texte_de("agents/developer.md");
    let (_, rapport) = developpeur.split_once("\n**Rapport**").expect("rapport");
    contient(
        rapport,
        &[&format!(
            "Il a toujours, même au-delà des 15 lignes, la ligne {FORMAT_ROUGE}"
        )],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ059_AC7_les_anciennes_phrases_contraires_sont_remplacees() {
    let developpeur = texte_de("agents/developer.md");
    for ancienne in [
        "laisse un doute",
        "Aucun doute : aucune casse",
        "Vérifie qu'ils échouent pour la bonne raison (fonctionnalité absente)",
    ] {
        assert!(
            !developpeur.contains(ancienne),
            "consigne avec « {ancienne} »"
        );
    }
}

#[test]
#[allow(non_snake_case)]
fn REQ059_AC8_les_regles_propres_restent() {
    contient(
        &point_tests_d_abord(),
        &[
            "Bug : d'abord un test qui le reproduit",
            "Tâche sans test : n'en écris pas pour ce cycle",
        ],
    );
    let developpeur = texte_de("agents/developer.md");
    contient(
        &entre(&developpeur, "\n**Tâche d'allègement**", "\n**Version**"),
        &[
            "Chaque AC garde un test qui échouerait sans la fonctionnalité",
            "Tes tests n'ont pas à être vus rouges",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ059_AC9_AC10_un_test_e2e_verifie_la_presence_avant_d_agir() {
    let rouge_d_abord = entre(
        &point_tests_d_abord(),
        "\n   **Rouge d'abord**",
        "\n   Un test déjà vert",
    );
    contient(
        &rouge_d_abord,
        &[
            "En e2e, un `expect` de présence (`toBeVisible`, `toHaveCount`…) précède la première action (clic, saisie, défilement) sur un élément que la tâche crée",
            "Un rouge dû au timeout d'une action ne compte pas comme un test vu rouge sur son assertion",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ059_AC11_playwright_n_a_pas_de_delai_global_pour_les_actions() {
    let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("playwright.config.mjs");
    let config = std::fs::read_to_string(config).expect("playwright.config.mjs");
    assert!(config.contains("defineConfig"), "{config}");
    assert!(!config.contains("actionTimeout"), "{config}");
}

/// La ligne « ROUGE: » du rapport du développeur, avec sa variante.
const FORMAT_ROUGE: &str = "`ROUGE: n/m tests vus rouges avant le code — <les autres, et pourquoi>`, ou `ROUGE: aucun nouveau test`";

/// Le paragraphe de l'étape 4 de `build` sur la ligne « ROUGE: ».
fn paragraphe_rouge() -> String {
    entre(&boucle_de_build(), "\n**Tests vus rouges**", "\n")
}

/// L'axe 1 des consignes du relecteur, « Tests ».
fn axe_tests_du_relecteur() -> String {
    entre(
        &texte_de("agents/reviewer.md"),
        "\n1. **Tests**",
        "\n2. **Conformité**",
    )
}

#[test]
#[allow(non_snake_case)]
fn REQ060_AC1_build_passe_la_ligne_rouge_au_relecteur() {
    contient(
        &paragraphe_rouge(),
        &[
            "Passe-la telle quelle au `reviewer`, dans `Note:`, avec les lignes « ÉCART: » s'il y en a",
        ],
    );
    let boucle = boucle_de_build();
    contient(
        &entre(&boucle, "\n3. ", "\n4. "),
        &["Ajoute à `Note:` la ligne « ROUGE: » de ce rapport"],
    );
    contient(
        &entre(&boucle, "\n4. ", "\n5. "),
        &["et de la ligne « ROUGE: » à jour"],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ060_AC2_la_ligne_rouge_ne_concerne_que_la_tache_en_cours() {
    contient(
        &paragraphe_rouge(),
        &["Elle ne concerne que la tâche en cours : ne la transmets pas aux tâches suivantes"],
    );
    let boucle = boucle_de_build();
    for point in [
        entre(&boucle, "\n1. ", "\n2. "),
        entre(&boucle, "\n5. ", "\n6. "),
    ] {
        assert!(!point.contains("ROUGE:"), "{point}");
    }
}

#[test]
#[allow(non_snake_case)]
fn REQ060_AC3_une_ligne_manquante_est_dite_sans_relancer_le_developpeur() {
    contient(
        &paragraphe_rouge(),
        &["Si elle manque, dis-le au `reviewer` dans `Note:`, sans relancer le `developer`"],
    );
    contient(
        &entre(&boucle_de_build(), "\n3. ", "\n4. "),
        &["ou dis qu'elle manque"],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ060_AC4_le_relecteur_examine_d_abord_les_tests_non_vus_rouges() {
    contient(
        &axe_tests_du_relecteur(),
        &["Examine d'abord les tests qu'elle donne comme non vus rouges, puis les autres"],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ060_AC5_la_ligne_rouge_est_une_declaration_pas_une_preuve() {
    contient(
        &axe_tests_du_relecteur(),
        &[
            "C'est une déclaration, pas une preuve",
            "un test qui resterait vert sans la fonctionnalité est un défaut majeur, même déclaré rouge",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ060_AC6_sans_ligne_rouge_tous_les_nouveaux_tests_sont_suspects() {
    contient(
        &axe_tests_du_relecteur(),
        &[
            "Son absence n'est pas un défaut en soi, mais tous les nouveaux tests sont alors à examiner comme non vus rouges",
            "`ROUGE: aucun nouveau test` ne dispense pas de vérifier que chaque AC a son test",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ060_AC7_les_anciens_tests_d_une_regle_changee_sont_verifies() {
    contient(
        &axe_tests_du_relecteur(),
        &[
            "Si le diff change une règle existante, vérifie que les anciens tests de cette règle la prouvent encore",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ060_AC8_le_format_de_la_ligne_rouge_est_le_meme_partout() {
    for nom in [
        "agents/developer.md",
        "agents/reviewer.md",
        "skills/build/SKILL.md",
    ] {
        contient(&texte_de(nom), &[FORMAT_ROUGE]);
    }
}

fn consignes_direct() -> String {
    texte_de("agents/direct.md")
}

#[test]
#[allow(non_snake_case)]
fn REQ062_AC1_la_factory_a_un_agent_direct_en_opus_effort_medium() {
    let direct = consignes_direct();
    let entete = |texte: &str| entre(texte, "---\n", "\n---\n");
    let champs = |texte: &str| {
        entete(texte)
            .lines()
            .map(|l| l.split(':').next().unwrap_or_default().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(champs(&direct), champs(&texte_de("agents/developer.md")));
    let lignes = entete(&direct);
    for attendue in [
        "name: direct",
        "model: opus",
        "effort: medium",
        "maxTurns: 150",
    ] {
        assert!(lignes.lines().any(|l| l == attendue), "{attendue}");
    }
}

#[test]
#[allow(non_snake_case)]
fn REQ062_AC2_il_ecrit_la_req_puis_une_tache_puis_code_teste_et_met_la_carte_a_jour() {
    let ordre = entre(&consignes_direct(), "\n## Ordre\n", "\n## Rapport\n");
    let mut reste = ordre.as_str();
    for etape in [
        "**Lire**",
        "**Décider**",
        "**Copier**",
        "**Écrire la REQ et la tâche** : la REQ et ses AC dans `spec.md`, puis une seule tâche dans `plan.md`, au format actuel",
        "verifier-plan.sh",
        "suivi.sh tâche T-nnn développement \"direct\"",
        "**Effacer les copies**",
        "**Coder**",
        "**Tester**",
        "`CARTE.md`",
        "test-tache.sh",
    ] {
        let (_, suite) = reste
            .split_once(etape)
            .unwrap_or_else(|| panic!("consigne sans « {etape} », ou pas à sa place"));
        reste = suite;
    }
}

/// Le bloc ```bash qui suit ce repère dans les consignes de l'agent direct.
fn commande_direct(repere: &str) -> String {
    let (_, suite) = consignes_direct()
        .split_once(repere)
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .expect(repere);
    entre(&suite, "```bash\n", "```")
}

#[test]
#[allow(non_snake_case)]
fn REQ062_AC3_cycle_complet_remet_spec_et_plan_comme_avant_sans_toucher_au_code() {
    contient(
        &consignes_direct(),
        &[
            "Tu t'arrêtes avant de coder : `CYCLE COMPLET: <raison>` en première ligne de ta réponse",
            "plusieurs tâches",
            "nouvelle vue ou un nouveau composant",
            "changement du design system",
            "choix de stack ou de données à trancher",
            "allègement de tests",
            "`Origine: code existant`",
            "Dans le doute aussi",
        ],
    );
    let copier = commande_direct("**Copier**");
    let remettre = commande_direct("**Remettre**");
    for archive_avant in [false, true] {
        let projet = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!(".test-data/scripts/direct-{archive_avant}"));
        let _ = std::fs::remove_dir_all(&projet);
        let memoire = projet.join(".kabiri/factory");
        std::fs::create_dir_all(&memoire).expect("mémoire");
        let ecrire = |nom: &str, texte: &str| {
            std::fs::write(memoire.join(nom), texte).expect(nom);
        };
        let lire = |nom: &str| std::fs::read_to_string(memoire.join(nom)).ok();
        let lancer = |commande: &str| {
            let statut = Command::new("bash")
                .args(["-c", commande])
                .current_dir(&projet)
                .status()
                .expect("bash");
            assert!(statut.success(), "{commande}");
        };
        ecrire("spec.md", "spec avant\n");
        ecrire("plan.md", "plan avant\n");
        if archive_avant {
            ecrire("spec-archive.md", "archive avant\n");
        }
        // Un dossier resté d'un ancien appel ne doit rien remettre.
        std::fs::create_dir_all(memoire.join("direct-avant")).expect("reste");
        ecrire("direct-avant/spec-archive.md", "reste\n");
        lancer(&copier);
        ecrire("spec.md", "spec après\n");
        ecrire("plan.md", "plan après\n");
        ecrire("spec-archive.md", "archive après\n");
        lancer(&remettre);
        assert_eq!(lire("spec.md").as_deref(), Some("spec avant\n"));
        assert_eq!(lire("plan.md").as_deref(), Some("plan avant\n"));
        assert_eq!(
            lire("spec-archive.md").as_deref(),
            archive_avant.then_some("archive avant\n")
        );
        assert!(!memoire.join("direct-avant").exists());
    }
}

#[test]
#[allow(non_snake_case)]
fn REQ062_AC4_il_renvoie_aux_regles_du_developpeur_sans_les_recopier() {
    let direct = consignes_direct();
    contient(
        &direct,
        &[
            "`<Outils>/../agents/developer.md`, en entier",
            "**Données de test**, **Commandes longues**, **Version** et **Interdits**",
        ],
    );
    let developpeur = texte_de("agents/developer.md");
    for titre in [
        "**Données de test**",
        "**Commandes longues**",
        "**Version**",
        "**Interdits**",
    ] {
        assert!(developpeur.contains(titre), "{titre}");
    }
    // Aucune phrase du développeur n'est recopiée.
    for phrase in developpeur.split(['.', '\n']).map(str::trim) {
        assert!(
            phrase.chars().count() < 60 || !direct.contains(phrase),
            "recopié : {phrase}"
        );
    }
}

#[test]
#[allow(non_snake_case)]
fn REQ062_AC5_un_test_par_comportement_demande_nomme_par_ses_ac() {
    contient(
        &consignes_direct(),
        &[
            "Un test pour chaque comportement demandé par le ticket",
            "un même test peut en couvrir plusieurs",
            "Le nom d'un test cite les AC qu'il prouve, seul ou groupés (`REQ012_AC1_AC2`)",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ062_AC6_pour_un_bug_un_test_de_reproduction_vu_rouge_et_la_ligne_rouge() {
    contient(
        &consignes_direct(),
        &[
            "**Bug** : d'abord un test qui le reproduit, vu rouge avant la correction. Ton rapport a alors la ligne « ROUGE: »",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ062_AC7_hors_bug_ni_tests_avant_le_code_ni_ligne_rouge() {
    contient(
        &consignes_direct(),
        &["**Hors bug** : ni les tests avant le code, ni la ligne « ROUGE: » ne sont exigés"],
    );
}

fn consignes_improve() -> String {
    texte_de("skills/improve/SKILL.md")
}

/// La section d'`improve` qui choisit la voie, avant le premier appel à un agent.
fn choix_de_la_voie() -> String {
    entre(
        &consignes_improve(),
        "\n## Choisir la voie\n",
        "\n## Voie directe\n",
    )
}

/// La section d'`improve` qui déroule la voie directe.
fn voie_directe() -> String {
    entre(
        &consignes_improve(),
        "\n## Voie directe\n",
        "\n## 1. Spécifier et planifier\n",
    )
}

#[test]
#[allow(non_snake_case)]
fn REQ061_AC1_la_voie_est_choisie_avant_tout_appel_a_un_agent() {
    let improve = consignes_improve();
    let avant = entre(
        &improve,
        "\n## 0. Pré-vérifications\n",
        "\n## 1. Spécifier et planifier\n",
    );
    assert!(avant.contains("\n## Choisir la voie\n"), "{avant}");
    contient(
        &choix_de_la_voie(),
        &[
            "avant tout appel à un agent",
            "**Voie directe** : le ticket est clair et tient en une seule tâche",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ061_AC2_chaque_cas_impose_le_cycle_complet() {
    let cycle = entre(
        &choix_de_la_voie(),
        "**Cycle complet**",
        "Dans le doute aussi",
    );
    contient(
        &cycle,
        &[
            "plusieurs tâches",
            "une nouvelle vue ou un nouveau composant",
            "un changement du design system",
            "un choix de stack ou de données à trancher",
            "un allègement de tests",
            "un projet pris en charge",
            "`grep '^Origine: code existant' .kabiri/factory/plan.md`",
            "une proposition de design à valider, ou des tâches `à-faire` restantes",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ061_AC3_la_demande_de_cycle_complet_est_suivie() {
    contient(
        &choix_de_la_voie(),
        &["Le ticket demande « cycle complet » : suis-le"],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ061_AC4_la_voie_et_sa_raison_sont_dites_au_suivi_et_au_rapport() {
    contient(
        &choix_de_la_voie(),
        &[
            "Dis la voie choisie et sa raison en une ligne",
            "`bash <scripts>/suivi.sh message info \"Voie directe : <raison>\"`",
            "`\"Cycle complet : <raison>\"`",
        ],
    );
    contient(
        &entre(&consignes_improve(), "\n## 4. ", "\nInterdits :"),
        &["La voie suivie et sa raison, en une ligne"],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ061_AC5_la_voie_directe_appelle_direct_puis_le_relecteur() {
    let directe = voie_directe();
    contient(
        &directe,
        &[
            "L'agent `factory:direct` fait tout le travail, puis le `reviewer` le relit",
            "n'appelle ni l'architecte, ni le designer, ni le développeur",
            "`direct`, `Cibles: rien`, `Note:` = le texte exact du ticket",
            "`direct` à la place du `developer`",
            "`bash <scripts>/bump.sh <patch|minor|major>`",
        ],
    );
    let (_, apres) = directe
        .split_once("`direct`, `Cibles: rien`")
        .expect("appel");
    assert!(apres.contains("`reviewer`"), "{apres}");
    // Coupé avant d'avoir écrit sa tâche, il reçoit de nouveau le ticket.
    contient(
        &directe,
        &[
            "`direct` neuf avec `Cibles: T-nnn`",
            "une seule relance, sans `compteur.sh`",
            "`Cibles: rien` et `Note: reprise après blocage`, suivi du texte exact du ticket",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ061_AC6_specifier_et_design_sont_ignorees() {
    contient(
        &voie_directe(),
        &["`suivi.sh étape specifier ignorée \"voie directe\"`, puis de même `design`"],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ061_AC7_cycle_complet_demarre_a_l_etape_1_avec_le_ticket() {
    let suite = entre(&voie_directe(), "`CYCLE COMPLET: <raison>`", "\n5. ");
    contient(
        &suite,
        &[
            "ni `bump.sh` ni `compteur.sh`",
            "`suivi.sh message info \"Cycle complet : <raison>\"`",
            "dans le rapport",
            "marque `boucle` `ignorée`, puis `specifier` `en-cours`",
            "reprends à l'étape 1 avec le ticket d'origine",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ061_AC8_les_controles_restent_les_memes() {
    let directe = voie_directe();
    contient(
        &directe,
        &[
            "`bash <scripts>/verifier-plan.sh`",
            "`test-tache.sh`",
            "`verifier-tache.sh`",
            "`commit-tache.sh`",
            "2 corrections au plus",
            "l'étape 3 : suite complète et lint",
        ],
    );
    contient(
        &entre(&consignes_improve(), "\n## 3. Valider\n", "\n## 4. "),
        &["Rouge : `developer` (voie directe : `direct`, `Cibles: rien`)"],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ061_AC9_build_et_les_etapes_du_cycle_complet_ne_changent_pas() {
    voie_directe();
    let build = texte_de("skills/build/SKILL.md");
    assert!(!build.contains("oie directe") && !build.contains("factory:direct"));
    let cycle = entre(
        &consignes_improve(),
        "\n## 1. Spécifier et planifier\n",
        "\n## 3. Valider\n",
    );
    assert!(!cycle.contains("oie directe") && !cycle.contains("`direct`"));
}

#[test]
#[allow(non_snake_case)]
fn REQ063_AC1_le_relecteur_recoit_la_voie_le_ticket_et_la_ligne_rouge() {
    contient(
        &voie_directe(),
        &[
            "`Note:` du `reviewer` = la mention « voie directe » et le texte exact du ticket",
            "pour un bug, aussi la ligne « ROUGE: »",
            "Hors bug, ne dis pas qu'elle manque",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ063_AC2_un_comportement_demande_et_non_teste_est_un_defaut_majeur() {
    contient(
        &axe_tests_du_relecteur(),
        &[
            "**Voie directe**",
            "tout comportement demandé par le ticket et non testé est un défaut majeur, même si aucun AC ne le cite",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ063_AC3_hors_bug_l_absence_de_test_d_abord_n_est_pas_signalee() {
    contient(
        &axe_tests_du_relecteur(),
        &[
            "Sur cette voie et hors bug, ne signale ni l'absence de tests écrits avant le code ni celle de la ligne « ROUGE: »",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ063_AC4_un_diff_de_textes_et_d_images_n_est_pas_relu() {
    contient(
        &voie_directe(),
        &[
            "après `verifier-tache.sh` (qui indexe le diff), lis `git diff --cached --name-only --no-renames`",
            "des `.md` ou des images (`.png`, `.jpg`, `.jpeg`, `.gif`, `.svg`, `.webp`, `.ico`), hors `factory/plugin/`, n'appelle pas le `reviewer`",
            "Les contrôles par script et la suite complète restent",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ063_AC5_le_plugin_et_tout_autre_fichier_sont_toujours_relus() {
    contient(
        &voie_directe(),
        &[
            "Un fichier de `factory/plugin/`, même `.md`, ou un seul fichier d'un autre type : relecture",
        ],
    );
}

/// La règle de l'architecte sur les lots de test.
fn regle_des_lots() -> String {
    entre(
        &texte_de("agents/architect.md"),
        "\n- **Lots de test**",
        "\n",
    )
}

#[test]
#[allow(non_snake_case)]
fn REQ068_AC6_le_format_des_lots_et_ce_qu_ils_remplacent() {
    let format = entre(
        &texte_de("agents/architect.md"),
        "\n## .kabiri/factory/plan.md\n```\n",
        "\n```\n",
    );
    contient(
        &format,
        &[
            "\n- préparer: TMPDIR=$PWD/.test-data timeout -k 10 540 …\n",
            "\n- test lot <nom>: TMPDIR=$PWD/.test-data timeout -k 10 540 …\n",
        ],
    );
    contient(
        &regle_des_lots(),
        &[
            "les lignes `test lot <nom>`, deux au moins, remplacent `test` et font ensemble toute la suite",
            "`préparer` (facultative)",
            "`test rapide` reste obligatoire",
            "sans vider ni créer ce dossier",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ068_AC7_les_lots_sont_reserves_aux_outils_independants() {
    let regle = regle_des_lots();
    contient(
        &regle,
        &[
            "seulement pour une suite qui enchaîne au moins deux outils de test indépendants : ni port, ni base, ni fichier, ni compilation partagés",
        ],
    );
    // La règle ne dépend d'aucune technologie.
    for outil in [
        "cargo",
        "nextest",
        "npm",
        "npx",
        "Playwright",
        "Vitest",
        "pytest",
        "go test",
    ] {
        assert!(!regle.contains(outil), "{outil} : {regle}");
    }
}

#[test]
#[allow(non_snake_case)]
fn REQ068_AC8_un_produit_existant_recoit_les_lots_sans_tache() {
    let evolution = entre(
        &texte_de("agents/architect.md"),
        "\n## Mode évolution\n",
        "\n## Mode déblocage\n",
    );
    contient(
        &evolution,
        &[
            "suite découpée en plusieurs commandes (les lots de test ne sont pas visés)",
            "Produit existant qui remplit la condition des lots de test sans en avoir : remplace `test` par les lots dans `plan.md` à cette évolution, sans ajouter de tâche",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ068_AC9_un_projet_pris_en_charge_n_a_pas_de_lots() {
    contient(
        &regle_des_lots(),
        &[
            "Un projet pris en charge (« Origine: code existant ») n'a pas de lots : `adopt.sh` s'appuie sur la ligne `test`",
        ],
    );
    contient(
        &mode_prise_en_charge(),
        &["Jamais de lots de test : `adopt.sh` s'appuie sur la ligne `test`"],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ068_AC10_la_suite_n_est_jamais_decoupee_sauf_en_lots() {
    contient(
        &texte_de("agents/architect.md"),
        &[
            "La suite reste une seule commande, jamais découpée : les lots de test sont la seule exception.",
        ],
    );
    let build = texte_de("skills/build/SKILL.md");
    let interdits = entre(&build, "\nInterdits : ", "\n");
    contient(
        &interdits,
        &["découper la suite (seule exception : les lots de test de `plan.md`)"],
    );
}

/// La règle « Composants d'une évolution » du découpage des tâches.
fn regle_des_composants() -> String {
    entre(
        &texte_de("agents/architect.md"),
        "\n- **Composants d'une évolution** : ",
        "\n",
    )
}

#[test]
#[allow(non_snake_case)]
fn REQ074_AC1_un_petit_composant_se_realise_avec_la_premiere_vue() {
    contient(
        &regle_des_composants(),
        &[
            "une variante ou un petit composant, ajouté ou modifié, se réalise dans la tâche de la première vue qui l'utilise, avec ses tests de composant.",
        ],
    );
    // L'ancienne règle, contraire, a disparu.
    assert!(!texte_de("agents/architect.md").contains("une tâche qui précède les vues"));
}

#[test]
#[allow(non_snake_case)]
fn REQ074_AC2_il_garde_sa_propre_tache_dans_trois_cas() {
    contient(
        &regle_des_composants(),
        &[
            "Il garde sa propre tâche, avant les vues, dans un de ces cas : la tâche commune dépasserait ~450 lignes, tests compris ; un token change ; plusieurs vues de cette évolution l'utilisent.",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ074_AC3_AC4_les_autres_taches_et_la_construction_initiale_ne_changent_pas() {
    contient(
        &texte_de("agents/architect.md"),
        &[
            "\n- Une tâche = un appel au développeur : ni micro-tâche, ni plus de ~300 lignes (seule exception : une vue réalisée avec son composant, « Composants d'une évolution »).",
            "\n- Avec un `design-system.md` : T-002 (et les suivantes si plus de ~300 lignes) le réalise dans le module qu'il indique, avant toute vue : ",
        ],
    );
}

/// La règle « Évolution réduite » du mode évolution du designer.
fn evolution_reduite() -> String {
    entre(
        &entre(
            &texte_de("agents/ux-designer.md"),
            "\n## Mode évolution\n",
            "\n## Rapport",
        ),
        "\n**Évolution réduite**",
        "\n\n",
    )
}

#[test]
#[allow(non_snake_case)]
fn REQ075_AC1_l_evolution_reduite_ne_touche_que_des_vues_existantes() {
    contient(
        &evolution_reduite(),
        &[
            "entre l'évolution légère et l'évolution normale",
            "ne touche que des vues existantes, avec des composants existants, une simple variante ou un petit composant, et aucun token ne change",
            "Dans le doute, évolution normale.",
        ],
    );
    // Un doute sur l'évolution légère ne saute plus le niveau réduit.
    contient(
        &texte_de("agents/ux-designer.md"),
        &["elle n'est pas légère : elle est réduite ou normale."],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ075_AC2_AC3_AC4_une_image_par_vue_et_les_autres_etats_decrits() {
    contient(
        &evolution_reduite(),
        &[
            "une seule image « Après » par vue modifiée, dans son état principal.",
            "Une image de téléphone en plus seulement si la mise en page y change.",
            "\n- **Autres états** (vide, erreur…) : décrits avec leurs textes exacts dans `design.md` et dans la proposition, sans image, sauf un état dont la mise en page est nouvelle.",
            "pas de page à part (`design-system-REQ-nnn`) ; le composant ou la variante se voit dans l'image de la vue",
        ],
    );
    // Les règles générales, qui demandent plus d'images, cèdent à celle-ci.
    contient(
        &texte_de("agents/ux-designer.md"),
        &[
            "(une « Évolution réduite », en mode évolution, en rend moins : sa règle passe avant celles-ci)",
            "(évolution réduite : seulement si l'évolution change la mise en page sur téléphone)",
            "(évolution réduite : celui de l'image de la vue qui le montre)",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ075_AC5_la_proposition_dit_l_evolution_reduite_et_les_etats_sans_image() {
    contient(
        &evolution_reduite(),
        &["`Évolution réduite: oui` sous la ligne `REQ:`, puis `États sans image:`"],
    );
    let modele = entre(
        &texte_de("agents/ux-designer.md"),
        "\n# Proposition de design — <date>\n",
        "\n## Parcours d'exemple\n",
    );
    contient(
        &modele,
        &[
            "\nÉvolution réduite: oui ",
            "\nÉtats sans image: ",
            "\n- V-00n, <état> : <ce qui s'affiche, avec les textes exacts>",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ075_AC6_improve_dit_les_etats_sans_image_avant_l_approbation() {
    contient(
        &evolution_reduite(),
        &["L'approbation de l'humain reste obligatoire."],
    );
    contient(
        &entre(
            &texte_de("skills/improve/SKILL.md"),
            "\nAvant ces questions, ",
            "\n",
        ),
        &[
            "Proposition avec `Évolution réduite: oui` : avec la liste des fichiers, dis quels états n'ont pas d'image et donne leurs textes (`États sans image:`), puis pose les mêmes questions : l'approbation reste obligatoire.",
        ],
    );
}

/// Les règles de l'architecte, du designer et de l'agent direct pour partir d'une analyse.
fn analyse_des_agents() -> String {
    entre(
        &texte_de("agents/architect.md"),
        "\n## Analyse du ticket\n",
        "\n## Mode déblocage\n",
    )
}

/// La section d'`improve` sur l'analyse, lue avant de choisir la voie.
fn analyse_dans_improve() -> String {
    entre(
        &consignes_improve(),
        "\n## Analyse du ticket\n",
        "\n## 0. Pré-vérifications\n",
    )
}

#[test]
#[allow(non_snake_case)]
fn REQ080_AC2_sans_chemin_ni_ligne_analyse_rien_ne_change() {
    contient(
        &analyse_dans_improve(),
        &["Sans ce chemin, il n'y a pas d'analyse : ne la cherche pas, et suis ce skill sans elle"],
    );
    contient(
        &analyse_des_agents(),
        &["Seulement si le prompt a une ligne `Analyse:`"],
    );
    for agent in ["agents/ux-designer.md", "agents/direct.md"] {
        contient(
            &texte_de(agent).to_lowercase(),
            &["si ton prompt a une ligne `analyse:`"],
        );
    }
}

#[test]
#[allow(non_snake_case)]
fn REQ080_AC3_la_voie_proposee_par_l_analyse_est_le_point_de_depart() {
    let choix = choix_de_la_voie();
    contient(
        &choix,
        &[
            "Avec une analyse, pars de la voie qu'elle propose : garde-la, sauf si un des cas ci-dessous impose le cycle complet ou si le code a changé",
            "Le ticket demande « cycle complet » : suis-le",
        ],
    );
    contient(
        &analyse_dans_improve(),
        &["Lis-la avant de choisir la voie"],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ080_AC4_AC9_le_chemin_va_aux_trois_agents_jamais_au_relecteur() {
    contient(
        &analyse_dans_improve(),
        &[
            "sur la ligne `Analyse:` du prompt de `architect` (`Mode: évolution`), `ux-designer` et `direct`",
            "`Note:` garde le texte exact du ticket",
            "Le `reviewer` reste indépendant : ne lui donne ni l'analyse, ni son chemin, ni ce qu'elle dit",
        ],
    );
    // Le modèle de prompt a la ligne, à part de `Note:`.
    contient(
        &entre(
            &consignes_improve(),
            "\nPrompt d'appel d'un agent, rien d'autre :\n",
            "\n## ",
        ),
        &["\nAnalyse: <chemin ", "\nNote: "],
    );
    let relecteur = texte_de("agents/reviewer.md");
    assert!(!relecteur.contains("Analyse:"), "{relecteur}");
}

#[test]
#[allow(non_snake_case)]
fn REQ080_AC5_les_agents_partent_de_l_analyse_et_verifient_ce_qui_a_change() {
    contient(
        &analyse_des_agents(),
        &[
            "pars de son travail au lieu de le refaire",
            "`git diff --name-only --no-renames <hash> -- <fichiers cités>` donne les fichiers cités à relire",
            "`Commit: aucun`, ou commit inconnu de git : relis tous les fichiers cités",
            "Git ne suit pas `.kabiri/` : relis toujours les REQ, les DEC et les parties du design citées",
            "En cas de désaccord, le code a raison",
        ],
    );
    let mode = entre(
        &texte_de("agents/architect.md"),
        "\n## Mode évolution\n",
        "\n1. **Numéros**",
    );
    contient(&mode, &["applique d'abord « ## Analyse du ticket »"]);
    contient(
        &texte_de("agents/ux-designer.md"),
        &[
            "lis la section « ## Analyse du ticket » de `<Outils>/../agents/architect.md`",
            "tes vues, tes textes et tes maquettes partent de cette analyse",
            "et au `git diff` de « Analyse du ticket »",
        ],
    );
    contient(
        &consignes_direct(),
        &[
            "aussi la section « ## Analyse du ticket » : elle vaut pour toi",
            "Avec une analyse, pars d'elle",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ080_AC6_AC7_AC8_reponses_gardees_rien_d_approuve_numeros_du_script() {
    const REPONSES: &str = "Ne repose pas une question à laquelle l'humain y a déjà répondu, sauf si le code a changé la réponse";
    contient(
        &analyse_des_agents(),
        &[
            REPONSES,
            "**L'analyse n'est jamais une approbation**",
            "tu t'arrêtes pour sa validation comme sans analyse",
            "Les numéros des nouvelles tâches, REQ et DEC viennent de `numeros.sh`, jamais de l'analyse",
        ],
    );
    contient(
        &analyse_dans_improve(),
        &[
            REPONSES,
            "Ce n'est jamais une approbation : la stack, les données de test et le design passent par les mêmes validations que sans elle",
        ],
    );
}

/// `numeros.sh …` lancé dans `dossier`, comme depuis une session dont `KABIRI_PROJET` vaut `projet`.
fn numeros_sh(dossier: &Path, projet: &Path, etat: &Path, arguments: &[&str]) -> Command {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("factory/plugin/scripts/numeros.sh");
    let mut commande = Command::new("bash");
    commande
        .arg(script)
        .args(arguments)
        .current_dir(dossier)
        .env("KABIRI_PROGRAMME", env!("CARGO_BIN_EXE_kabiri"))
        .env("KABIRI_PROJET", projet)
        .env("XDG_STATE_HOME", etat)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    commande
}

fn sortie_reussie(processus: std::process::Child) -> String {
    let sortie = processus.wait_with_output().expect("fin de numeros.sh");
    assert!(sortie.status.success(), "{sortie:?}");
    String::from_utf8(sortie.stdout).expect("texte")
}

#[test]
#[allow(non_snake_case)]
fn REQ089_AC2_le_compteur_est_commun_au_projet_et_a_sa_copie() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join(".test-data/scripts/numeros");
    let _ = std::fs::remove_dir_all(&base);
    let (projet, etat, ailleurs) = (
        base.join("projet"),
        base.join("etat"),
        base.join("ailleurs"),
    );
    std::fs::create_dir_all(&projet).expect("projet");
    let copie = kabiri::copie::Copie::de(&projet, &etat).code();
    for dossier in [&projet, &copie, &ailleurs] {
        let memoire = dossier.join(".kabiri/factory");
        std::fs::create_dir_all(memoire).expect("mémoire");
        std::fs::write(dossier.join(".kabiri/factory/plan.md"), "Produit: demo\n").expect("plan");
    }
    let sous_dossier = copie.join("src");
    std::fs::create_dir_all(&sous_dossier).expect("sous-dossier");
    let donne = |dossier: &Path, arguments: &[&str]| {
        let commande = numeros_sh(dossier, &projet, &etat, arguments).spawn();
        sortie_reussie(commande.expect("numeros.sh"))
    };

    assert_eq!(donne(&projet, &["réserver", "T=2"]), "TÂCHE: T-001 T-002\n");
    assert_eq!(donne(&copie, &["réserver", "T=1"]), "TÂCHE: T-003\n");
    assert_eq!(donne(&sous_dossier, &["réserver", "T=1"]), "TÂCHE: T-004\n");
    assert_eq!(donne(&projet, &["réserver", "T=1"]), "TÂCHE: T-005\n");
    assert!(!copie.join(".kabiri/factory/numeros.json").exists());
    // Ailleurs que dans la copie, la variable est ignorée.
    assert_eq!(donne(&ailleurs, &["réserver", "T=1"]), "TÂCHE: T-001\n");
    assert!(ailleurs.join(".kabiri/factory/numeros.json").is_file());
    assert_eq!(donne(&projet, &["réserver", "T=1"]), "TÂCHE: T-006\n");

    let simultanees: Vec<_> = (0..12)
        .map(|i| {
            let dossier = if i % 2 == 0 { &projet } else { &copie };
            numeros_sh(dossier, &projet, &etat, &["réserver", "T=5"])
                .spawn()
                .expect("numeros.sh")
        })
        .collect();
    let mut donnes: Vec<u32> = simultanees
        .into_iter()
        .flat_map(|processus| {
            let texte = sortie_reussie(processus);
            let numeros = texte.split_whitespace().skip(1);
            numeros
                .map(|n| n.trim_start_matches("T-").parse().expect("numéro"))
                .collect::<Vec<_>>()
        })
        .collect();
    donnes.sort_unstable();
    assert_eq!(donnes, (7..67).collect::<Vec<u32>>());
}

#[test]
#[allow(non_snake_case)]
fn REQ089_AC5_les_consignes_demandent_de_reserver_avant_d_ecrire() {
    const REGLE: &str = "réserve chaque numéro nouveau avant de l'écrire, avec la quantité";
    for (nom, appel) in [
        (
            "agents/architect.md",
            "numeros.sh réserver T=3 REQ=1 DEC=1 AC-014=2",
        ),
        (
            "agents/ux-designer.md",
            "numeros.sh réserver V=1 C=1 P=1 AC-014=2",
        ),
        ("agents/direct.md", "numeros.sh réserver T=1 REQ=1 AC-014=2"),
        ("skills/build/SKILL.md", "numeros.sh réserver DEC=1"),
    ] {
        contient(&texte_de(nom), &[REGLE, appel]);
    }
    let architecte = texte_de("agents/architect.md");
    // Avant les modes : la règle vaut pour tous.
    assert!(architecte.find(REGLE) < architecte.find("\n## Mode build\n"));
}

#[test]
#[allow(non_snake_case)]
fn REQ093_AC2_le_relecteur_controle_la_resolution_avant_la_suite() {
    let skill = texte_de("skills/fusion/SKILL.md");
    contient(
        &skill,
        &[
            ".kabiri/factory/fusion/demandes.md",
            "`factory:developer`",
            "`factory:reviewer`",
            "Ne commite pas",
            "Ne change pas la version",
            "Ne lance pas la suite complète",
            "ni `suivi.sh début` ni `suivi.sh fin`",
            "sans « (Recommandé) »",
            "Le code et la spec suivent la réponse",
        ],
    );
    contient(
        &entre(&skill, "\n3. ", "\n4. "),
        &[
            "Rapport `BLOQUÉ:` avec deux demandes qui se contredisent : pose la question du point 2, puis relance le developer avec la réponse en `Note:`",
            "Tout autre `BLOQUÉ:` : passe au point 5",
        ],
    );
    let (avant, apres) = skill
        .split_once("`factory:reviewer`, `Mode: fusion`")
        .expect("relecture");
    assert!(
        avant.contains("`factory:developer`, `Mode: fusion`"),
        "{avant}"
    );
    assert!(apres.contains("kanban.sh fait"), "{apres}");
    contient(
        &texte_de("agents/reviewer.md"),
        &[
            "**Mode fusion**",
            "compare le résultat aux trois versions",
            "rien de voulu par l'une ou l'autre demande n'est perdu",
        ],
    );
    contient(
        &texte_de("agents/developer.md"),
        &[
            "**Mode fusion**",
            "Garde le comportement voulu par chaque demande",
            "`git add`",
        ],
    );
}

/// La section « ## 0. Pré-vérifications » d'`improve`.
fn pre_verifications_d_improve() -> String {
    entre(&consignes_improve(), "\n## 0. Pré-vérifications\n", "\n## ")
}

/// La section « ## Surveillance » de `build`, que les autres skills citent.
fn surveillance_de_build() -> String {
    entre(
        &texte_de("skills/build/SKILL.md"),
        "\n## Surveillance\n",
        "\n## Suivi\n",
    )
}

#[test]
#[allow(non_snake_case)]
fn REQ105_AC1_AC2_AC7_AC8_la_surveillance_ne_reveille_l_orchestrateur_que_pour_une_alerte() {
    let surveillance = surveillance_de_build();
    contient(
        &surveillance,
        &[
            "démarre celle-ci avec Bash, `run_in_background: true` et `timeout: 7200000` (2 h",
            "un agent qui tourne a toujours sa surveillance",
            "N'utilise pas l'outil Monitor : il expire au bout de 10 min",
            "Lis alors sa sortie à elle",
            "Aucune alerte, code 0 : l'agent a fini ou a été arrêté. Aucun autre appel d'outil",
            "`FORMAT DU JOURNAL INCONNU` : signale-le une fois à l'humain (la détection des boucles ne marche plus), et relance aussitôt la même commande avec `--format-connu` à la fin",
            "Coupée par sa limite de 2 h, agent encore en cours : relance-la en un seul appel",
            "dès que l'agent a fini, dans le même message que ton action suivante",
            "ne réponds à cette notification par aucun appel d'outil",
        ],
    );
    for retire in ["1800000", "timeout_ms", "Monitor expiré"] {
        assert!(!surveillance.contains(retire), "{retire} : {surveillance}");
    }
}

#[test]
#[allow(non_snake_case)]
fn REQ105_AC9_les_autres_skills_renvoient_a_la_section_sans_la_recopier() {
    for skill in ["review", "security", "adopt", "improve", "release"] {
        let texte = texte_de(&format!("skills/{skill}/SKILL.md"));
        contient(&texte, &["../build/SKILL.md", "`## Surveillance`"]);
        for recopie in ["Monitor", "timeout_ms", "surveillance.sh <output_file>"] {
            assert!(!texte.contains(recopie), "{skill} : {recopie}");
        }
    }
}

#[test]
#[allow(non_snake_case)]
fn REQ103_AC1_ni_la_session_ni_ses_agents_n_attendent_une_machine_calme() {
    contient(
        &surveillance_de_build(),
        &[
            "Avant de lancer des tests, ni toi ni tes agents ne surveillez la charge, la mémoire ou les programmes ouverts",
            "personne n'écrit un script qui attend le calme",
            "Attendre la fin d'une autre commande de tests (code 75, ou tour des deux tickets) reste permis",
        ],
    );
    for agent in ["developer", "reviewer", "release-reviewer"] {
        contient(
            &texte_de(&format!("agents/{agent}.md")),
            &[
                "ne surveille ni la charge, ni la mémoire, ni les programmes ouverts, et n'écris pas de script qui attend le calme",
            ],
        );
    }
    // Chaque renvoi vers la section couvre la règle.
    contient(
        &consignes_improve(),
        &[
            "(agent bloqué, données de test) ; ses règles « Machine chargée » et « Test de tâche coupé » valent aussi pour toi",
        ],
    );
    for skill in ["adopt", "release", "review"] {
        contient(
            &texte_de(&format!("skills/{skill}/SKILL.md")),
            &["Sa règle « Machine chargée » vaut aussi pour toi"],
        );
    }
    contient(
        &texte_de("skills/fusion/SKILL.md"),
        &[
            "La règle « Machine chargée » de `../build/SKILL.md`, section `## Surveillance` (chemin depuis le dossier de ce skill), vaut pour toi et tes agents",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ103_AC2_l_attente_demande_l_accord_de_l_humain_pour_elle_seule() {
    contient(
        &surveillance_de_build(),
        &[
            "Seule exception : l'humain l'a accepté en réponse à une question ; l'accord vaut pour l'attente demandée, pas pour une autre",
        ],
    );
    contient(
        &texte_de("agents/developer.md"),
        &[
            "Seule exception : un accord de l'humain reçu dans ton prompt, pour la seule attente qu'il nomme",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ103_AC3_fermer_un_programme_ne_se_demande_qu_apres_une_limite_plus_longue() {
    contient(
        &surveillance_de_build(),
        &[
            "Ne demande pas à l'humain de fermer un programme avant d'avoir essayé une limite plus longue",
        ],
    );
    contient(
        &texte_de("agents/developer.md"),
        &["Ne demande pas de fermer un programme avant d'avoir essayé une limite plus longue"],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ103_AC4_un_test_coupe_sans_echec_est_relance_une_fois_sans_compter() {
    contient(
        &surveillance_de_build(),
        &[
            "Coupé une première fois sans échec constaté (`RELANCE POSSIBLE:`) : relance une seule fois, avec la commande donnée par le script, telle quelle. Ce n'est pas une correction",
        ],
    );
    let developpeur = texte_de("agents/developer.md");
    contient(
        &developpeur,
        &[
            "`RELANCE POSSIBLE: <commande>` : lance cette commande une seule fois, telle quelle, sans rien modifier. Ce n'est pas une correction",
            "seule exception : un test coupé (« Test de tâche coupé »)",
            "Un test qui dépasse son propre timeout est un échec",
            "sauf `test-tache.sh` coupé sans échec constaté",
        ],
    );
    let boucle = boucle_de_build();
    contient(
        &boucle,
        &[
            "code 124 avec un test en échec",
            "Une coupure sans échec constaté n'est pas une correction",
        ],
    );
    assert!(
        !boucle.contains("code 124 : la limite de temps a coupé"),
        "{boucle}"
    );
    contient(
        &pre_verifications_d_improve(),
        &[
            "coupée sans échec constaté (`RELANCE POSSIBLE:`) : relance toi-même une seule fois avec la commande donnée",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ103_AC5_apres_la_seconde_coupure_la_session_pose_la_question() {
    let surveillance = surveillance_de_build();
    contient(
        &surveillance,
        &[
            "Relance coupée aussi (`LIMITE À ARBITRER:`, vue par toi ou rendue par l'agent) : AskUserQuestion, avec les limites, les durées mesurées et le nombre de fichiers de tests finis",
            "Deux choix : « Autoriser <s> s », une limite encore plus longue que la dernière atteinte, ou « Mettre la tâche de côté »",
            "Aucun n'est marqué « (Recommandé) », pour que la question soit toujours posée",
            "`Note: accord de l'humain : relance test-tache.sh --limite <s> --accord`",
            "point 6 de l'étape 4",
            "Sans tâche (régression, `Cibles: rien`) : pas de `bloquer-tache.sh`, suis les règles de la suite rouge",
            "Seul un accord reçu permet `--accord`",
        ],
    );
    contient(
        &texte_de("agents/developer.md"),
        &[
            "`LIMITE À ARBITRER:` : tu ne peux pas poser de question : arrête-toi et rends cette ligne telle quelle",
            "Seul un accord de l'humain reçu permet `--accord`",
        ],
    );
    contient(
        &boucle_de_build(),
        &[
            "Rapport avec `LIMITE À ARBITRER:` : pose la question de « Test de tâche coupé » (`## Surveillance`)",
        ],
    );
    contient(
        &texte_de("skills/build/SKILL.md"),
        &[
            "C'est, avec « Test de tâche coupé » (`## Surveillance`), la seule autre pause de la construction",
        ],
    );
    contient(
        &pre_verifications_d_improve(),
        &[
            "(`LIMITE À ARBITRER:`) : pose la question de « Test de tâche coupé », où « Mettre la tâche de côté » devient « L'ajouter aux corrections à faire »",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ103_AC6_un_test_rouge_reste_rouge_et_les_timeouts_ne_montent_pas() {
    for texte in [surveillance_de_build(), texte_de("agents/developer.md")] {
        contient(
            &texte,
            &[
                "Un test rouge reste rouge : ni relance pour obtenir du vert, ni test retiré ou allégé",
            ],
        );
    }
    contient(
        &surveillance_de_build(),
        &["Ne relève ni le timeout d'un test ni une limite de `plan.md`"],
    );
    contient(
        &texte_de("agents/developer.md"),
        &[
            "ne change ni l'un ni l'autre, ni dans un test ni dans `plan.md`",
            "seule l'option `--limite` de `test-tache.sh` est permise",
        ],
    );
    contient(
        &axe_tests_du_relecteur(),
        &[
            "aucun timeout relevé ou retiré, dans un test comme dans `plan.md` (seule permise : l'option `--limite` de `test-tache.sh`)",
        ],
    );
}

#[test]
#[allow(non_snake_case)]
fn REQ103_AC7_le_delai_d_appel_depasse_la_limite_des_commandes() {
    contient(
        &surveillance_de_build(),
        &[
            "lance `test-tache.sh` et `suite.sh` avec `run_in_background: true` et `timeout: 7200000`, un délai plus long que la limite de leurs commandes",
        ],
    );
    contient(
        &texte_de("agents/developer.md"),
        &[
            "`test-tache.sh` prend aussi `timeout: 7200000`, un délai d'appel plus long que la limite de ses commandes",
        ],
    );
    contient(
        &pre_verifications_d_improve(),
        &["`run_in_background: true` et `timeout: 7200000`"],
    );
    contient(
        &texte_de("agents/architect.md"),
        &["`test-tache.sh` suit aussi ses durées"],
    );
    contient(
        &texte_de("skills/release/SKILL.md"),
        &["`bash <scripts>/suite.sh`, avec Bash `run_in_background: true` et `timeout: 7200000`"],
    );
    contient(
        &texte_de("skills/adopt/SKILL.md"),
        &[
            "`bash <scripts>/adopt.sh tests` avec Bash `run_in_background: true` et `timeout: 7200000`",
        ],
    );
}
