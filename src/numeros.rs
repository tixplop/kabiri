//! Les numéros de la factory (tâches, REQ, DEC, AC, vues, composants, parcours) : un compteur
//! sous verrou, `factory/numeros.json` dans la mémoire principale (DEC-063). « Principale » est
//! celle du projet, « locale » celle du dossier courant : la même, ou celle de la copie.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io;

use crate::memoire::{self, Memoire};
use crate::tickets::Erreur;
use crate::{copie, suivi};

const COMPTEUR: &str = "factory/numeros.json";
const VERROU: &str = "factory/numeros.lock";
const USAGE: &str = "Usage : numeros.sh [REQ-nnn…] ou numeros.sh réserver T=3 REQ=1 DEC=1 AC-014=2 \
                     V=1 C=1 P=1 (de 1 à 1000 de chaque sorte, une seule fois)";
const PLAN: &[&str] = &["plan.md", "plan-archive.md"];
const SPEC: &[&str] = &["spec.md", "spec-archive.md"];
const DESIGN: &[&str] = &["design.md", "design-archive.md"];
/// Les sortes de numéros, hors les AC : préfixe, nom affiché, fichiers de `factory/` qui les
/// portent.
const SORTES: [(&str, &str, &[&str]); 6] = [
    ("T", "TÂCHE", PLAN),
    ("REQ", "REQ", SPEC),
    ("DEC", "DEC", &["decisions.md"]),
    ("V", "VUE", DESIGN),
    (
        "C",
        "COMPOSANT",
        &["design-system.md", "design.md", "design-archive.md"],
    ),
    ("P", "PARCOURS", DESIGN),
];

/// Le plus grand numéro donné de chaque sorte, par son préfixe (`T`, `AC-014`…).
type Compteur = BTreeMap<String, u32>;

pub fn executer(arguments: &[String]) -> Result<(), Erreur> {
    let racine = suivi::racine()?;
    let principale = copie::memoire_principale(&racine);
    print!("{}", tenir(&principale, &Memoire::de(&racine), arguments)?);
    Ok(())
}

/// Fait ce que demandent ces arguments ; rend le texte à afficher.
fn tenir(principale: &Memoire, locale: &Memoire, arguments: &[String]) -> Result<String, Erreur> {
    let memoires = [principale, locale];
    match arguments {
        [action, demandes @ ..] if action == "réserver" => reserver(&memoires, demandes),
        reqs => montrer(&memoires, reqs),
    }
}

/// Porte le compteur au plus grand numéro des fichiers d'une autre mémoire.
pub fn relever(principale: &Memoire, autre: &Memoire) -> Result<(), Erreur> {
    let _verrou = verrouiller(principale)?;
    let mut compteur = lire_compteur(principale)?;
    let mut sortes: BTreeSet<String> = SORTES.iter().map(|(sorte, ..)| (*sorte).into()).collect();
    for fichier in SPEC {
        let texte = lire(autre, fichier)?;
        let reqs = texte.match_indices("AC-").filter_map(|(i, ac)| {
            let (req, suite) = texte[i + ac.len()..].split_once('-')?;
            suite
                .starts_with(|c: char| c.is_ascii_digit())
                .then_some(req)
        });
        sortes.extend(reqs.filter_map(sorte_des_ac));
    }
    for sorte in sortes {
        let vu = dans_les_fichiers(&[autre], &sorte)?;
        if vu > compteur.get(&sorte).copied().unwrap_or(0) {
            compteur.insert(sorte, vu);
        }
    }
    ecrire_compteur(principale, &compteur)
}

fn reserver(memoires: &[&Memoire; 2], demandes: &[String]) -> Result<String, Erreur> {
    // Toute la demande est lue avant de réserver quoi que ce soit.
    let mut voulus: Vec<(String, u32)> = Vec::new();
    for demande in demandes {
        let lue = demande.split_once('=').and_then(|(nom, quantite)| {
            let sorte = match nom.strip_prefix("AC-") {
                Some(req) => sorte_des_ac(req)?,
                None => SORTES.iter().find(|(s, ..)| *s == nom)?.0.into(),
            };
            let quantite = quantite.parse().ok().filter(|q| (1..=1000).contains(q))?;
            Some((sorte, quantite))
        });
        let lue = lue.filter(|(sorte, _)| voulus.iter().all(|(s, _)| s != sorte));
        voulus.push(lue.ok_or_else(usage)?);
    }
    if voulus.is_empty() {
        return Err(usage());
    }

    let principale = memoires[0];
    let _verrou = verrouiller(principale)?;
    let mut compteur = lire_compteur(principale)?;
    let mut texte = String::new();
    for (sorte, quantite) in voulus {
        let dernier = dernier(memoires, &compteur, &sorte)?;
        let fin = dernier
            .checked_add(quantite)
            .ok_or_else(|| Erreur::Panne(format!("Plus aucun numéro libre pour {sorte}.")))?;
        let numeros: Vec<String> = (dernier + 1..=fin).map(|n| numero(&sorte, n)).collect();
        texte += &format!("{}: {}\n", nom_affiche(&sorte), numeros.join(" "));
        compteur.insert(sorte, fin);
    }
    // Écrit avant d'être affiché : un numéro donné est toujours retenu.
    ecrire_compteur(principale, &compteur)?;
    Ok(texte)
}

/// Les prochains numéros, sans les réserver.
fn montrer(memoires: &[&Memoire; 2], reqs: &[String]) -> Result<String, Erreur> {
    let compteur = lire_compteur(memoires[0])?;
    let prochain = |sorte: &str| -> Result<String, Erreur> {
        let suivant = dernier(memoires, &compteur, sorte)?.saturating_add(1);
        Ok(numero(sorte, suivant))
    };
    let mut texte = String::new();
    for (sorte, nom, _) in &SORTES[..3] {
        texte += &format!("{nom}: {}\n", prochain(sorte)?);
    }
    if memoires
        .iter()
        .any(|m| m.chemin("factory/design.md").is_file())
    {
        let design: Vec<String> = SORTES[3..]
            .iter()
            .map(|(sorte, nom, _)| Ok(format!("{nom}: {}", prochain(sorte)?)))
            .collect::<Result<_, Erreur>>()?;
        texte += &format!("{}\n", design.join(" · "));
    }
    for req in reqs {
        let sorte = req.strip_prefix("REQ-").and_then(sorte_des_ac);
        let sorte = sorte.ok_or_else(usage)?;
        texte += &format!("{req}: prochain AC {}\n", prochain(&sorte)?);
    }
    Ok(texte)
}

fn usage() -> Erreur {
    Erreur::refus(USAGE)
}

/// La sorte des AC de la REQ de ce numéro, écrit en chiffres.
fn sorte_des_ac(req: &str) -> Option<String> {
    let chiffres = !req.is_empty() && req.bytes().all(|b| b.is_ascii_digit());
    let req: u32 = chiffres.then(|| req.parse().ok())??;
    Some(format!("AC-{req:03}"))
}

fn numero(sorte: &str, n: u32) -> String {
    if sorte.starts_with("AC-") {
        format!("{sorte}-{n}")
    } else {
        format!("{sorte}-{n:03}")
    }
}

fn nom_affiche(sorte: &str) -> String {
    match sorte.strip_prefix("AC-") {
        Some(req) => format!("REQ-{req}"),
        None => SORTES
            .iter()
            .find(|(s, ..)| *s == sorte)
            .map_or(sorte, |(_, nom, _)| nom)
            .into(),
    }
}

/// Le dernier numéro pris : le plus grand du compteur et des fichiers.
fn dernier(memoires: &[&Memoire], compteur: &Compteur, sorte: &str) -> Result<u32, Erreur> {
    let retenu = compteur.get(sorte).copied().unwrap_or(0);
    Ok(retenu.max(dans_les_fichiers(memoires, sorte)?))
}

fn dans_les_fichiers(memoires: &[&Memoire], sorte: &str) -> Result<u32, Erreur> {
    let ac = sorte.starts_with("AC-");
    let fichiers = SORTES
        .iter()
        .find(|(s, ..)| *s == sorte)
        .map_or(SPEC, |(.., fichiers)| fichiers);
    let prefixe = format!("{sorte}-");
    let mut plus_grand = 0;
    for memoire in memoires {
        for fichier in fichiers {
            let texte = lire(memoire, fichier)?;
            let numeros = texte.match_indices(&prefixe).filter_map(|(i, _)| {
                // « AC-014 » n'est pas le composant 14.
                if !ac && texte[..i].ends_with(|c: char| c.is_ascii_alphabetic()) {
                    return None;
                }
                let suite = &texte[i + prefixe.len()..];
                let fin = suite.find(|c: char| !c.is_ascii_digit());
                suite[..fin.unwrap_or(suite.len())].parse::<u32>().ok()
            });
            plus_grand = numeros.fold(plus_grand, u32::max);
        }
    }
    Ok(plus_grand)
}

/// Un fichier de `factory/`, vide s'il n'est pas là.
fn lire(memoire: &Memoire, fichier: &str) -> Result<String, Erreur> {
    let chemin = memoire.chemin(&format!("factory/{fichier}"));
    match fs::read(&chemin) {
        Ok(octets) => Ok(String::from_utf8_lossy(&octets).into_owned()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(Erreur::Panne(format!(
            "Impossible de lire {} : {e}. Aucun numéro n'est donné.",
            chemin.display()
        ))),
    }
}

fn verrouiller(principale: &Memoire) -> Result<File, Erreur> {
    principale.preparer()?;
    fs::create_dir_all(principale.chemin("factory"))?;
    Ok(principale.attendre_verrou(VERROU)?)
}

fn lire_compteur(principale: &Memoire) -> Result<Compteur, Erreur> {
    let illisible = |cause: String| {
        Erreur::Panne(format!(
            "Impossible de lire le compteur {}/{COMPTEUR} : {cause}. Aucun numéro n'est donné.",
            principale.projet().join(memoire::DOSSIER).display()
        ))
    };
    match principale.lire(COMPTEUR) {
        Ok(Some(texte)) => serde_json::from_str(&texte).map_err(|e| illisible(e.to_string())),
        Ok(None) => Ok(Compteur::new()),
        Err(e) => Err(illisible(e.to_string())),
    }
}

fn ecrire_compteur(principale: &Memoire, compteur: &Compteur) -> Result<(), Erreur> {
    let texte = serde_json::to_string(compteur).map_err(io::Error::from)?;
    principale.ecrire(COMPTEUR, &texte, 0o644)?;
    Ok(())
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::fs;

    use super::*;
    use crate::memoire_de_test;

    fn ecrire(memoire: &Memoire, fichier: &str, texte: &str) {
        let chemin = memoire.chemin(&format!("factory/{fichier}"));
        fs::create_dir_all(chemin.parent().expect("dossier")).expect("mémoire");
        fs::write(chemin, texte).expect("fichier");
    }

    fn lancer(principale: &Memoire, locale: &Memoire, mots: &str) -> Result<String, Erreur> {
        let arguments: Vec<String> = mots.split_whitespace().map(String::from).collect();
        tenir(principale, locale, &arguments)
    }

    fn donne(memoire: &Memoire, mots: &str) -> String {
        lancer(memoire, memoire, mots).expect("numéros")
    }

    #[test]
    fn REQ089_AC1_chaque_sorte_est_reservee_dans_la_quantite_demandee() {
        let memoire = memoire_de_test("numeros-reserver");
        assert_eq!(
            donne(&memoire, "réserver T=3 REQ=1 DEC=1 AC-014=2 V=1 C=1 P=1"),
            "TÂCHE: T-001 T-002 T-003\n\
             REQ: REQ-001\n\
             DEC: DEC-001\n\
             REQ-014: AC-014-1 AC-014-2\n\
             VUE: V-001\n\
             COMPOSANT: C-001\n\
             PARCOURS: P-001\n"
        );
        assert_eq!(
            donne(&memoire, "réserver AC-014=1 T=1"),
            "REQ-014: AC-014-3\nTÂCHE: T-004\n"
        );
    }

    #[test]
    fn REQ089_AC1_un_numero_reserve_n_est_plus_donne_meme_la_copie_effacee() {
        let principale = memoire_de_test("numeros-repartir");
        let copie = memoire_de_test("numeros-repartir-copie");
        let premier = lancer(&principale, &copie, "réserver REQ=2").expect("copie");
        assert_eq!(premier, "REQ: REQ-001 REQ-002\n");
        fs::remove_dir_all(copie.chemin("")).expect("copie effacée");
        assert_eq!(donne(&principale, "réserver REQ=1"), "REQ: REQ-003\n");
    }

    #[test]
    fn REQ089_AC1_une_demande_invalide_ne_reserve_rien() {
        let memoire = memoire_de_test("numeros-invalides");
        for mots in [
            "réserver",
            "réserver T",
            "réserver T=0",
            "réserver T=-1",
            "réserver T=1001",
            "réserver X=1",
            "réserver AC-=1",
            "réserver AC-x=1",
            "réserver T=1 T=2",
            "réserver T=1 REQ=deux",
            "T=1",
            "REQ-",
            "REQ-abc",
        ] {
            let erreur = lancer(&memoire, &memoire, mots).expect_err(mots);
            assert!(
                erreur.to_string().starts_with("Usage : numeros.sh"),
                "{mots}"
            );
        }
        assert_eq!(donne(&memoire, "réserver T=1"), "TÂCHE: T-001\n");
    }

    #[test]
    fn REQ089_AC3_un_numero_utilise_sans_reservation_n_est_pas_redonne() {
        let memoire = memoire_de_test("numeros-fichiers");
        assert_eq!(
            donne(&memoire, "réserver T=1 REQ=1"),
            "TÂCHE: T-001\nREQ: REQ-001\n"
        );
        ecrire(&memoire, "plan.md", "### T-010 — écrite à la main\n");
        ecrire(&memoire, "spec-archive.md", "### REQ-020 — remplacé\n");
        assert_eq!(
            donne(&memoire, "réserver T=1 REQ=1"),
            "TÂCHE: T-011\nREQ: REQ-021\n"
        );
    }

    #[test]
    fn REQ089_AC3_les_fichiers_du_projet_et_de_la_copie_comptent_ensemble() {
        let principale = memoire_de_test("numeros-deux-memoires");
        let copie = memoire_de_test("numeros-deux-memoires-copie");
        ecrire(
            &copie,
            "plan.md",
            "### T-010 — écrite à la main dans la copie\n",
        );
        ecrire(
            &principale,
            "spec.md",
            "### REQ-020 — écrite dans le projet\n",
        );
        assert_eq!(
            lancer(&principale, &copie, "réserver T=1 REQ=1").expect("numéros"),
            "TÂCHE: T-011\nREQ: REQ-021\n"
        );
    }

    #[test]
    fn REQ089_AC3_relever_porte_le_compteur_aux_numeros_de_la_copie() {
        let principale = memoire_de_test("numeros-relever");
        let copie = memoire_de_test("numeros-relever-copie");
        ecrire(&copie, "plan.md", "### T-007 — faite\n");
        ecrire(&copie, "plan-archive.md", "### T-008 — archivée\n");
        ecrire(
            &copie,
            "spec.md",
            "### REQ-030\n- AC-014-7: a\n- AC-030-2: b\n",
        );
        ecrire(&copie, "spec-archive.md", "- AC-014-9: ancien\n");
        ecrire(&copie, "decisions.md", "### DEC-005\n");
        ecrire(&copie, "design.md", "### V-004 — vue\nP-002, C-003\n");
        ecrire(&copie, "design-system.md", "### C-006 — bouton\n");
        donne(&principale, "réserver DEC=9");

        relever(&principale, &copie).expect("relever");
        fs::remove_dir_all(copie.chemin("")).expect("copie effacée");

        assert_eq!(
            donne(
                &principale,
                "réserver T=1 REQ=1 DEC=1 AC-014=1 AC-030=1 V=1 C=1 P=1"
            ),
            "TÂCHE: T-009\n\
             REQ: REQ-031\n\
             DEC: DEC-010\n\
             REQ-014: AC-014-10\n\
             REQ-030: AC-030-3\n\
             VUE: V-005\n\
             COMPOSANT: C-007\n\
             PARCOURS: P-003\n"
        );
    }

    #[test]
    fn REQ089_AC4_sans_compteur_il_part_des_fichiers_et_des_archives() {
        let memoire = memoire_de_test("numeros-depart");
        ecrire(&memoire, "plan.md", "### T-002 — a\n");
        ecrire(&memoire, "plan-archive.md", "### T-005 — b\n");
        ecrire(&memoire, "spec.md", "### REQ-003\n- AC-003-2: a\n");
        ecrire(&memoire, "spec-archive.md", "- AC-003-4: ancien\n");
        ecrire(&memoire, "decisions.md", "### DEC-002\n");
        // « AC-014-1 » n'est pas le composant 14.
        ecrire(&memoire, "design.md", "### V-002\nC-002 · AC-014-1\n");
        ecrire(&memoire, "design-archive.md", "P-007\n");
        let montre = "TÂCHE: T-006\n\
                      REQ: REQ-004\n\
                      DEC: DEC-003\n\
                      VUE: V-003 · COMPOSANT: C-003 · PARCOURS: P-008\n\
                      REQ-003: prochain AC AC-003-5\n";
        assert_eq!(donne(&memoire, "REQ-003"), montre);
        // Montrer ne réserve rien.
        assert_eq!(donne(&memoire, "REQ-003"), montre);
        assert!(!memoire.chemin(COMPTEUR).exists());
        assert_eq!(donne(&memoire, "réserver T=1"), "TÂCHE: T-006\n");
        // Le compteur compte aussi dans ce qui est montré ; sans design, pas de ligne VUE.
        fs::remove_file(memoire.chemin("factory/design.md")).expect("design");
        assert_eq!(
            donne(&memoire, ""),
            "TÂCHE: T-007\nREQ: REQ-004\nDEC: DEC-003\n"
        );
    }

    #[test]
    fn REQ089_AC4_un_compteur_illisible_arrete_sans_donner_de_numero() {
        let memoire = memoire_de_test("numeros-illisible");
        for abime in ["pas du JSON", "", "{\"T\": -1}"] {
            ecrire(&memoire, "numeros.json", abime);
            for mots in ["", "réserver T=1"] {
                let erreur = lancer(&memoire, &memoire, mots).expect_err(abime);
                let message = erreur.to_string();
                assert!(message.contains("numeros.json"), "{message}");
                assert!(message.contains("Aucun numéro n'est donné"), "{message}");
            }
            assert!(relever(&memoire, &memoire).is_err());
            assert_eq!(
                fs::read_to_string(memoire.chemin(COMPTEUR)).expect("compteur"),
                abime
            );
        }
    }
}
