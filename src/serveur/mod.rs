//! Serveur https de la page : pour ce poste, et pour le réseau quand un mot de passe est fixé.

mod api;
mod changements;
mod connexion;
mod page;
pub mod tls;

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum_server::tls_rustls::{RustlsConfig, from_tcp_rustls};
use tokio::signal::unix::{SignalKind, signal};
use tokio::task::JoinSet;

use crate::acces;
use crate::activites::Activites;
use crate::budget::{Budget, duree_reglee};
use crate::claude::Claude;
use crate::discussion::{self, Discussion};
use crate::memoire::Memoire;
use crate::questions;
use crate::traitement::{Etat, Traitement};
use changements::{Changements, Sources};

/// Intervalle de relecture du réglage d'accès.
const RELECTURE: Duration = Duration::from_millis(200);
/// Temps laissé à une connexion pour sa première requête, puis pour les en-têtes de chaque
/// requête ; la variable d'environnement, en millisecondes, le remplace dans les tests.
const DELAI_CONNEXION: Duration = Duration::from_secs(10);
const REGLAGE_DELAI_CONNEXION: &str = "KABIRI_DELAI_CONNEXION";

/// Ouvre le premier port libre à partir de `premier`.
pub fn ouvrir(premier: u16, reseau: bool) -> Result<(u16, Vec<TcpListener>), String> {
    for port in premier..=u16::MAX {
        match ouvrir_port(port, reseau) {
            Ok(ecoutes) => return Ok((port, ecoutes)),
            Err(e) if e.kind() == io::ErrorKind::AddrInUse => {}
            Err(e) => return Err(format!("Impossible d'ouvrir le port {port} : {e}")),
        }
    }
    Err(format!("Aucun port libre à partir de {premier}."))
}

/// Écoute sur le poste seul, ou, avec `reseau`, sur toutes ses adresses.
fn ouvrir_port(port: u16, reseau: bool) -> io::Result<Vec<TcpListener>> {
    let ecouter = |adresse: IpAddr| TcpListener::bind(SocketAddr::new(adresse, port));
    if !reseau {
        // `localhost` mène à 127.0.0.1 ou à ::1 : le port doit être libre sur les deux.
        let mut ecoutes = vec![ecouter(Ipv4Addr::LOCALHOST.into())?];
        match ecouter(Ipv6Addr::LOCALHOST.into()) {
            Ok(ecoute) => ecoutes.push(ecoute),
            Err(e) if e.kind() == io::ErrorKind::AddrInUse => return Err(e),
            // Poste sans IPv6.
            Err(_) => {}
        }
        return Ok(ecoutes);
    }
    let six = match ecouter(Ipv6Addr::UNSPECIFIED.into()) {
        Ok(ecoute) => Some(ecoute),
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => return Err(e),
        // Poste sans IPv6.
        Err(_) => None,
    };
    match ecouter(Ipv4Addr::UNSPECIFIED.into()) {
        Ok(quatre) => Ok(six.into_iter().chain([quatre]).collect()),
        // L'écoute IPv6 prend déjà les connexions IPv4.
        Err(e) if e.kind() == io::ErrorKind::AddrInUse && six.is_some() => {
            Ok(six.into_iter().collect())
        }
        Err(e) => Err(e),
    }
}

/// L'adresse du poste sur son réseau, s'il en a un.
pub fn adresse_du_poste() -> Option<IpAddr> {
    // Associer une socket UDP choisit l'interface de sortie, sans rien envoyer.
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

/// La demande d'arrêt : Ctrl+C, signal d'arrêt, ou terminal fermé. Les signaux sont pris en
/// compte dès l'appel, avant même d'attendre.
pub fn demande_d_arret() -> io::Result<impl Future<Output = ()>> {
    let mut interruption = signal(SignalKind::interrupt())?;
    let mut arret = signal(SignalKind::terminate())?;
    let mut raccrochage = signal(SignalKind::hangup())?;
    Ok(async move {
        tokio::select! {
            _ = interruption.recv() => {}
            _ = arret.recv() => {}
            _ = raccrochage.recv() => {}
        }
    })
}

/// Refuse le réseau dès que le mot de passe est retiré, même sur une connexion restée ouverte.
async fn filtrer_le_reseau(
    State(memoire): State<Arc<Memoire>>,
    ConnectInfo(appareil): ConnectInfo<SocketAddr>,
    requete: Request,
    suite: Next,
) -> Response {
    if appareil.ip().to_canonical().is_loopback() || acces::ouvert(&memoire) {
        suite.run(requete).await
    } else {
        (StatusCode::FORBIDDEN, "Accès au réseau fermé.").into_response()
    }
}

/// Sert la page sur les ports ouverts jusqu'à la demande d'arrêt, ouvre ou ferme le réseau
/// quand le mot de passe est fixé ou retiré, traite « Prêt », lit le budget, et arrête les
/// sessions Claude Code à la fin, même en erreur.
pub async fn servir(
    memoire: Arc<Memoire>,
    claude: Arc<Claude>,
    arret: impl Future<Output = ()>,
    port: u16,
    mut reseau: bool,
    mut ecoutes: Vec<TcpListener>,
    tls: RustlsConfig,
) -> io::Result<()> {
    let titres = claude.clone();
    tokio::spawn(async move { titres.titrer_les_tickets().await });
    let budget = Arc::new(Budget::default());
    let (lu, lecteur) = (budget.clone(), claude.clone());
    tokio::spawn(async move { lu.suivre(&lecteur).await });
    let etat = Arc::new(Etat::default());
    let activites = Arc::new(Activites::new(memoire.clone(), claude.clone()));
    // Avant le traitement : le suivi d'un atelier ou d'une construction interrompus est fermé.
    if let Err(e) = activites.clore_l_interrompu() {
        eprintln!("Impossible de fermer le suivi interrompu : {e}");
    }
    if let Err(e) = discussion::clore_l_interrompu(&memoire) {
        eprintln!("Impossible de signaler le message interrompu : {e}");
    }
    // Liste faite avant de servir la page : un premier message envoyé ensuite n'y est pas.
    discussion::titrer_les_discussions(memoire.clone(), claude.clone());
    let traitement = Traitement::new(
        memoire.clone(),
        claude.clone(),
        etat.clone(),
        activites.clone(),
    );
    traitement.reprendre_au_lancement();
    let traite = tokio::spawn(async move {
        tokio::join!(traitement.traiter(), traitement.analyser_les_demandes())
    });
    tokio::pin!(arret);
    // « Pas maintenant » vaut jusqu'à l'arrêt.
    let remis = Arc::new(AtomicBool::new(false));
    let surveillance = Arc::new(Changements::new(memoire.clone()));
    let discussion = Arc::new(Discussion::new(memoire.clone(), claude.clone()));
    let sources = Sources {
        memoire: memoire.clone(),
        remis: remis.clone(),
        etat: etat.clone(),
        activites: activites.clone(),
        budget: budget.clone(),
        discussion: discussion.clone(),
    };
    let surveillee = surveillance.clone();
    tokio::spawn(async move { surveillee.surveiller(sources).await });
    let routes = page::routes(memoire.clone(), remis.clone())
        .merge(api::routes(
            memoire.clone(),
            etat,
            remis,
            activites,
            budget,
            claude.clone(),
            discussion,
        ))
        .merge(changements::routes(surveillance.clone()));
    let routes = connexion::proteger(routes, memoire.clone()).layer(
        middleware::from_fn_with_state(memoire.clone(), filtrer_le_reseau),
    );
    let delai = duree_reglee(REGLAGE_DELAI_CONNEXION, DELAI_CONNEXION);
    // Une erreur sort de ce bloc, pas de la fonction : les sessions sont arrêtées dans tous les cas.
    let fin = async {
        let mut relecture = tokio::time::interval(RELECTURE);
        // Dernier réglage traité ; aucun au départ, pour rattraper un changement fait entre-temps.
        let mut traite = None;
        loop {
            let mut serveurs = JoinSet::new();
            for ecoute in ecoutes {
                let mut serveur =
                    from_tcp_rustls(ecoute, tls.clone())?.first_request_timeout(delai);
                serveur.http_builder().http1().header_read_timeout(delai);
                let service = routes
                    .clone()
                    .into_make_service_with_connect_info::<SocketAddr>();
                serveurs.spawn(serveur.serve(service));
            }
            let voulu = loop {
                tokio::select! {
                    () = &mut arret => return Ok::<(), io::Error>(()),
                    Some(fin) = serveurs.join_next() => fin.map_err(io::Error::other)??,
                    _ = relecture.tick() => {
                        let reglage = acces::reglage(&memoire);
                        let voulu = reglage.is_some();
                        if traite.as_ref() != Some(&reglage) {
                            traite = Some(reglage);
                            // Les flux ouverts sous l'ancien réglage se ferment.
                            surveillance.reveiller();
                            if voulu != reseau {
                                break voulu;
                            }
                        }
                    }
                }
            };
            // Ferme les écoutes ; les connexions déjà ouvertes continuent.
            serveurs.shutdown().await;
            // `reseau` suit les écoutes réelles : après un échec, le prochain réglage réessaie.
            ecoutes = match ouvrir_port(port, voulu) {
                Ok(nouvelles) => {
                    reseau = voulu;
                    nouvelles
                }
                Err(e) => {
                    let anciennes = ouvrir_port(port, reseau)?;
                    eprintln!("Impossible de changer l'accès au réseau : {e}");
                    anciennes
                }
            };
        }
    }
    .await;
    claude.arreter().await;
    // Chaque ticket mené finit d'écrire avant la fin de Kabiri.
    if let Err(e) = traite.await {
        eprintln!("Le traitement s'est arrêté sur une erreur : {e}");
    }
    oublier_les_questions(&memoire);
    fin
}

/// Retire les questions qui n'ont plus personne au bout : au lancement, avant l'annonce, et à
/// l'arrêt. Un kanban illisible n'empêche pas de servir la page.
pub fn oublier_les_questions(memoire: &Memoire) {
    if let Err(e) = questions::oublier(memoire, None) {
        eprintln!("Impossible de retirer les anciennes questions : {e}");
    }
}
