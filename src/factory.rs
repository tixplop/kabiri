//! La factory jointe : le plugin inclus dans le programme, recopié dans le cache de l'utilisateur.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::{self, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use aws_lc_rs::digest::{SHA256, digest};

/// Chemin, contenu et droits de chaque fichier du plugin (`build.rs`).
const FICHIERS: &[(&str, &[u8], u32)] = include!(concat!(env!("OUT_DIR"), "/factory.rs"));
/// Il porte la version de Kabiri, que la vue Versions affiche.
const MANIFESTE: &str = ".claude-plugin/plugin.json";

/// Un dossier de l'utilisateur selon la norme XDG : `xdg`, sinon `defaut` dans sa maison.
pub(crate) fn dossier_xdg(
    xdg: Option<OsString>,
    maison: Option<OsString>,
    defaut: &str,
) -> Option<PathBuf> {
    // La norme XDG fait ignorer un chemin relatif.
    let absolu = |valeur: Option<OsString>| valeur.map(PathBuf::from).filter(|c| c.is_absolute());
    absolu(xdg).or_else(|| absolu(maison).map(|maison| maison.join(defaut)))
}

/// Le cache de l'utilisateur : `$XDG_CACHE_HOME`, sinon `~/.cache`.
pub fn cache(xdg: Option<OsString>, maison: Option<OsString>) -> Result<PathBuf, String> {
    dossier_xdg(xdg, maison, ".cache")
        .ok_or_else(|| "Aucun dossier de cache : définis la variable HOME.".to_string())
}

/// Met à jour la copie dans le cache de cet utilisateur, et rend son dossier.
pub fn preparer() -> Result<PathBuf, String> {
    let (xdg, maison) = (std::env::var_os("XDG_CACHE_HOME"), std::env::var_os("HOME"));
    installer(&cache(xdg, maison)?)
}

/// Met la copie de cette version à jour sous `cache`, et rend son dossier.
pub fn installer(cache: &Path) -> Result<PathBuf, String> {
    let version = env!("CARGO_PKG_VERSION");
    let dossier = cache.join("kabiri/factory").join(version);
    mettre_a_jour(&dossier, &BTreeSet::new())?;
    Ok(dossier)
}

/// La copie dont les agents ont aussi les outils de ces MCP, à côté de la copie `factory`, et
/// mise à jour ; sans MCP, `factory` telle quelle. Chaque liste a son dossier : deux projets ne
/// se gênent pas.
pub(crate) fn avec_mcp<'a>(
    factory: &Path,
    mcp: impl IntoIterator<Item = &'a str>,
) -> Result<PathBuf, String> {
    // Un nom ne doit rien ajouter d'autre à la ligne `tools:`.
    let permis = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    let mcp: BTreeSet<String> = mcp
        .into_iter()
        .map(|nom| nom.replace(|c| !permis(c), "_"))
        .collect();
    if mcp.is_empty() {
        return Ok(factory.to_path_buf());
    }
    let liste: Vec<&str> = mcp.iter().map(String::as_str).collect();
    let empreinte: String = digest(&SHA256, liste.join("\n").as_bytes())
        .as_ref()
        .iter()
        .map(|octet| format!("{octet:02x}"))
        .collect();
    let mut dossier = factory.as_os_str().to_owned();
    dossier.push(format!("-{empreinte}"));
    let dossier = PathBuf::from(dossier);
    mettre_a_jour(&dossier, &mcp)?;
    Ok(dossier)
}

fn mettre_a_jour(dossier: &Path, mcp: &BTreeSet<String>) -> Result<(), String> {
    if a_jour(dossier, mcp) {
        return Ok(());
    }
    recopier(dossier, mcp).map_err(|e| {
        format!(
            "Impossible de copier la factory dans {} : {e}",
            dossier.display()
        )
    })
}

/// Le contenu d'un fichier de la copie où les agents ont les outils de ces MCP.
fn contenu(nom: &str, octets: &[u8], mcp: &BTreeSet<String>) -> Vec<u8> {
    if nom.starts_with("agents/") && !mcp.is_empty() {
        return avec_les_outils(&String::from_utf8_lossy(octets), mcp).into_bytes();
    }
    if nom != MANIFESTE {
        return octets.to_vec();
    }
    String::from_utf8_lossy(octets)
        .lines()
        .map(|ligne| {
            if ligne.trim_start().starts_with("\"version\":") {
                format!("  \"version\": \"{}\",\n", env!("CARGO_PKG_VERSION"))
            } else {
                format!("{ligne}\n")
            }
        })
        .collect::<String>()
        .into_bytes()
}

/// La consigne d'un agent, sa ligne `tools:` finie par les outils de ces MCP qu'il n'a pas.
fn avec_les_outils(agent: &str, mcp: &BTreeSet<String>) -> String {
    agent
        .split_inclusive('\n')
        .map(|ligne| {
            let Some(outils) = ligne.strip_prefix("tools:") else {
                return ligne.to_string();
            };
            let presents: Vec<&str> = outils.split(',').map(str::trim).collect();
            let ajouts: String = mcp
                .iter()
                .map(|nom| format!("mcp__{nom}__*"))
                .filter(|outil| !presents.contains(&outil.as_str()))
                .map(|outil| format!(", {outil}"))
                .collect();
            format!("tools:{}{ajouts}\n", outils.trim_end())
        })
        .collect()
}

/// Les mêmes fichiers, avec les mêmes contenus et droits, et aucun autre.
fn a_jour(dossier: &Path, mcp: &BTreeSet<String>) -> bool {
    let conformes = FICHIERS.iter().all(|&(nom, octets, droits)| {
        let chemin = dossier.join(nom);
        fs::read(&chemin).is_ok_and(|lu| lu == contenu(nom, octets, mcp))
            && fs::metadata(&chemin).is_ok_and(|m| m.permissions().mode() & 0o777 == droits)
    });
    conformes && compter(dossier).is_ok_and(|nombre| nombre == FICHIERS.len())
}

fn compter(dossier: &Path) -> io::Result<usize> {
    let mut nombre = 0;
    for entree in fs::read_dir(dossier)? {
        let entree = entree?;
        nombre += if entree.file_type()?.is_dir() {
            compter(&entree.path())?
        } else {
            1
        };
    }
    Ok(nombre)
}

/// Écrit à côté puis renomme : la copie n'est jamais à moitié faite.
fn recopier(dossier: &Path, mcp: &BTreeSet<String>) -> io::Result<()> {
    let mut provisoire = dossier.as_os_str().to_owned();
    provisoire.push(format!(".tmp-{}", std::process::id()));
    let provisoire = PathBuf::from(provisoire);
    // Restes éventuels : leur absence est le cas normal.
    let _ = fs::remove_dir_all(&provisoire);
    for &(nom, octets, droits) in FICHIERS {
        let chemin = provisoire.join(nom);
        if let Some(parent) = chemin.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&chemin, contenu(nom, octets, mcp))?;
        fs::set_permissions(&chemin, Permissions::from_mode(droits))?;
    }
    // Un échec ici fait échouer le renommage, qui le signale.
    let _ = fs::remove_dir_all(dossier);
    if let Err(e) = fs::rename(&provisoire, dossier) {
        let _ = fs::remove_dir_all(&provisoire);
        // Un autre Kabiri a pu faire la même copie en même temps.
        if !a_jour(dossier, mcp) {
            return Err(e);
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    /// La ligne `tools:` de chaque agent de cette copie, par nom de fichier.
    fn outils(factory: &Path) -> Vec<(String, String)> {
        let mut agents: Vec<(String, String)> = fs::read_dir(factory.join("agents"))
            .expect("agents")
            .map(|entree| {
                let entree = entree.expect("agent");
                let texte = fs::read_to_string(entree.path()).expect("texte");
                let ligne = texte.lines().find(|l| l.starts_with("tools:"));
                (
                    entree.file_name().to_string_lossy().into_owned(),
                    ligne.expect("outils").to_string(),
                )
            })
            .collect();
        agents.sort();
        agents
    }

    /// Ces agents, chaque ligne suivie de `ajout`, sauf celle du designer, suivie de `designer`.
    fn suivis_de(
        agents: &[(String, String)],
        ajout: &str,
        designer: &str,
    ) -> Vec<(String, String)> {
        agents
            .iter()
            .map(|(nom, ligne)| {
                let ajout = if nom == "ux-designer.md" {
                    designer
                } else {
                    ajout
                };
                (nom.clone(), format!("{ligne}{ajout}"))
            })
            .collect()
    }

    #[test]
    fn REQ047_AC2_AC3_AC6_chaque_liste_a_sa_copie_ou_les_huit_agents_ont_ses_seuls_mcp() {
        let cache = crate::dossier_de_test("factory-mcp");
        let base = installer(&cache).expect("factory");
        let origine = outils(&base);
        assert_eq!(origine.len(), 8);
        assert!(origine.iter().any(|(nom, _)| nom == "direct.md"));

        // Aucun MCP choisi : la copie d'aujourd'hui.
        assert_eq!(avec_mcp(&base, []), Ok(base.clone()));

        let un = avec_mcp(&base, ["playwright", "context7"]).expect("copie");
        let autre = avec_mcp(&base, ["claude.ai Claude Docs"]).expect("copie");
        assert!(un != base && autre != base && un != autre);
        assert_eq!(un.parent(), base.parent());
        // Le designer a déjà playwright : pas de doublon.
        let ajout = ", mcp__context7__*, mcp__playwright__*";
        assert_eq!(
            outils(&un),
            suivis_de(&origine, ajout, ", mcp__context7__*")
        );
        let ajout = ", mcp__claude_ai_Claude_Docs__*";
        assert_eq!(outils(&autre), suivis_de(&origine, ajout, ajout));
        assert_eq!(outils(&base), origine);
        // La même liste, dans un autre ordre et avec un doublon : la même copie.
        let encore = avec_mcp(&base, ["context7", "playwright", "context7"]);
        assert_eq!(encore, Ok(un.clone()));
        // Le reste du plugin est là, droits compris, et la copie d'origine reste conforme.
        for dossier in [&un, &autre] {
            for &(nom, _, droits) in FICHIERS {
                let mode = fs::metadata(dossier.join(nom)).expect(nom).permissions();
                assert_eq!(mode.mode() & 0o777, droits, "{nom}");
            }
        }
        assert!(a_jour(&base, &BTreeSet::new()));
    }

    #[test]
    fn REQ047_AC3_un_nom_ne_peut_pas_ajouter_un_autre_outil() {
        let cache = crate::dossier_de_test("factory-noms");
        let base = installer(&cache).expect("factory");
        let origine = outils(&base);
        for (nom, attendu) in [
            ("a, Bash", "a__Bash"),
            ("a Write", "a_Write"),
            ("a\ntools: Edit", "a_tools__Edit"),
            ("Bash(rm:*)", "Bash_rm___"),
            ("plugin:outils:base-2", "plugin_outils_base-2"),
            ("é*", "__"),
        ] {
            let copie = avec_mcp(&base, [nom]).expect("copie");
            let ajout = format!(", mcp__{attendu}__*");
            assert_eq!(
                outils(&copie),
                suivis_de(&origine, &ajout, &ajout),
                "{nom:?}"
            );
            let agent = |dossier: &Path| {
                fs::read_to_string(dossier.join("agents/developer.md")).expect("agent")
            };
            // Seule la ligne des outils a changé.
            assert_eq!(
                agent(&copie).replacen(&ajout, "", 1),
                agent(&base),
                "{nom:?}"
            );
        }
    }

    #[test]
    fn le_cache_est_xdg_sinon_le_dossier_cache_de_la_maison() {
        let valeur = |v: &str| Some(OsString::from(v));
        assert_eq!(cache(valeur("/c"), valeur("/m")), Ok("/c".into()));
        for xdg in [None, valeur(""), valeur("relatif")] {
            assert_eq!(cache(xdg, valeur("/m")), Ok("/m/.cache".into()));
        }
        assert!(cache(None, None).is_err());
    }
}
