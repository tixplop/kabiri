# Kabiri

<img src="page/logo.svg" alt="Logo de Kabiri" width="96">

Kabiri pilote depuis une page web la construction et l'évolution d'un logiciel par Claude Code :
atelier, discussion avec un agent, kanban de tickets, revues, coûts. Il contient la factory (les skills, agents et scripts
qui font le travail) : aucun plugin à installer.

## Aperçu

L'atelier construit la spécification avec toi, une question à la fois.

![Une question de l'atelier et ses trois choix, à côté de la liste des phases](docs/captures/atelier.png)

Le kanban suit chaque demande, de l'idée à la version livrée.

![Les six colonnes du kanban, avec un ticket en cours et sa barre d'avancement](docs/captures/kanban.png)

Les statistiques montrent ce que coûte chaque demande.

![Les chiffres des statistiques et le graphique du coût par demande](docs/captures/statistiques.png)

## Prérequis

- Linux, ou Windows avec WSL 2.
- [Claude Code](https://claude.com/claude-code), installé et connecté : lance `claude` une fois
  pour te connecter. Les sessions lancées par Kabiri consomment ton compte Claude.
- `git`, `bash`, `awk` et les coreutils.
- Selon le projet : `curl` et `jq` pour la revue de sécurité ; Node.js, Playwright et Chromium
  (ou le MCP Playwright) pour les maquettes d'un produit avec interface.

## Installation

Dans un terminal WSL ou Linux (processeur x86_64) :

```sh
curl -fsSL https://github.com/tixplop/kabiri/releases/latest/download/installer-kabiri.sh | sh
```

Le script télécharge la dernière version publiée, construite par GitHub, vérifie son empreinte et
installe la commande `kabiri` dans `~/.local/bin`, qui doit être dans ton `PATH`. Elle contient sa
page et sa factory. La liste des versions est sur
<https://github.com/tixplop/kabiri/releases>.

Pour mettre à jour, dans n'importe quel dossier :

```sh
kabiri --update
```

La commande télécharge la dernière version publiée et remplace le programme `kabiri` lancé, là où
il se trouve. Si Kabiri tourne déjà, arrête-le (Ctrl+C) puis relance Kabiri.

Pour choisir une version fixe (un tag `v…` publié) ou le dossier, ajoute-les devant `sh` :
`curl … | KABIRI_VERSION=v0.2.0 KABIRI_DOSSIER=~/bin sh`.

### Depuis le dépôt

Il faut Rust 1.89 ou plus récent, avec `cargo` (<https://rustup.rs>), et un compilateur C (`gcc`).
Dans le dépôt de Kabiri :

```sh
cargo install --path .
```

`kabiri` est alors installé dans `~/.cargo/bin`. S'il est aussi dans `~/.local/bin`, le premier
des deux dans ton `PATH` l'emporte.

## Premier lancement

Place-toi dans le dossier de ton projet, puis lance Kabiri :

```sh
mkdir mon-projet && cd mon-projet
kabiri
```

Le terminal affiche `Kabiri tourne : https://localhost:8443/?jeton=<jeton>`.
Ouvre cette adresse complète une fois, et accepte
l'[avertissement du navigateur](#avertissement-du-navigateur) :
ce navigateur est ensuite retenu, et `https://localhost:8443` lui suffit. Sur un nouveau projet, la
page s'ouvre sur l'atelier : écris ton idée, réponds aux questions, puis « Construire ».

L'adresse à jeton ouvre le projet à qui l'a. Ne la partage pas. Pour la revoir, relance `kabiri`
dans le dossier du projet.

- Un nouveau projet est un dossier vide, ou qui ne contient qu'un README, une licence, un
  `.gitignore` et `.git/`. Pour un dossier qui a déjà du code, voir
  [Un projet qui a déjà du code](#un-projet-qui-a-déjà-du-code).
- Il garde tout dans `.kabiri/`, que git ignore.
- Ctrl+C l'arrête, et la session Claude Code en cours avec lui.
- `kabiri --port 9000` change de port ; le projet retient le sien.
- `kabiri --mode acceptEdits` ou `--mode manual` change le mode d'autorisation des sessions
  (`auto` par défaut).
- `kabiri --version` affiche la version installée.

L'onglet « Configuration » garde les réglages propres au projet : réponses automatiques aux
questions qui ont une recommandation, modèles de tickets, choix des MCP et taux de l'euro. Les
coûts sont des estimations en euros, avec le taux de Kabiri ou celui choisi dans « Configuration ».
Le guide, présenté ci-dessous, explique comment t'en servir.

Le guide utilisateur explique, avec des captures, comment construire un projet, suivre ses tickets,
répondre à Kabiri et reprendre après une pause. Ouvre-le avec le bouton « ? », en haut à droite de
la page, juste avant celui du thème.

### Demander un changement

Pour changer un produit déjà livré, tu as trois façons de commencer.

**Discussion.** Pour une décision qui donne plusieurs tickets. L'agent te conseille, puis te propose
les tickets. Tu les relis avant de les créer.

**Atelier.** Pour une évolution à spécifier en détail. Kabiri te pose des questions, puis prépare un
ticket complet.

**Nouveau ticket.** Pour une demande simple, que tu peux décrire en quelques phrases.

La discussion marche aussi pendant qu'un ticket est en cours. Elle consomme alors le budget Claude
en même temps que lui.

**Retrouver une discussion.** Dans « Discussion », la liste « Historique » garde toutes tes
discussions, la plus récente en haut. Sur un petit écran, elle s'ouvre avec le bouton
« Historique ». Clique sur une discussion pour la relire. Pour la continuer, écris un message :
l'agent se souvient de ce que vous avez dit.

L'agent ne répond qu'à un message à la fois. Pendant ce temps, tu peux relire les autres
discussions ou préparer un message, puis l'envoyer après sa réponse.

**Analyse.** Pendant un développement, Kabiri analyse les demandes suivantes, une à une. Si rien
n'est en développement et qu'aucune analyse n'attend, la demande démarre sans analyse. Une session
lit le code et prépare le travail, sans rien modifier. Elle peut te poser des questions. Les
livraisons, les revues et les audits ne sont pas analysés.

Pour suivre une analyse, ouvre l'onglet « Analyse » : il montre le travail en cours. Une fois
l'analyse terminée, clique sur le ticket, puis sur « Lire l'analyse ». « Arrêter et remettre à
trier » arrête l'analyse sans mettre Kabiri en pause.

L'analyse dit aussi de quelles demandes le ticket dépend. Tant qu'elles ne sont pas dans « Fait »,
sa carte écrit « Attend #41 », et les demandes qui n'attendent rien passent devant. Pour corriger la
liste, ouvre le ticket, coche ou décoche des demandes sous « Dépend de », puis clique sur
« Enregistrer ».

Une analyse échouée ne bloque rien : le ticket est développé sans elle, après toutes les demandes
qui le précédaient. L'analyse consomme le budget Claude en même temps que le développement.

Si l'analyse montre qu'il n'y a rien à développer, Kabiri te le demande. Réponds « Rien à
développer » : le ticket passe dans « Fait » sans développement. Ouvre-le pour lire l'analyse et ce
qu'il te reste à faire.

**Voie directe.** Pour un ticket simple, Kabiri choisit seul une voie plus courte. Un seul agent fait
tout le travail, puis un autre le relit. Tu n'as pas de maquette à approuver.

Pour demander le cycle complet, écris `cycle complet` dans le ticket. Tu peux alors approuver les
changements d'écran avant qu'ils soient faits.

**Copie de travail.** Kabiri développe chaque demande dans une copie de ton projet, à part. Ton
projet ne change qu'une fois la demande finie. Sans dépôt git, Kabiri travaille directement dans ton
projet.

Les fichiers ignorés par git, comme `.env`, ne sont pas dans la copie. Si les tests en ont besoin,
écris leurs noms dans un fichier `.worktreeinclude`, à la racine du projet. Kabiri les copie quand il
commence un ticket neuf.

**Fusion.** Si ton projet a reçu un commit pendant le travail, Kabiri réunit les deux et relance tous
les tests, avant de toucher à ton projet. Si deux demandes se contredisent, il te pose la question.
Ensuite, le ticket dit s'il y a eu un conflit, et où.

**Deux demandes en même temps.** Kabiri développe ensemble deux demandes qui ne dépendent pas l'une
de l'autre. Une demande qui en attend une autre ne démarre qu'après elle. Si tu arrêtes l'une, ou si
elle échoue, l'autre continue.

Les tests des deux passent l'un après l'autre. Deux développements consomment le budget Claude plus
vite. Pour revenir à un seul, ouvre « Configuration ». Sous « Développements en même temps »,
choisis « 1 développement ».

**Coûts et tokens.** Les coûts sont des estimations, en euros. À côté, la page montre le total des
tokens. Avec un abonnement, rien n'est facturé à l'appel. Pour changer le taux qui convertit les
dollars en euros, ouvre « Configuration », puis va à « Taux de l'euro ».

### Reprendre un travail arrêté

Une demande arrêtée ou bloquée garde son travail. « Mettre dans Prêt » la reprend là où elle en
était ; « Repartir de zéro » efface ce travail et la refait depuis le projet à jour.

Un ticket fini peut ne pas entrer dans le projet : il dit alors ce qui bloque. Si des fichiers ne
sont pas commités, commite-les, ou mets-les de côté avec `git stash -u` et reprends-les plus tard
avec `git stash pop`. Si des tests échouent encore après la fusion, Kabiri peut réessayer. Dans les
deux cas, clique ensuite sur « Mettre dans Prêt ».

Les copies de travail sont dans `~/.local/state/kabiri/copies/` (sous `$XDG_STATE_HOME` s'il est
défini), deux au plus. Chacune a ses propres dépendances et fichiers de compilation : elle prend de
la place sur le disque.

### Un dossier que Kabiri ne connaît pas

Si le dossier contient déjà un `.kabiri/` que Kabiri ne connaît pas sur ce poste, il demande ton
accord dans le terminal avant de l'ouvrir : ce `.kabiri/`, venu d'un tiers, pourrait faire agir
Claude Code à ta place. Ne réponds « oui » que si tu fais confiance à tout le projet. Toute autre
réponse arrête Kabiri sans rien changer.

Un « oui » retire le mot de passe, le jeton de l'adresse et le certificat du projet (sans nouveau
mot de passe, la page ne s'ouvre que sur ce poste) et ramène les tickets « Prêt »,
« Analyse » et « Développement » dans « À trier ». La question n'est ensuite plus posée. Un dossier
déplacé ou renommé la repose.

Les projets utilisés avec une version précédente la posent aussi une fois. Arrête d'abord l'ancien
Kabiri (Ctrl+C) avant de lancer le nouveau : tant qu'il tourne, rien n'est retiré.

## Un projet qui a déjà du code

Lance `kabiri` dans le dossier du code. L'onglet « Atelier » propose « Prendre en charge ce
projet ? ».

Il faut un dépôt git à la racine du dossier, avec au moins un commit et aucun fichier non commité.

Kabiri lit le code, lance l'installation et les tests du projet, note ce que le projet fait déjà,
pose un tag de version local s'il n'y en a pas, puis crée dans « À trier » le ticket
« Préparer le projet ». Traite-le en premier.

Il ne modifie ni les fichiers du projet ni `.gitignore`, et ne commite ni ne pousse rien.

Si la prise en charge s'interrompt, « Atelier » dit pourquoi. « Reprendre la prise en charge »
repart de là où elle s'est arrêtée.

## Importer un projet simple-factory

Lance `kabiri` dans le dossier du code, à côté de l'ancienne mémoire `../project/`. Kabiri propose
l'import si la ligne `Produit:` de `../project/factory/plan.md` est le nom de ce dossier, et si
`.kabiri/` n'a pas déjà un produit. La page montre la dernière version et le nombre d'exigences,
de tickets et de rapports.

- « Importer » copie la mémoire dans `.kabiri/`. Le code et l'ancien `project/` ne changent pas.
- Les tickets « Prêt », « Analyse » et « Développement » arrivent dans « À trier » : rien ne démarre
  sans toi.
- Un lien de l'ancienne mémoire qui mène hors du dossier qui contient `project/` et le code fait
  refuser l'import : remplace-le par le vrai fichier ou dossier.
- « Pas maintenant » ne copie rien ; l'import est proposé de nouveau au lancement suivant.

## Accès depuis un téléphone

Sans mot de passe, la page ne s'ouvre que sur le poste, avec l'adresse à jeton. Pour l'ouvrir au
réseau local :

```sh
kabiri --mot-de-passe
```

Choisis un mot de passe de 8 caractères au moins (une saisie vide le retire). Au lancement, le
terminal affiche alors `Depuis un autre appareil : https://<adresse>:<port>`, puis l'empreinte du
certificat. Ouvre cette adresse sur le téléphone, connecté au même réseau. Avant de saisir le mot
de passe, compare l'empreinte du certificat : voir
[Avertissement du navigateur](#avertissement-du-navigateur). Le mot de passe est propre au projet.
N'ouvre pas ce port sur Internet.

Si Kabiri tournait déjà, l'accès au réseau s'ouvre aussitôt ; arrête-le et relance-le pour voir
l'adresse et l'empreinte.

### Avec WSL 2

Les commandes PowerShell qui suivent se lancent sous Windows, en administrateur. Remplace `8443`
par le port affiché par Kabiri. Choisis l'une des deux méthodes.

**Réseau en miroir** (Windows 11 22H2 ou plus récent), le plus simple :

1. Dans le fichier `%UserProfile%\.wslconfig`, ajoute :

   ```ini
   [wsl2]
   networkingMode=mirrored
   ```

2. Redémarre WSL avec `wsl --shutdown`.
3. Autorise le port dans le pare-feu de WSL :

   ```powershell
   New-NetFirewallHyperVRule -Name "Kabiri" -DisplayName "Kabiri" -Direction Inbound -VMCreatorId '{40E0AC32-46A5-438A-A0B2-2B479E8F2E90}' -Protocol TCP -LocalPorts 8443
   ```

**Réseau par défaut (NAT)** : l'adresse affichée par Kabiri est interne à WSL, le téléphone ne
peut pas la joindre. Il faut faire suivre le port par Windows :

1. Relève l'adresse de WSL (la première affichée) : `wsl hostname -I`.
2. Fais suivre le port vers cette adresse, et autorise-le dans le pare-feu :

   ```powershell
   netsh interface portproxy add v4tov4 listenport=8443 listenaddress=0.0.0.0 connectport=8443 connectaddress=<adresse de WSL>
   New-NetFirewallRule -DisplayName "Kabiri" -Direction Inbound -Protocol TCP -LocalPort 8443 -Action Allow
   ```

3. Sur le téléphone, ouvre `https://<adresse de Windows>:8443` ; `ipconfig` donne cette adresse
   (« Adresse IPv4 » de la carte Wi-Fi ou Ethernet).

L'adresse de WSL peut changer à son redémarrage : refais alors la redirection. Pour la retirer :
`netsh interface portproxy delete v4tov4 listenport=8443 listenaddress=0.0.0.0`.

## Avertissement du navigateur

La page est servie en https avec un certificat que Kabiri crée lui-même pour le projet. Aucune
autorité ne l'a signé : à la première visite, sur chaque appareil, le navigateur avertit que la
connexion n'est pas privée.

Sur le poste, vérifie que l'adresse est bien celle affichée par Kabiri, puis passe outre : en
général « Paramètres avancés » (ou « Avancé », « Afficher les détails »), puis
« Continuer vers le site » (ou « Accepter le risque »).

Depuis un autre appareil, avant d'accepter et de saisir le mot de passe :

1. Ouvre les détails du certificat dans le navigateur.
2. Compare son empreinte SHA-256 avec celle du terminal. Prends celle du certificat, pas celle de
   la clé publique. Les majuscules, les espaces et les « : » ne comptent pas.
3. Accepte seulement si elle est identique. Si elle diffère, refuse. Si le navigateur ne la montre
   pas, refuse et essaies-en un autre.

Si l'avertissement revient plus tard, refuse, sauf si l'empreinte, comparée de nouveau, est
identique à celle du terminal.

L'empreinte s'affiche au démarrage. Si tu as fixé le mot de passe pendant que Kabiri tournait,
arrête-le et relance-le pour la voir.

## Limites connues

- Pas de notifications sur Chrome Android, ni si tu les refuses : les annonces s'affichent alors
  dans la page, avec le son.
- Un navigateur peut bloquer le son avant le premier clic sur la page.
- Un clic sur l'adresse à jeton dans le terminal peut la montrer un court instant
  aux autres comptes du poste, parmi les commandes en cours. En cas de doute,
  supprime `.kabiri/jeton` puis relance Kabiri : il en tire un nouveau.
- Un autre service https ouvert à la même adresse que Kabiri, sur un autre port, peut recevoir la
  preuve de connexion de ton navigateur, et donc agir dans Kabiri. N'ouvre à cette adresse que des
  services de confiance. En cas de doute, change le mot de passe ; s'il n'y en a pas, supprime
  `.kabiri/jeton` puis relance Kabiri.
- À la construction, un projet sans tag git dont les manifestes portent une version plus haute
  (par exemple 2.3.0) est ramené à 0.1.0.
