//! Serveur https de la page : pour ce poste, et pour le réseau quand un mot de passe est fixé.

mod api;
mod connexion;
pub mod tls;

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum_server::tls_rustls::{RustlsConfig, from_tcp_rustls};
use tokio::task::JoinSet;

use crate::acces;
use crate::memoire::Memoire;

const PAGE: &str = "<!doctype html><html lang=\"fr\"><meta charset=\"utf-8\">\
<title>Kabiri</title><h1>Kabiri</h1></html>";
/// Intervalle de relecture du réglage d'accès.
const RELECTURE: Duration = Duration::from_millis(200);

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

/// Sert la page sur les ports ouverts, jusqu'à l'arrêt du programme, et ouvre ou ferme
/// le réseau quand le mot de passe est fixé ou retiré.
pub async fn servir(
    memoire: Memoire,
    port: u16,
    mut reseau: bool,
    mut ecoutes: Vec<TcpListener>,
    tls: RustlsConfig,
) -> io::Result<()> {
    let memoire = Arc::new(memoire);
    let routes = Router::new()
        .route("/", get(|| async { Html(PAGE) }))
        .merge(api::routes(memoire.clone()));
    let routes = connexion::proteger(routes, memoire.clone()).layer(
        middleware::from_fn_with_state(memoire.clone(), filtrer_le_reseau),
    );
    let mut relecture = tokio::time::interval(RELECTURE);
    // Dernier réglage traité ; aucun au départ, pour rattraper un changement fait entre-temps.
    let mut traite = None;
    loop {
        let mut serveurs = JoinSet::new();
        for ecoute in ecoutes {
            let serveur = from_tcp_rustls(ecoute, tls.clone())?;
            let service = routes
                .clone()
                .into_make_service_with_connect_info::<SocketAddr>();
            serveurs.spawn(serveur.serve(service));
        }
        let voulu = loop {
            tokio::select! {
                Some(fin) = serveurs.join_next() => fin.map_err(io::Error::other)??,
                _ = relecture.tick() => {
                    let reglage = acces::reglage(&memoire);
                    let voulu = reglage.is_some();
                    if traite.as_ref() != Some(&reglage) {
                        traite = Some(reglage);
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
