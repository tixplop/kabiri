//! La construction lancée depuis la page : depuis les spécifications, une seule activité à la
//! fois, interrompue puis reprise, livrée.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::process::Command;

use serde_json::{Value, json};

use commun::{
    ARRETEE, Appel, KABIRI, Kabiri, PLAN_FAIT, Projet, RELANCEE, REUSSIE, SANS_MARGE, TOUR_FINI,
    atelier, attendre_que, attente, aucune_session, blocages, bloquer_deux_fois,
    bloquer_le_travail_fini, couper_a_la_limite, demande, depenser, ecrire, git, lancer, lancer_et,
    lancer_surveille, livrer, page, pas_de_session, projet, reussie, rien_apres_le_retour, session,
    suivi, suivi_sh, ticket, version, vit,
};

const SPEC: &str = "# Recettes\n\n## But\n";

fn construire(projet: &Projet) -> (u16, Value) {
    page(projet, r#"{"action":"construire"}"#)
}

fn lancee(projet: &Projet) {
    let (statut, corps) = construire(projet);
    assert_eq!(statut, 200, "{corps}");
}

fn refus(projet: &Projet, message: &str) {
    let (statut, corps) = construire(projet);
    assert_eq!((statut, &corps["erreur"]), (400, &json!(message)));
}

fn specs(projet: &Projet) {
    ecrire(projet, ".kabiri/specs/recettes.md", SPEC);
}

fn interrompue(cause: &str) -> Value {
    json!({"genre": "interrompue", "cause": cause})
}

fn attendre_l_interruption(projet: &Projet, cause: &str) {
    attendre_que(cause, || attente(projet) == interrompue(cause));
}

/// La phase que la factory donne à une session qui reprend la construction.
fn phase_de_la_factory(projet: &Projet) -> String {
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/factory/plugin/scripts/etat.sh"
    );
    let mut etat = Command::new("bash");
    etat.arg(script)
        .current_dir(&projet.dossier)
        .env("KABIRI_PROGRAMME", KABIRI);
    let sortie = reussie(etat.output().expect("etat.sh"));
    let phase = sortie.lines().find_map(|l| l.strip_prefix("PHASE: "));
    phase.expect("phase").to_string()
}

fn relancer(projet: &Projet, mut kabiri: Kabiri, signal: &str) -> Kabiri {
    kabiri.arreter_par(signal);
    lancer(projet, "0")
}

/// La session de construction attendue à ce rang.
fn construction(projet: &Projet, rang: usize) -> Appel {
    let appel = session(projet, rang);
    assert_eq!(appel.lire("entree"), "/factory:build");
    appel
}

#[test]
fn REQ019_AC2_des_specifications_deposees_se_construisent_sans_atelier() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    let rien =
        "Dépose tes spécifications dans .kabiri/specs/, ou mène l'atelier, avant de construire.";
    assert_eq!(atelier(&projet)["specs"], json!([]));
    refus(&projet, rien);
    // Ni un autre fichier ni une spec d'évolution ne se construisent.
    ecrire(&projet, ".kabiri/specs/notes.txt", "x");
    ecrire(&projet, ".kabiri/specs/evolution-tri.md", SPEC);
    assert_eq!(atelier(&projet)["specs"], json!([]));
    refus(&projet, rien);
    pas_de_session(&projet, 1);

    specs(&projet);
    ecrire(&projet, ".kabiri/specs/export.md", SPEC);
    let vue = atelier(&projet);
    assert_eq!(vue["specs"], json!(["export.md", "recettes.md"]));
    assert_eq!(vue["raison_construire"], Value::Null);
    lancee(&projet);
    let appel = construction(&projet, 1);
    let consigne = appel.option("--append-system-prompt");
    assert!(consigne.contains("construit le produit"), "{consigne}");
    let conf: Value = serde_json::from_str(&appel.option("--mcp-config")).expect("JSON");
    assert_eq!(
        conf["mcpServers"]["kabiri"]["args"],
        json!(["mcp", "construction"])
    );
    assert_eq!(suivi(&projet)["commande"], "build");
    assert_eq!(suivi(&projet)["statut"], "en-cours");
    // Le coût de sa session va à la construction.
    depenser(&projet, &appel, "specifier");
    let cout = suivi(&projet)["cout"]["usd"].as_f64().expect("coût");
    assert!(cout > 0.0, "{cout}");
}

#[test]
fn REQ019_AC4_REQ001_AC8_une_construction_interrompue_ne_reprend_que_sur_demande() {
    let projet = projet();
    specs(&projet);
    let kabiri = lancer(&projet, "0");
    lancee(&projet);
    let appel = construction(&projet, 1);
    assert_eq!(attente(&projet), json!({"genre": "construction"}));

    // La session coupée : son suivi se ferme, sa cause est dite, rien ne repart.
    appel.finir(r#"{"is_error": true, "result": "limite d'usage atteinte"}"#);
    let coupee = "La session s'est coupée : limite d'usage atteinte";
    attendre_l_interruption(&projet, coupee);
    assert_eq!(suivi(&projet)["statut"], "échec");
    demande(&projet, "export");

    // La cause reste après un redémarrage, et ni la construction ni le ticket ne partent.
    let kabiri = relancer(&projet, kabiri, "INT");
    assert_eq!(attente(&projet), interrompue(coupee));
    aucune_session(&projet, 2);
    assert_eq!(ticket(&projet, 1)["statut"], "prêt");
    lancee(&projet);
    construction(&projet, 2);

    // Kabiri arrêté, proprement ou non, pendant la session.
    let mut kabiri = kabiri;
    for (rang, signal) in [(3, "INT"), (4, "KILL")] {
        let processus = session(&projet, rang - 1).processus();
        kabiri = relancer(&projet, kabiri, signal);
        assert!(!processus.iter().any(|p| vit(p)), "{signal}: {processus:?}");
        assert_eq!(attente(&projet), interrompue("Kabiri s'est arrêté"));
        // Reprise d'elle-même, elle serait « en cours », et son suivi avec.
        assert_eq!(suivi(&projet)["statut"], "arrêté");
        pas_de_session(&projet, rang);
        lancee(&projet);
        construction(&projet, rang);
    }

    // Finie sans rien livrer : elle reste à reprendre.
    session(&projet, 4).finir(REUSSIE);
    attendre_l_interruption(&projet, "La session s'est terminée sans livrer de version");
    assert_eq!(suivi(&projet)["statut"], "arrêté");

    // Livrée : plus d'avis, et les tickets repartent.
    lancee(&projet);
    let appel = construction(&projet, 5);
    livrer(&projet);
    appel.finir(REUSSIE);
    assert_eq!(
        session(&projet, 6).lire("entree"),
        "/factory:improve export"
    );
    assert_eq!(attente(&projet), Value::Null);
    let historique = fs::read_to_string(projet.memoire("factory/suivis/historique.js"));
    assert!(historique.expect("historique").contains("\"terminé\""));
}

#[test]
fn REQ019_AC4_un_plan_inacheve_avant_la_premiere_livraison_est_une_construction_interrompue() {
    let projet = projet();
    let plan = "Produit: demo\n\n### T-001 — socle\nStatut: à-faire\n";
    ecrire(&projet, ".kabiri/factory/plan.md", plan);
    git(&projet, &["init", "--quiet"]);
    let _kabiri = lancer(&projet, "0");
    assert_eq!(
        attente(&projet),
        interrompue("La construction n'est pas finie")
    );
    pas_de_session(&projet, 1);
    lancee(&projet);
    construction(&projet, 1);
}

#[test]
fn REQ019_AC1_AC2_AC4_les_versions_d_avant_la_construction_ne_la_livrent_pas() {
    let projet = projet();
    git(&projet, &["init", "--quiet", "--initial-branch=main"]);
    version(&projet, "v1.2.0");
    specs(&projet);
    let _kabiri = lancer(&projet, "0");
    // Sans plan, les tags du projet ne disent rien du produit.
    assert_eq!(atelier(&projet)["specs"], json!(["recettes.md"]));
    lancee(&projet);
    let appel = construction(&projet, 1);

    // Coupée après l'écriture du plan : toujours à reprendre, pour Kabiri comme pour la factory.
    let plan = PLAN_FAIT.replace("fait", "à-faire");
    ecrire(&projet, ".kabiri/factory/plan.md", &plan);
    appel.finir(r#"{"is_error": true, "result": "limite d'usage atteinte"}"#);
    let coupee = "La session s'est coupée : limite d'usage atteinte";
    attendre_l_interruption(&projet, coupee);
    assert_eq!(atelier(&projet)["specs"], json!(["recettes.md"]));
    assert_eq!(phase_de_la_factory(&projet), "boucle");

    // Ni un tag d'une autre forme, ni une version hors de HEAD ne la livrent.
    git(&projet, &["tag", "v2-essai"]);
    git(&projet, &["checkout", "--quiet", "--orphan", "ailleurs"]);
    version(&projet, "v9.0.0");
    git(&projet, &["checkout", "--quiet", "main"]);
    assert_eq!(attente(&projet), interrompue(coupee));

    // Reprise puis livrée, sous un numéro plus petit que celui d'avant.
    lancee(&projet);
    let appel = construction(&projet, 2);
    livrer(&projet);
    assert_eq!(phase_de_la_factory(&projet), "livré");
    appel.finir(REUSSIE);
    attendre_que("livrée", || attente(&projet) == Value::Null);
    assert_eq!(atelier(&projet)["specs"], json!([]));
}

#[test]
fn REQ019_AC4_un_produit_livre_ne_se_reconstruit_pas() {
    let projet = projet();
    let _kabiri = lancer(&projet, "0");
    let (statut, corps) = page(
        &projet,
        r#"{"action":"commencer-atelier","idee":"des recettes"}"#,
    );
    assert_eq!(statut, 200, "{corps}");
    let appel = session(&projet, 1);
    let spec = "# Recettes\nAtelier: terminé\n";
    ecrire(&projet, ".kabiri/specs/produit.md", spec);
    appel.finir(REUSSIE);
    attendre_que("spec validée", || atelier(&projet)["validee"] == true);

    git(&projet, &["init", "--quiet"]);
    livrer(&projet);
    let vue = atelier(&projet);
    assert_eq!(
        (&vue["validee"], &vue["etat"], &vue["spec"], &vue["specs"]),
        (&json!(false), &json!("aucun"), &Value::Null, &json!([]))
    );
    refus(
        &projet,
        "Le produit est déjà livré : prépare une évolution dans l'atelier.",
    );
    pas_de_session(&projet, 2);
}

#[test]
fn REQ019_AC5_le_depot_est_cree_a_la_racine_du_projet() {
    // Le dossier parent est un dépôt : ce n'est pas celui du projet.
    let projet = Projet::nouveau_dans("code");
    fs::create_dir_all(projet.memoire("sessions")).expect("sessions");
    let parent = projet.dossier.parent().expect("parent");
    let mut init = Command::new("git");
    init.args(["init", "--quiet"]).current_dir(parent);
    reussie(init.output().expect("git init"));
    specs(&projet);
    let _kabiri = lancer(&projet, "0");
    assert!(!projet.dossier.join(".git").exists());
    lancee(&projet);
    construction(&projet, 1);
    assert!(projet.dossier.join(".git/HEAD").is_file());
    // La mémoire s'y ignore elle-même.
    let mut statut = Command::new("git");
    statut
        .args(["status", "--porcelain", "--untracked-files=all"])
        .current_dir(&projet.dossier);
    assert_eq!(reussie(statut.output().expect("git status")), "");
}

#[test]
fn REQ019_AC6_aucune_construction_pendant_un_atelier_un_ticket_ou_une_construction() {
    let projet = projet();
    specs(&projet);
    let _kabiri = lancer(&projet, "0");
    let raison = |attendue: &str| {
        assert_eq!(atelier(&projet)["raison_construire"], attendue);
        refus(&projet, attendue);
    };

    // Une commande lancée hors de Kabiri.
    for (commande, attendue) in [
        (
            "ideate",
            "Un atelier est en cours. Finis-le ou arrête-le avant de construire.",
        ),
        ("build", "Une construction est en cours."),
        (
            "review",
            "Une commande est en cours. La construction pourra commencer quand elle sera finie.",
        ),
    ] {
        suivi_sh(&projet, &["début", commande], None);
        refus(&projet, attendue);
        suivi_sh(&projet, &["fin", "terminé"], None);
    }

    // Un ticket en cours.
    demande(&projet, "export");
    let ticket_en_cours = session(&projet, 1);
    raison(
        "La construction pourra commencer quand « Analyse » et « Développement » seront vides. Il y reste #1.",
    );
    reussie(projet.kanban(&["fait", "1"], ""));
    ticket_en_cours.finir(REUSSIE);
    attendre_que("ticket fini", || {
        atelier(&projet)["raison_construire"] == Value::Null
    });

    // Un atelier mené par Kabiri.
    let (statut, corps) = page(
        &projet,
        r#"{"action":"commencer-atelier","idee":"des recettes"}"#,
    );
    assert_eq!(statut, 200, "{corps}");
    let appel = session(&projet, 2);
    refus(
        &projet,
        "Un atelier est en cours. Finis-le ou arrête-le avant de construire.",
    );
    appel.finir(REUSSIE);
    attendre_que("atelier arrêté", || atelier(&projet)["etat"] == "arrete");

    // Une spec dont l'atelier n'est pas validé.
    let inachevee = "# Recettes\nAtelier: en cours · Phase: 3\n";
    ecrire(&projet, ".kabiri/specs/recettes.md", inachevee);
    refus(
        &projet,
        "Un atelier n'est pas terminé. Reprends-le avant de construire.",
    );
    pas_de_session(&projet, 3);
    specs(&projet);

    // Une construction déjà lancée.
    lancee(&projet);
    construction(&projet, 3);
    raison("Une construction est en cours.");
    // Même son suivi clos, la session encore là.
    suivi_sh(&projet, &["fin", "échec"], None);
    raison("Une construction est en cours.");
    assert_eq!(attente(&projet), json!({"genre": "construction"}));
    aucune_session(&projet, 4);
}

#[test]
fn REQ014_AC29_la_construction_coupee_par_la_limite_donne_son_heure_et_ne_reprend_pas() {
    let projet = projet();
    specs(&projet);
    git(&projet, &["init", "--quiet", "--initial-branch=main"]);
    version(&projet, "v1.2.0");
    let kabiri = lancer_et(&projet, "0", SANS_MARGE);
    lancee(&projet);
    let appel = construction(&projet, 1);
    demande(&projet, "export");
    let (limite, retour) = couper_a_la_limite(&projet, &appel);
    let coupee = json!({"genre": "interrompue", "cause": limite["nom"], "limite": limite});
    attendre_que("limite", || attente(&projet) == coupee);

    rien_apres_le_retour(&projet, retour, 2);
    assert_eq!(attente(&projet), coupee);
    assert_eq!(ticket(&projet, 1)["statut"], "prêt");

    // La note garde la limite d'un lancement à l'autre, sous la ligne que `etat.sh` lit.
    let note = fs::read_to_string(projet.memoire("factory/suivis/construction")).expect("note");
    assert_eq!(note.lines().next(), Some("v1.2.0"));
    let _kabiri = relancer(&projet, kabiri, "INT");
    assert_eq!(attente(&projet), coupee);
}

#[test]
fn REQ104_AC1_AC13_une_construction_bloquee_est_relancee_une_fois_puis_interrompue() {
    let projet = projet();
    specs(&projet);
    let _kabiri = lancer_surveille(&projet);
    lancee(&projet);
    construction(&projet, 1);
    bloquer_deux_fois(&projet, 1);
    let bloquee = format!("La session s'est bloquée : {TOUR_FINI}, même après une relance");
    attendre_l_interruption(&projet, &bloquee);
    // Sous la ligne des versions d'avant, que `etat.sh` lit.
    let note = fs::read_to_string(projet.memoire("factory/suivis/construction")).expect("note");
    assert_eq!(note, format!("\n{bloquee}"));
    assert_eq!(suivi(&projet)["statut"], "échec");
    assert_eq!(blocages(&projet), [RELANCEE, ARRETEE]);
    aucune_session(&projet, 3);
}

#[test]
fn REQ104_AC1_AC15_une_version_deja_livree_au_blocage_suit_son_issue_sans_relance() {
    let projet = projet();
    specs(&projet);
    let _kabiri = lancer_surveille(&projet);
    lancee(&projet);
    let appel = construction(&projet, 1);
    livrer(&projet);
    bloquer_le_travail_fini(&projet, &appel);
    attendre_que("construction livrée", || {
        !projet.memoire("factory/suivis/construction").exists()
    });
    assert_eq!(attente(&projet), Value::Null);
    assert_eq!(suivi(&projet)["statut"], "terminé");
    assert_eq!(blocages(&projet), [""; 0]);
    aucune_session(&projet, 2);
}
