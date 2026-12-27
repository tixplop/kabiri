//! Les modèles de tickets du projet, gardés dans `.kabiri/modeles.json` : leur lecture, les
//! contrôles d'un enregistrement et leur suppression.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::mcp::objet;
use crate::memoire::Memoire;
use crate::tickets::{Erreur, TEXTE_MAX, TITRE_MAX, en_une_ligne, longueur};

const FICHIER: &str = "modeles.json";
/// Tenu de la lecture à l'écriture : deux pages peuvent enregistrer ou supprimer en même temps.
const VERROU: &str = "modeles.lock";
/// Le début de chaque refus.
const NON_ENREGISTRE: &str = "Modèle non enregistré";
const NON_SUPPRIME: &str = "Modèle non supprimé";
/// Ce qui est cité d'un paramètre mal écrit, au plus.
const PASSAGE_MAX: usize = 40;

/// Le type d'un paramètre.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Type {
    #[default]
    Court,
    Long,
    Nombre,
    Date,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Parametre {
    nom: String,
    #[serde(default, rename = "type")]
    genre: Type,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Modele {
    nom: String,
    #[serde(default)]
    titre: String,
    texte: String,
    #[serde(default)]
    parametres: Vec<Parametre>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Fichier {
    modeles: Vec<Modele>,
}

/// Ce que la page envoie ; `ancien` : le nom du modèle modifié, absent pour un nouveau.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envoi {
    ancien: Option<String>,
    modele: Modele,
}

/// Le modèle que la page demande de supprimer.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Suppression {
    nom: String,
}

/// Ce que la page lit.
#[derive(Debug, Serialize)]
#[serde(tag = "etat", rename_all = "lowercase")]
pub(crate) enum Vue {
    Lu { modeles: Vec<Modele> },
    Illisible,
}

pub(crate) fn vue(memoire: &Memoire) -> Vue {
    match lire(memoire) {
        Some(modeles) => Vue::Lu { modeles },
        None => Vue::Illisible,
    }
}

/// Les modèles du projet ; `None` si le fichier est là sans pouvoir être compris.
fn lire(memoire: &Memoire) -> Option<Vec<Modele>> {
    match memoire.lire(FICHIER) {
        Ok(None) => Some(Vec::new()),
        Ok(Some(texte)) => comprendre(&texte),
        Err(_) => None,
    }
}

/// Les modèles de ce texte, s'il a la forme écrite par Kabiri et que chacun passerait les
/// contrôles d'un enregistrement.
fn comprendre(texte: &str) -> Option<Vec<Modele>> {
    let valeur: Value = serde_json::from_str(texte).ok()?;
    let fichier = Fichier::deserialize(&valeur).ok()?;
    // Ni champ absent, ni tableau à la place d'un objet, que serde accepterait.
    if json!(fichier) != valeur {
        return None;
    }
    let mut modeles = Vec::new();
    for modele in fichier.modeles {
        let modele = controler(modele, modeles.iter()).ok()?;
        modeles.push(modele);
    }
    Some(modeles)
}

/// Enregistre le modèle envoyé par la page, et rend ce qu'elle lirait ensuite.
pub(crate) fn enregistrer(memoire: &Memoire, demande: &str) -> Result<Vue, Erreur> {
    let Envoi { ancien, modele } =
        objet(demande).ok_or_else(|| Erreur::refus("requête illisible"))?;
    changer(memoire, NON_ENREGISTRE, |modeles| {
        let place = ancien
            .map(|ancien| {
                place_de(modeles, &ancien).ok_or_else(|| {
                    Erreur::refus(format!(
                        "{NON_ENREGISTRE} : « {ancien} » a été supprimé ou renommé ailleurs. Ta saisie reste ici : copie-la dans un nouveau modèle pour la garder."
                    ))
                })
            })
            .transpose()?;
        let autres = modeles
            .iter()
            .enumerate()
            .filter(|&(rang, _)| Some(rang) != place)
            .map(|(_, autre)| autre);
        let modele = controler(modele, autres)?;
        match place {
            Some(place) => modeles[place] = modele,
            None => modeles.push(modele),
        }
        Ok(())
    })
}

/// Supprime le modèle que la page nomme, et rend ce qu'elle lirait ensuite.
pub(crate) fn supprimer(memoire: &Memoire, demande: &str) -> Result<Vue, Erreur> {
    let Suppression { nom } = objet(demande).ok_or_else(|| Erreur::refus("requête illisible"))?;
    changer(memoire, NON_SUPPRIME, |modeles| {
        let place = place_de(modeles, &nom).ok_or_else(|| {
            Erreur::refus(format!(
                "{NON_SUPPRIME} : « {nom} » a déjà été supprimé ou renommé ailleurs. Ferme ce panneau pour voir la liste à jour."
            ))
        })?;
        modeles.remove(place);
        Ok(())
    })
}

/// Relit les modèles, les change et les écrit, sous le verrou. `entete` : le début du refus d'un
/// fichier illisible ou d'une panne.
fn changer(
    memoire: &Memoire,
    entete: &str,
    changement: impl FnOnce(&mut Vec<Modele>) -> Result<(), Erreur>,
) -> Result<Vue, Erreur> {
    let panne = |e| Erreur::Panne(format!("{entete} : {e}. Réessaie."));
    let _verrou = memoire.attendre_verrou(VERROU).map_err(panne)?;
    let mut modeles = lire(memoire).ok_or_else(|| {
        Erreur::refus(format!(
            "{entete} : le fichier .kabiri/modeles.json est illisible. Répare-le ou supprime-le, puis réessaie."
        ))
    })?;
    changement(&mut modeles)?;
    memoire
        .ecrire(
            FICHIER,
            &format!("{}\n", json!({"modeles": modeles})),
            0o600,
        )
        .map_err(panne)?;
    Ok(Vue::Lu { modeles })
}

fn place_de(modeles: &[Modele], nom: &str) -> Option<usize> {
    modeles.iter().position(|m| meme_nom(&m.nom, nom))
}

fn meme_nom(un: &str, autre: &str) -> bool {
    un.to_lowercase() == autre.to_lowercase()
}

/// Le modèle tel qu'il s'enregistre, ou le refus de son premier champ en faute : le nom, le
/// titre, puis la demande. Ses paramètres sont relus du titre et du texte.
fn controler<'a>(
    modele: Modele,
    mut autres: impl Iterator<Item = &'a Modele>,
) -> Result<Modele, Erreur> {
    let nom = modele.nom.trim();
    if nom.is_empty() {
        return Err(Erreur::refus("Donne un nom au modèle."));
    }
    if longueur(nom) > TITRE_MAX {
        return Err(Erreur::refus("Nom trop long : 80 caractères au plus."));
    }
    if autres.any(|autre| meme_nom(&autre.nom, nom)) {
        return Err(Erreur::refus("Ce nom est déjà pris. Choisis-en un autre."));
    }
    let mut noms = Vec::new();
    let titre = en_une_ligne(&modele.titre);
    if longueur(&titre) > TITRE_MAX {
        return Err(Erreur::refus("Titre trop long : 80 caractères au plus."));
    }
    relever(&titre, &mut noms)?;
    let texte = modele.texte.trim();
    if texte.is_empty() {
        return Err(Erreur::refus("Écris la demande du modèle."));
    }
    if longueur(texte) > TEXTE_MAX {
        return Err(Erreur::refus(
            "Demande trop longue : 4 000 caractères au plus.",
        ));
    }
    relever(texte, &mut noms)?;
    let parametres = noms
        .into_iter()
        .map(|nom| {
            let recu = modele.parametres.iter().find(|p| p.nom == nom);
            Parametre {
                nom: nom.to_string(),
                genre: recu.map(|p| p.genre).unwrap_or_default(),
            }
        })
        .collect();
    Ok(Modele {
        nom: nom.to_string(),
        texte: texte.to_string(),
        titre,
        parametres,
    })
}

/// Ajoute à `noms`, une fois chacun, les paramètres `${…}` de ce texte ; refuse le premier qui
/// est mal écrit, en le citant.
fn relever<'a>(texte: &'a str, noms: &mut Vec<&'a str>) -> Result<(), Erreur> {
    for (debut, _) in texte.match_indices("${") {
        let passage = &texte[debut..];
        let ligne = passage.lines().next().unwrap_or(passage);
        let fin = ligne.find('}');
        match fin.map(|fin| &ligne[2..fin]).filter(|nom| bien_ecrit(nom)) {
            Some(nom) => {
                if !noms.contains(&nom) {
                    noms.push(nom);
                }
            }
            None => {
                let fautif = fin.map_or(ligne, |fin| &ligne[..=fin]);
                let cite: String = fautif.chars().take(PASSAGE_MAX).collect();
                return Err(Erreur::refus(format!(
                    "« {cite} » est mal écrit. Utilise des lettres sans accent, des chiffres et _, sans commencer par un chiffre."
                )));
            }
        }
    }
    Ok(())
}

/// Des lettres sans accent, des chiffres et `_`, sans commencer par un chiffre.
fn bien_ecrit(nom: &str) -> bool {
    nom.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && nom.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::fs;
    use std::thread;

    use super::*;
    use crate::memoire_de_test as memoire;

    /// Enregistre ce modèle ; les modèles rendus, ou le message du refus.
    fn envoyer(memoire: &Memoire, ancien: Option<&str>, modele: Value) -> Result<Value, String> {
        let demande = json!({"ancien": ancien, "modele": modele});
        enregistrer(memoire, &demande.to_string())
            .map(|vue| json!(vue)["modeles"].clone())
            .map_err(|e| e.to_string())
    }

    fn modele(nom: &str, titre: &str, texte: &str) -> Value {
        json!({"nom": nom, "titre": titre, "texte": texte})
    }

    /// Supprime ce modèle ; les modèles rendus, ou le message du refus.
    fn retirer(memoire: &Memoire, nom: &str) -> Result<Value, String> {
        supprimer(memoire, &json!({"nom": nom}).to_string())
            .map(|vue| json!(vue)["modeles"].clone())
            .map_err(|e| e.to_string())
    }

    fn noms(modeles: &Value) -> Vec<&str> {
        let modeles = modeles.as_array().expect("liste");
        modeles.iter().filter_map(|m| m["nom"].as_str()).collect()
    }

    fn introuvable(nom: &str) -> String {
        format!(
            "Modèle non enregistré : « {nom} » a été supprimé ou renommé ailleurs. Ta saisie reste ici : copie-la dans un nouveau modèle pour la garder."
        )
    }

    /// Les paramètres enregistrés pour ce titre et ce texte, avec les types reçus.
    fn parametres(memoire: &Memoire, titre: &str, texte: &str, recus: Value) -> Value {
        let mut voulu = modele("m", titre, texte);
        voulu["parametres"] = recus;
        let ancien = lire(memoire).expect("lu").first().map(|_| "m");
        envoyer(memoire, ancien, voulu).expect("enregistré")[0]["parametres"].clone()
    }

    fn mal_ecrit(passage: &str) -> String {
        format!(
            "« {passage} » est mal écrit. Utilise des lettres sans accent, des chiffres et _, sans commencer par un chiffre."
        )
    }

    #[test]
    fn REQ048_AC2_un_modele_a_un_nom_un_titre_facultatif_et_un_texte() {
        let memoire = memoire("modeles-champs");
        assert_eq!(json!(vue(&memoire)), json!({"etat": "lu", "modeles": []}));
        assert!(!memoire.chemin(FICHIER).exists());

        let sans_titre = json!({"nom": "  Site ", "texte": "\n Importer\n le site \n "});
        let attendu =
            json!({"nom": "Site", "titre": "", "texte": "Importer\n le site", "parametres": []});
        assert_eq!(envoyer(&memoire, None, sans_titre), Ok(json!([attendu])));
        let titre = modele("Autre", " Un\n  titre ", "texte");
        let rendus = envoyer(&memoire, None, titre).expect("enregistré");
        assert_eq!(rendus[1]["titre"], "Un titre");
        assert_eq!(
            json!(vue(&memoire)),
            json!({"etat": "lu", "modeles": rendus})
        );
    }

    #[test]
    fn REQ048_AC3_les_parametres_sont_les_noms_bien_ecrits_une_fois_chacun() {
        let memoire = memoire("modeles-noms");
        let trouves = parametres(
            &memoire,
            "${site}",
            "${site} ${_a} ${B_2}\n${site}$${x}} $ {y} {z} $",
            json!([]),
        );
        let court = |nom: &str| json!({"nom": nom, "type": "court"});
        assert_eq!(
            trouves,
            json!([court("site"), court("_a"), court("B_2"), court("x")])
        );
        for nom in ["", "2a", "é", "a-b", "a b", " a", "a "] {
            let passage = format!("${{{nom}}}");
            assert_eq!(
                envoyer(&memoire, None, modele("n", "", &passage)),
                Err(mal_ecrit(&passage)),
                "{nom:?}"
            );
        }
    }

    #[test]
    fn REQ048_AC4_les_parametres_suivent_le_titre_puis_le_texte_avec_leur_type() {
        let memoire = memoire("modeles-types");
        let types = json!([
            {"nom": "d", "type": "date"},
            {"nom": "a", "type": "long"},
            {"nom": "c", "type": "nombre"},
            {"nom": "absent", "type": "date"},
        ]);
        assert_eq!(
            parametres(&memoire, "${a}", "${b} ${c} ${a} ${d}", types),
            json!([
                {"nom": "a", "type": "long"},
                {"nom": "b", "type": "court"},
                {"nom": "c", "type": "nombre"},
                {"nom": "d", "type": "date"},
            ])
        );
        // Retiré du titre et du texte, il n'est plus dans le modèle.
        assert_eq!(
            parametres(&memoire, "", "${b}", json!([{"nom": "a", "type": "long"}])),
            json!([{"nom": "b", "type": "court"}])
        );
        let inconnu =
            json!({"nom": "n", "texte": "${a}", "parametres": [{"nom": "a", "type": "liste"}]});
        assert_eq!(
            envoyer(&memoire, None, inconnu),
            Err("requête illisible".to_string())
        );
    }

    #[test]
    fn REQ048_AC5_un_modele_refuse_dit_pourquoi_et_rien_n_est_enregistre() {
        let memoire = memoire("modeles-refus");
        envoyer(&memoire, None, modele("Été", "", "texte")).expect("enregistré");
        envoyer(&memoire, None, modele("Autre", "", "texte")).expect("enregistré");
        let avant = fs::read(memoire.chemin(FICHIER)).expect("fichier");

        let long = "é".repeat(TITRE_MAX + 1);
        let texte_long = "é".repeat(TEXTE_MAX + 1);
        let pris = "Ce nom est déjà pris. Choisis-en un autre.".to_string();
        let dit = str::to_string;
        let cas = [
            (modele(" \n", "", "texte"), dit("Donne un nom au modèle.")),
            (
                modele(&long, "", "texte"),
                dit("Nom trop long : 80 caractères au plus."),
            ),
            (modele("éTÉ", "", "texte"), pris.clone()),
            (modele("n", "", " \n "), dit("Écris la demande du modèle.")),
            (
                modele("n", "", &texte_long),
                dit("Demande trop longue : 4 000 caractères au plus."),
            ),
            (
                modele("n", &long, "texte"),
                dit("Titre trop long : 80 caractères au plus."),
            ),
            (
                modele("n", "", "à ${date limite} près ${x y}"),
                mal_ecrit("${date limite}"),
            ),
            (modele("n", "${1}", "${2}"), mal_ecrit("${1}")),
            (modele("n", "", "${a\n} fin"), mal_ecrit("${a")),
            (modele("n", "", "${a${b}"), mal_ecrit("${a${b}")),
            (
                modele("n", "", &format!("${{{}", "é".repeat(60))),
                mal_ecrit(&format!("${{{}", "é".repeat(38))),
            ),
        ];
        for (voulu, message) in cas {
            assert_eq!(
                envoyer(&memoire, None, voulu.clone()),
                Err(message),
                "{voulu}"
            );
        }
        // Un modèle modifié ne prend pas le nom d'un autre.
        assert_eq!(
            envoyer(&memoire, Some("Autre"), modele("été", "", "texte")),
            Err(pris)
        );
        assert_eq!(
            envoyer(&memoire, Some("Parti"), modele("n", "", "texte")),
            Err(introuvable("Parti"))
        );
        assert_eq!(fs::read(memoire.chemin(FICHIER)).expect("fichier"), avant);

        // Aux limites, et avec son propre nom écrit autrement : accepté, à la même place.
        let limites = modele(
            &"n".repeat(TITRE_MAX),
            &"t".repeat(TITRE_MAX),
            &"x".repeat(TEXTE_MAX),
        );
        envoyer(&memoire, None, limites).expect("aux limites");
        let rendus = envoyer(&memoire, Some("été"), modele("ÉTÉ", "", "neuf")).expect("modifié");
        assert_eq!(rendus[0]["nom"], "ÉTÉ");
        assert_eq!(rendus[0]["texte"], "neuf");
        assert_eq!(rendus.as_array().map(Vec::len), Some(3));
    }

    #[test]
    fn REQ048_AC5_une_ecriture_impossible_est_dite_avec_sa_cause() {
        let memoire = memoire("modeles-ecriture");
        let provisoire = format!("{FICHIER}.tmp-{}", std::process::id());
        fs::create_dir(memoire.chemin(&provisoire)).expect("dossier");
        let message = envoyer(&memoire, None, modele("n", "", "texte")).expect_err("écrit");
        assert!(
            message.starts_with("Modèle non enregistré : ") && message.ends_with(". Réessaie."),
            "{message}"
        );
        assert!(!memoire.chemin(FICHIER).exists());
    }

    #[test]
    fn REQ048_AC6_un_modele_sans_parametre_est_accepte() {
        let memoire = memoire("modeles-sans-parametre");
        assert_eq!(
            parametres(&memoire, "Titre", "Rien à remplir, 5 $.", json!([])),
            json!([])
        );
    }

    #[test]
    fn REQ048_AC8_des_enregistrements_simultanes_gardent_tous_les_modeles() {
        let memoire = memoire("modeles-ensemble");
        thread::scope(|portee| {
            for n in 0..8 {
                let memoire = &memoire;
                portee.spawn(move || {
                    envoyer(memoire, None, modele(&format!("m{n}"), "", "texte"))
                        .expect("enregistré")
                });
            }
        });
        assert_eq!(lire(&memoire).expect("lu").len(), 8);
    }

    #[test]
    fn REQ048_AC8_une_suppression_pendant_des_enregistrements_ne_retire_que_le_modele_vise() {
        let memoire = memoire("modeles-suppression-ensemble");
        envoyer(&memoire, None, modele("visé", "", "texte")).expect("enregistré");
        thread::scope(|portee| {
            for n in 0..8 {
                let memoire = &memoire;
                portee.spawn(move || {
                    envoyer(memoire, None, modele(&format!("m{n}"), "", "texte"))
                        .expect("enregistré")
                });
                if n == 4 {
                    portee.spawn(move || retirer(memoire, "visé").expect("supprimé"));
                }
            }
        });
        let mut restants = noms(&json!(vue(&memoire))["modeles"])
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>();
        restants.sort();
        assert_eq!(
            restants,
            (0..8).map(|n| format!("m{n}")).collect::<Vec<_>>()
        );
    }

    #[test]
    fn REQ048_AC19_une_suppression_laisse_les_autres_modeles_et_libere_le_nom() {
        let memoire = memoire("modeles-suppression");
        for nom in ["Un", "Été", "Trois"] {
            envoyer(&memoire, None, modele(nom, "", "${p}")).expect("enregistré");
        }
        let avant = json!(vue(&memoire))["modeles"].clone();
        let rendus = retirer(&memoire, "été").expect("supprimé");
        assert_eq!(rendus, json!([avant[0], avant[2]]));
        assert_eq!(json!(vue(&memoire))["modeles"], rendus);
        let repris = envoyer(&memoire, None, modele("Été", "", "neuf")).expect("nom libre");
        assert_eq!(noms(&repris), ["Un", "Trois", "Été"]);

        for demande in ["", "{}", r#"{"nom": 1}"#, r#"{"nom": "Un", "x": 1}"#] {
            assert_eq!(
                supprimer(&memoire, demande)
                    .map(|_| ())
                    .map_err(|e| e.to_string()),
                Err("requête illisible".to_string()),
                "{demande}"
            );
        }
        assert_eq!(json!(vue(&memoire))["modeles"], repris);
    }

    #[test]
    fn REQ048_AC20_un_modele_deja_supprime_ou_renomme_est_refuse() {
        let memoire = memoire("modeles-absent");
        envoyer(&memoire, None, modele("Un", "", "texte")).expect("enregistré");
        envoyer(&memoire, None, modele("Deux", "", "texte")).expect("enregistré");
        retirer(&memoire, "Un").expect("supprimé");
        envoyer(&memoire, Some("Deux"), modele("Neuf", "", "texte")).expect("renommé");
        let avant = fs::read(memoire.chemin(FICHIER)).expect("fichier");
        for nom in ["Un", "Deux"] {
            assert_eq!(
                retirer(&memoire, nom),
                Err(format!(
                    "Modèle non supprimé : « {nom} » a déjà été supprimé ou renommé ailleurs. Ferme ce panneau pour voir la liste à jour."
                ))
            );
            assert_eq!(
                envoyer(&memoire, Some(nom), modele(nom, "", "saisie")),
                Err(introuvable(nom))
            );
        }
        assert_eq!(fs::read(memoire.chemin(FICHIER)).expect("fichier"), avant);
    }

    #[test]
    fn REQ048_AC21_une_suppression_en_echec_est_dite_et_le_modele_reste() {
        let memoire = memoire("modeles-suppression-echec");
        envoyer(&memoire, None, modele("n", "", "texte")).expect("enregistré");
        let avant = fs::read(memoire.chemin(FICHIER)).expect("fichier");
        let provisoire = format!("{FICHIER}.tmp-{}", std::process::id());
        fs::create_dir(memoire.chemin(&provisoire)).expect("dossier");
        let message = retirer(&memoire, "n").expect_err("supprimé");
        assert!(
            message.starts_with("Modèle non supprimé : ") && message.ends_with(". Réessaie."),
            "{message}"
        );
        assert_eq!(fs::read(memoire.chemin(FICHIER)).expect("fichier"), avant);
    }

    #[test]
    fn REQ048_AC9_un_fichier_illisible_est_dit_et_reste_tel_quel() {
        let memoire = memoire("modeles-illisible");
        let fichier = memoire.chemin(FICHIER);
        let un = r#"{"nom": "a", "titre": "", "texte": "t", "parametres": []}"#;
        let formes = [
            String::new(),
            "{".to_string(),
            "null".to_string(),
            "[[]]".to_string(),
            "{}".to_string(),
            r#"{"modeles": {}}"#.to_string(),
            r#"{"modeles": [], "autre": 1}"#.to_string(),
            r#"{"modeles": [["a", "", "t", []]]}"#.to_string(),
            r#"{"modeles": [{"nom": "a", "texte": "t", "parametres": []}]}"#.to_string(),
            format!(r#"{{"modeles": [{}]}}"#, un.replace("[]", r#"[], "x": 1"#)),
            format!(
                r#"{{"modeles": [{}]}}"#,
                un.replace("[]", r#"[["p", "court"]]"#)
            ),
            format!(
                r#"{{"modeles": [{}]}}"#,
                un.replace("[]", r#"[{"nom": "p", "type": "liste"}]"#)
            ),
            // Écrits à la main sans passer les contrôles d'un enregistrement.
            format!(r#"{{"modeles": [{}]}}"#, un.replace(r#""a""#, r#""""#)),
            format!(r#"{{"modeles": [{}]}}"#, un.replace(r#""t""#, r#""${é}""#)),
            format!(
                r#"{{"modeles": [{un}, {}]}}"#,
                un.replace(r#""a""#, r#""A""#)
            ),
        ];
        let refuse = || {
            assert_eq!(json!(vue(&memoire)), json!({"etat": "illisible"}));
            assert_eq!(
                envoyer(&memoire, None, modele("n", "", "texte")),
                Err("Modèle non enregistré : le fichier .kabiri/modeles.json est illisible. Répare-le ou supprime-le, puis réessaie.".to_string())
            );
            assert_eq!(
                retirer(&memoire, "a"),
                Err("Modèle non supprimé : le fichier .kabiri/modeles.json est illisible. Répare-le ou supprime-le, puis réessaie.".to_string())
            );
        };
        let formes = formes.iter().map(String::as_bytes);
        for forme in formes.chain([&b"\xff\xfe"[..]]) {
            fs::write(&fichier, forme).expect("fichier");
            refuse();
            assert_eq!(fs::read(&fichier).expect("fichier"), forme);
        }
        // Une lecture en échec : un dossier à la place du fichier.
        fs::remove_file(&fichier).expect("fichier");
        fs::create_dir(&fichier).expect("dossier");
        refuse();
    }
}
