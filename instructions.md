# Mission : développer « RustChat » V1

Tu es un ingénieur Rust senior. Tu dois concevoir et livrer une **V1 fonctionnelle, testée et documentée** d'un système de chat temps réel composé de :

1. un **serveur** (chat + API admin + dashboard web),
2. un **client terminal (TUI)** pour les utilisateurs,
3. un **dashboard web** d'administration (utilisateurs connectés, statistiques en direct, actions admin),
4. une **documentation technique complète** (wiki lisible sur GitHub),
5. des **tâches VS Code**, une **CI GitHub Actions** et une **suite de tests complète**.

Le projet a aussi une vocation **pédagogique** : le code doit être idiomatique, lisible et commenté là où une notion Rust importante apparaît (ownership, `Arc`, canaux, async, gestion d'erreurs, traits).

---

## 0. Règles de travail

- Travaille **par phases** (section 8). À la fin de chaque phase : `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo nextest run --workspace` (ou `cargo test`) doivent passer, puis fais un commit au format **Conventional Commits** (`feat:`, `test:`, `docs:`, `chore:`...).
- **Versions** : utilise la dernière version stable de chaque dépendance. Ne devine pas les numéros : utilise `cargo add <crate>` (ou `cargo search`) pour obtenir les versions actuelles, et vérifie dans la doc officielle si une API a changé (axum, ratatui et sqlx évoluent vite). Toolchain : **Rust stable récent, edition 2024**, fixée via `rust-toolchain.toml` (avec `rustfmt` et `clippy`).
- Aucun `unwrap()`/`expect()` dans le code de production hors cas prouvés impossibles (documentés). Pas de `unsafe` (`#![forbid(unsafe_code)]` dans chaque crate).
- Si une décision d'architecture n'est pas couverte ici, choisis l'option la plus simple et fiable, et **documente-la dans un ADR** (`docs/wiki/ADR/`).
- Ne laisse aucun `TODO` bloquant, aucune fonctionnalité à moitié finie. Si quelque chose est hors périmètre V1, note-le dans `docs/wiki/Roadmap.md`.
- Tout doit fonctionner sous Linux, macOS et Windows (sauf mention contraire).

---

## 1. Stack technique imposée

| Besoin | Choix | Justification |
|---|---|---|
| Runtime async | **tokio** | Standard de fait |
| Serveur HTTP + WebSocket | **axum** (WebSocket natif `axum::extract::ws`) + **tower / tower-http** | Moderne, maintenu par l'équipe tokio, testable avec `tower::ServiceExt` |
| Client WebSocket (TUI) | **tokio-tungstenite** | Mature, compatible tokio |
| Sérialisation | **serde** + **serde_json** | Protocole JSON lisible et partagé entre crates |
| Base de données | **SQLite** via **sqlx** (migrations `sqlx::migrate!`, requêtes runtime ou vérifiées) | Zéro infra, async, fiable |
| TUI | **ratatui** + **crossterm** | Référence de l'écosystème |
| CLI / config | **clap** (derive, feature `env`) | Standard |
| Erreurs | **thiserror** (bibliothèques) + **anyhow** (binaires) | Convention reconnue |
| Logs / métriques | **tracing** + **tracing-subscriber** (JSON en prod, lisible en dev) | Standard |
| Identifiants | **uuid** (v7) | Triables par date |
| Dates | **time** ou **chrono** (un seul des deux, justifier dans un ADR) | |
| Dashboard web | **HTML + CSS + JS vanilla (ES modules)**, **sans étape de build**, servi par axum via **rust-embed** (ou `include_dir`), mise à jour live par **SSE** (`axum::response::sse`). Aucun CDN : toute lib front est vendorisée. | Léger, pas de Node requis |
| Tests | **cargo-nextest**, **insta** (snapshots), **proptest** (propriétés), **tokio::test**, **tower::ServiceExt::oneshot**, **ratatui `TestBackend`**, **cargo-llvm-cov** (couverture) | |
| Qualité / sécurité | **rustfmt**, **clippy**, **cargo-deny**, **cargo-audit** (ou deny seul), **typos** | |
| Conteneur | **Dockerfile multi-stage** (build + image finale minimale non-root) | |

---

## 2. Architecture

Workspace Cargo :

```
rustchat/
├── Cargo.toml                 # [workspace], lints partagés, versions de deps centralisées
├── rust-toolchain.toml
├── deny.toml
├── Dockerfile
├── README.md
├── crates/
│   ├── common/                # types du protocole, erreurs, validation (aucune I/O)
│   ├── server/                # binaire + lib : état, chat, API admin, dashboard, DB
│   │   ├── migrations/
│   │   └── assets/            # dashboard web statique (embarqué dans le binaire)
│   └── client-tui/            # binaire : client terminal
├── docs/wiki/                 # documentation (voir section 6)
├── .vscode/                   # tasks, launch, settings, extensions
└── .github/workflows/         # CI
```

Principes :

- `server` est découpé en **bibliothèque** (`lib.rs`, testable) + **binaire** mince (`main.rs`).
- Un seul processus serveur, **un seul port** (configurable) exposant :
  - `GET /ws` : WebSocket du chat,
  - `/admin` + `/api/admin/*` : dashboard et API (protégés, voir section 4),
  - `GET /healthz` : santé.
- **État partagé** : un `AppState` cloné via `Arc`, contenant le registre des connexions, les salons, les compteurs et un `broadcast::Sender<ServerEvent>` d'événements internes. Préfère le **passage de messages (canaux)** au verrouillage large : un `mpsc` borné par client pour l'envoi sortant, un `broadcast` pour les événements. Ne garde jamais un verrou à travers un `.await`.
- **Backpressure** : canaux bornés ; un client trop lent (canal plein) est déconnecté proprement avec un code explicite.
- **Arrêt propre** : `tokio::signal` (Ctrl+C / SIGTERM) → `axum::serve(...).with_graceful_shutdown`, fermeture des WebSockets avec un message d'adieu, flush de la DB.

---

## 3. Protocole de chat (crate `common`)

Messages JSON sur WebSocket, enums `serde` taggés (`#[serde(tag = "type", rename_all = "snake_case")]`). Définis-les dans `common` avec une **version de protocole** (`PROTOCOL_VERSION`) échangée au handshake.

**Client → Serveur** : `Hello { protocol, nickname }`, `Join { room }`, `Leave { room }`, `Say { room, text }`, `Nick { nickname }`, `ListRooms`, `ListUsers { room }`, `Ping`.

**Serveur → Client** : `Welcome { user_id, protocol, motd }`, `Message { id, room, from, text, ts }`, `System { room?, text, ts }`, `UserJoined/UserLeft { room, nickname }`, `NickChanged { old, new }`, `Rooms { rooms }`, `Users { room, users }`, `Error { code, message }`, `Kicked { reason }`, `Announcement { text, ts }`, `Pong`.

Règles de validation (centralisées dans `common`, testées avec proptest) :

- pseudo : 2 à 24 caractères, `[A-Za-z0-9_-]`, unique (insensible à la casse) ;
- nom de salon : 1 à 32 caractères, `[a-z0-9_-]`, salon par défaut `general` ;
- message : 1 à 2000 caractères, trim, pas de caractères de contrôle ;
- taille max d'une trame WebSocket : 8 Kio ;
- **rate limiting** par connexion (ex. 5 messages / 3 s, configurable) avec erreur `rate_limited`.

---

## 4. Fonctionnalités serveur V1

**Chat**
- Connexion avec pseudo unique, salons multiples créés à la volée, diffusion par salon.
- Historique : les 50 derniers messages d'un salon sont renvoyés au `Join` (persistés en SQLite).
- Commandes côté client (`/nick`, `/join`, `/leave`, `/rooms`, `/users`, `/quit`, `/help`) traduites en messages de protocole.
- Heartbeat : ping/pong, déconnexion des clients inactifs (timeout configurable).

**Persistance (SQLite + migrations)**
- Tables : `messages`, `connection_log` (connexion/déconnexion, IP, durée), `rooms`.
- Pool sqlx, écriture des messages **asynchrone** via une tâche dédiée (ne bloque pas le chemin chaud).
- Rétention configurable (purge des anciens messages).

**API admin (JSON) — protégée par jeton**
- Authentification : en-tête `Authorization: Bearer <ADMIN_TOKEN>` (variable d'environnement ; refus de démarrer le dashboard si absent ou < 16 caractères). Comparaison en **temps constant**. Le dashboard demande le jeton à l'ouverture et le garde en `sessionStorage`.
- `GET /api/admin/stats` : uptime, utilisateurs connectés, salons actifs, messages total / par minute (fenêtre glissante), pic de connexions, octets échangés, version.
- `GET /api/admin/users` : pseudo, id, IP, date de connexion, salons, nombre de messages.
- `GET /api/admin/rooms` : nom, nombre d'utilisateurs, nombre de messages.
- `GET /api/admin/connections?limit=` : historique des connexions.
- `POST /api/admin/users/{id}/kick` : expulse (message `Kicked`).
- `POST /api/admin/announce` : annonce diffusée à tous.
- `GET /api/admin/events` : flux **SSE** des événements en temps réel (join, leave, message count, kick...). Le jeton passe par en-tête (utiliser `fetch` + lecture de flux côté JS, pas `EventSource` qui ne gère pas les en-têtes) ou par un ticket court à usage unique — documente le choix dans un ADR.
- Erreurs d'API au format cohérent `{ "error": { "code": "...", "message": "..." } }`.

**Configuration** (clap + variables d'environnement, avec valeurs par défaut) : adresse/port, `ADMIN_TOKEN`, `DATABASE_URL`, niveaux de log, limites (rate limit, taille, timeout), rétention. Fournis un `.env.example`.

---

## 5. Clients

### 5.1 Client TUI (`client-tui`, ratatui + crossterm)
- Arguments : `--server ws://host:port/ws`, `--nick`, `--room`.
- Disposition : zone de messages (défilement, couleurs par pseudo stables, horodatage), liste des utilisateurs du salon, liste/onglets des salons, champ de saisie avec curseur et édition basique (flèches, Début/Fin, suppression), barre d'état (connecté / reconnexion, latence).
- **Architecture** : boucle d'événements unique (`tokio::select!`) fusionnant entrées clavier, messages réseau et tick ; état de l'application séparé du rendu (pattern Elm : `AppState`, `Action`, `update()`, `view()`) pour rendre `update()` testable sans terminal.
- Reconnexion automatique avec backoff exponentiel.
- Restauration correcte du terminal à la sortie, **y compris en cas de panic** (hook de panic).
- Raccourcis : `Entrée` envoyer, `Tab` changer de salon, `PgUp/PgDn` défiler, `Ctrl+C`/`/quit` quitter.

### 5.2 Dashboard web (`crates/server/assets/`)
- Page unique, responsive, thème clair/sombre (`prefers-color-scheme`), accessible (contrastes, navigation clavier, `aria-live` pour les mises à jour).
- Écran de connexion (saisie du jeton) puis vues : **Vue d'ensemble** (cartes de stats + graphique de messages/minute dessiné en SVG ou canvas, sans dépendance lourde), **Utilisateurs** (tableau triable/filtrable, bouton Kick avec confirmation), **Salons**, **Historique des connexions**, **Journal d'événements live**, formulaire d'**annonce**.
- Mise à jour en temps réel via le flux SSE, avec reconnexion automatique et indicateur d'état.
- Aucun secret en dur, échappement systématique du contenu utilisateur (pas de `innerHTML` avec des données non assainies) et **en-têtes de sécurité** (CSP stricte, `X-Content-Type-Options`, `Referrer-Policy`).

---

## 6. Documentation (wiki GitHub)

Rédige tout en **français**, dans `docs/wiki/`, au format compatible **GitHub Wiki** (fichiers `.md` à plat + `Home.md` + `_Sidebar.md` + `_Footer.md`), avec des **diagrammes Mermaid** (rendus nativement par GitHub). Ajoute dans le README un lien vers chaque page et une section « Publier le wiki » expliquant comment pousser `docs/wiki/` vers `<repo>.wiki.git` (et fournis un workflow GitHub Actions optionnel qui le fait automatiquement).

Pages minimales :

1. `Home.md` : présentation, captures/schémas, démarrage en 5 minutes.
2. `Architecture.md` : vue d'ensemble, diagrammes de composants et de séquence (connexion, envoi de message, kick), flux de données, modèle de concurrence.
3. `Protocole.md` : spécification complète du protocole (tous les messages, exemples JSON, codes d'erreur, règles de validation, versionnage).
4. `API-Admin.md` : chaque endpoint (méthode, chemin, auth, corps, réponses, exemples `curl`), format SSE.
5. `Dashboard.md` : guide d'utilisation et structure du code front.
6. `Client-TUI.md` : usage, raccourcis, architecture (Elm-like), tests.
7. `Base-de-donnees.md` : schéma (diagramme ER Mermaid), migrations, rétention.
8. `Configuration.md` : toutes les options et variables d'environnement.
9. `Securite.md` : modèle de menace, authentification admin, rate limiting, validation, durcissement, limites connues.
10. `Tests.md` : stratégie (pyramide), comment lancer chaque type de test, couverture, snapshots.
11. `Developpement.md` : prérequis, build, tâches VS Code, conventions de code et de commit, debug, ajout d'un message au protocole pas à pas.
12. `Deploiement.md` : binaire, Docker, reverse proxy (TLS via Caddy/nginx avec exemple), systemd.
13. `Concepts-Rust.md` : **page pédagogique** qui relie chaque notion Rust (ownership, `Arc`, `mpsc`/`broadcast`, `select!`, traits, `thiserror`, enums serde) à l'endroit précis du code où elle est utilisée, avec liens vers les fichiers.
14. `Roadmap.md` : pistes V2 (comptes + Argon2, messages privés, TLS natif, métriques Prometheus, client web, E2E).
15. `ADR/` : décisions d'architecture numérotées (`0001-...md`) : WebSocket vs TCP brut, canaux vs verrous, SSE, SQLite/sqlx, choix de la lib de dates, auth admin.

Chaque item public Rust doit avoir une **doc rustdoc** (`#![warn(missing_docs)]` sur `common`), et `cargo doc --no-deps --workspace` doit passer sans warning.

---

## 7. Tests (complets)

Objectif : **couverture ≥ 80 %** sur `common` et `server`, ≥ 60 % sur la logique de `client-tui` (hors I/O terminal). Rapport via `cargo llvm-cov`.

- **Unitaires** : validation (pseudo, salon, message), rate limiter (avec temps contrôlé via `tokio::time::pause`), registre d'utilisateurs, calcul des stats (fenêtre glissante), `update()` du TUI, parsing des commandes `/...`.
- **Propriétés (proptest)** : aller-retour sérialisation/désérialisation de tous les messages du protocole ; la validation n'accepte jamais d'entrée hors règles ; aucun panic sur entrées arbitraires.
- **Intégration serveur** : démarrer le serveur sur un **port aléatoire (`:0`)** avec une **DB SQLite en mémoire/temporaire**, connecter de vrais clients `tokio-tungstenite`, et vérifier : handshake, pseudo dupliqué refusé, diffusion par salon, isolation entre salons, historique au join, changement de pseudo, rate limiting, message trop gros, heartbeat/timeout, déconnexion propre, client lent déconnecté, arrêt gracieux, persistance après redémarrage.
- **API admin** : via `tower::ServiceExt::oneshot` : 401 sans jeton / mauvais jeton, stats cohérentes avec l'état réel, kick effectif (le client reçoit `Kicked` et est déconnecté), annonce reçue par tous, flux SSE émettant les événements attendus.
- **Snapshots (insta)** : rendu du TUI avec `TestBackend` (écran vide, conversation, liste d'utilisateurs, état de reconnexion) ; réponses JSON de l'API.
- **Concurrence** : test de charge léger (ex. 200 clients simulés envoyant des messages) vérifiant l'absence de perte/doublon et de deadlock, avec timeout global. Tests stables, **sans `sleep` arbitraire** (utilise des signaux, `timeout`, `pause`).
- **Front** : tests JS minimaux du module d'échappement/formatage (via `node --test` si Node est disponible, sinon test d'intégration vérifiant les en-têtes et le contenu servi). Ne rends pas Node obligatoire pour construire le projet.
- **Qualité** : `cargo deny check`, `cargo doc`, `typos`.

---

## 8. Phases de livraison

1. **Fondations** : workspace, toolchain, lints, `common` (protocole + validation + tests), CI de base, `.vscode`.
2. **Serveur chat** : WebSocket, état, salons, canaux, rate limit, heartbeat, arrêt gracieux + tests d'intégration.
3. **Persistance** : sqlx, migrations, historique, journal de connexions, rétention + tests.
4. **API admin + stats** : auth, endpoints, SSE, sécurité HTTP + tests.
5. **Dashboard web** : toutes les vues, temps réel, accessibilité.
6. **Client TUI** : architecture Elm-like, rendu, reconnexion, tests snapshots.
7. **Documentation** : toutes les pages du wiki, diagrammes, README, rustdoc.
8. **Finition** : Dockerfile, couverture, audit sécurité, nettoyage, vérification de bout en bout (section 10).

---

## 9. Outillage

### 9.1 `.vscode/`

- `extensions.json` : rust-analyzer, CodeLLDB, Even Better TOML, crates (ou équivalent), Error Lens, Markdown Preview Mermaid Support, Test Explorer / nextest si dispo.
- `settings.json` : rust-analyzer avec `check.command = "clippy"`, formatage à l'enregistrement, `files.exclude` pour `target/`.
- `launch.json` (CodeLLDB) : lancer le serveur (avec variables d'env de dev), lancer le client TUI, déboguer un test.
- `tasks.json` (toutes avec `problemMatcher: "$rustc"` quand pertinent, regroupées par `group`) :
  - `build` (par défaut), `build release`
  - `run server` (dev, `ADMIN_TOKEN` de dev), `run client`, `run 2 clients` (tâche composée)
  - `test` (nextest), `test: watch` (cargo-watch si dispo), `coverage` (llvm-cov HTML), `snapshots: review` (cargo insta review)
  - `lint` (fmt --check + clippy `-D warnings`), `fmt`, `deny`, `doc` (cargo doc --open), `typos`
  - `db: migrate`, `db: reset` (supprimer la DB de dev)
  - `check all` : enchaîne fmt, clippy, tests, doc, deny (équivalent de la CI)
  - `docker: build`, `docker: run`
- Fournis aussi un script `scripts/dev.sh` et `scripts/dev.ps1` pour lancer serveur + clients sans VS Code, et un `justfile` miroir des tâches principales.

### 9.2 CI GitHub Actions
- Matrice Linux / macOS / Windows pour build + tests ; clippy et fmt sur Linux ; cache `Swatinem/rust-cache` ; `cargo deny` ; couverture publiée en artefact ; `cargo doc` ; build Docker sans push.
- Workflow de release (sur tag) qui construit les binaires par plateforme et les attache à la release.
- Dependabot pour cargo et GitHub Actions.

---

## 10. Critères d'acceptation (à vérifier et à consigner dans `docs/wiki/Home.md`)

- [ ] `cargo build --workspace --release` réussit ; `cargo clippy ... -D warnings`, `cargo fmt --check`, `cargo doc`, `cargo deny check` passent sans erreur.
- [ ] Tous les tests passent de façon **stable** (lancés 3 fois de suite) ; couverture conforme à la section 7.
- [ ] Scénario manuel validé : lancer le serveur → ouvrir 3 clients TUI avec des pseudos différents dans 2 salons → échanger des messages → voir les stats évoluer en direct dans le dashboard → kicker un utilisateur depuis le dashboard → envoyer une annonce → redémarrer le serveur et retrouver l'historique.
- [ ] Le dashboard refuse tout accès sans jeton valide ; aucun contenu utilisateur n'est injecté sans échappement (test XSS avec un pseudo/message contenant `<script>`).
- [ ] Le wiki s'affiche correctement sur GitHub (liens relatifs valides, diagrammes Mermaid rendus, sidebar fonctionnelle) ; aucun lien mort.
- [ ] Le projet démarre avec une seule commande documentée (`just dev` ou tâche VS Code « run server ») et via `docker run`.

---

## 11. Livrable final

À la fin, produis un résumé court contenant : l'arborescence finale, les commandes essentielles, les décisions d'architecture notables (avec renvoi aux ADR), les limites connues et les prochaines étapes recommandées.

**Commence par la phase 1.** Avant d'écrire du code, affiche un plan détaillé de la phase 1 et signale toute ambiguïté bloquante ; sinon, avance sans attendre de validation.