//! Serveur https de la page, pour ce poste seulement.

pub mod tls;

use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};

use axum::Router;
use axum::response::Html;
use axum::routing::get;
use axum_server::tls_rustls::{RustlsConfig, from_tcp_rustls};
use tokio::task::JoinSet;

const PAGE: &str = "<!doctype html><html lang=\"fr\"><meta charset=\"utf-8\">\
<title>Kabiri</title><h1>Kabiri</h1></html>";

/// Ouvre le premier port libre à partir de `premier`.
pub fn ouvrir(premier: u16) -> Result<(u16, Vec<TcpListener>), String> {
    for port in premier..=u16::MAX {
        match ouvrir_port(port) {
            Ok(ecoutes) => return Ok((port, ecoutes)),
            Err(e) if e.kind() == io::ErrorKind::AddrInUse => {}
            Err(e) => return Err(format!("Impossible d'ouvrir le port {port} : {e}")),
        }
    }
    Err(format!("Aucun port libre à partir de {premier}."))
}

/// `localhost` mène à 127.0.0.1 ou à ::1 : le port doit être libre sur les deux.
fn ouvrir_port(port: u16) -> io::Result<Vec<TcpListener>> {
    let mut ecoutes = vec![TcpListener::bind(SocketAddr::from((
        Ipv4Addr::LOCALHOST,
        port,
    )))?];
    match TcpListener::bind(SocketAddr::from((Ipv6Addr::LOCALHOST, port))) {
        Ok(ecoute) => ecoutes.push(ecoute),
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => return Err(e),
        // Poste sans IPv6.
        Err(_) => {}
    }
    Ok(ecoutes)
}

/// Sert la page sur les ports ouverts, jusqu'à l'arrêt du programme.
pub async fn servir(ecoutes: Vec<TcpListener>, tls: RustlsConfig) -> io::Result<()> {
    let routes = Router::new().route("/", get(|| async { Html(PAGE) }));
    let mut serveurs = JoinSet::new();
    for ecoute in ecoutes {
        let serveur = from_tcp_rustls(ecoute, tls.clone())?;
        serveurs.spawn(serveur.serve(routes.clone().into_make_service()));
    }
    while let Some(fin) = serveurs.join_next().await {
        fin.map_err(io::Error::other)??;
    }
    Ok(())
}
