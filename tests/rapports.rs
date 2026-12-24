//! Les rapports de revue et d'audit, et les tickets nés de leurs constats.
#![allow(non_snake_case)]

mod commun;

use std::fs;

use commun::{Projet, kanban, page, refusee, reussie, texte, ticket};
use serde_json::{Value, json};

fn projet() -> Projet {
    let projet = Projet::nouveau();
    fs::create_dir_all(projet.memoire("reviews")).expect("mémoire");
    projet
}

/// Un rapport de revue, avec ses constats critiques puis majeurs, et un mineur.
fn revue(projet: &Projet, fichier: &str, verdict: &str, critiques: &[&str], majeurs: &[&str]) {
    let table = |ids: &[&str]| {
        let lignes: String = ids
            .iter()
            .map(|id| {
                format!(
                    "| {id} | Sécurité | **Défaut {id}.** Avec `a \\| b` et <b>$HOME</b>. | \
                     `x.js:1` | Corriger {id}. | S |\n"
                )
            })
            .collect();
        format!(
            "| ID | Aspect | Constat | Preuve | Évolution recommandée | Effort (S/M/L) |\n\
             |---|---|---|---|---|---|\n{lignes}"
        )
    };
    let md = format!(
        "# Revue — Essai (v0.1.0)\nDate: 2026-01-02 · Produit: demo · Commit: abc · \
         Périmètre: dépôt entier\nVerdict: {verdict}\n\n## Synthèse\nBref.\n\n\
         | Aspect | Critique |\n|---|---|\n\n## Constats\n### Critique\n{}### Majeure\n{}\
         ### Mineure\n{}### Info\nAucun constat.\n\n## Points solides\nTout.\n",
        table(critiques),
        table(majeurs),
        table(&["M-01"])
    );
    fs::write(projet.memoire(&format!("reviews/{fichier}")), md).expect("rapport");
}

/// Les tickets d'une colonne, dans l'ordre : leur numéro, et leur constat ou leur genre.
fn colonne(projet: &Projet, statut: &str) -> Vec<String> {
    let kanban = kanban(projet);
    let tickets = kanban["tickets"].as_array().expect("tickets");
    tickets
        .iter()
        .filter(|t| t["statut"] == statut)
        .map(|t| {
            let quoi = t["constat"]["id"].as_str().or(t["type"].as_str());
            format!("{} {}", t["id"], quoi.expect("genre"))
        })
        .collect()
}

fn rapport(projet: &Projet, chemin: &str) -> String {
    reussie(projet.kanban(&["rapport", chemin], ""))
}

#[test]
fn REQ012_AC5_un_rapport_a_corriger_met_ses_tickets_en_tete_et_ramene_les_livraisons() {
    let projet = projet();
    reussie(projet.kanban(&["soumettre", "revue"], ""));
    reussie(projet.kanban(&["soumettre", "livraison", "patch"], ""));
    reussie(projet.kanban(&["ajouter", "idée"], ""));
    reussie(projet.kanban(&["soumettre", "livraison", "minor"], ""));
    revue(
        &projet,
        "r.md",
        "à corriger avant livraison",
        &["R-01", "R-02"],
        &["R-03"],
    );

    let sortie = reussie(projet.kanban_avec(
        &[("KANBAN_TICKET", "1")],
        &["rapport", ".kabiri/reviews/r.md"],
        "",
    ));
    assert_eq!(
        sortie,
        "RAPPORT: r.md · à corriger avant livraison\n\
         À CORRIGER: #5, #6 dans « À trier »\n\
         LIVRAISON REPORTÉE: #2 remise dans « À trier », après #5, #6\n\
         LIVRAISON REPORTÉE: #4 remise dans « À trier », après #5, #6\n"
    );
    assert_eq!(
        colonne(&projet, "à-trier"),
        [
            "5 R-01",
            "6 R-02",
            "2 livraison",
            "4 livraison",
            "3 demande"
        ]
    );
    assert_eq!(colonne(&projet, "prêt"), ["1 revue"]);
    assert_eq!(ticket(&projet, 1)["rapport"], "r.md");

    let constat = ticket(&projet, 5);
    assert_eq!(
        constat["constat"],
        json!({"rapport": "r.md", "id": "R-01", "severite": "critique", "bloquant": true})
    );
    assert_eq!(constat["titre"], "Défaut R-01");
    assert_eq!(
        constat["texte"],
        "Corriger : **Défaut R-01.** Avec `a | b` et <b>$HOME</b>.\n\n\
         Solution proposée : Corriger R-01.\n\nPreuve : `x.js:1`\n\n\
         (Constat R-01 de .kabiri/reviews/r.md)"
    );
    for id in [2, 4] {
        let livraison = ticket(&projet, id);
        assert_eq!(
            livraison["cause"],
            "Revue : à corriger avant livraison, #5, #6 d'abord"
        );
        assert!(livraison["bloque"].is_string(), "{livraison}");
        assert_eq!(livraison["pret"], Value::Null);
    }

    let avant = texte(&projet);
    let sortie = rapport(&projet, "r.md");
    assert!(sortie.contains("À CORRIGER: #5, #6"), "{sortie}");
    assert!(!sortie.contains("LIVRAISON"), "{sortie}");
    assert_eq!(texte(&projet), avant, "même rapport : aucun doublon");
}

#[test]
fn REQ012_AC5_avec_reserves_rien_ne_bouge_et_sans_critique_les_majeurs() {
    let projet = projet();
    reussie(projet.kanban(&["soumettre", "livraison"], ""));
    revue(&projet, "a.md", "livrable avec réserves", &["R-01"], &[]);
    assert_eq!(
        rapport(&projet, "a.md"),
        "RAPPORT: a.md · livrable avec réserves\n"
    );
    assert_eq!(colonne(&projet, "prêt"), ["1 livraison"]);
    assert_eq!(colonne(&projet, "à-trier"), [""; 0]);

    revue(
        &projet,
        "b.md",
        "à corriger avant livraison",
        &[],
        &["R-02"],
    );
    let sortie = rapport(&projet, "b.md");
    assert!(sortie.contains("LIVRAISON REPORTÉE: #1 "), "{sortie}");
    assert_eq!(colonne(&projet, "à-trier"), ["2 R-02", "1 livraison"]);
    assert_eq!(ticket(&projet, 2)["constat"]["severite"], "majeure");
}

#[test]
fn REQ012_AC5_les_rapports_sont_rendus_et_une_autre_forme_refusee() {
    let projet = projet();
    reussie(projet.kanban(&["soumettre", "livraison"], ""));
    fs::write(
        projet.memoire("reviews/notes.md"),
        "# Notes\nTexte libre.\n",
    )
    .expect("notes");
    assert_eq!(
        refusee(projet.kanban(&["rapport", "notes.md"], "")),
        "ERREUR: .kabiri/reviews/notes.md n'a pas la forme attendue : verdict ou constats absents\n"
    );
    for absent in ["absent.md", "../factory/plan.md"] {
        assert_eq!(
            refusee(projet.kanban(&["rapport", absent], "")),
            format!("ERREUR: rapport introuvable : .kabiri/reviews/{absent}\n")
        );
    }
    assert_eq!(colonne(&projet, "prêt"), ["1 livraison"]);

    let audit = "# Revue de sécurité — Essai (v0.2.0)\n\
        Date: 2026-02-01 · Commit: def · Périmètre du code: dépôt entier\n\
        Verdict: à corriger avant livraison — revue incomplète\n\n\
        ## 1. Synthèse\nUne faille.\n\n## 2. Éléments analysés\nlodash.\n\n\
        ## 3. Problèmes identifiés\n### Critique\n\
        | ID | Élément | Problème | Références | Preuve | Risque |\n|---|---|---|---|---|---|\n\
        | S-01 | Recherche | Injection SQL. Grave. | CVE-1 | `a.rs:1` | fuite |\n\
        ## 4. Solutions proposées\n\
        | ID | Sévérité | Solution | Effort (S/M/L) |\n|---|---|---|---|\n\
        | S-01 | critique | Paramétrer. | — |\n";
    fs::write(projet.memoire("reviews/audit.md"), audit).expect("audit");
    let sortie = rapport(&projet, "audit.md");
    assert!(
        sortie.starts_with("RAPPORT: audit.md · à corriger avant livraison\n"),
        "{sortie}"
    );
    assert_eq!(
        ticket(&projet, 1)["cause"],
        "Audit de sécurité : à corriger avant livraison, #2 d'abord"
    );

    let lire = |nom: &str| {
        fs::read_to_string(projet.memoire(&format!("factory/suivis/{nom}"))).expect("revues")
    };
    let json_ecrit = lire("revues.json");
    assert_eq!(
        lire("revues.js"),
        format!("revuesRecues({});\n", json_ecrit.trim_end())
    );
    let revues: Value = serde_json::from_str(&json_ecrit).expect("revues.json lisible");
    assert_eq!(
        revues,
        json!([
            {"fichier": "audit.md", "type": "audit", "titre": "Essai", "version": "v0.2.0",
             "date": "2026-02-01", "commit": "def", "perimetre": "dépôt entier",
             "verdict": "à corriger avant livraison", "incomplet": true, "synthese": "Une faille.",
             "constats": [{"id": "S-01", "severite": "critique", "sujet": "Recherche",
                "constat": "Injection SQL. Grave.", "risque": "fuite", "references": "CVE-1",
                "preuve": "`a.rs:1`", "solution": "Paramétrer.", "effort": "",
                "demande": {"titre": "Injection SQL", "texte":
                    "Corriger : Recherche. Injection SQL. Grave.\n\nSolution proposée : Paramétrer.\
                     \n\nPreuve : `a.rs:1`\n\n(Constat S-01 de .kabiri/reviews/audit.md)"}}],
             "details": [{"titre": "Éléments analysés", "texte": "lodash."}]},
            {"fichier": "notes.md", "type": "autre", "titre": "Notes", "date": "",
             "texte": "Texte libre."},
        ])
    );
}

#[test]
fn REQ012_AC5_la_page_cree_les_tickets_des_constats() {
    let projet = projet();
    let _kabiri = projet.lancer(&[]);
    reussie(projet.kanban(&["ajouter", "idée"], ""));
    revue(
        &projet,
        "r.md",
        "à corriger avant livraison",
        &["R-01"],
        &["R-02"],
    );
    let erreur = |corps: &str| {
        let (statut, reponse) = page(&projet, corps);
        assert_eq!(statut, 400, "{corps} {reponse}");
        reponse["erreur"].as_str().expect("erreur").to_string()
    };

    let tous = r#"{"action":"constats","rapport":"r.md"}"#;
    let (statut, reponse) = page(&projet, tous);
    assert_eq!((statut, &reponse["ticket"]), (200, &json!(3)));
    assert_eq!(
        colonne(&projet, "à-trier"),
        ["1 demande", "2 R-01", "3 R-02"]
    );
    assert_eq!(ticket(&projet, 2)["constat"]["bloquant"], false);
    assert_eq!(erreur(tous), "ces constats ont déjà leur ticket");
    assert_eq!(
        erreur(r#"{"action":"constats","rapport":"absent.md"}"#),
        "rapport introuvable"
    );

    let mineur = r#"{"action":"creer","texte":"x","bloquant":true,"constat":{"rapport":"r.md","id":"M-01"}}"#;
    assert_eq!(page(&projet, mineur).0, 200);
    assert_eq!(
        ticket(&projet, 4)["constat"],
        json!({"rapport": "r.md", "id": "M-01", "severite": "mineure", "bloquant": false})
    );
    assert_eq!(erreur(mineur), "ce constat a déjà le ticket #4");
    assert_eq!(
        erreur(
            r#"{"action":"creer","texte":"x","constat":{"rapport":"../factory/plan.md","id":"R-01"}}"#
        ),
        "constat introuvable dans les rapports"
    );

    // Une livraison remise avant ses corrections annonce les seuls constats bloquants.
    revue(
        &projet,
        "s.md",
        "à corriger avant livraison",
        &["R-01"],
        &[],
    );
    rapport(&projet, "s.md");
    reussie(projet.kanban(&["soumettre", "livraison"], ""));
    assert_eq!(
        reussie(projet.kanban(&["prochain"], "")),
        "TICKET: #6 · livraison · prêt\n\
         ARGUMENTS: aucun\n\
         À CONFIRMER: #5 corrige un constat à régler avant de livrer (R-01) et ne partira pas : \
         Défaut R-01\n\
         RESTE: 0 dans « Prêt »\n"
    );
}
