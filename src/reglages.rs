//! Les réglages du projet, gardés dans `.kabiri/reglages.json`.

use std::io;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::mcp::{Objet, lire_objet};
use crate::memoire::Memoire;
use crate::tickets::{Erreur, REQUETE_ILLISIBLE, maintenant};

pub(crate) const FICHIER: &str = "reglages.json";
/// Tenu à l'écriture : deux écritures en même temps partageraient le même fichier provisoire.
const VERROU: &str = "reglages.lock";

/// Le nombre de développements en même temps sans choix enregistré.
const PAR_DEFAUT: Developpements = Developpements(2);

const TAUX_REFUSE: &str = "Écris un nombre plus grand que 0, par exemple 0,92.";

/// Ce que contient le fichier.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Reglages {
    accepter_recommandations: bool,
    #[serde(
        default,
        deserialize_with = "donne",
        skip_serializing_if = "Option::is_none"
    )]
    developpements: Option<Developpements>,
    /// Absent : la page utilise le taux de Kabiri.
    #[serde(
        default,
        deserialize_with = "objet",
        skip_serializing_if = "Option::is_none"
    )]
    taux: Option<Taux>,
}

impl Reglages {
    /// Avec le nombre de développements que le fichier ne dit pas, pour la page.
    fn completes(self) -> Self {
        Self {
            developpements: Some(self.developpements.unwrap_or(PAR_DEFAUT)),
            ..self
        }
    }
}

/// Ce que la page envoie : les seuls champs changés.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Envoi {
    #[serde(default, deserialize_with = "donne")]
    accepter_recommandations: Option<bool>,
    #[serde(default, deserialize_with = "donne")]
    developpements: Option<Developpements>,
    /// Lu tel quel : `null` l'efface, et une valeur refusée a son propre message.
    #[serde(default, deserialize_with = "donne")]
    taux: Option<Value>,
}

/// 1 ou 2.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(try_from = "u8")]
struct Developpements(u8);

impl TryFrom<u8> for Developpements {
    type Error = &'static str;

    fn try_from(nombre: u8) -> Result<Self, Self::Error> {
        match nombre {
            1 | 2 => Ok(Self(nombre)),
            _ => Err("1 ou 2"),
        }
    }
}

/// Le taux de l'euro choisi, et le jour (`AAAA-MM-JJ`) de son enregistrement.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Taux {
    valeur: Euros,
    date: String,
}

/// Des euros pour 1 dollar : plus grand que 0.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(try_from = "f64")]
struct Euros(f64);

impl TryFrom<f64> for Euros {
    type Error = &'static str;

    fn try_from(nombre: f64) -> Result<Self, Self::Error> {
        if nombre > 0.0 {
            Ok(Self(nombre))
        } else {
            Err("plus grand que 0")
        }
    }
}

/// Un champ facultatif qui, présent, est un objet : ni `null`, ni un tableau.
fn objet<'de, D: Deserializer<'de>, T: Deserialize<'de>>(source: D) -> Result<Option<T>, D::Error> {
    Objet::deserialize(source).map(|Objet(lu)| Some(lu))
}

/// Un champ facultatif qui, présent, doit avoir une valeur : `null` est refusé.
fn donne<'de, D: Deserializer<'de>, T: Deserialize<'de>>(source: D) -> Result<Option<T>, D::Error> {
    T::deserialize(source).map(Some)
}

/// Ce que la page lit.
#[derive(Debug, Serialize)]
#[serde(tag = "etat", rename_all = "lowercase")]
pub(crate) enum Vue {
    Lu(Reglages),
    Illisible,
}

pub(crate) fn vue(memoire: &Memoire) -> Vue {
    lire(memoire).map_or(Vue::Illisible, |reglages| Vue::Lu(reglages.completes()))
}

/// Vrai si le projet accepte les recommandations sans les montrer ; faux s'il est illisible.
pub(crate) fn accepter(memoire: &Memoire) -> bool {
    lire(memoire).is_some_and(|reglages| reglages.accepter_recommandations)
}

/// Le nombre de développements en même temps ; un seul si le fichier est illisible.
pub(crate) fn developpements(memoire: &Memoire) -> usize {
    lire(memoire).map_or(1, |reglages| {
        usize::from(reglages.developpements.unwrap_or(PAR_DEFAUT).0)
    })
}

/// Les réglages du projet ; `None` si le fichier est là sans pouvoir être compris.
fn lire(memoire: &Memoire) -> Option<Reglages> {
    lire_objet(memoire, FICHIER)
}

/// Enregistre les champs envoyés par la page en gardant les autres, et rend ce qu'elle lirait
/// ensuite. Un fichier illisible est remplacé : les autres champs reprennent leur valeur par défaut.
pub(crate) fn enregistrer(memoire: &Memoire, envoi: Envoi) -> Result<Vue, Erreur> {
    if envoi.accepter_recommandations.is_none()
        && envoi.developpements.is_none()
        && envoi.taux.is_none()
    {
        return Err(Erreur::refus(REQUETE_ILLISIBLE));
    }
    // Vérifié avant toute écriture.
    let taux = envoi.taux.map(choisi).transpose()?;
    // La cause seule : la page dit que le choix n'est pas enregistré.
    let panne = |e: io::Error| Erreur::Panne(e.to_string());
    // La lecture aussi sous le verrou : sinon deux envois en même temps s'effaceraient.
    let _verrou = memoire.attendre_verrou(VERROU).map_err(panne)?;
    let mut reglages = lire(memoire).unwrap_or_default();
    if let Some(accepter) = envoi.accepter_recommandations {
        reglages.accepter_recommandations = accepter;
    }
    reglages.developpements = envoi.developpements.or(reglages.developpements);
    if let Some(taux) = taux {
        reglages.taux = taux;
    }
    memoire
        .ecrire(FICHIER, &format!("{}\n", json!(reglages)), 0o600)
        .map_err(panne)?;
    Ok(Vue::Lu(reglages.completes()))
}

/// Le taux que la page demande, daté d'aujourd'hui ; aucun pour `null`.
fn choisi(envoye: Value) -> Result<Option<Taux>, Erreur> {
    if envoye.is_null() {
        return Ok(None);
    }
    let valeur = serde_json::from_value(envoye).map_err(|_| Erreur::refus(TAUX_REFUSE))?;
    let date = maintenant()[..10].to_string();
    Ok(Some(Taux { valeur, date }))
}

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)]

    use std::fs;
    use std::sync::Barrier;
    use std::thread;

    use super::*;
    use crate::memoire_de_test;

    #[test]
    fn REQ050_AC8_un_fichier_illisible_vaut_desactive() {
        let memoire = memoire_de_test("reglages-illisibles");
        assert_eq!(json!(vue(&memoire)), lu(false));
        assert!(!accepter(&memoire));
        for contenu in [
            "",
            "{abîmé",
            "true",
            "[true]",
            "{}",
            r#"{"accepterRecommandations": "true"}"#,
            r#"{"accepterRecommandations": 1}"#,
            r#"{"accepterRecommandations": null}"#,
            r#"{"accepterRecommandations": true, "autre": 1}"#,
        ] {
            memoire.ecrire(FICHIER, contenu, 0o600).expect("fichier");
            assert_eq!(
                json!(vue(&memoire)),
                json!({"etat": "illisible"}),
                "{contenu}"
            );
            assert!(!accepter(&memoire), "{contenu}");
        }
        // Là, mais impossible à lire.
        fs::remove_file(memoire.chemin(FICHIER)).expect("retiré");
        fs::create_dir(memoire.chemin(FICHIER)).expect("dossier");
        assert_eq!(json!(vue(&memoire)), json!({"etat": "illisible"}));
        assert!(!accepter(&memoire));
    }

    #[test]
    fn REQ099_AC1_deux_sans_choix_et_un_ancien_fichier_garde_son_reglage() {
        let memoire = memoire_de_test("reglages-developpements");
        assert_eq!(developpements(&memoire), 2);
        assert_eq!(json!(vue(&memoire)), lu(false));
        assert!(memoire.lire(FICHIER).expect("lecture").is_none());

        // Le fichier d'une version précédente se lit tel quel.
        memoire.ecrire(FICHIER, ANCIEN, 0o600).expect("fichier");
        assert_eq!(developpements(&memoire), 2);
        assert_eq!(json!(vue(&memoire)), lu(true));
        assert!(accepter(&memoire));
        assert_eq!(ecrit(&memoire), ANCIEN);

        envoyer(&memoire, json!({"developpements": 1})).expect("choix");
        assert_eq!(developpements(&memoire), 1);
        assert!(accepter(&memoire));
    }

    #[test]
    fn REQ099_AC4_chaque_choix_garde_l_autre_reglage() {
        let memoire = memoire_de_test("reglages-ensemble");
        memoire.ecrire(FICHIER, ANCIEN, 0o600).expect("fichier");
        envoyer(&memoire, json!({"developpements": 1})).expect("choix");
        assert_eq!(
            ecrit(&memoire),
            "{\"accepterRecommandations\":true,\"developpements\":1}\n"
        );
        envoyer(&memoire, json!({"accepterRecommandations": false})).expect("choix");
        assert_eq!(
            ecrit(&memoire),
            "{\"accepterRecommandations\":false,\"developpements\":1}\n"
        );

        // Les deux en même temps, depuis deux pages : aucun n'efface l'autre.
        for tour in 0..50 {
            memoire.ecrire(FICHIER, ANCIEN, 0o600).expect("fichier");
            let depart = Barrier::new(2);
            thread::scope(|portee| {
                for corps in [
                    json!({"accepterRecommandations": false}),
                    json!({"developpements": 1}),
                ] {
                    let (memoire, depart) = (&memoire, &depart);
                    portee.spawn(move || {
                        depart.wait();
                        envoyer(memoire, corps).expect("choix");
                    });
                }
            });
            assert!(!accepter(&memoire), "tour {tour}");
            assert_eq!(developpements(&memoire), 1, "tour {tour}");
        }
    }

    #[test]
    fn REQ099_AC5_seuls_un_et_deux_sont_acceptes() {
        let memoire = memoire_de_test("reglages-refuses");
        for valeur in ["0", "3", "-1", "1.5", "\"1\"", "true", "null", "[1]"] {
            let corps = format!("{{\"developpements\": {valeur}}}");
            assert!(serde_json::from_str::<Envoi>(&corps).is_err(), "{corps}");
            // Même à côté d'un autre champ valable.
            let avec =
                format!("{{\"accepterRecommandations\": true, \"developpements\": {valeur}}}");
            assert!(serde_json::from_str::<Envoi>(&avec).is_err(), "{avec}");
            memoire.ecrire(FICHIER, &avec, 0o600).expect("fichier");
            assert_eq!(json!(vue(&memoire)), json!({"etat": "illisible"}), "{avec}");
        }
        fs::remove_file(memoire.chemin(FICHIER)).expect("retiré");
        let refus = envoyer(&memoire, json!({})).expect_err("sans champ");
        assert_eq!(refus.to_string(), "requête illisible");
        assert!(memoire.lire(FICHIER).expect("lecture").is_none());
    }

    #[test]
    fn REQ099_AC6_illisible_un_seul_et_le_choix_suivant_remplace_le_fichier() {
        let memoire = memoire_de_test("reglages-remplaces");
        let abimer = || memoire.ecrire(FICHIER, "{abîmé", 0o600).expect("fichier");
        abimer();
        assert_eq!(developpements(&memoire), 1);
        assert_eq!(json!(vue(&memoire)), json!({"etat": "illisible"}));

        envoyer(&memoire, json!({"developpements": 2})).expect("choix");
        assert_eq!(developpements(&memoire), 2);
        assert_eq!(
            ecrit(&memoire),
            "{\"accepterRecommandations\":false,\"developpements\":2}\n"
        );

        abimer();
        envoyer(&memoire, json!({"accepterRecommandations": true})).expect("choix");
        assert_eq!(ecrit(&memoire), ANCIEN);
        assert_eq!(developpements(&memoire), 2);

        // Là, mais impossible à lire.
        fs::remove_file(memoire.chemin(FICHIER)).expect("retiré");
        fs::create_dir(memoire.chemin(FICHIER)).expect("dossier");
        assert_eq!(developpements(&memoire), 1);
    }

    #[test]
    fn REQ109_AC3_le_taux_est_un_nombre_plus_grand_que_0() {
        let memoire = memoire_de_test("reglages-taux-refuses");
        memoire.ecrire(FICHIER, ANCIEN, 0o600).expect("fichier");
        for valeur in [
            json!(""),
            json!("0,92"),
            json!("0.92"),
            json!("texte"),
            json!(0),
            json!(0.0),
            json!(-0.92),
            json!(true),
            json!([0.92]),
            json!({"valeur": 0.92, "date": "2026-12-31"}),
        ] {
            // Même à côté d'un autre champ valable, rien n'est enregistré.
            let corps = json!({"developpements": 1, "taux": valeur});
            let refus = envoyer(&memoire, corps).expect_err("refusé");
            assert_eq!(
                refus.to_string(),
                "Écris un nombre plus grand que 0, par exemple 0,92.",
                "{valeur}"
            );
            assert_eq!(ecrit(&memoire), ANCIEN, "{valeur}");
        }
        for valeur in [0.92, 1.0, 1.5] {
            envoyer(&memoire, json!({"taux": valeur})).expect("choix");
            assert_eq!(json!(vue(&memoire))["taux"]["valeur"], json!(valeur));
        }
    }

    #[test]
    fn REQ109_AC4_le_choix_est_garde_avec_la_date_du_jour() {
        let memoire = memoire_de_test("reglages-taux-date");
        // Le fichier d'une version précédente se lit sans conversion, sans taux.
        memoire.ecrire(FICHIER, ANCIEN, 0o600).expect("fichier");
        assert_eq!(json!(vue(&memoire)), lu(true));
        assert_eq!(ecrit(&memoire), ANCIEN);

        let jour = || maintenant()[..10].to_string();
        let avant = jour();
        let rendu = json!(envoyer(&memoire, json!({"taux": 0.92})).expect("choix"));
        let date = rendu["taux"]["date"].as_str().expect("date").to_string();
        assert!(date == avant || date == jour(), "{date}");
        assert_eq!(rendu["taux"], json!({"valeur": 0.92, "date": date}));
        assert_eq!(json!(vue(&memoire)), rendu);
        assert_eq!(
            ecrit(&memoire),
            format!(
                "{{\"accepterRecommandations\":true,\"taux\":{{\"date\":\"{date}\",\"valeur\":0.92}}}}\n"
            )
        );
    }

    #[test]
    fn REQ109_AC7_illisible_le_prochain_choix_remplace_le_fichier() {
        let memoire = memoire_de_test("reglages-taux-illisible");
        // Un taux valide écrit à la main se lit.
        let valide =
            r#"{"accepterRecommandations": true, "taux": {"valeur": 0.8, "date": "2026-01-02"}}"#;
        memoire.ecrire(FICHIER, valide, 0o600).expect("fichier");
        assert_eq!(
            json!(vue(&memoire))["taux"],
            json!({"valeur": 0.8, "date": "2026-01-02"})
        );
        for taux in [
            "null",
            "0.92",
            r#"[0.92, "2026-12-31"]"#,
            r#"{"valeur": 0, "date": "2026-12-31"}"#,
            r#"{"valeur": -1, "date": "2026-12-31"}"#,
            r#"{"valeur": "0,92", "date": "2026-12-31"}"#,
            r#"{"valeur": 0.92}"#,
            r#"{"date": "2026-12-31"}"#,
            r#"{"valeur": 0.92, "date": 1}"#,
            r#"{"valeur": 0.92, "date": "2026-12-31", "autre": 1}"#,
        ] {
            let contenu = format!("{{\"accepterRecommandations\": true, \"taux\": {taux}}}");
            memoire.ecrire(FICHIER, &contenu, 0o600).expect("fichier");
            // Sans taux lu, celui de Kabiri sert.
            assert_eq!(json!(vue(&memoire)), json!({"etat": "illisible"}), "{taux}");
        }
        envoyer(&memoire, json!({"taux": 0.92})).expect("choix");
        let lues = json!(vue(&memoire));
        assert_eq!(lues["etat"], "lu");
        assert_eq!(lues["taux"]["valeur"], 0.92);
        assert_eq!(lues["accepterRecommandations"], false);
    }

    #[test]
    fn REQ109_AC8_le_taux_et_les_autres_reglages_ne_se_changent_pas() {
        let memoire = memoire_de_test("reglages-taux-ensemble");
        const AVEC: &str = "{\"accepterRecommandations\":true,\"developpements\":1,\
            \"taux\":{\"date\":\"2026-01-02\",\"valeur\":0.8}}\n";
        let avec = json!({"date": "2026-01-02", "valeur": 0.8});
        memoire.ecrire(FICHIER, AVEC, 0o600).expect("fichier");
        envoyer(&memoire, json!({"developpements": 2})).expect("choix");
        envoyer(&memoire, json!({"accepterRecommandations": false})).expect("choix");
        assert_eq!(json!(vue(&memoire))["taux"], avec);
        envoyer(&memoire, json!({"taux": 0.92})).expect("choix");
        let lues = json!(vue(&memoire));
        assert_eq!(lues["accepterRecommandations"], false);
        assert_eq!(lues["developpements"], 2);

        // En même temps, depuis deux pages : aucun n'efface l'autre.
        for tour in 0..50 {
            memoire.ecrire(FICHIER, ANCIEN, 0o600).expect("fichier");
            let depart = Barrier::new(2);
            thread::scope(|portee| {
                for corps in [json!({"taux": 0.92}), json!({"developpements": 1})] {
                    let (memoire, depart) = (&memoire, &depart);
                    portee.spawn(move || {
                        depart.wait();
                        envoyer(memoire, corps).expect("choix");
                    });
                }
            });
            let lues = json!(vue(&memoire));
            assert_eq!(lues["taux"]["valeur"], 0.92, "tour {tour}");
            assert_eq!(lues["developpements"], 1, "tour {tour}");
            assert_eq!(lues["accepterRecommandations"], true, "tour {tour}");
        }
    }

    const ANCIEN: &str = "{\"accepterRecommandations\":true}\n";

    fn envoyer(memoire: &Memoire, corps: serde_json::Value) -> Result<Vue, Erreur> {
        enregistrer(memoire, serde_json::from_value(corps).expect("envoi"))
    }

    fn ecrit(memoire: &Memoire) -> String {
        memoire.lire(FICHIER).expect("lecture").expect("fichier")
    }

    fn lu(accepter: bool) -> serde_json::Value {
        json!({"etat": "lu", "accepterRecommandations": accepter, "developpements": 2})
    }
}
