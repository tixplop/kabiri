// Les noms des tests citent l'exigence et le critère d'acceptation qu'ils prouvent.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::process::Command;

use commun::{
    Appel, FICHIER_KANBAN, Projet, REUSSIE, Relais, atelier, attendre_que, attente, aucune_session,
    avec_du_code, demande, donnees, ecrire, git, kanban, lancer, page, pas_de_session, projet,
    refus, session, suivi, ticket, version,
};
use serde_json::{Value, json};

const NON_COMMITES: &str = "La prise en charge n'a pas démarré : des fichiers ne sont pas commités. Commite-les ou retire-les, puis réessaie.";
const PAS_FINIE: &str = "La prise en charge n'est pas finie. Reprends-la d'abord.";
const PREPARATION: &str = "Écris CARTE.md, puis traite la duplication.";
const ARRETEE_AVANT: &str =
    "La commande s'est arrêtée avant la fin. Le détail est dans « En cours ».";

fn prendre(projet: &Projet) -> (u16, Value) {
    page(projet, r#"{"action":"prendre-en-charge"}"#)
}

fn reprendre(projet: &Projet) -> (u16, Value) {
    page(projet, r#"{"action":"reprendre-la-prise-en-charge"}"#)
}

fn commencer_un_atelier(projet: &Projet) -> (u16, Value) {
    page(projet, r#"{"action":"commencer-atelier","idee":"notes"}"#)
}

fn construire(projet: &Projet) -> (u16, Value) {
    page(projet, r#"{"action":"construire"}"#)
}

fn head(projet: &Projet) -> String {
    let sortie = Command::new("git")
        .arg("-C")
        .arg(&projet.dossier)
        .args(["rev-parse", "HEAD"])
        .output()
        .expect("git");
    String::from_utf8(sortie.stdout)
        .expect("commit")
        .trim()
        .to_string()
}

fn lire(projet: &Projet, nom: &str) -> String {
    fs::read_to_string(projet.dossier.join(nom)).expect(nom)
}

fn note(projet: &Projet) -> String {
    lire(projet, ".kabiri/factory/suivis/prise-en-charge")
}

/// La session de prise en charge attendue à ce rang : neuve, avec `/factory:adopt`.
fn adoption(projet: &Projet, rang: usize) -> Appel {
    let appel = session(projet, rang);
    assert_eq!(appel.lire("entree"), "/factory:adopt");
    assert!(!appel.arguments().contains(&"--resume".to_string()));
    appel
}

fn attendre_l_interruption(projet: &Projet, cause: &str) {
    let attendue = json!({"genre": "prise-en-charge-interrompue", "cause": cause});
    attendre_que(cause, || attente(projet) == attendue);
}

/// Ce que la page lit de la prise en charge.
fn prise_en_charge(projet: &Projet) -> Value {
    atelier(projet)["prise_en_charge"].clone()
}

#[test]
fn REQ039_AC1_AC2_AC7_un_projet_existant_est_propose_avec_ses_faits_sans_rien_lancer() {
    let projet = projet();
    avec_du_code(&projet);
    let _kabiri = lancer(&projet, "0");

    assert_eq!(
        prise_en_charge(&projet),
        json!({
            "etat": "proposee",
            "commits": 1,
            "fichiers_suivis": 1,
            "version": null,
            "fichiers": [],
            "cause": "",
            "raison": null,
        })
    );
    aucune_session(&projet, 1);
    assert!(!projet.memoire("factory/suivis/suivi.json").exists());

    // La dernière version, par ses nombres ; la vue suit le dépôt sans relancer Kabiri.
    ecrire(&projet, "lib.rs", "");
    git(&projet, &["add", "lib.rs"]);
    git(&projet, &["commit", "--quiet", "-m", "suite"]);
    for tag in ["v0.10.0", "v0.9.0", "v2-essai"] {
        version(&projet, tag);
    }
    let vue = prise_en_charge(&projet);
    assert_eq!(
        (&vue["commits"], &vue["fichiers_suivis"], &vue["version"]),
        (&json!(5), &json!(2), &json!("v0.10.0"))
    );
}

#[test]
fn REQ039_AC5_les_fichiers_non_commites_sont_listes_jusqu_au_commit() {
    let projet = projet();
    avec_du_code(&projet);
    ecrire(&projet, "main.rs", "fn main() { }\n");
    ecrire(&projet, "src/neuf.rs", "");
    let _kabiri = lancer(&projet, "0");

    assert_eq!(
        prise_en_charge(&projet)["fichiers"],
        json!(["main.rs", "src/neuf.rs"])
    );

    git(&projet, &["add", "main.rs", "src"]);
    git(&projet, &["commit", "--quiet", "-m", "à la main"]);
    assert_eq!(prise_en_charge(&projet)["fichiers"], json!([]));
}

#[test]
fn REQ039_AC6_rien_n_est_propose_a_un_projet_deja_commence() {
    let projet = projet();
    avec_du_code(&projet);
    let _kabiri = lancer(&projet, "0");

    // Une spécification vide ne compte pas.
    ecrire(&projet, ".kabiri/specs/vide.md", "");
    assert_eq!(prise_en_charge(&projet)["etat"], "proposee");

    for (cas, fichier) in [
        ("produit", "factory/plan.md"),
        ("construction commencée", "factory/suivis/construction"),
        ("atelier commencé", "factory/suivis/atelier.json"),
        ("spécification de la factory", "factory/spec.md"),
        ("spécification à construire", "specs/recettes.md"),
        (
            "spécification d'un sous-dossier",
            "specs/idees/v2/recettes.md",
        ),
    ] {
        let contenu = if fichier.ends_with(".json") {
            r#"{"idee":"","debut":null,"cout":0,"cause":"","validees":[],"validee":null}"#
        } else {
            "Produit: demo\n"
        };
        ecrire(&projet, &format!(".kabiri/{fichier}"), contenu);
        assert_eq!(prise_en_charge(&projet), Value::Null, "{cas}");
        fs::remove_file(projet.memoire(fichier)).expect(cas);
        assert_eq!(prise_en_charge(&projet)["etat"], "proposee", "après {cas}");
    }
}

#[test]
fn REQ039_AC6_ni_a_un_import_possible_ni_sans_code_ni_sans_commit() {
    // Un import possible : la mémoire simple-factory de ce produit, à côté du code.
    let importable = Projet::nouveau_dans("demo");
    avec_du_code(&importable);
    ecrire(&importable, "../project/factory/plan.md", "Produit: demo\n");

    let sans_code = projet();
    git(&sans_code, &["init", "--quiet"]);
    version(&sans_code, "v0.1.0");

    let sans_commit = projet();
    ecrire(&sans_commit, "main.rs", "");
    git(&sans_commit, &["init", "--quiet"]);
    fs::create_dir_all(sans_commit.memoire("")).expect(".kabiri");

    // Le dépôt d'un dossier parent ne compte pas.
    let sans_depot = projet();
    ecrire(&sans_depot, "main.rs", "");

    for (cas, projet) in [
        ("import", &importable),
        ("sans code", &sans_code),
        ("sans commit", &sans_commit),
        ("sans dépôt", &sans_depot),
    ] {
        let _kabiri = lancer(projet, "0");
        assert_eq!(prise_en_charge(projet), Value::Null, "{cas}");
    }
}

#[test]
fn REQ040_AC1_une_commande_en_cours_dit_pourquoi_la_prise_en_charge_attend() {
    let projet = projet();
    avec_du_code(&projet);
    let _kabiri = lancer(&projet, "0");
    ecrire(
        &projet,
        ".kabiri/factory/suivis/suivi.json",
        r#"{"commande":"review","statut":"en-cours","debut":"2026-01-02T10:00:00Z"}"#,
    );

    assert_eq!(
        prise_en_charge(&projet)["raison"],
        "Une commande est en cours. La prise en charge pourra commencer quand elle sera finie."
    );
}

#[test]
fn REQ040_AC8_un_ticket_pret_attend_tant_que_la_prise_en_charge_est_proposee() {
    let projet = projet();
    avec_du_code(&projet);
    let _kabiri = lancer(&projet, "0");
    demande(&projet, "export");

    attendre_que("attente", || {
        attente(&projet) == json!({"genre": "a-prendre-en-charge"})
    });
    aucune_session(&projet, 1);
    assert_eq!(ticket(&projet, 1)["statut"], "prêt");

    // Un atelier ou une construction ouverts dans un terminal passent avant.
    for (commande, genre) in [("ideate", "atelier"), ("build", "construction")] {
        let suivi = format!(
            r#"{{"commande":"{commande}","statut":"en-cours","debut":"2026-01-02T10:00:00Z"}}"#
        );
        ecrire(&projet, ".kabiri/factory/suivis/suivi.json", &suivi);
        assert_eq!(attente(&projet), json!({"genre": genre}));
    }
}

#[test]
fn REQ039_AC4_REQ040_AC1_AC2_AC3_AC4_REQ042_AC1_AC2_AC3_AC5_lancee_coupee_puis_reprise() {
    let projet = projet();
    avec_du_code(&projet);
    ecrire(&projet, ".gitignore", "cible/\n");
    git(&projet, &["add", ".gitignore"]);
    git(&projet, &["commit", "--quiet", "-m", "ignorés"]);
    // Sans saut de ligne final.
    ecrire(&projet, ".git/info/exclude", "local/");
    let _kabiri = lancer(&projet, "0");
    let depart = head(&projet);

    let (statut, corps) = prendre(&projet);
    assert_eq!(statut, 200, "{corps}");
    assert_eq!(corps["atelier"]["prise_en_charge"]["etat"], "en-cours");
    assert_eq!(corps["atelier"]["prise_en_charge"]["raison"], Value::Null);
    assert_eq!(
        corps["traitement"]["attente"],
        json!({"genre": "prise-en-charge"})
    );
    assert_eq!(corps["projet"]["produit"], false);
    assert!(corps["kanban"]["tickets"].is_array(), "{corps}");

    let appel = adoption(&projet, 1);
    assert!(
        appel
            .option("--append-system-prompt")
            .contains("ne demande pas à l'humain de le créer")
    );
    assert_eq!(suivi(&projet)["commande"], "adopt");
    assert_eq!(note(&projet), format!("{depart}\n"));
    assert_eq!(lire(&projet, ".git/info/exclude"), "local/\n.test-data/\n");
    assert_eq!(lire(&projet, ".gitignore"), "cible/\n");

    // La session pose ses questions sur la page.
    let mut relais = Relais::de_la_session(&projet, &appel);
    relais.appeler(
        1,
        "AskUserQuestion",
        json!({"questions": [{"question": "Quelle version ?"}]}),
    );
    attendre_que("question", || {
        projet.memoire(FICHIER_KANBAN).exists()
            && kanban(&projet)["questions"][0]["activite"] == "prise-en-charge"
    });

    // Ni seconde prise en charge, ni atelier, ni construction.
    refus(
        prendre(&projet),
        "Une commande est en cours. La prise en charge pourra commencer quand elle sera finie.",
    );
    refus(
        commencer_un_atelier(&projet),
        "Une prise en charge est en cours. L'atelier pourra commencer quand elle sera finie.",
    );
    refus(
        construire(&projet),
        "Une prise en charge est en cours. La construction pourra commencer quand elle sera finie.",
    );
    // `plan.md` écrit, le projet ne compte pas encore comme un produit.
    ecrire(&projet, ".kabiri/factory/plan.md", "Produit: demo\n");
    assert_eq!(donnees(&projet, "projet")["produit"], false);
    demande(&projet, "export");
    assert_eq!(attente(&projet), json!({"genre": "prise-en-charge"}));

    appel.finir(r#"{"is_error": true, "result": "limite d'usage atteinte."}"#);
    let coupee = "La session s'est coupée : limite d'usage atteinte.";
    attendre_l_interruption(&projet, coupee);
    assert_eq!(note(&projet), format!("{depart}\n{coupee}"));
    assert_eq!(suivi(&projet)["statut"], "échec");
    let vue = prise_en_charge(&projet);
    assert_eq!(
        (&vue["etat"], &vue["cause"], &vue["raison"]),
        (&json!("interrompue"), &json!(coupee), &Value::Null)
    );
    for reponse in [commencer_un_atelier(&projet), construire(&projet)] {
        refus(reponse, PAS_FINIE);
    }
    assert_eq!(atelier(&projet)["raison"], PAS_FINIE);
    assert_eq!(atelier(&projet)["raison_construire"], PAS_FINIE);
    assert_eq!(donnees(&projet, "projet")["produit"], false);
    refus(prendre(&projet), "aucune prise en charge à lancer");
    assert_eq!(ticket(&projet, 1)["statut"], "prêt");
    aucune_session(&projet, 2);

    // Un fichier suivi modifié bloque la reprise ; un fichier nouveau, non.
    ecrire(&projet, "main.rs", "fn main() { }\n");
    ecrire(&projet, "installe.lock", "");
    assert_eq!(prise_en_charge(&projet)["fichiers"], json!(["main.rs"]));
    refus(reprendre(&projet), NON_COMMITES);
    pas_de_session(&projet, 2);
    git(
        &projet,
        &["commit", "--quiet", "-m", "à la main", "main.rs"],
    );
    assert_eq!(prise_en_charge(&projet)["fichiers"], json!([]));

    let (statut, corps) = reprendre(&projet);
    assert_eq!(statut, 200, "{corps}");
    let reprise = adoption(&projet, 2);
    assert_ne!(reprise.option("--session-id"), appel.option("--session-id"));
    assert_eq!(note(&projet), format!("{}\n", head(&projet)));
    assert_eq!(lire(&projet, ".git/info/exclude"), "local/\n.test-data/\n");

    // Finie sans clôture ; `adopt` aurait exclu le fichier nouveau.
    fs::remove_file(projet.dossier.join("installe.lock")).expect("installe.lock");
    reprise.finir(REUSSIE);
    attendre_l_interruption(&projet, ARRETEE_AVANT);
    assert_eq!(suivi(&projet)["statut"], "arrêté");
}

#[test]
fn REQ040_AC3_REQ042_AC1_AC2_AC3_kabiri_arrete_pendant_la_session() {
    let projet = projet();
    avec_du_code(&projet);
    let mut kabiri = lancer(&projet, "0");
    let (statut, corps) = prendre(&projet);
    assert_eq!(statut, 200, "{corps}");
    adoption(&projet, 1);
    ecrire(&projet, ".kabiri/factory/plan.md", "Produit: demo\n");
    kabiri.arreter_par("TERM");
    let _kabiri = lancer(&projet, "0");

    let cause = "Kabiri s'est arrêté pendant la prise en charge.";
    attendre_l_interruption(&projet, cause);
    assert_eq!(note(&projet), format!("{}\n{cause}", head(&projet)));
    assert_eq!(suivi(&projet)["statut"], "arrêté");
    assert_eq!(prise_en_charge(&projet)["etat"], "interrompue");
    assert_eq!(donnees(&projet, "projet")["produit"], false);
    aucune_session(&projet, 2);

    // Une autre commande retient la reprise, et la carte le dit.
    ecrire(
        &projet,
        ".kabiri/factory/suivis/suivi.json",
        r#"{"commande":"review","statut":"en-cours","debut":"2026-01-02T10:00:00Z"}"#,
    );
    let occupee =
        "Une commande est en cours. La prise en charge pourra reprendre quand elle sera finie.";
    assert_eq!(prise_en_charge(&projet)["raison"], occupee);
    refus(reprendre(&projet), occupee);
    fs::remove_file(projet.memoire("factory/suivis/suivi.json")).expect("suivi");

    let (statut, corps) = reprendre(&projet);
    assert_eq!(statut, 200, "{corps}");
    adoption(&projet, 2);
}

#[test]
fn REQ039_AC5_REQ040_AC1_un_depart_refuse_ne_lance_rien() {
    let projet = projet();
    avec_du_code(&projet);
    let _kabiri = lancer(&projet, "0");
    let rien_de_lance = || {
        pas_de_session(&projet, 1);
        assert!(!projet.memoire("factory/suivis/prise-en-charge").exists());
        assert!(!lire(&projet, ".git/info/exclude").contains(".test-data/"));
    };

    refus(reprendre(&projet), "aucune prise en charge à reprendre");
    ecrire(&projet, "neuf.rs", "");
    refus(prendre(&projet), NON_COMMITES);
    rien_de_lance();
    fs::remove_file(projet.dossier.join("neuf.rs")).expect("neuf.rs");

    ecrire(
        &projet,
        ".kabiri/factory/suivis/suivi.json",
        r#"{"commande":"review","statut":"en-cours","debut":"2026-01-02T10:00:00Z"}"#,
    );
    refus(
        prendre(&projet),
        "Une commande est en cours. La prise en charge pourra commencer quand elle sera finie.",
    );
    rien_de_lance();
    fs::remove_file(projet.memoire("factory/suivis/suivi.json")).expect("suivi");

    ecrire(&projet, ".kabiri/factory/spec.md", "# Spec\n");
    refus(prendre(&projet), "aucune prise en charge à lancer");
    rien_de_lance();
}

/// Ce que laisse une commande `adopt` qui a fait sa clôture, tag compris.
fn clore_la_commande(projet: &Projet) {
    for (nom, texte) in [
        ("plan.md", "Produit: demo\nOrigine: code existant\n"),
        ("spec.md", "# Spec\n"),
        ("preparation.md", PREPARATION),
        ("prise-en-charge.tsv", "lancé\ntesté\nfini\n"),
    ] {
        ecrire(projet, &format!(".kabiri/factory/{nom}"), texte);
    }
    git(projet, &["tag", "v0.1.0"]);
}

/// Les titres, textes et colonnes des tickets du projet.
fn tickets(projet: &Projet) -> Vec<(Value, Value, Value)> {
    if !projet.memoire(FICHIER_KANBAN).exists() {
        return Vec::new();
    }
    let kanban = kanban(projet);
    let tickets = kanban["tickets"].as_array().expect("tickets");
    tickets
        .iter()
        .map(|t| (t["titre"].clone(), t["texte"].clone(), t["statut"].clone()))
        .collect()
}

fn preparer_le_projet() -> Vec<(Value, Value, Value)> {
    vec![(
        json!("Préparer le projet"),
        json!(PREPARATION),
        json!("à-trier"),
    )]
}

fn attendre_la_fin(projet: &Projet) {
    attendre_que("prise en charge finie", || {
        !projet.memoire("factory/suivis/prise-en-charge").exists()
    });
}

#[test]
fn REQ041_AC2_AC4_finie_le_ticket_est_a_trier_et_le_projet_a_son_produit() {
    let projet = projet();
    avec_du_code(&projet);
    let _kabiri = lancer(&projet, "0");
    let (statut, corps) = prendre(&projet);
    assert_eq!(statut, 200, "{corps}");
    let appel = adoption(&projet, 1);
    clore_la_commande(&projet);
    appel.finir(REUSSIE);
    attendre_la_fin(&projet);

    assert_eq!(tickets(&projet), preparer_le_projet());
    attendre_que("suivi fermé", || suivi(&projet)["statut"] == "terminé");
    // Il ne démarre pas seul.
    aucune_session(&projet, 2);
    assert_eq!(donnees(&projet, "projet")["produit"], true);
    assert_eq!(prise_en_charge(&projet), Value::Null);
    assert_eq!(attente(&projet), Value::Null);
    refus(
        construire(&projet),
        "Le produit est déjà livré : prépare une évolution dans l'atelier.",
    );

    // L'atelier commence une évolution, puis un ticket de « Prêt » démarre.
    assert_eq!(atelier(&projet)["raison_commencer"], Value::Null);
    let (statut, corps) = commencer_un_atelier(&projet);
    assert_eq!(statut, 200, "{corps}");
    let ideation = session(&projet, 2);
    assert_eq!(ideation.lire("entree"), "/factory:ideate notes");
    ideation.finir(REUSSIE);
    attendre_que("atelier arrêté", || atelier(&projet)["etat"] == "arrete");
    demande(&projet, "export");
    session(&projet, 3);
    assert_eq!(ticket(&projet, 2)["statut"], "en-cours");
}

#[test]
fn REQ041_AC1_AC5_REQ042_AC4_ce_qui_manque_est_nomme_puis_la_reprise_verifie_sans_session() {
    let projet = projet();
    avec_du_code(&projet);
    let _kabiri = lancer(&projet, "0");
    let (statut, corps) = prendre(&projet);
    assert_eq!(statut, 200, "{corps}");
    let appel = adoption(&projet, 1);
    // Sans clôture : les fichiers et le tag, pas encore attendus, ne sont pas cités.
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", "pendant"],
    );
    ecrire(&projet, "main.rs", "fn main() { }\n");
    ecrire(&projet, "neuf.rs", "");
    appel.finir(REUSSIE);
    attendre_l_interruption(
        &projet,
        "L'installation ou les tests ont modifié des fichiers du projet. \
         Des fichiers nouveaux ne sont pas commités. \
         Un commit a été fait pendant la prise en charge.",
    );
    attendre_que("suivi fermé", || suivi(&projet)["statut"] == "arrêté");
    assert_eq!(tickets(&projet), []);
    assert_eq!(donnees(&projet, "projet")["produit"], false);

    git(
        &projet,
        &["commit", "--quiet", "-m", "à la main", "main.rs"],
    );
    fs::remove_file(projet.dossier.join("neuf.rs")).expect("neuf.rs");
    let (statut, corps) = reprendre(&projet);
    assert_eq!(statut, 200, "{corps}");
    let reprise = adoption(&projet, 2);
    // Clôture faite, mais rien de ce qu'elle doit laisser.
    ecrire(&projet, ".kabiri/factory/preparation.md", " \n");
    ecrire(&projet, ".kabiri/factory/prise-en-charge.tsv", "fini\n");
    reprise.finir(REUSSIE);
    let manques = "Il manque le fichier .kabiri/factory/plan.md. \
                   Il manque le fichier .kabiri/factory/spec.md. \
                   Il manque le fichier .kabiri/factory/preparation.md. \
                   Il manque un tag de version, comme v0.1.0.";
    attendre_l_interruption(&projet, manques);
    assert_eq!(tickets(&projet), []);
    let ferme = suivi(&projet);

    // La reprise d'une commande close vérifie sur place, depuis le commit d'aujourd'hui.
    clore_la_commande(&projet);
    ecrire(&projet, ".kabiri/factory/preparation.md", &"a".repeat(4001));
    git(
        &projet,
        &["commit", "--quiet", "--allow-empty", "-m", "depuis"],
    );
    ecrire(&projet, "neuf.rs", "");
    let (statut, corps) = reprendre(&projet);
    assert_eq!(statut, 200, "{corps}");
    assert_eq!(
        corps["atelier"]["prise_en_charge"]["cause"],
        "Des fichiers nouveaux ne sont pas commités."
    );
    fs::remove_file(projet.dossier.join("neuf.rs")).expect("neuf.rs");

    // Un ticket refusé devient la cause.
    let (statut, corps) = reprendre(&projet);
    assert_eq!(statut, 200, "{corps}");
    let refusee = "demande trop longue : 4 000 caractères au plus";
    assert_eq!(corps["atelier"]["prise_en_charge"]["cause"], refusee);
    assert_eq!(note(&projet), format!("{}\n{refusee}", head(&projet)));
    assert_eq!(tickets(&projet), []);

    ecrire(&projet, ".kabiri/factory/preparation.md", PREPARATION);
    let (statut, corps) = reprendre(&projet);
    assert_eq!(statut, 200, "{corps}");
    assert_eq!(corps["atelier"]["prise_en_charge"], Value::Null);
    assert_eq!(corps["projet"]["produit"], true);
    assert_eq!(tickets(&projet), preparer_le_projet());
    assert_eq!(suivi(&projet), ferme);
    pas_de_session(&projet, 3);
}

#[test]
fn REQ041_AC1_AC3_REQ042_AC4_session_coupee_puis_coupure_apres_le_ticket() {
    let projet = projet();
    avec_du_code(&projet);
    let mut kabiri = lancer(&projet, "0");
    let (statut, corps) = prendre(&projet);
    assert_eq!(statut, 200, "{corps}");
    let appel = adoption(&projet, 1);
    // Tout est là, mais la session n'a pas réussi : sa phrase seule.
    clore_la_commande(&projet);
    ecrire(&projet, "neuf.rs", "");
    appel.finir(r#"{"is_error": true, "result": "limite d'usage atteinte."}"#);
    attendre_l_interruption(
        &projet,
        "La session s'est coupée : limite d'usage atteinte.",
    );
    assert_eq!(tickets(&projet), []);
    fs::remove_file(projet.dossier.join("neuf.rs")).expect("neuf.rs");
    let (statut, corps) = reprendre(&projet);
    assert_eq!(statut, 200, "{corps}");
    assert_eq!(tickets(&projet), preparer_le_projet());

    // Kabiri coupé entre le ticket et l'effacement de la note.
    kabiri.arreter_par("TERM");
    ecrire(
        &projet,
        ".kabiri/factory/suivis/prise-en-charge",
        &format!("{}\n", head(&projet)),
    );
    let _kabiri = lancer(&projet, "0");
    attendre_l_interruption(&projet, "Kabiri s'est arrêté pendant la prise en charge.");
    let (statut, corps) = reprendre(&projet);
    assert_eq!(statut, 200, "{corps}");
    attendre_la_fin(&projet);
    assert_eq!(tickets(&projet), preparer_le_projet());
    pas_de_session(&projet, 2);
}

#[test]
fn REQ042_AC1_une_cloture_en_echec_laisse_la_carte_interrompue() {
    let projet = projet();
    avec_du_code(&projet);
    let _kabiri = lancer(&projet, "0");
    // La note sans cause d'une session que plus personne ne mène.
    ecrire(
        &projet,
        ".kabiri/factory/suivis/prise-en-charge",
        &format!("{}\n", head(&projet)),
    );

    let cause = "Kabiri s'est arrêté pendant la prise en charge.";
    let vue = prise_en_charge(&projet);
    assert_eq!(
        (&vue["etat"], &vue["cause"]),
        (&json!("interrompue"), &json!(cause))
    );
    assert_eq!(
        attente(&projet),
        json!({"genre": "prise-en-charge-interrompue", "cause": cause})
    );
}
