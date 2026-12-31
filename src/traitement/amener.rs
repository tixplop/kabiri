//! Le travail fini d'une demande amené dans le projet. Si le projet a changé depuis le départ du
//! ticket, il est d'abord réuni avec lui dans la copie, puis vérifié par Kabiri : version,
//! installation, suite complète et lint. Une session n'est ouverte que pour un conflit ou une
//! suite rouge (DEC-065).

use std::fs::{self, File};
use std::future::Future;
use std::path::Path;
use std::process::Output;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use tokio::sync::MutexGuard;
use tokio::time::sleep;

use super::{PAS, SANS_VERDICT, Traitement, hors_des_requetes, nettoyer, reporter};
use crate::activites::Reservation;
use crate::claude::Travail;
use crate::copie::{self, Copie};
use crate::fusion::{self, Etat, Moment, bout, demandes};
use crate::memoire::{self, Memoire};
use crate::retour::{self, Retour};
use crate::suivi::{self, Contexte};
use crate::tickets::{self, Erreur, Statut};
use crate::veille::Limite;

/// Le code de `suite.sh` quand une autre suite tient la copie.
const SUITE_OCCUPEE: i32 = 75;
/// Les sessions qui corrigent une suite rouge, au plus, pour une fusion.
const CORRECTIONS: u32 = 2;
/// Les dernières lignes du journal de la suite données à la session qui corrige.
const LIGNES_DU_JOURNAL: usize = 60;

/// Une suite ou un lint rouge : ce que dira le ticket, et ce que reçoit la correction.
struct Rouge {
    cause: String,
    echecs: String,
}

/// Pourquoi le travail n'est pas arrivé dans le projet.
enum Issue {
    /// L'humain a arrêté le ticket, ou Kabiri s'arrête.
    Arret,
    Bloque(String),
    /// La session de fusion s'est coupée, à la limite d'usage dite ou non, est restée bloquée
    /// (vrai), ou a fini sans verdict.
    Coupee(String, Option<Limite>, bool),
}

/// La cause d'un échec technique de la fusion.
fn fusion_echouee(message: &str) -> Issue {
    Issue::Bloque(format!(
        "la fusion avec le projet a échoué : {}. Remets le ticket dans « Prêt » pour réessayer.",
        message.trim().trim_end_matches('.')
    ))
}

impl From<Erreur> for Issue {
    fn from(e: Erreur) -> Self {
        fusion_echouee(&e.to_string())
    }
}

/// Le code de `timeout` quand la limite de temps est atteinte.
const LIMITE_DE_TEMPS: i32 = 124;

/// Pourquoi un script a échoué : sa limite de temps, sinon la dernière ligne qu'il a écrite.
fn message_de(sortie: &Output) -> String {
    let derniere = |texte: &[u8]| {
        let texte = String::from_utf8_lossy(texte);
        let ligne = texte.lines().map(str::trim).rfind(|l| !l.is_empty());
        ligne.map(|l| l.trim_start_matches("ERREUR: ").to_string())
    };
    let code = sortie.status.code();
    if code == Some(LIMITE_DE_TEMPS) {
        return "limite de temps atteinte".into();
    }
    derniere(&sortie.stderr)
        .or_else(|| derniere(&sortie.stdout))
        .unwrap_or_else(|| match code {
            Some(code) => format!("code de sortie {code}"),
            None => "arrêté par un signal".into(),
        })
}

/// Commite la réunion, sauf s'il y reste un conflit.
fn valider(copie: &Copie, id: u64, scripts: &Path) -> Result<(), Issue> {
    let restent = fusion::valider_sans_conflit(copie, id, scripts)?;
    if !restent.is_empty() {
        return Err(Issue::Bloque(format!(
            "il reste un conflit après la fusion : {}. Remets le ticket dans « Prêt » pour réessayer.",
            retour::cinq(&restent)
        )));
    }
    Ok(())
}

/// Les noms des tests en échec, d'après les rapports JUnit de ce dossier, chacun une fois.
fn tests_en_echec(rapports: &Path) -> Vec<String> {
    let mut fichiers: Vec<_> = fs::read_dir(rapports)
        .into_iter()
        .flatten()
        .filter_map(|entree| Some(entree.ok()?.path()))
        .filter(|chemin| chemin.extension().is_some_and(|e| e == "xml"))
        .collect();
    fichiers.sort();
    let mut noms: Vec<String> = Vec::new();
    for fichier in fichiers {
        let texte = fs::read_to_string(fichier).unwrap_or_default();
        for cas in texte.split("<testcase ").skip(1) {
            let cas = cas.split("</testcase>").next().unwrap_or_default();
            if !cas.contains("<failure") && !cas.contains("<error") {
                continue;
            }
            let cas = format!(" {cas}");
            let Some((_, suite)) = cas.split_once(" name=\"") else {
                continue;
            };
            let mut nom = suite.split('"').next().unwrap_or_default().to_string();
            // « & » en dernier : il ne doit pas former une autre entité.
            for (entite, caractere) in [
                ("&lt;", "<"),
                ("&gt;", ">"),
                ("&quot;", "\""),
                ("&apos;", "'"),
                ("&#39;", "'"),
                ("&amp;", "&"),
            ] {
                nom = nom.replace(entite, caractere);
            }
            if !noms.contains(&nom) {
                noms.push(nom);
            }
        }
    }
    noms
}

/// Ce que dit une suite rouge, d'après son journal et ses rapports, dans la copie `code`.
fn rouge(code: &Path) -> Rouge {
    let journal = Memoire::de(code).chemin("factory/full-test.log");
    let journal = String::from_utf8_lossy(&fs::read(journal).unwrap_or_default()).into_owned();
    // `suite.sh` ne lance le lint que les tests verts.
    let lint = journal.lines().any(|l| l == "--- lint");
    let tests = if lint {
        Vec::new()
    } else {
        tests_en_echec(&code.join(".test-data/junit"))
    };
    let quoi = if lint {
        "le contrôle du code (lint) échoue".to_string()
    } else if tests.is_empty() {
        "la suite complète échoue".to_string()
    } else {
        "des tests échouent".to_string()
    };
    let liste = if tests.is_empty() {
        String::new()
    } else {
        format!(" : {}", retour::cinq(&tests))
    };
    let lignes: Vec<&str> = journal.lines().collect();
    let fin = lignes[lignes.len().saturating_sub(LIGNES_DU_JOURNAL)..].join("\n");
    Rouge {
        cause: format!(
            "{quoi} encore après la fusion et deux corrections{liste}. Remets le ticket dans « Prêt » : Kabiri essaiera encore, deux fois au plus."
        ),
        echecs: format!(
            "{quoi}.\n\n{}\n\nFin du journal de la suite :\n\n{fin}\n",
            tests.join("\n")
        ),
    }
}

/// Écrit l'étape « Fusion » au suivi du ticket, qui la refuse s'il a été commencé avant elle.
/// `session` compte dans son coût, même alors.
fn noter_l_etape(du_ticket: &Memoire, statut: &str, moment: &Moment, session: Option<&str>) {
    let detail = fusion::detail(moment);
    let demande = ["étape", "fusion", statut, &detail].map(String::from);
    let mut contexte = Contexte::de_l_environnement();
    if let Some(session) = session {
        contexte.session = session.to_string();
    }
    let _ = suivi::tenir(du_ticket, &contexte, &demande);
}

/// Finit l'étape et referme le suivi que la session avait clos.
fn fermer_l_etape(copie: &Copie, id: u64, statut: &str, moment: &Moment, fin: &str) {
    if let Some(du_ticket) = copie.memoire_de(id) {
        noter_l_etape(&du_ticket, statut, moment, None);
        let demande = ["fin", fin].map(String::from);
        if let Err(e) = suivi::tenir(&du_ticket, &Contexte::de_l_environnement(), &demande) {
            eprintln!("Impossible de fermer le suivi du ticket #{id} : {e}");
        }
    }
}

impl Traitement {
    /// Amène le travail fini dans le projet, la copie tenue, fusion comprise ; puis range le
    /// ticket, ou le renvoie dans « À trier » avec ce qui bloque.
    pub(super) async fn amener(
        &self,
        reservation: &Reservation,
        copie: Copie,
        verrou: File,
        id: u64,
    ) {
        let copie = Arc::new(copie);
        // Tenu jusqu'au rangement : la note du retour est commune aux deux copies.
        let tour = self.attendre_son_tour(reservation, &copie, id).await;
        let issue = match tour {
            Some(_) => self.integrer(reservation, &copie, id).await,
            None => Err(Issue::Arret),
        };
        // Kabiri s'arrête : le ticket reste « fini » et sera repris au lancement suivant. Un
        // travail déjà arrivé est rangé quand même.
        if issue.is_err() && self.claude.arrete() {
            return;
        }
        // Le dossier de la session ne sert qu'à elle. Rendue à l'humain, `abandonner` l'efface.
        if issue.is_ok()
            && let Err(e) = demandes::effacer(&copie)
        {
            eprintln!("Impossible d'effacer le dossier de la fusion du ticket #{id} : {e}");
        }
        // Arrêté, le ticket l'abandonne de même, dans `Etat::arreter`.
        if matches!(issue, Err(Issue::Bloque(_)))
            && let Err(e) = fusion::abandonner(&copie, id)
        {
            eprintln!("Impossible d'annuler la fusion du ticket #{id} : {e}");
        }
        match issue {
            Ok(()) => {
                drop(verrou);
                // Le rangement nettoie les copies : pas pendant une préparation.
                let _seul = self.etat.projet.write().await;
                return self.ranger(&copie, id);
            }
            // Le suivi reste ouvert : le ticket sera repris.
            Err(Issue::Coupee(cause, limite, bloquee)) => {
                self.couper(id, &cause, limite, bloquee).await;
            }
            Err(Issue::Arret) => {
                // Le suivi reste ouvert : l'arrêt le ferme.
                if let Some(du_ticket) = copie.memoire_de(id) {
                    noter_l_etape(&du_ticket, "échec", &Moment::Echec, None);
                }
                if let Err(e) = self.etat.arreter(&self.memoire, id) {
                    self.interrompre(id, &e.to_string()).await;
                }
            }
            Err(Issue::Bloque(cause)) => {
                fermer_l_etape(&copie, id, "échec", &Moment::Echec, "échec");
                reporter(&self.memoire, &copie, id);
                self.retour_bloque(id, &cause);
            }
        }
        drop(verrou);
        let _seul = self.etat.projet.write().await;
        nettoyer(&copie);
    }

    /// Attend que la fusion d'un autre ticket soit finie, en le disant sur l'étape ; rien si
    /// l'arrêt est demandé pendant ce temps.
    async fn attendre_son_tour(
        &self,
        reservation: &Reservation,
        copie: &Copie,
        id: u64,
    ) -> Option<MutexGuard<'_, ()>> {
        let tour = match self.etat.fusion.try_lock() {
            Ok(tour) => tour,
            Err(_) => {
                let autre = self.etat.en_fusion.load(Ordering::Relaxed);
                self.etape(copie, id, &Moment::Attente(autre));
                reservation.attendre(self.etat.fusion.lock()).await?
            }
        };
        self.etat.en_fusion.store(id, Ordering::Relaxed);
        Some(tour)
    }

    /// Ramène le travail ; tant que le projet a changé, fusionne et vérifie d'abord.
    async fn integrer(
        &self,
        reservation: &Reservation,
        copie: &Arc<Copie>,
        id: u64,
    ) -> Result<(), Issue> {
        // Une coupure a pu laisser une fusion à finir ou à annuler.
        self.pas(reservation, copie, move |copie, _| {
            Ok(fusion::reprendre(copie, id)?)
        })
        .await?;
        let mut deja_reunie = false;
        let mut verifie = None;
        loop {
            // Avant la suite, et à chaque nouvel état du projet.
            let etat = self
                .pas(reservation, copie, move |copie, projet| {
                    retour::controler(copie, projet, id)
                        .map_err(|b| Issue::Bloque(b.to_string()))?;
                    Ok(fusion::etat(copie, projet, id)?)
                })
                .await?;
            if etat != Etat::Inchange {
                let moment = if deja_reunie {
                    Moment::Recommence
                } else {
                    Moment::Reunion
                };
                self.etape(copie, id, &moment);
                let scripts = self.claude.scripts();
                let conflits = self
                    .pas(reservation, copie, move |copie, projet| {
                        Ok(fusion::reunir(copie, projet, id, &scripts)?)
                    })
                    .await?;
                if !conflits.is_empty() {
                    let mut noms: Vec<String> = Vec::new();
                    for conflit in conflits {
                        if !noms.contains(&conflit.nom) {
                            noms.push(conflit.nom);
                        }
                    }
                    let moment = Moment::Conflit(&noms);
                    self.session_de_fusion(reservation, copie, id, &moment, None)
                        .await?;
                }
                let scripts = self.claude.scripts();
                self.pas(reservation, copie, move |copie, _| {
                    valider(copie, id, &scripts)
                })
                .await?;
                deja_reunie = true;
                continue;
            }
            if fusion::a_verifier(copie, id)? && verifie != Some(bout(copie, id)?) {
                let conflits = fusion::resultat(copie, id)?.map(|f| f.conflits);
                let conflits = conflits.unwrap_or_default();
                self.etape(copie, id, &Moment::Suite(&conflits));
                match self.verifier(reservation, copie, id).await? {
                    None => verifie = Some(bout(copie, id)?),
                    Some(rouge) => {
                        let faites = fusion::corrections(copie, id)?;
                        if faites >= CORRECTIONS {
                            return Err(Issue::Bloque(rouge.cause));
                        }
                        let moment = Moment::Correction(&conflits, faites + 1);
                        self.corriger(reservation, copie, id, &moment, rouge.echecs)
                            .await?;
                    }
                }
                // Le projet a pu changer pendant la suite.
                continue;
            }
            match fusion::resultat(copie, id)? {
                Some(f) => {
                    fermer_l_etape(copie, id, "fait", &Moment::Finie(&f.conflits), "terminé")
                }
                None => fermer_l_etape(copie, id, "ignorée", &Moment::Inchange, "terminé"),
            }
            // Hors de `surveiller` : un arrêt demandé pendant le retour ne le défait pas. À
            // fusionner, l'étape suivante le voit.
            let (ici, memoire) = (copie.clone(), self.memoire.clone());
            let seul = self.etat.projet.write().await;
            let retour = hors_des_requetes(move || Ok(retour::ramener(&ici, memoire.projet(), id)))
                .await?
                .map_err(|b| Issue::Bloque(b.to_string()))?;
            drop(seul);
            if retour == Retour::Ramene {
                return Ok(());
            }
        }
    }

    /// Montre l'étape « Fusion » en cours.
    fn etape(&self, copie: &Copie, id: u64, moment: &Moment) {
        if let Some(du_ticket) = copie.memoire_de(id) {
            noter_l_etape(&du_ticket, "en-cours", moment, None);
        }
    }

    /// Fait corriger la suite rouge par une session, puis commite ce qu'elle a changé.
    async fn corriger(
        &self,
        reservation: &Reservation,
        copie: &Arc<Copie>,
        id: u64,
        moment: &Moment<'_>,
        echecs: String,
    ) -> Result<(), Issue> {
        // Ce que la suite a laissé ne doit pas partir dans le commit de la correction.
        self.pas(reservation, copie, move |copie, _| {
            Ok(fusion::remettre_au_bout(copie, id)?)
        })
        .await?;
        self.session_de_fusion(reservation, copie, id, moment, Some(echecs))
            .await?;
        self.pas(reservation, copie, move |copie, _| {
            Ok(fusion::commiter_la_correction(copie, id)?)
        })
        .await
    }

    /// Confie à une session un conflit, ou les échecs d'une suite ; rend la main quand elle se
    /// dit finie.
    async fn session_de_fusion(
        &self,
        reservation: &Reservation,
        copie: &Arc<Copie>,
        id: u64,
        moment: &Moment<'_>,
        echecs: Option<String>,
    ) -> Result<(), Issue> {
        self.pas(reservation, copie, move |copie, projet| {
            demandes::ecrire(copie, projet, id, echecs.as_deref())?;
            Ok(fusion::attendre_le_verdict(copie, id)?)
        })
        .await?;
        let session = memoire::uuid().map_err(|e| fusion_echouee(&e.to_string()))?;
        if let Some(du_ticket) = copie.memoire_de(id) {
            noter_l_etape(&du_ticket, "en-cours", moment, Some(&session));
        }
        // Une note illisible passe pour l'absence de verdict.
        let resolu = || fusion::resolu(copie, id).unwrap_or(false);
        let travail = Travail::Fusion { id };
        let du_ticket = (travail, session.as_str(), "/factory:fusion");
        let (fin, arretee) = self
            .mener_la_session(reservation, id, Some(copie), du_ticket, resolu)
            .await;
        reporter(&self.memoire, copie, id);
        if arretee || self.claude.arrete() {
            return Err(Issue::Arret);
        }
        let kanban = tickets::lire(&self.memoire)?;
        let ticket = kanban.trouver(id)?;
        // La session a dit le ticket bloqué : il est déjà dans « À trier ».
        if ticket.statut != Statut::EnCours {
            return Err(Issue::Bloque(ticket.cause.clone().unwrap_or_default()));
        }
        if resolu() {
            return Ok(());
        }
        let cause = if fin.reussie {
            SANS_VERDICT.to_string()
        } else {
            fin.cause
        };
        Err(Issue::Coupee(cause, fin.limite, fin.blocage.is_some()))
    }

    /// Version alignée, dépendances installées, suite complète et lint verts sur le commit exact
    /// de la branche du ticket, sans fichier modifié ; rend ce qui est rouge, sinon rien.
    async fn verifier(
        &self,
        reservation: &Reservation,
        copie: &Arc<Copie>,
        id: u64,
    ) -> Result<Option<Rouge>, Issue> {
        // Une coupure a pu laisser la version à moitié écrite.
        self.pas(reservation, copie, move |copie, _| {
            Ok(fusion::remettre_au_bout(copie, id)?)
        })
        .await?;
        for (script, arguments) in [
            ("version.sh", &["aligner"][..]),
            ("commande.sh", &["--lancer", "install"]),
        ] {
            let sortie = self.lancer(reservation, id, script, arguments).await?;
            if !sortie.status.success() {
                return Err(fusion_echouee(&message_de(&sortie)));
            }
        }
        let verifie = bout(copie, id)?;
        let code = copie.code();
        // Des rapports d'un passage précédent diraient en échec des tests qui ne le sont plus.
        copie::effacer(&code.join(".test-data/junit")).map_err(Erreur::from)?;
        let sortie = loop {
            let sortie = self.lancer(reservation, id, "suite.sh", &[]).await?;
            if sortie.status.code() != Some(SUITE_OCCUPEE) {
                break sortie;
            }
            self.surveiller(reservation, sleep(PAS)).await?;
        };
        // Sans cette ligne, la suite n'a pas tourné.
        let lancee = String::from_utf8_lossy(&sortie.stdout)
            .lines()
            .any(|l| l.starts_with("SUITE: "));
        if !lancee {
            return Err(fusion_echouee(&message_de(&sortie)));
        }
        if !sortie.status.success() {
            return Ok(Some(rouge(&code)));
        }
        let modifies = tickets::non_commites(&code)?;
        if !modifies.is_empty() {
            // Le journal vert ferait passer l'essai suivant sans suite ni lint.
            Memoire::de(&code)
                .supprimer("factory/full-test.log")
                .map_err(Erreur::from)?;
            return Err(fusion_echouee(&format!(
                "la suite complète a modifié la copie : {}",
                retour::cinq(&modifies)
            )));
        }
        if tickets::dernier_commit(&code)? != Some(verifie) {
            return Err(fusion_echouee(
                "la suite complète a changé le commit de la copie",
            ));
        }
        Ok(None)
    }

    /// Lance ce script de la factory dans la copie, au nom du ticket.
    async fn lancer(
        &self,
        reservation: &Reservation,
        id: u64,
        script: &str,
        arguments: &[&str],
    ) -> Result<Output, Issue> {
        let commande = self.claude.executer(id, script, arguments);
        let sortie = self.surveiller(reservation, commande).await?;
        sortie.map_err(|e| fusion_echouee(&e.to_string()))
    }

    /// Un travail sur la copie et le projet, hors des fils qui servent les requêtes.
    async fn pas<T: Send + 'static>(
        &self,
        reservation: &Reservation,
        copie: &Arc<Copie>,
        travail: impl FnOnce(&Copie, &Path) -> Result<T, Issue> + Send + 'static,
    ) -> Result<T, Issue> {
        let (copie, memoire) = (copie.clone(), self.memoire.clone());
        let fait = hors_des_requetes(move || Ok(travail(&copie, memoire.projet())));
        self.surveiller(reservation, fait)
            .await?
            .map_err(Issue::from)?
    }

    /// Mène une étape jusqu'à sa fin ; l'arrêt demandé, plus rien n'est lancé.
    async fn surveiller<T>(
        &self,
        reservation: &Reservation,
        etape: impl Future<Output = T>,
    ) -> Result<T, Issue> {
        let (fait, arretee) = reservation.mener(etape).await;
        if arretee || self.claude.arrete() {
            return Err(Issue::Arret);
        }
        Ok(fait)
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::os::unix::process::ExitStatusExt;
    use std::path::PathBuf;
    use std::process::ExitStatus;
    use std::time::{Duration, Instant};

    use serde_json::json;

    use super::*;
    use crate::activites::Activites;
    use crate::claude::Claude;
    use crate::questions::Sujet;
    use crate::tickets::{EtatTravail, Statut, Ticket};
    use crate::traitement::Etat as EtatDuTraitement;

    fn git(dossier: &Path, args: &[&str]) {
        tickets::git_reussi(dossier, args).expect("git");
    }

    fn commiter(dossier: &Path, nom: &str) {
        fs::write(dossier.join(nom), nom).expect("fichier");
        git(dossier, &["add", "-A"]);
        git(dossier, &["commit", "--quiet", "-m", nom]);
    }

    #[test]
    fn REQ091_AC2_un_script_en_echec_dit_pourquoi_en_francais() {
        let sortie = |statut: i32, stdout: &str| Output {
            status: ExitStatus::from_raw(statut),
            stdout: stdout.into(),
            stderr: Vec::new(),
        };
        // Le code de sortie est dans l'octet haut ; en bas, le signal.
        for (statut, ecrit, attendu) in [
            (124 << 8, "", "limite de temps atteinte"),
            (124 << 8, "téléchargement\n", "limite de temps atteinte"),
            (1 << 8, "ERREUR: réseau coupé\n\n", "réseau coupé"),
            (2 << 8, "", "code de sortie 2"),
            (9, "", "arrêté par un signal"),
        ] {
            assert_eq!(
                message_de(&sortie(statut, ecrit)),
                attendu,
                "{statut} {ecrit:?}"
            );
        }
    }

    #[test]
    fn REQ093_AC9_les_tests_en_echec_sont_lus_dans_les_rapports() {
        let dossier = crate::dossier_de_test("rapports-en-echec");
        fs::write(
            dossier.join("a.xml"),
            r#"<testsuites><testsuite><testcase name="vert" time="1"/>
<testcase classname="x" name="trie &quot;a&quot; &amp;lt; b" time="1"><failure message="x"/></testcase>
<testcase name="casse"><error/></testcase>
<testcase name="instable"><flakyFailure/></testcase></testsuite></testsuites>"#,
        )
        .expect("rapport");
        fs::write(
            dossier.join("b.xml"),
            r#"<testcase name="casse"><failure/></testcase>"#,
        )
        .expect("rapport");
        fs::write(
            dossier.join("c.txt"),
            r#"<testcase name="autre"><failure/>"#,
        )
        .expect("texte");
        assert_eq!(tests_en_echec(&dossier), ["trie \"a\" &lt; b", "casse"]);
        assert_eq!(
            tests_en_echec(&dossier.join("absent")),
            Vec::<String>::new()
        );
    }

    const RETENU: &str = "retenu";
    const LACHER: &str = "lacher";

    /// Un projet et son traitement ; des tickets en cours, finis, chacun dans sa copie.
    struct Banc {
        dossier: PathBuf,
        projet: PathBuf,
        memoire: Arc<Memoire>,
        etat: Arc<EtatDuTraitement>,
        activites: Arc<Activites>,
        traitement: Traitement,
    }

    impl Banc {
        fn new(nom: &str) -> Self {
            let dossier = crate::dossier_de_test(nom);
            let projet = dossier.join("code");
            fs::create_dir_all(&projet).expect("projet");
            git(&projet, &["init", "--quiet", "--initial-branch=master"]);
            git(&projet, &["config", "user.name", "t"]);
            git(&projet, &["config", "user.email", "t@example.invalid"]);
            commiter(&projet, "socle");
            let projet = projet.canonicalize().expect("chemin réel");
            let memoire = Arc::new(Memoire::ouvrir(&projet).expect("mémoire"));
            // Aucune session ne doit aboutir.
            let claude = Arc::new(Claude::new(
                "false".into(),
                "kabiri".into(),
                Path::new(env!("CARGO_MANIFEST_DIR")).join("factory/plugin"),
                memoire.clone(),
                None,
            ));
            let activites = Arc::new(Activites::new(memoire.clone(), claude.clone()));
            let etat = Arc::new(EtatDuTraitement::default());
            let traitement =
                Traitement::new(memoire.clone(), claude, etat.clone(), activites.clone());
            Self {
                dossier,
                projet,
                memoire,
                etat,
                activites,
                traitement,
            }
        }

        fn ajouter(&self, ticket: serde_json::Value) {
            let ticket: Ticket = serde_json::from_value(ticket).expect("ticket");
            tickets::modifier(&self.memoire, |kanban| {
                kanban.tickets.push(ticket);
                Ok(())
            })
            .expect("kanban");
        }

        /// Un ticket en cours, fini dans sa copie, son suivi ouvert.
        fn finir(&self, id: u64) -> (Copie, File) {
            self.ajouter(json!({"id": id, "type": "demande", "texte": "tri",
                "statut": "en-cours", "local": false, "cree": "2026-01-01T00:00:00Z",
                "travail": "fini"}));
            let copie = Copie::de(&self.projet, &self.dossier.join("etat"));
            let (copie, verrou) = copie.reserver(id, true, None).expect("copie");
            let du_ticket = copie.memoire_de(id).expect("mémoire du ticket");
            tickets::ouvrir_commande(&du_ticket, "improve", &["tri".to_string()], Some("s"))
                .expect("suivi");
            (copie, verrou)
        }

        /// Retient le retour quand git écrit `tri.rs` dans le projet, jusqu'à `lacher`.
        fn retenir_le_retour(&self) {
            let temoin = |nom: &str| self.dossier.join(nom);
            let filtre = format!(
                "if [ \"$(pwd -P)\" = \"{}\" ]; then : >\"{}\"; until [ -e \"{}\" ] || [ ! -d \"{}\" ]; do sleep 0.02; done; fi; cat",
                self.projet.display(),
                temoin(RETENU).display(),
                temoin(LACHER).display(),
                self.dossier.display(),
            );
            git(&self.projet, &["config", "filter.retenu.smudge", &filtre]);
            fs::write(
                self.projet.join(".git/info/attributes"),
                "tri.rs filter=retenu\n",
            )
            .expect("filtre");
        }

        async fn retour_retenu(&self) {
            attendre("le retour commencé", || self.dossier.join(RETENU).exists()).await;
        }

        fn lacher(&self) {
            fs::write(self.dossier.join(LACHER), "").expect("lâché");
        }

        fn ticket(&self, id: u64) -> Ticket {
            let kanban = tickets::lire(&self.memoire).expect("kanban");
            kanban.trouver(id).expect("ticket").clone()
        }
    }

    impl Drop for Banc {
        /// Un test en échec ne laisse pas git retenu.
        fn drop(&mut self) {
            let _ = fs::write(self.dossier.join(LACHER), "");
        }
    }

    async fn attendre(quoi: &str, vrai: impl Fn() -> bool) {
        let limite = Instant::now() + Duration::from_secs(5);
        while !vrai() {
            assert!(Instant::now() < limite, "pas vu : {quoi}");
            sleep(Duration::from_millis(1)).await;
        }
    }

    /// Le statut et le détail de l'étape « Fusion » au suivi de la copie.
    fn etape_fusion(copie: &Copie, id: u64) -> (String, String) {
        let Some(du_ticket) = copie.memoire_de(id) else {
            return Default::default();
        };
        let suivi = tickets::suivi(&du_ticket);
        let etapes = suivi["etapes"].as_array().cloned().unwrap_or_default();
        let fusion = etapes.iter().find(|e| e["id"] == "fusion");
        let champ = |nom: &str| fusion.and_then(|e| e[nom].as_str()).unwrap_or_default();
        (champ("statut").to_string(), champ("detail").to_string())
    }

    /// Le ticket 1, fini avec un commit, retenu pendant son retour ; le ticket 2, fini sans
    /// commit, amené à ce moment-là. `ensuite` part quand le 2 dit qu'il attend.
    async fn deux_fusions(banc: &Banc, ensuite: impl AsyncFnOnce(&Copie)) {
        let (premiere, premier) = banc.finir(1);
        let (seconde, second) = banc.finir(2);
        commiter(&premiere.code(), "tri.rs");
        banc.retenir_le_retour();
        let reserver = |id| banc.activites.reserver_une_demande(id, 2).expect("place");
        let (une, deux) = (reserver(1), reserver(2));
        let (vue_1, vue_2) = (premiere.clone(), seconde.clone());
        tokio::join!(
            banc.traitement.amener(&une, premiere, premier, 1),
            async {
                banc.retour_retenu().await;
                banc.traitement.amener(&deux, seconde, second, 2).await;
            },
            async {
                let attente = (
                    "en-cours".to_string(),
                    "Attend la fin de la fusion de #1".into(),
                );
                attendre("l'attente du ticket 2", || {
                    etape_fusion(&vue_2, 2) == attente
                })
                .await;
                assert!(!etape_fusion(&vue_1, 1).1.starts_with("Attend"));
                ensuite(&vue_2).await;
            },
        );
    }

    #[tokio::test]
    async fn REQ091_AC5_REQ096_AC7_le_second_ticket_fini_attend_puis_fusionne_le_projet_a_jour() {
        let banc = Banc::new("deux-fusions");
        deux_fusions(&banc, async |_| {
            assert!(banc.etat.fusion.try_lock().is_err(), "le 1 tient son tour");
            assert_eq!(banc.ticket(2).statut, Statut::EnCours);
            // Pendant le retour, aucun départ.
            assert!(banc.etat.projet.try_read().is_err());
            banc.lacher();
        })
        .await;

        for id in [1, 2] {
            assert_eq!(banc.ticket(id).statut, Statut::Fait, "#{id}");
            assert_eq!(banc.ticket(id).cause, None, "#{id}");
        }
        assert!(banc.ticket(1).fusion.is_none());
        assert!(
            banc.ticket(2).fusion.is_some(),
            "réuni avec le travail du 1"
        );
        assert!(banc.projet.join("tri.rs").exists());
    }

    #[tokio::test]
    async fn REQ091_AC5_le_ticket_qui_attend_son_tour_peut_etre_arrete() {
        let banc = Banc::new("arret-pendant-l-attente");
        deux_fusions(&banc, async |_| {
            assert!(banc.activites.demander_l_arret(Sujet::Ticket(2)));
            attendre("le ticket 2 renvoyé", || {
                banc.ticket(2).statut == Statut::ATrier
            })
            .await;
            assert_eq!(banc.ticket(1).statut, Statut::EnCours, "le 1 est retenu");
            banc.lacher();
        })
        .await;

        assert_eq!(banc.ticket(1).statut, Statut::Fait);
        assert_eq!(banc.ticket(2).cause.as_deref(), Some(tickets::ARRETE));
        assert_eq!(banc.ticket(2).travail, Some(EtatTravail::Fini));
        assert!(banc.etat.fusion.try_lock().is_ok(), "verrou rendu");
    }

    #[tokio::test]
    async fn REQ096_AC7_un_depart_attend_la_fin_du_retour() {
        let mut banc = Banc::new("depart-pendant-le-retour");
        banc.traitement.delai = 0;
        std::fs::create_dir_all(banc.memoire.chemin("factory")).expect("dossier");
        banc.memoire
            .ecrire("factory/plan.md", "Produit: demo\n", 0o644)
            .expect("plan");
        git(&banc.projet, &["add", "-A"]);
        // Avec un sous-module, aucune copie (AC-086-9) : la demande se mène dans le projet, et
        // rien ne s'écrit dans le dossier d'état de l'utilisateur.
        let tete = tickets::dernier_commit(&banc.projet).expect("git");
        let module = format!("160000,{},module", tete.expect("commit"));
        git(
            &banc.projet,
            &["update-index", "--add", "--cacheinfo", &module],
        );
        fs::create_dir(banc.projet.join("module")).expect("sous-module");
        git(&banc.projet, &["commit", "--quiet", "-m", "plan"]);
        banc.ajouter(
            json!({"id": 1, "type": "demande", "texte": "tri", "statut": "prêt",
            "local": false, "cree": "2026-01-01T00:00:00Z", "pret": "2026-01-01T00:00:00Z"}),
        );
        // Un fichier que le retour en cours écrit.
        let ecrit = banc.projet.join("tri.rs");
        fs::write(&ecrit, "tri").expect("fichier");
        let retour = banc.etat.projet.try_write().expect("libre");

        let mut menes = tokio::task::JoinSet::new();
        tokio::join!(banc.traitement.avancer(&mut menes), async {
            sleep(Duration::from_millis(300)).await;
            assert_eq!(banc.ticket(1).statut, Statut::Pret);
            fs::remove_file(&ecrit).expect("retour fini");
            drop(retour);
            // Un retour ne commence pas avant que le ticket soit pris.
            attendre("le départ fini", || banc.etat.projet.try_write().is_ok()).await;
            assert_eq!(
                banc.ticket(1).statut,
                Statut::EnCours,
                "pris sous le verrou"
            );
        });
        menes.join_all().await;
    }

    #[tokio::test]
    async fn REQ014_AC1_une_tache_qui_panique_rend_sa_place_et_met_en_pause() {
        let banc = Banc::new("tache-qui-panique");
        banc.ajouter(
            json!({"id": 1, "type": "demande", "texte": "tri", "statut": "en-cours",
            "local": false, "cree": "2026-01-01T00:00:00Z"}),
        );
        let reservation = banc.activites.reserver_une_demande(1, 2).expect("place");
        let reservation = Arc::new(reservation);
        let traitement = banc.traitement.clone();
        let suite = async { panic!("panne voulue") };
        traitement.garder(reservation, 1, suite).await;

        assert_eq!(banc.activites.tickets_menes(), Vec::<u64>::new());
        assert!(banc.etat.en_pause(&banc.memoire));
        let cause = banc.ticket(1).cause;
        assert_eq!(
            cause.as_deref(),
            Some("Kabiri a rencontré une erreur interne")
        );
    }

    #[tokio::test]
    async fn REQ094_AC3_un_arret_demande_pendant_le_retour_ne_jette_pas_un_retour_reussi() {
        let banc = Banc::new("arret-pendant-le-retour");
        let (copie, verrou) = banc.finir(1);
        commiter(&copie.code(), "tri.rs");
        banc.retenir_le_retour();
        let reservation = banc
            .activites
            .reserver(Sujet::Ticket(1))
            .expect("réservation");
        tokio::join!(
            banc.traitement.amener(&reservation, copie, verrou, 1),
            async {
                banc.retour_retenu().await;
                assert!(banc.activites.demander_l_arret(Sujet::Ticket(1)));
                banc.lacher();
            }
        );

        assert_eq!(banc.ticket(1).statut, Statut::Fait);
        assert_eq!(banc.ticket(1).cause, None);
        assert!(banc.projet.join("tri.rs").exists());
    }
}
