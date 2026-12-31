//! Un projet sous git et sa copie de travail, pour les tests de la bibliothèque.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use kabiri::copie::Copie;
use kabiri::memoire::Memoire;
use kabiri::tickets::{self, EtatTravail, Statut};

use super::{
    Appel, FICHIER_KANBAN, Projet, courant, dans_la_session, ecrire, git, reussie, script,
    transcrire,
};

/// Un projet avec un premier commit sur `master`, et à côté le dossier d'état.
pub fn projet() -> Projet {
    let projet = Projet::nouveau_dans("code");
    git(&projet, &["init", "--quiet", "--initial-branch=master"]);
    ecrire(&projet, ".gitignore", "target/\n.env\nconf/\n*.secret\n");
    ecrire(&projet, "main.rs", "fn main() {}\n");
    commiter(&projet, "socle");
    ecrire(&projet, ".kabiri/.gitignore", "*\n");
    projet
}

pub fn commiter(projet: &Projet, message: &str) {
    git(projet, &["add", "-A"]);
    git(projet, &["commit", "--quiet", "-m", message]);
}

pub fn etat(projet: &Projet) -> PathBuf {
    projet.dossier.with_file_name("etat")
}

pub fn copie(projet: &Projet) -> Copie {
    Copie::de(&projet.dossier, &etat(projet))
}

/// La sortie de `git` dans ce dossier, qui doit réussir.
pub fn sortie(dossier: &Path, args: &[&str]) -> String {
    let mut git = Command::new("git");
    let sortie = git.arg("-C").arg(dossier).args(args).output().expect("git");
    reussie(sortie).trim().to_string()
}

/// Les références du dépôt du projet, branches et travaux mis de côté compris.
pub fn references(projet: &Projet) -> String {
    sortie(&projet.dossier, &["for-each-ref", "--format=%(refname)"])
}

pub fn lu(chemin: PathBuf) -> String {
    fs::read_to_string(&chemin).unwrap_or_else(|e| panic!("{} : {e}", chemin.display()))
}

pub fn poser(chemin: PathBuf, contenu: &str) {
    fs::create_dir_all(chemin.parent().expect("parent")).expect("dossier");
    fs::write(chemin, contenu).expect("écriture");
}

pub fn committer_en_session(dossier: &Path, message: &str) {
    let identite = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
    sortie(
        dossier,
        &[&identite[..], &["commit", "-qm", message]].concat(),
    );
}

/// Indexe et commite tout, comme une session.
pub fn commiter_en_copie(code: &Path, message: &str) {
    sortie(code, &["add", "-A"]);
    committer_en_session(code, message);
}

pub fn tete(dossier: &Path, reference: &str) -> String {
    sortie(dossier, &["rev-parse", reference])
}

/// Ajoute `suite` à la fin du fichier.
pub fn completer(chemin: PathBuf, suite: &str) {
    let texte = lu(chemin.clone());
    poser(chemin, &format!("{texte}{suite}"));
}

/// La copie que voit le Kabiri lancé pour ce projet.
pub fn copie_du_serveur(projet: &Projet) -> Copie {
    Copie::de(&projet.dossier, &projet.etat)
}

/// Des choix de MCP illisibles retiennent le traitement : les tickets écrits par le test restent
/// où il les met.
pub fn retenir_le_traitement(projet: &Projet) {
    ecrire(projet, ".kabiri/mcp.json", "{");
}

/// Ajoute au kanban la demande #`id`, en développement.
pub fn en_developpement(projet: &Projet, id: u64) {
    let ticket = serde_json::json!({"id": id, "type": "demande", "texte": "trier",
        "statut": "en-cours", "local": false, "cree": "2026-01-01T00:00:00Z",
        "travail": "en-cours"});
    let memoire = Memoire::ouvrir(&projet.dossier).expect("mémoire");
    tickets::modifier(&memoire, |kanban| {
        kanban
            .tickets
            .push(serde_json::from_value(ticket).expect("ticket"));
        Ok(())
    })
    .expect("kanban");
}

/// La colonne et le travail du ticket #`id`, écrits dans le kanban.
pub fn noter_le_travail(projet: &Projet, id: u64, statut: Statut, travail: Option<EtatTravail>) {
    let memoire = Memoire::ouvrir(&projet.dossier).expect("mémoire");
    tickets::modifier(&memoire, |kanban| {
        let ticket = kanban.tickets.iter_mut().find(|t| t.id == id);
        let ticket = ticket.expect("ticket");
        ticket.statut = statut;
        ticket.travail = travail;
        Ok(())
    })
    .expect("kanban");
}

/// Ce que Kabiri tient dans la mémoire du projet et qu'un ticket ne change pas avant sa fin.
pub const MEMOIRE: [&str; 4] = ["spec.md", "plan.md", "design.md", "decisions.md"];
/// Un projet sous git, avec sa mémoire.
pub fn projet_git() -> Projet {
    let projet = projet();
    fs::create_dir_all(projet.memoire("sessions")).expect("faux claude");
    ecrire(&projet, "vieux.rs", "// vieux\n");
    commiter(&projet, "vieux");
    for nom in MEMOIRE {
        ecrire(
            &projet,
            &format!(".kabiri/factory/{nom}"),
            "Produit: demo\n",
        );
    }
    projet
}

/// Comme `projet_git`, le faux claude tenant les analyses en cours.
pub fn projet_git_avec_analyses() -> Projet {
    let projet = projet_git();
    fs::create_dir_all(projet.memoire("faux-analyses")).expect("faux claude");
    projet
}

/// La session écrit ce fichier dans sa copie et le commite.
pub fn coder(appel: &Appel, nom: &str, contenu: &str) {
    let code = courant(appel);
    poser(code.join(nom), contenu);
    commiter_en_copie(&code, nom);
}

pub const PLAN: &str = "Produit: demo\n\n## Commandes\n- install: timeout -k 10 30 bash outils/install.sh\n- test: timeout -k 10 60 bash outils/test.sh\n- lint: timeout -k 10 30 bash outils/lint.sh\n";

/// Les témoins que les scripts du projet lisent et écrivent sont à côté de lui : `journal`, ce
/// qui a tourné ; `retenir`, la suite attend `lacher` ; `rouge`, `lint-rouge`, `commite`,
/// `modifie` et `install-rouge`, les échecs ; `echecs`, les noms des tests que le rapport de la
/// suite dit en échec.
const INSTALL: &str = r#"j=$KABIRI_PROJET/..
echo "install $(git rev-parse HEAD)" >>"$j/journal"
[ ! -e "$j/install-rouge" ] || { echo "réseau coupé." ; exit 1; }
"#;
const TEST: &str = r#"j=$KABIRI_PROJET/..
echo "test $(git rev-parse HEAD) $(git status --porcelain | wc -l)" >>"$j/journal"
if [ -e "$j/retenir" ]; then
  echo $$ >"$j/pid.tmp" && mv "$j/pid.tmp" "$j/pid"
  until [ -e "$j/lacher" ] || [ ! -d "$j" ]; do sleep 0.02; done
  rm -f "$j/lacher"
fi
echo fin >>"$j/journal"
[ ! -e "$j/modifie" ] || echo // modifié >>main.rs
[ ! -e "$j/commite" ] || git commit --quiet --allow-empty -m "de la suite"
if [ -e "$j/echecs" ]; then
  mkdir -p .test-data/junit
  { echo '<testsuites><testsuite><testcase name="vert" time="1"></testcase>'
    while read -r nom; do
      printf '<testcase name="%s" time="1"><failure message="x"/></testcase>\n' "$nom"
    done <"$j/echecs"
    echo '</testsuite></testsuites>'; } >.test-data/junit/rapport.xml
fi
[ ! -e "$j/rouge" ]
"#;
const LINT: &str = r#"j=$KABIRI_PROJET/..
echo lint >>"$j/journal"
[ ! -e "$j/lint-rouge" ]
"#;

/// Un projet sous git avec ses commandes, sa mémoire et la version 1.0.0 livrée.
pub fn projet_a_fusionner() -> Projet {
    let projet = projet();
    fs::create_dir_all(projet.memoire("sessions")).expect("faux claude");
    for (cle, valeur) in [("user.name", "t"), ("user.email", "t@example.invalid")] {
        git(&projet, &["config", cle, valeur]);
    }
    completer(projet.dossier.join(".gitignore"), ".test-data/\n");
    ecrire(&projet, "outils/install.sh", INSTALL);
    ecrire(&projet, "outils/test.sh", TEST);
    ecrire(&projet, "outils/lint.sh", LINT);
    ecrire(
        &projet,
        "package.json",
        "{\n  \"name\": \"demo\",\n  \"version\": \"1.0.0\"\n}\n",
    );
    commiter(&projet, "socle du produit");
    git(&projet, &["tag", "v1.0.0"]);
    ecrire(&projet, ".kabiri/factory/spec.md", "Interface: web\n");
    ecrire(&projet, ".kabiri/factory/plan.md", PLAN);
    ecrire(&projet, ".kabiri/factory/design.md", "# Design\n");
    ecrire(&projet, ".kabiri/factory/decisions.md", "# Décisions\n");
    projet
}

/// Un coût dans le suivi de la copie, comme la session l'écrit : la transcription, puis une étape.
/// La commande est datée `avant`, dans le passé : les dates sont à la seconde, et un appel daté du début
/// d'un suivi clos dans la même seconde ne compterait pas.
pub fn depenser_dans_la_copie(projet: &Projet, appel: &Appel, avant: &str) {
    let code = courant(appel);
    let suivi: Value =
        serde_json::from_str(&lu(code.join(".kabiri/factory/suivis/suivi.json"))).expect("suivi");
    let debut = suivi["debut"].as_str().expect("début");
    // Le kanban aussi : sinon le verdict ne fermerait pas ce suivi.
    for fichier in [
        code.join(".kabiri/factory/suivis/suivi.json"),
        projet.memoire(FICHIER_KANBAN),
    ] {
        poser(fichier.clone(), &lu(fichier).replace(debut, avant));
    }
    let id = appel.option("--session-id");
    transcrire(projet, &id, avant);
    let mut commande = Command::new("bash");
    commande
        .arg(script(appel).with_file_name("suivi.sh"))
        .args(["étape", "specifier", "en-cours"]);
    // Claude Code pose la sienne dans ce qu'il lance.
    let statut = dans_la_session(&mut commande, appel)
        .env("CLAUDE_CODE_SESSION_ID", &id)
        .status();
    assert!(statut.expect("suivi.sh").success());
}
