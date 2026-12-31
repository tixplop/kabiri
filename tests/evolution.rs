//! L'évolution préparée par l'atelier d'un produit livré, et le ticket créé depuis sa spec.
#![allow(non_snake_case)]

mod commun;

use std::fs;

use serde_json::{Value, json};

use commun::{
    ARRETEE, Kabiri, PLAN_A_FAIRE, PLAN_FAIT, Projet, RELANCEE, REUSSIE, SANS_MARGE, agir, atelier,
    attendre_analyse, attendre_que, attente, aucune_session, blocages, bloquer_deux_fois,
    bloquer_le_travail_fini, couper_a_la_limite, demande, ecrire, evolution_inachevee, git, lancer,
    lancer_et, lancer_surveille, livrer, page, projet, refus, reussie, rien_apres_le_retour,
    session, suivi, suivi_sh, ticket,
};

const EVOLUTION: &str = ".kabiri/specs/evolution-tri.md";

fn creer_le_ticket(projet: &Projet) -> (u16, Value) {
    page(projet, r#"{"action":"creer-le-ticket"}"#)
}

fn tickets(projet: &Projet) -> Vec<Value> {
    let kanban = commun::kanban(projet);
    kanban["tickets"].as_array().expect("tickets").clone()
}

/// Un produit livré, avec les specs de ses ateliers passés.
fn produit_livre() -> Projet {
    let projet = projet();
    git(&projet, &["init", "--quiet"]);
    livrer(&projet);
    for (nom, titre) in [("produit", "Recettes"), ("evolution-export", "Exporter")] {
        let texte = format!("# {titre}\nAtelier: terminé\n");
        ecrire(&projet, &format!(".kabiri/specs/{nom}.md"), &texte);
    }
    projet
}

fn spec(projet: &Projet, statut: &str) {
    let texte = format!("# Trier les recettes\nAtelier: {statut}\nSlug: tri\n");
    ecrire(projet, EVOLUTION, &texte);
}

/// L'atelier mené jusqu'à la validation de sa spec d'évolution, session 1.
fn evolution_validee(projet: &Projet) {
    agir(
        projet,
        json!({"action": "commencer-atelier", "idee": "trier les recettes"}),
    );
    let appel = session(projet, 1);
    spec(projet, "terminé");
    appel.finir(REUSSIE);
    attendre_que("évolution validée", || atelier(projet)["validee"] == true);
}

#[test]
fn REQ018_AC1_l_evolution_a_sa_propre_spec_et_les_autres_ne_changent_pas() {
    let projet = produit_livre();
    let anciennes = || {
        ["produit", "evolution-export"].map(|nom| {
            fs::read_to_string(projet.memoire(&format!("specs/{nom}.md"))).expect("spec")
        })
    };
    let avant = anciennes();
    let _kabiri = lancer(&projet, "0");
    agir(
        &projet,
        json!({"action": "commencer-atelier", "idee": "trier les recettes"}),
    );
    let appel = session(&projet, 1);
    assert_eq!(appel.lire("entree"), "/factory:ideate trier les recettes");

    spec(&projet, "en cours · Phase: 3");
    assert_eq!(atelier(&projet)["phase"], 3);
    spec(&projet, "terminé");
    appel.finir(REUSSIE);
    attendre_que("évolution validée", || {
        atelier(&projet)["validee"] == true
    });
    assert_eq!(atelier(&projet)["spec"]["fichier"], "evolution-tri.md");
    assert_eq!(anciennes(), avant);

    // La reprendre ne rouvre qu'elle.
    agir(&projet, json!({"action": "reprendre-atelier"}));
    session(&projet, 2);
    let reprise = fs::read_to_string(projet.dossier.join(EVOLUTION)).expect("spec");
    assert!(
        reprise.contains("Atelier: en cours · Phase: 7"),
        "{reprise}"
    );
    assert_eq!(anciennes(), avant);
}

#[test]
fn REQ018_AC2_creer_le_ticket_ajoute_a_la_fin_de_pret_une_demande_qui_cite_la_spec() {
    let projet = produit_livre();
    let mut kabiri: Kabiri = lancer(&projet, "3600");
    refus(creer_le_ticket(&projet), "aucune évolution validée");
    evolution_validee(&projet);
    demande(&projet, "export");

    let (statut, corps) = creer_le_ticket(&projet);
    assert_eq!(statut, 200, "{corps}");
    assert_eq!(corps["ticket"], 2);
    let texte = "Réalise l'évolution décrite dans la spec `.kabiri/specs/evolution-tri.md`.";
    let cree = ticket(&projet, 2);
    assert_eq!(
        (
            &cree["type"],
            &cree["statut"],
            &cree["texte"],
            &cree["titre"]
        ),
        (
            &json!("demande"),
            &json!("prêt"),
            &json!(texte),
            &json!("Trier les recettes")
        )
    );
    assert_eq!(corps["kanban"]["tickets"][1]["spec"], "evolution-tri.md");
    let ordre: Vec<Value> = tickets(&projet).iter().map(|t| t["id"].clone()).collect();
    assert_eq!(ordre, [1, 2]);

    // Un seul ticket par spec, même au second clic ou après un redémarrage.
    let deja = "cette spec a déjà le ticket #2";
    refus(creer_le_ticket(&projet), deja);
    kabiri.arreter_par("INT");
    let _kabiri = lancer(&projet, "0");
    refus(creer_le_ticket(&projet), deja);
    assert_eq!(tickets(&projet).len(), 2);

    // Traité comme les autres, à son tour.
    let export = session(&projet, 2);
    assert_eq!(export.lire("entree"), "/factory:improve export");
    // À côté de « #1 », « #2 » part à l'analyse, sans attendre.
    attendre_analyse(&projet, 2, "terminée");
    // Pendant un ticket, chaque bouton de la carte et du formulaire a sa raison.
    let vue = atelier(&projet);
    assert_eq!(
        (&vue["raison"], &vue["raison_commencer"]),
        (
            &json!(
                "L'atelier pourra reprendre quand « Analyse » et « Développement » seront vides. Il y reste #1, #2."
            ),
            &json!(
                "L'atelier pourra commencer quand « Analyse » et « Développement » seront vides. Il y reste #1, #2."
            )
        )
    );
    reussie(projet.kanban(&["fait", "1"], ""));
    export.finir(REUSSIE);
    let evolution = session(&projet, 3);
    assert_eq!(
        evolution.lire("entree"),
        format!("/factory:improve {texte}")
    );
}

#[test]
fn REQ018_AC2_un_titre_de_spec_trop_long_n_empeche_pas_le_ticket() {
    let projet = produit_livre();
    let _kabiri = lancer(&projet, "3600");
    evolution_validee(&projet);
    let texte = format!("# {}\nAtelier: terminé\n", "t".repeat(81));
    ecrire(&projet, EVOLUTION, &texte);

    let (statut, corps) = creer_le_ticket(&projet);
    assert_eq!(statut, 200, "{corps}");
    // Sans titre à la création : il sera trouvé comme pour toute demande.
    let cree = &corps["kanban"]["tickets"][0];
    assert_eq!(
        (&cree["statut"], &cree["titre"]),
        (&json!("prêt"), &Value::Null)
    );
}

#[test]
fn REQ014_AC29_l_evolution_coupee_par_la_limite_donne_son_heure_et_ne_reprend_pas() {
    let projet = projet();
    evolution_inachevee(&projet);
    let _kabiri = lancer_et(&projet, "0", SANS_MARGE);
    let inachevee = json!({"genre": "evolution", "demande": "Trier par durée"});
    let terminer = || assert_eq!(page(&projet, r#"{"action":"terminer"}"#).0, 200);
    terminer();
    let (limite, retour) = couper_a_la_limite(&projet, &session(&projet, 1));
    let mut coupee = inachevee.clone();
    coupee["limite"] = limite;
    attendre_que("limite", || attente(&projet) == coupee);

    demande(&projet, "export");
    rien_apres_le_retour(&projet, retour, 2);
    assert_eq!(attente(&projet), coupee);
    assert_eq!(ticket(&projet, 1)["statut"], "prêt");

    // Le « Terminer » suivant l'oublie : sa coupure ordinaire n'en montre aucune.
    terminer();
    session(&projet, 2).finir(r#"{"is_error": true, "result": "erreur"}"#);
    attendre_que("sans limite", || attente(&projet) == inachevee);

    // Un ticket qui démarre aussi : elle ne se montre pas sur une autre évolution.
    terminer();
    couper_a_la_limite(&projet, &session(&projet, 3));
    attendre_que("limite", || attente(&projet)["limite"].is_object());
    // Le plan fini à la main, le ticket part.
    ecrire(&projet, ".kabiri/factory/plan.md", PLAN_FAIT);
    let export = session(&projet, 4);
    assert_eq!(export.lire("entree"), "/factory:improve export");
    reussie(projet.kanban(&["fait", "1"], ""));
    export.finir(REUSSIE);
    attendre_que("ticket fait", || ticket(&projet, 1)["statut"] == "fait");
    ecrire(&projet, ".kabiri/factory/plan.md", PLAN_A_FAIRE);
    let autre = json!({"genre": "evolution", "demande": "export"});
    attendre_que("autre évolution", || attente(&projet) == autre);
}

/// « Terminer » sur une évolution inachevée.
fn terminer(projet: &Projet) {
    agir(projet, json!({"action": "terminer"}));
}

#[test]
fn REQ104_AC1_AC13_une_evolution_a_finir_bloquee_est_relancee_une_fois_puis_inachevee() {
    let projet = projet();
    evolution_inachevee(&projet);
    let _kabiri = lancer_surveille(&projet);
    terminer(&projet);
    session(&projet, 1);
    suivi_sh(&projet, &["début", "improve", "Trier par durée"], None);
    bloquer_deux_fois(&projet, 1);
    attendre_que("suivi fermé", || suivi(&projet)["statut"] == "échec");
    // L'avis ne change pas : la cause est dans les messages du suivi.
    let inachevee = json!({"genre": "evolution", "demande": "Trier par durée"});
    attendre_que("évolution inachevée", || attente(&projet) == inachevee);
    assert_eq!(blocages(&projet), [RELANCEE, ARRETEE]);
    aucune_session(&projet, 3);
}

#[test]
fn REQ104_AC1_AC15_une_evolution_deja_terminee_au_blocage_n_est_pas_relancee() {
    let projet = projet();
    evolution_inachevee(&projet);
    let _kabiri = lancer_surveille(&projet);
    terminer(&projet);
    let appel = session(&projet, 1);
    ecrire(&projet, ".kabiri/factory/plan.md", PLAN_FAIT);
    bloquer_le_travail_fini(&projet, &appel);
    attendre_que("évolution finie", || attente(&projet) == Value::Null);
    aucune_session(&projet, 2);
}
