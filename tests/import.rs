//! Reprise d'un projet simple-factory : sa mémoire, `../project/`, copiée dans `.kabiri/`.
#![allow(non_snake_case)]

mod commun;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::process::Command;

use commun::{Projet, aucune_session, avec_du_code, fichiers, kanban, lancer, page, ticket};
use serde_json::{Value, json};

const IMPORTER: &str = r#"{"action":"importer"}"#;
/// Une image, avec un octet nul : ses chemins ne sont pas récrits.
const IMAGE: &str = "PNG\0project/factory/plan.md";

fn ancien(projet: &Projet, nom: &str) -> PathBuf {
    projet.dossier.join("../project").join(nom)
}

fn ecrire(chemin: PathBuf, contenu: &str) {
    fs::create_dir_all(chemin.parent().expect("dossier")).expect("dossier");
    fs::write(chemin, contenu).expect("écriture");
}

/// Un projet `recettes`, et à côté la mémoire simple-factory du produit `produit`.
fn projet_de(produit: &str) -> Projet {
    let projet = Projet::nouveau_dans("recettes");
    let tickets = json!({
        "$schema": "kanban.schema.json",
        "format": 1,
        "suivant": 3,
        "questions": [{"id": "q1", "ticket": 1, "date": "2026-01-01T00:00:00Z",
            "outil": "Bash", "entree": {"command": "ls"}}],
        "tickets": [
            {"id": 1, "type": "demande", "titre": "Trier", "texte": "Voir project/factory/spec.md",
             "statut": "à-trier", "version": null, "local": false, "cree": "2026-01-01T00:00:00Z"},
            {"id": 2, "type": "demande", "titre": "Noter", "texte": "Noter", "statut": "à-trier",
             "version": null, "local": false, "cree": "2026-01-01T00:00:00Z"},
        ],
    });
    let commande = |jour: u8, version: Value| {
        let debut = format!("2026-01-0{jour}T00:00:00Z");
        format!(
            "demande({});\n",
            json!({"debut": debut, "commande": "release", "version": version})
        )
    };
    let historique = [
        commande(1, json!("v0.1.0")),
        commande(2, json!("v0.2.0")),
        commande(3, Value::Null),
    ]
    .concat();
    for (nom, contenu) in [
        (
            "factory/plan.md",
            format!("Produit: {produit}\n\nVoir project/factory/spec.md\n"),
        ),
        (
            "factory/spec.md",
            "### REQ-001 — a\n### REQ-002 — b\n### REQ-003 — c\n".to_string(),
        ),
        (
            "factory/design.md",
            "`../project/factory/maquettes/V-001.png`\n".to_string(),
        ),
        ("factory/maquettes/V-001.png", IMAGE.to_string()),
        ("factory/suivis/kanban.json", tickets.to_string()),
        (
            "factory/suivis/kanban.js",
            format!("kanbanRecu({tickets});\n"),
        ),
        ("factory/suivis/historique.js", historique),
        ("factory/suivis/.lock", String::new()),
        ("factory/suivis/.kanban.lock", String::new()),
        ("factory/suivis/.reponse-q0.json", "{}".to_string()),
        ("factory/.tests.lock", String::new()),
        ("factory/.tests.lock.d/pid", "1".to_string()),
        (
            "reviews/2026-01-01-revue.md",
            "# Revue\n\n![x](project/factory/maquettes/V-001.png)\n".to_string(),
        ),
        ("specs/produit.md", "# Produit\n".to_string()),
    ] {
        ecrire(ancien(&projet, nom), &contenu);
    }
    projet
}

fn lu(projet: &Projet, nom: &str) -> String {
    fs::read_to_string(projet.memoire(nom)).expect(nom)
}

/// Ce que la page lit du projet.
fn proposition(projet: &Projet) -> Value {
    let reponse = projet.requete_retenue("/donnees/projet.json", &[]);
    assert_eq!(reponse.statut, 200);
    let lu: Value = serde_json::from_str(&reponse.corps).expect("projet.json");
    lu["import"].clone()
}

/// Rien de l'ancienne mémoire n'est dans `.kabiri/`, pas même un reste de copie.
fn rien_de_copie(projet: &Projet) {
    for nom in ["factory/plan.md", "reviews", "specs", "import.tmp"] {
        assert!(!projet.memoire(nom).exists(), "{nom}");
    }
}

fn proposee() -> Value {
    json!({"remis": false, "version": "v0.2.0", "exigences": 3, "tickets": 2, "rapports": 1,
        "de_cote": null})
}

#[test]
fn REQ008_AC1_l_import_est_propose_avec_les_chiffres_de_l_ancienne_memoire() {
    let projet = projet_de("recettes");
    let _kabiri = projet.lancer(&[]);
    assert_eq!(proposition(&projet), proposee());
    // Tant qu'il est proposé, aucun ticket.
    let (statut, corps) = page(&projet, r#"{"action":"creer","texte":"x","statut":"prêt"}"#);
    assert_eq!(statut, 400);
    assert_eq!(
        corps["erreur"],
        "importe d'abord le projet : aucun ticket avant"
    );
    assert!(!projet.memoire(commun::FICHIER_KANBAN).exists());
}

#[test]
fn REQ008_AC1_le_produit_d_un_autre_dossier_n_est_pas_propose() {
    let projet = projet_de("cuisine");
    let _kabiri = projet.lancer(&[]);
    assert_eq!(proposition(&projet), Value::Null);
}

#[test]
fn REQ008_AC3_l_import_copie_la_memoire_sans_toucher_au_code_ni_a_l_ancienne() {
    let projet = projet_de("recettes");
    avec_du_code(&projet);
    let sortie_git = |args: &[&str]| {
        let sortie = Command::new("git")
            .args(args)
            .current_dir(&projet.dossier)
            .output()
            .expect("git");
        assert!(sortie.status.success(), "git {args:?}");
        String::from_utf8(sortie.stdout).expect("UTF-8")
    };
    let historique = sortie_git(&["log", "--format=%H %s", "--all"]);
    let code = || {
        let mut tout = fichiers(&projet.dossier);
        tout.retain(|nom, _| !nom.starts_with(".git/") && !nom.starts_with(".kabiri/"));
        tout
    };
    let avant = (code(), fichiers(&ancien(&projet, "")));
    let _kabiri = projet.lancer(&[]);

    let (statut, corps) = page(&projet, IMPORTER);
    assert_eq!(statut, 200, "{corps}");
    assert_eq!(corps["projet"]["produit"], true);
    assert_eq!(corps["projet"]["import"], Value::Null);
    assert_eq!(corps["kanban"]["tickets"][1]["titre"], "Noter");
    assert_eq!(proposition(&projet), Value::Null);

    assert_eq!(sortie_git(&["status", "--porcelain"]), "");
    assert_eq!(sortie_git(&["log", "--format=%H %s", "--all"]), historique);
    assert_eq!((code(), fichiers(&ancien(&projet, ""))), avant);

    // La copie, avec les chemins des seuls fichiers texte récrits.
    assert_eq!(
        lu(&projet, "factory/plan.md"),
        "Produit: recettes\n\nVoir .kabiri/factory/spec.md\n"
    );
    assert_eq!(
        lu(&projet, "factory/design.md"),
        "`.kabiri/factory/maquettes/V-001.png`\n"
    );
    assert!(lu(&projet, "reviews/2026-01-01-revue.md").contains("(.kabiri/factory/maquettes/"));
    assert_eq!(lu(&projet, "factory/maquettes/V-001.png"), IMAGE);
    assert_eq!(lu(&projet, "specs/produit.md"), "# Produit\n");
    assert_eq!(
        kanban(&projet)["tickets"][0]["texte"],
        "Voir .kabiri/factory/spec.md"
    );

    // Ni verrous, ni questions en attente, ni réponses.
    for nom in [
        "factory/suivis/.lock",
        "factory/.tests.lock",
        "factory/.tests.lock.d",
        "factory/suivis/.reponse-q0.json",
        "import.tmp",
    ] {
        assert!(!projet.memoire(nom).exists(), "{nom}");
    }
    assert!(kanban(&projet)["questions"].is_null());
    assert!(!lu(&projet, "factory/suivis/kanban.js").contains("q1"));
}

#[test]
fn REQ008_AC4_pas_maintenant_ne_copie_rien_et_l_import_revient_au_lancement_suivant() {
    let projet = projet_de("recettes");
    let mut kabiri = projet.lancer(&[]);
    let (statut, corps) = page(&projet, r#"{"action":"plus-tard"}"#);
    assert_eq!(statut, 200, "{corps}");
    assert_eq!(corps["projet"]["import"]["remis"], true);
    assert_eq!(proposition(&projet)["remis"], true);
    rien_de_copie(&projet);
    assert_eq!(kabiri.arreter_par("TERM"), Some(0));

    let _kabiri = projet.lancer(&[]);
    assert_eq!(proposition(&projet), proposee());
    rien_de_copie(&projet);
}

#[test]
fn REQ008_AC5_avec_un_produit_dans_kabiri_aucun_import_n_est_propose() {
    let projet = projet_de("recettes");
    ecrire(projet.memoire("factory/plan.md"), "Produit: recettes\n");
    let _kabiri = projet.lancer(&[]);
    assert_eq!(proposition(&projet), Value::Null);
    let (statut, corps) = page(&projet, IMPORTER);
    assert_eq!(statut, 400);
    assert_eq!(corps["erreur"], "aucun projet à importer");
    assert_eq!(lu(&projet, "factory/plan.md"), "Produit: recettes\n");
    assert!(!projet.memoire("reviews").exists());
}

#[test]
fn REQ008_AC6_une_copie_qui_echoue_ne_garde_rien() {
    let projet = projet_de("recettes");
    let illisible = ancien(&projet, "specs/produit.md");
    fs::set_permissions(&illisible, fs::Permissions::from_mode(0o000)).expect("droits");
    let _kabiri = projet.lancer(&[]);

    let (statut, corps) = page(&projet, IMPORTER);
    assert_eq!(statut, 500, "{corps}");
    let cause = corps["erreur"].as_str().expect("cause");
    assert!(cause.contains("specs/produit.md"), "{cause}");
    rien_de_copie(&projet);
    assert_eq!(proposition(&projet), proposee());
}

/// Le nom de la seule mise de côté de ce rang dans `.kabiri/`.
fn mise_de_cote(projet: &Projet, proposee: &Value) -> String {
    let vers = proposee["de_cote"]["vers"].as_str().expect("vers");
    assert!(vers.starts_with(".kabiri/avant-import-2"), "{vers}");
    assert!(!projet.dossier.join(vers).exists(), "{vers}");
    vers.to_string()
}

#[test]
fn REQ008_AC6_apres_une_copie_coupee_l_import_est_propose_de_nouveau_et_complet() {
    let projet = projet_de("recettes");
    // Ce que laisse un Kabiri tué en pleine installation : un reste de copie, et un dossier déjà
    // en place, sans `factory/`, placé en dernier.
    ecrire(projet.memoire("import.tmp/factory/plan.md"), "Produit: rec");
    ecrire(projet.memoire("reviews/2026-01-01-revue.md"), "# Revue\n");
    let _kabiri = projet.lancer(&[]);
    let proposee = proposition(&projet);
    assert_eq!(proposee["de_cote"]["dossiers"], json!(["reviews"]));
    let cote = mise_de_cote(&projet, &proposee);

    let (statut, corps) = page(&projet, IMPORTER);
    assert_eq!(statut, 200, "{corps}");
    assert!(!projet.memoire("import.tmp").exists());
    assert!(lu(&projet, "reviews/2026-01-01-revue.md").contains("![x]"));
    assert_eq!(kanban(&projet)["tickets"].as_array().map(Vec::len), Some(2));
    assert!(projet.dossier.join(cote).join("reviews").is_dir());
}

#[test]
fn REQ008_AC2_ce_que_kabiri_contient_deja_est_mis_de_cote_sans_rien_ecraser() {
    let projet = projet_de("recettes");
    let deja = [
        "factory/spec.md",
        "factory/suivis/kanban.json",
        "reviews/atelier.md",
        "specs/atelier.md",
    ];
    for nom in deja {
        ecrire(projet.memoire(nom), nom);
    }
    let _kabiri = projet.lancer(&[]);
    let premiere = proposition(&projet)["de_cote"]["vers"].clone();
    // Une mise de côté précédente du même jour.
    let precedente = projet
        .dossier
        .join(premiere.as_str().expect("vers"))
        .join("garde");
    ecrire(precedente.clone(), "garde");
    let proposee = proposition(&projet);
    assert_eq!(
        proposee["de_cote"]["dossiers"],
        json!(["reviews", "specs", "factory"])
    );
    let cote = mise_de_cote(&projet, &proposee);
    assert_eq!(cote, format!("{}-2", premiere.as_str().expect("vers")));

    let (statut, corps) = page(&projet, IMPORTER);
    assert_eq!(statut, 200, "{corps}");
    for nom in deja {
        let range = projet.dossier.join(&cote).join(nom);
        assert_eq!(fs::read_to_string(range).expect(nom), nom);
    }
    assert_eq!(fs::read_to_string(precedente).expect("garde"), "garde");
    assert!(lu(&projet, "factory/spec.md").starts_with("### REQ-001"));
}

#[test]
fn REQ008_AC3_les_liens_sont_copies_par_leur_contenu_et_l_ancienne_memoire_reste_intacte() {
    let projet = projet_de("recettes");
    let ailleurs = projet.dossier.join("../ailleurs");
    fs::rename(ancien(&projet, "factory"), &ailleurs).expect("déplacement");
    symlink("../ailleurs", ancien(&projet, "factory")).expect("lien");
    symlink("../specs/produit.md", ancien(&projet, "reviews/lien.md")).expect("lien");
    // Des liens qui reviennent sur eux-mêmes, au-dessus d'eux, ou ne mènent à rien.
    symlink(".", ailleurs.join("boucle")).expect("lien");
    symlink("..", ailleurs.join("parent")).expect("lien");
    symlink("soi", ailleurs.join("soi")).expect("lien");
    symlink("absent", ailleurs.join("vide")).expect("lien");
    let origine = || fs::read_to_string(ailleurs.join("suivis/kanban.json")).expect("origine");
    let avant = origine();
    let _kabiri = projet.lancer(&[]);

    let (statut, corps) = page(&projet, IMPORTER);
    assert_eq!(statut, 200, "{corps}");
    let (statut, corps) = page(&projet, r#"{"action":"creer","texte":"Trier"}"#);
    assert_eq!(statut, 200, "{corps}");
    assert_eq!(origine(), avant);
    for nom in ["factory", "factory/suivis/kanban.json", "reviews/lien.md"] {
        assert!(!projet.memoire(nom).is_symlink(), "{nom}");
    }
    assert_eq!(lu(&projet, "reviews/lien.md"), "# Produit\n");
    for nom in ["boucle", "parent", "soi", "vide"] {
        assert!(!projet.memoire("factory").join(nom).exists(), "{nom}");
    }
}

#[test]
fn REQ008_AC9_les_tickets_prets_et_en_cours_arrivent_a_trier_et_aucun_ne_demarre() {
    let projet = projet_de("recettes");
    fs::create_dir_all(projet.memoire("sessions")).expect("sessions");
    let ticket_de = |id: u64, statut: &str| {
        let parti = statut != "à-trier";
        json!({"id": id, "type": "demande", "titre": "Trier", "titre_auto": false,
            "texte": "Trier", "statut": statut, "version": null, "local": false,
            "cree": "2026-01-01T00:00:00Z",
            "pret": parti.then_some("2026-01-01T00:00:00Z"),
            "pris": parti.then_some("2026-01-02T00:00:00Z"),
            "fini": (statut == "fait").then_some("2026-01-03T00:00:00Z"),
            "commande": parti.then_some("2026-01-02T00:00:00Z"),
            "session": null, "cause": null, "bloque": null})
    };
    let analyse = |id: u64, etat: &str| {
        let mut ticket = ticket_de(id, "analyse");
        ticket["analyse"] = json!({"etat": etat, "cause": null, "cout": 0.5});
        ticket
    };
    let anciens = [
        ticket_de(2, "prêt"),
        ticket_de(1, "à-trier"),
        ticket_de(3, "en-cours"),
        ticket_de(4, "fait"),
        ticket_de(5, "prêt"),
        analyse(6, "terminée"),
        analyse(7, "interrompue"),
    ];
    let contenu =
        json!({"$schema": "kanban.schema.json", "format": 1, "suivant": 8, "tickets": anciens});
    ecrire(
        ancien(&projet, "factory/suivis/kanban.json"),
        &contenu.to_string(),
    );
    let avant = fichiers(&ancien(&projet, ""));
    let _kabiri = lancer(&projet, "0");

    let (statut, corps) = page(&projet, IMPORTER);
    assert_eq!(statut, 200, "{corps}");
    aucune_session(&projet, 1);

    let importes = kanban(&projet)["tickets"].clone();
    let ordre: Vec<_> = importes
        .as_array()
        .expect("tickets")
        .iter()
        .map(|t| (t["id"].as_u64(), t["statut"].as_str()))
        .collect();
    assert_eq!(
        ordre,
        [
            (Some(2), Some("à-trier")),
            (Some(1), Some("à-trier")),
            (Some(3), Some("à-trier")),
            (Some(4), Some("fait")),
            (Some(5), Some("à-trier")),
            (Some(6), Some("à-trier")),
            (Some(7), Some("à-trier")),
        ]
    );
    // Seule une analyse terminée reste.
    assert_eq!(importes[5]["analyse"], anciens[5]["analyse"]);
    assert_eq!(importes[6].get("analyse"), None);
    // Les autres tickets ne changent pas.
    assert_eq!(importes[1], anciens[1]);
    assert_eq!(importes[3], anciens[3]);
    assert!(!lu(&projet, "factory/suivis/kanban.js").contains("\"prêt\""));
    assert_eq!(fichiers(&ancien(&projet, "")), avant);
}

/// L'import est refusé en nommant ce lien, rien n'est copié et il reste proposé.
fn refuse_le_lien(projet: &Projet, nom: &str) {
    let (statut, corps) = page(projet, IMPORTER);
    assert_eq!(statut, 400, "{nom} {corps}");
    assert_eq!(
        corps["erreur"],
        format!(
            "le lien {nom} mène hors du dossier qui contient project/ et ton code. Remplace-le \
             par le vrai fichier ou dossier, puis réessaie"
        )
    );
    rien_de_copie(projet);
    assert_eq!(proposition(projet), proposee(), "{nom}");
}

#[test]
fn REQ008_AC11_un_lien_qui_sort_du_dossier_parent_du_code_fait_refuser_l_import() {
    let dehors = Projet::nouveau();
    let prive = dehors.dossier.join("prive");
    ecrire(prive.join("secret.md"), "secret");
    // Un fichier, un dossier, puis un des trois dossiers de la mémoire.
    for (lien, cible) in [
        ("factory/maquettes/logo.png", prive.join("secret.md")),
        ("reviews/prive", prive.clone()),
        ("specs", prive.clone()),
    ] {
        let projet = projet_de("recettes");
        let place = ancien(&projet, lien);
        if place.is_dir() {
            fs::remove_dir_all(&place).expect("retrait");
        }
        symlink(cible, place).expect("lien");
        let _kabiri = projet.lancer(&[]);
        refuse_le_lien(&projet, &format!("../project/{lien}"));
    }

    // `project/` lui-même.
    let projet = projet_de("recettes");
    let ailleurs = dehors.dossier.join("project");
    fs::rename(ancien(&projet, ""), &ailleurs).expect("déplacement");
    symlink(&ailleurs, projet.dossier.join("../project")).expect("lien");
    let _kabiri = projet.lancer(&[]);
    refuse_le_lien(&projet, "../project");
}

#[test]
fn REQ008_AC12_un_lien_qui_reste_dans_le_dossier_parent_du_code_est_copie_par_son_contenu() {
    let projet = projet_de("recettes");
    ecrire(projet.dossier.join("../partage/note.md"), "partagé");
    ecrire(projet.dossier.join("LISEZ.md"), "du code");
    for (lien, cible) in [
        ("reviews/note.md", "../../partage/note.md"),
        ("reviews/partage", "../../partage"),
        ("reviews/code.md", "../../recettes/LISEZ.md"),
    ] {
        symlink(cible, ancien(&projet, lien)).expect("lien");
    }
    let _kabiri = projet.lancer(&[]);

    let (statut, corps) = page(&projet, IMPORTER);
    assert_eq!(statut, 200, "{corps}");
    for (nom, contenu) in [
        ("reviews/note.md", "partagé"),
        ("reviews/partage/note.md", "partagé"),
        ("reviews/code.md", "du code"),
    ] {
        assert_eq!(lu(&projet, nom), contenu, "{nom}");
    }
    for nom in ["reviews/note.md", "reviews/partage", "reviews/code.md"] {
        assert!(!projet.memoire(nom).is_symlink(), "{nom}");
    }
}

#[test]
fn REQ008_AC6_un_kanban_illisible_arrete_l_import_avant_de_rien_garder() {
    let projet = projet_de("recettes");
    ecrire(ancien(&projet, "factory/suivis/kanban.json"), "{");
    let _kabiri = projet.lancer(&[]);

    let (statut, corps) = page(&projet, IMPORTER);
    assert_eq!(statut, 400, "{corps}");
    assert_eq!(
        corps["erreur"],
        "../project/factory/suivis/kanban.json est illisible : corrige-le"
    );
    rien_de_copie(&projet);
    assert_eq!(proposition(&projet)["tickets"], 0);
}

#[test]
fn REQ008_AC1_aucun_ticket_deja_present_n_est_traite_tant_que_l_import_est_propose() {
    for statut in ["prêt", "en-cours"] {
        let projet = projet_de("recettes");
        fs::create_dir_all(projet.memoire("sessions")).expect("sessions");
        let tickets = json!({
            "$schema": "kanban.schema.json", "format": 1, "suivant": 2,
            "tickets": [{"id": 1, "type": "demande", "titre": "Trier", "texte": "Trier",
                "statut": statut, "version": null, "local": false,
                "cree": "2026-01-01T00:00:00Z", "pret": "2026-01-01T00:00:00Z"}],
        });
        ecrire(projet.memoire(commun::FICHIER_KANBAN), &tickets.to_string());
        let _kabiri = lancer(&projet, "0");
        aucune_session(&projet, 1);
        assert_eq!(ticket(&projet, 1)["statut"], statut);
    }
}
