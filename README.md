# PR viewer

Barre de menus + dashboard macOS pour suivre ses pull requests GitHub, regroupées par feature
(clé de ticket dans le titre ou la branche, ex. `LW-1482`), en Rust avec [Dioxus](https://dioxuslabs.com) 0.7.

- **Vues** : À traiter (reviews demandées, mes PR bloquées ou prêtes à merger), À reviewer, Mes PR, Toutes.
- **Regroupement** : par feature, par repo ou en liste ; filtre texte et filtre par repo.
- **Synchro** : rechargement complet toutes les 30 s (réglable via `full_refresh_secs`), plus un suivi de
  `/notifications` en requêtes conditionnelles (un 304 ne consomme pas de quota) qui peut l'anticiper.
- **Actions** (menu ⋯ sur chaque PR) : merger (méthode autorisée par le repo, suppression de branche),
  auto-merge quand c'est prêt, approuver avec commentaire, prête pour review / repasser en brouillon,
  mettre à jour la branche, fermer ; copier la branche ou `gh pr checkout`. Le bouton « Merger » apparaît
  directement sur tes PR approuvées et vertes. Les actions irréversibles demandent confirmation.
- **Barre de menus** : le nombre de PR à traiter s'affiche à côté de l'icône ; fermer la fenêtre la masque.

## Prérequis

```sh
xcode-select --install                     # outils de compilation Apple (si pas déjà là)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # ou : brew install rustup && rustup-init
gh auth login                              # le jeton est repris de `gh auth token`
```

## Lancer en dev

```sh
cargo run                       # données réelles
PR_VIEWER_DEMO=1 cargo run      # données fictives, sans GitHub
cargo test                      # tests du regroupement / extraction de ticket
```

## Installer l'app

```sh
./scripts/bundle-macos.sh       # compile, crée « PR viewer.app », l'installe dans /Applications et la lance
```

Pour la lancer au démarrage : Réglages Système › Général › Ouverture › ajouter « PR viewer ».

## Configuration

Facultative : `~/.config/pr-viewer/config.toml` (voir `config.example.toml`). Les plus utiles :
`orgs` pour limiter la recherche, `ticket_prefixes = ["LW"]` pour une détection fiable des tickets,
`ticket_url` pour le lien vers le ticket.

## Structure

| Fichier | Rôle |
|---|---|
| `src/main.rs` | fenêtre, icône de barre de menus, boucle de synchro |
| `src/github.rs` | jeton, requête GraphQL (3 recherches en un appel), poll des notifications, données de démo |
| `src/actions.rs` | mutations GitHub (merge, close, approve, auto-merge…) |
| `src/model.rs` | modèle de PR, statuts, extraction de ticket, vues, regroupement (+ tests) |
| `src/ui.rs` | composants Dioxus (dashboard, groupe, ligne de PR) |
| `assets/style.css` | thème sombre (tokens Hestia) |
