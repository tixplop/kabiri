//! La connexion des appareils : page de connexion, envoi du mot de passe, échange du jeton de
//! l'adresse contre le cookie et contrôle des requêtes.

use std::net::{IpAddr, SocketAddr};
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Request, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE,
    X_CONTENT_TYPE_OPTIONS,
};
use axum::http::uri::Authority;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::post;

use super::page::{CSS, Fichier, JS, statiques};
use crate::acces::{self, Acces, EssaisParAdresse};
use crate::memoire::Memoire;

const PAGE: &str = include_str!("../../page/connexion.html");
/// Le texte de la page et l'aide sous la carte, avec un mot de passe.
const AVEC_MOT_DE_PASSE: [&str; 2] = [
    "Saisis le mot de passe fixé sur ton poste. Cet appareil sera retenu.",
    "Oublié ? Lance <code>kabiri --mot-de-passe</code> sur ton poste.",
];
/// Les mêmes sans mot de passe, pour un navigateur qui n'est pas retenu.
const SANS_MOT_DE_PASSE: [&str; 2] = [
    "Pour ouvrir ce projet, utilise l'adresse affichée dans le terminal. Copie-la jusqu'au bout. \
     Ce navigateur sera ensuite retenu.",
    "Adresse introuvable\u{a0}? Lance <code>kabiri</code> dans le dossier du projet\u{a0}: elle s'affichera \
     de nouveau.",
];
const ENVOI: &str = "/connexion";
/// La taille la plus grande, en octets, d'un mot de passe envoyé.
const ENVOI_AU_PLUS: usize = 4096;
/// Ce qu'il faut à la page de connexion : servi sans connexion.
const FICHIERS: [Fichier; 6] = [
    (
        "/logo.svg",
        "image/svg+xml",
        include_str!("../../page/logo.svg"),
    ),
    ("/connexion.js", JS, include_str!("../../page/connexion.js")),
    (
        "/composants.js",
        JS,
        include_str!("../../page/composants.js"),
    ),
    // Importé par `composants.js`.
    ("/format.js", JS, include_str!("../../page/format.js")),
    (
        "/styles/tokens.css",
        CSS,
        include_str!("../../page/styles/tokens.css"),
    ),
    (
        "/styles/composants.css",
        CSS,
        include_str!("../../page/styles/composants.css"),
    ),
];
/// Durée pendant laquelle un appareil est retenu : 400 jours, le plus qu'un navigateur accepte.
const RETENU: u32 = 400 * 24 * 3600;

/// Le réglage d'accès au moment où la requête a été contrôlée.
#[derive(Clone)]
pub(super) struct Reglage(pub(super) Option<String>);

struct Connexion {
    memoire: Arc<Memoire>,
    /// Nom du cookie, propre au projet : `localhost` partage ses cookies entre tous ses ports.
    cookie: String,
    /// Nom du poste, admis comme hôte.
    poste: Option<String>,
    essais: Mutex<EssaisParAdresse>,
}

/// Ajoute la connexion à ces routes : toutes l'exigent, sauf la page de connexion, ses fichiers
/// et l'envoi du mot de passe.
pub(super) fn proteger(routes: Router, memoire: Arc<Memoire>) -> Router {
    let connexion = Arc::new(Connexion {
        cookie: nom_du_cookie(memoire.projet().as_os_str().as_encoded_bytes()),
        poste: nom_du_poste(),
        essais: Mutex::default(),
        memoire,
    });
    let saisie = Router::new()
        .route(ENVOI, post(envoyer))
        // Au-delà : 413, sans vérifier le mot de passe ni compter un essai.
        .layer(DefaultBodyLimit::max(ENVOI_AU_PLUS))
        .with_state(connexion.clone());
    routes
        .merge(statiques(&FICHIERS))
        .merge(saisie)
        .layer(middleware::from_fn_with_state(connexion, controler))
}

/// `kabiri-` suivi d'une empreinte FNV-1a du chemin du projet, stable d'une version à l'autre.
fn nom_du_cookie(projet: &[u8]) -> String {
    let empreinte = projet.iter().fold(0xcbf2_9ce4_8422_2325_u64, |e, &octet| {
        (e ^ u64::from(octet)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("kabiri-{empreinte:016x}")
}

fn nom_du_poste() -> Option<String> {
    let sortie = Command::new("hostname").output().ok()?;
    let nom = String::from_utf8(sortie.stdout).ok()?.trim().to_string();
    (sortie.status.success() && !nom.is_empty()).then_some(nom)
}

/// L'hôte demandé : dans l'adresse en HTTP/2, dans `Host` en HTTP/1.1.
fn hote(requete: &Request) -> Option<String> {
    match requete.uri().authority() {
        Some(autorite) => Some(autorite.to_string()),
        None => Some(requete.headers().get(HOST)?.to_str().ok()?.to_string()),
    }
}

/// Une écriture doit venir de la page elle-même ; une lecture qui dit son origine aussi.
fn origine_admise(requete: &Request, hote: &str) -> bool {
    match requete.headers().get(ORIGIN) {
        Some(origine) => origine.as_bytes() == format!("https://{hote}").as_bytes(),
        None => [Method::GET, Method::HEAD].contains(requete.method()),
    }
}

impl Connexion {
    /// `localhost`, une adresse IP ou le nom du poste : un autre nom peut être celui d'un site
    /// qui se fait passer pour Kabiri.
    fn hote_admis(&self, hote: &str) -> bool {
        let Ok(autorite) = hote.parse::<Authority>() else {
            return false;
        };
        let nom = autorite.host();
        let adresse = nom.trim_start_matches('[').trim_end_matches(']');
        nom.eq_ignore_ascii_case("localhost")
            || adresse.parse::<IpAddr>().is_ok()
            || self
                .poste
                .as_ref()
                .is_some_and(|poste| nom.eq_ignore_ascii_case(poste))
    }

    /// Vrai avec le cookie du jeton des appareils connectés, ou, sans mot de passe, de celui de
    /// l'adresse du terminal.
    fn connecte(&self, entetes: &HeaderMap) -> bool {
        // Réglage illisible : fermé.
        let Ok(acces) = Acces::lire(&self.memoire) else {
            return false;
        };
        entetes
            .get_all(COOKIE)
            .iter()
            .filter_map(|valeur| valeur.to_str().ok())
            .flat_map(|valeur| valeur.split(';'))
            .filter_map(|paire| paire.trim().split_once('='))
            .filter(|(nom, _)| *nom == self.cookie)
            .any(|(_, jeton)| match &acces {
                Some(acces) => acces.reconnait(jeton),
                None => acces::jeton_reconnu(&self.memoire, jeton),
            })
    }

    /// L'en-tête `Set-Cookie` qui retient un appareil.
    fn retenir(&self, jeton: &str) -> String {
        format!(
            "{}={jeton}; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age={RETENU}",
            self.cookie
        )
    }

    /// Sans mot de passe, échange le jeton de l'adresse contre le cookie, puis renvoie vers `/` ;
    /// `None` si la requête ne porte pas le bon jeton.
    fn echanger(&self, requete: &str) -> Option<Response> {
        let jeton = requete
            .split('&')
            .find_map(|paire| paire.strip_prefix("jeton="))?;
        if acces::ouvert(&self.memoire) || !acces::jeton_reconnu(&self.memoire, jeton) {
            return None;
        }
        let entetes = [
            (SET_COOKIE, self.retenir(jeton)),
            (LOCATION, "/".to_string()),
        ];
        Some((StatusCode::SEE_OTHER, entetes).into_response())
    }

    /// 204 et le cookie si le mot de passe est juste ; 401 et les essais restants s'il est faux ;
    /// 429 et les secondes à attendre après trop d'essais, de cette adresse ou de toutes ensemble.
    fn essayer(&self, adresse: IpAddr, mot_de_passe: &str) -> Response {
        // Tenu pendant la vérification : des envois simultanés ne dépassent pas le compte.
        let mut essais = self.essais.lock().unwrap_or_else(PoisonError::into_inner);
        let attendre = |s: u64| (StatusCode::TOO_MANY_REQUESTS, s.to_string()).into_response();
        if let Some(secondes) = essais.attente(adresse, Instant::now()) {
            return attendre(secondes);
        }
        let acces = match Acces::lire(&self.memoire) {
            Ok(Some(acces)) => acces,
            // Mot de passe retiré entre-temps : plus rien à vérifier.
            Ok(None) => return StatusCode::NO_CONTENT.into_response(),
            Err(e) => {
                eprintln!("Impossible de lire .kabiri/acces : {e}");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };
        match acces.verifier(mot_de_passe) {
            Some(jeton) => {
                essais.reussite(adresse);
                (StatusCode::NO_CONTENT, [(SET_COOKIE, self.retenir(jeton))]).into_response()
            }
            None => match essais.echec(adresse, Instant::now()) {
                Ok(restants) => (StatusCode::UNAUTHORIZED, restants.to_string()).into_response(),
                Err(secondes) => attendre(secondes),
            },
        }
    }

    fn page_de_connexion(&self, adresse: IpAddr) -> Response {
        let attente = acces::ouvert(&self.memoire).then(|| {
            self.essais
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .attente(adresse, Instant::now())
                .unwrap_or(0)
        });
        let nom = self.memoire.projet().file_name().unwrap_or_default();
        Html(remplir(&nom.to_string_lossy(), attente)).into_response()
    }
}

/// La page de connexion de ce projet ; son nom reste du texte, jamais du HTML. `attente` : les
/// secondes avant une nouvelle saisie ; `None` sans mot de passe, où rien n'est à saisir.
fn remplir(projet: &str, attente: Option<u64>) -> String {
    let projet = projet
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");
    let [texte, aide] = match attente {
        Some(_) => AVEC_MOT_DE_PASSE,
        None => SANS_MOT_DE_PASSE,
    };
    let attente = attente.map_or_else(String::new, |s| s.to_string());
    PAGE.replace("{{attente}}", &attente)
        .replace("{{texte}}", texte)
        .replace("{{aide}}", aide)
        .replace("{{projet}}", &projet)
}

async fn envoyer(
    State(connexion): State<Arc<Connexion>>,
    ConnectInfo(appareil): ConnectInfo<SocketAddr>,
    mot_de_passe: String,
) -> Response {
    // Une adresse IPv4 reçue par l'écoute IPv6 est la même.
    let adresse = appareil.ip().to_canonical();
    // La vérification prend du temps : hors des fils qui servent les requêtes.
    tokio::task::spawn_blocking(move || connexion.essayer(adresse, &mot_de_passe))
        .await
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn controler(
    State(connexion): State<Arc<Connexion>>,
    ConnectInfo(appareil): ConnectInfo<SocketAddr>,
    mut requete: Request,
    suite: Next,
) -> Response {
    // Lu avant le contrôle : un changement fait pendant celui-ci se voit ensuite.
    let reglage = Reglage(acces::reglage(&connexion.memoire));
    requete.extensions_mut().insert(reglage);
    let admise = hote(&requete)
        .is_some_and(|hote| connexion.hote_admis(&hote) && origine_admise(&requete, &hote));
    let chemin = requete.uri().path();
    let lecture = [Method::GET, Method::HEAD].contains(requete.method());
    let libre = (lecture && FICHIERS.iter().any(|(fichier, ..)| *fichier == chemin))
        || (requete.method() == Method::POST && chemin == ENVOI);
    let echange = (admise && lecture && chemin == "/")
        .then(|| requete.uri().query())
        .flatten()
        .and_then(|parametres| connexion.echanger(parametres));
    let mut reponse = if !admise {
        (StatusCode::FORBIDDEN, "Requête refusée.").into_response()
    } else if let Some(echange) = echange {
        echange
    } else if libre || connexion.connecte(requete.headers()) {
        suite.run(requete).await
    } else if lecture && chemin == "/" {
        connexion.page_de_connexion(appareil.ip().to_canonical())
    } else {
        (StatusCode::UNAUTHORIZED, "Connexion requise.").into_response()
    };
    let entetes = reponse.headers_mut();
    // Aucun site ne l'affiche dans un cadre, et rien ne reste en cache après une déconnexion.
    // Ajoutée : une réponse qui a déjà la sienne (maquettes) garde les deux.
    entetes.append(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("frame-ancestors 'none'"),
    );
    entetes.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    // Une balise script n'envoie pas d'`Origin` : c'est le navigateur qui refuse à une page d'une
    // autre origine, même d'un autre port du poste, de charger la réponse.
    entetes.insert(
        HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("same-origin"),
    );
    entetes.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    reponse
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[test]
    fn REQ021_AC1_le_nom_du_projet_reste_du_texte() {
        let page = remplir("<b>\"A&B\" {{attente}}", Some(7));
        assert!(page.contains("<h1>&lt;b&gt;&quot;A&amp;B&quot; {{attente}}</h1>"));
        assert!(page.contains("data-attente=\"7\""));
    }
}
