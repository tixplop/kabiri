//! Tests des scripts bash de la factory : un test par bloc de `run.sh`, sur un faux projet
//! dont le code est à la racine, à côté de `.kabiri/`.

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
    req006_ac3_suivi => "suivi",
    req006_ac3_couts => "couts",
    req006_ac3_historique => "historique",
    req006_ac3_reprise => "reprise",
    req006_ac3_contrastes => "contrastes",
    req006_ac3_maquette => "maquette",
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
