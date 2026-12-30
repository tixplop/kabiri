//! Le travail fini d'une demande amené dans le projet. Si le projet a changé depuis le départ du
//! ticket, il est d'abord réuni avec lui dans la copie, puis vérifié par Kabiri : version,
//! installation, suite complète et lint, sans session (DEC-065).

use std::fs::{self, File};
use std::future::Future;
use std::path::Path;
use std::process::Output;
use std::sync::Arc;

use tokio::time::sleep;

use super::{PAS, Traitement, hors_des_requetes, nettoyer, reporter};
use crate::activites::Reservation;
use crate::copie::Copie;
use crate::fusion::{self, Etat, Moment, bout};
use crate::memoire::Memoire;
use crate::retour::{self, Retour};
use crate::suivi::{self, Contexte};
use crate::tickets::{self, Erreur};

/// Le code de `suite.sh` quand une autre suite tient la copie.
const SUITE_OCCUPEE: i32 = 75;

/// Pourquoi le travail n'est pas arrivé dans le projet.
enum Issue {
    /// L'humain a arrêté le ticket, ou Kabiri s'arrête.
    Arret,
    Bloque(String),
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

/// Réunit le projet avec le travail du ticket et le commite ; un conflit annule tout.
fn reunir(copie: &Copie, projet: &Path, id: u64, scripts: &Path) -> Result<(), Issue> {
    let conflits = fusion::reunir(copie, projet, id, scripts)?;
    if !conflits.is_empty() {
        fusion::reprendre(copie, id)?;
        let noms: Vec<String> = conflits.into_iter().map(|c| c.nom).collect();
        return Err(Issue::Bloque(format!(
            "il reste un conflit après la fusion : {}. Remets le ticket dans « Prêt » pour réessayer.",
            retour::cinq(&noms)
        )));
    }
    if let Err(e) = fusion::valider(copie, id, scripts) {
        fusion::reprendre(copie, id)?;
        return Err(e.into());
    }
    Ok(())
}

/// Écrit l'étape « Fusion » au suivi du ticket ; faux s'il la refuse, comme un suivi commencé
/// avant elle.
fn noter_l_etape(du_ticket: &Memoire, statut: &str, moment: &Moment) -> bool {
    let detail = fusion::detail(moment);
    let demande = ["étape", "fusion", statut, &detail].map(String::from);
    suivi::tenir(du_ticket, &Contexte::de_l_environnement(), &demande).is_ok()
}

/// Finit l'étape et referme le suivi que la session avait clos.
fn fermer_l_etape(copie: &Copie, id: u64, statut: &str, moment: &Moment, fin: &str) {
    if let Some(du_ticket) = copie.memoire_de(id)
        && noter_l_etape(&du_ticket, statut, moment)
    {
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
        let issue = self.integrer(reservation, &copie, id).await;
        // Kabiri s'arrête : le ticket reste « fini » et sera repris au lancement suivant. Un
        // travail déjà arrivé est rangé quand même.
        if issue.is_err() && self.claude.arrete() {
            return;
        }
        match issue {
            Ok(()) => {
                drop(verrou);
                return self.ranger(&copie, id);
            }
            Err(Issue::Arret) => {
                // Le suivi reste ouvert : l'arrêt le ferme.
                if let Some(du_ticket) = copie.memoire_de(id) {
                    noter_l_etape(&du_ticket, "échec", &Moment::Echec);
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
        nettoyer(&copie);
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
                self.pas(reservation, copie, move |copie, projet| {
                    reunir(copie, projet, id, &scripts)
                })
                .await?;
                deja_reunie = true;
                continue;
            }
            if fusion::a_verifier(copie, id)? && verifie != Some(bout(copie, id)?) {
                let conflits = fusion::resultat(copie, id)?.map(|f| f.conflits);
                self.etape(copie, id, &Moment::Suite(&conflits.unwrap_or_default()));
                self.verifier(reservation, copie, id).await?;
                verifie = Some(bout(copie, id)?);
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
            let retour = hors_des_requetes(move || Ok(retour::ramener(&ici, memoire.projet(), id)))
                .await?
                .map_err(|b| Issue::Bloque(b.to_string()))?;
            if retour == Retour::Ramene {
                return Ok(());
            }
        }
    }

    /// Montre l'étape « Fusion » en cours.
    fn etape(&self, copie: &Copie, id: u64, moment: &Moment) {
        if let Some(du_ticket) = copie.memoire_de(id) {
            noter_l_etape(&du_ticket, "en-cours", moment);
        }
    }

    /// Version alignée, dépendances installées, suite complète et lint verts sur le commit exact
    /// de la branche du ticket, sans fichier modifié.
    async fn verifier(
        &self,
        reservation: &Reservation,
        copie: &Arc<Copie>,
        id: u64,
    ) -> Result<(), Issue> {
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
        let sortie = loop {
            let sortie = self.lancer(reservation, id, "suite.sh", &[]).await?;
            if sortie.status.code() != Some(SUITE_OCCUPEE) {
                break sortie;
            }
            self.surveiller(reservation, sleep(PAS)).await?;
        };
        let code = copie.code();
        // Sans cette ligne, la suite n'a pas tourné.
        let lancee = String::from_utf8_lossy(&sortie.stdout)
            .lines()
            .any(|l| l.starts_with("SUITE: "));
        if !lancee {
            return Err(fusion_echouee(&message_de(&sortie)));
        }
        if !sortie.status.success() {
            let journal = Memoire::de(&code).chemin("factory/full-test.log");
            let journal = fs::read(journal).unwrap_or_default();
            // `suite.sh` ne lance le lint que les tests verts.
            let lint = String::from_utf8_lossy(&journal)
                .lines()
                .any(|l| l == "--- lint");
            let quoi = if lint {
                "le contrôle du code (lint) échoue"
            } else {
                "la suite complète échoue"
            };
            return Err(Issue::Bloque(format!(
                "{quoi} encore après la fusion et deux corrections. Remets le ticket dans « Prêt » : Kabiri essaiera encore, deux fois au plus."
            )));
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
        Ok(())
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
    use std::process::ExitStatus;
    use std::time::Instant;

    use serde_json::json;

    use super::*;
    use crate::activites::Activites;
    use crate::claude::Claude;
    use crate::questions::Sujet;
    use crate::tickets::{Statut, Ticket};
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

    #[tokio::test]
    async fn REQ094_AC3_un_arret_demande_pendant_le_retour_ne_jette_pas_un_retour_reussi() {
        let dossier = crate::dossier_de_test("arret-pendant-le-retour");
        let projet = dossier.join("code");
        fs::create_dir_all(&projet).expect("projet");
        git(&projet, &["init", "--quiet", "--initial-branch=master"]);
        git(&projet, &["config", "user.name", "t"]);
        git(&projet, &["config", "user.email", "t@example.invalid"]);
        commiter(&projet, "socle");
        let projet = projet.canonicalize().expect("chemin réel");
        let memoire = Arc::new(Memoire::ouvrir(&projet).expect("mémoire"));
        let ticket = json!({"id": 1, "type": "demande", "texte": "tri", "statut": "en-cours",
            "local": false, "cree": "2026-01-01T00:00:00Z", "travail": "fini"});
        let ticket: Ticket = serde_json::from_value(ticket).expect("ticket");
        tickets::modifier(&memoire, |kanban| {
            kanban.tickets.push(ticket);
            Ok(())
        })
        .expect("kanban");
        let copie = Copie::de(&projet, &dossier.join("etat"));
        let verrou = copie.occuper(1, true, None).expect("copie");
        commiter(&copie.code(), "tri.rs");

        // Le retour est retenu quand git écrit le fichier du ticket dans le projet.
        let temoin = |nom: &str| dossier.join(nom);
        let filtre = format!(
            "if [ \"$(pwd -P)\" = \"{}\" ]; then : >\"{}\"; until [ -e \"{}\" ] || [ ! -d \"{}\" ]; do sleep 0.02; done; fi; cat",
            projet.display(),
            temoin("retenu").display(),
            temoin("lacher").display(),
            dossier.display(),
        );
        git(&projet, &["config", "filter.retenu.smudge", &filtre]);
        fs::write(
            projet.join(".git/info/attributes"),
            "tri.rs filter=retenu\n",
        )
        .expect("filtre");

        let claude = Arc::new(Claude::new(
            "claude".into(),
            "kabiri".into(),
            dossier.clone(),
            memoire.clone(),
            None,
        ));
        let activites = Arc::new(Activites::new(memoire.clone(), claude.clone()));
        let etat = Arc::new(EtatDuTraitement::default());
        let traitement = Traitement::new(memoire.clone(), claude, etat, activites.clone());
        let reservation = activites.reserver(Sujet::Ticket(1)).expect("réservation");
        tokio::join!(traitement.amener(&reservation, copie, verrou, 1), async {
            let limite = Instant::now() + std::time::Duration::from_secs(5);
            while !temoin("retenu").exists() {
                assert!(Instant::now() < limite, "le retour n'a pas commencé");
                sleep(std::time::Duration::from_millis(10)).await;
            }
            assert!(activites.demander_l_arret(Sujet::Ticket(1)));
            fs::write(temoin("lacher"), "").expect("lâché");
        });

        let kanban = tickets::lire(&memoire).expect("kanban");
        assert_eq!(kanban.tickets[0].statut, Statut::Fait);
        assert_eq!(kanban.tickets[0].cause, None);
        assert!(projet.join("tri.rs").exists());
    }
}
