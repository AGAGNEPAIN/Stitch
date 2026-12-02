# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Stitch : app macOS de barre de menus (Rust 2024 + Dioxus 0.7 desktop) qui regroupe les pull requests GitHub par ticket. Le README, les messages de commit, les commentaires et les libellés d'UI sont en français : continue dans cette langue.

## Commandes

```sh
cargo run                       # données réelles (jeton : config, $GITHUB_TOKEN, $GH_TOKEN, puis `gh auth token`)
STITCH_DEMO=1 cargo run      # données fictives, aucune requête réseau, actions simulées
cargo test                      # tous les tests (unitaires, dans les modules)
cargo test <nom>                # un seul test, ex. `cargo test feature_merge_plan`
./scripts/bundle-macos.sh [--no-install]   # compile en release, assemble « Stitch.app » (et l'installe)
./scripts/make-dmg.sh           # .dmg à partir du bundle
```

Pas de lint/format configurés au-delà de `cargo fmt`/`clippy` par défaut. Pas de dossier `tests/` : les tests sont des `#[cfg(test)]` dans `config`, `github`, `update`, `notify`, `checkout`, `model` et `ui/settings_dialog`.

## Architecture

- **`main.rs`** : fenêtre Dioxus, icône de barre de menus (le compteur « à traiter » s'affiche en titre du tray) et deux boucles `use_future` : `sync_loop` et `update_loop`. Fermer la fenêtre la masque (`WindowHides`). `Config` est un `Signal` : les réglages s'appliquent à chaud, et `sync_loop` recrée le client GitHub si le jeton change.
- **Synchro** (`sync_loop`) : rechargement complet toutes les `full_refresh_secs` (min. 10), anticipé par un poll conditionnel de `/notifications` (`304` = pas de quota consommé). Une `tokio::sync::Notify` partagée permet de forcer une synchro depuis l'UI ou le menu du tray. L'indicateur « Synchro… » n'apparaît que pour une synchro forcée ou la première, pas pour le rechargement périodique.
- **`github.rs`** : `Api` (client HTTP partagé avec les actions) et `GitHub` (synchro : une requête GraphQL à 3 recherches). `github/actions.rs` contient les mutations (merge, close, approve, auto-merge…). Le mode démo passe par `Api::demo()` (`is_demo()`), qui court-circuite les appels réseau : toute nouvelle action ou requête doit gérer ce cas.
- **`model.rs`** : cœur métier, sans UI ni réseau. `Pr`, statuts, extraction du ticket (`TicketMatcher`, titre/branche) et des liens entre PR (`parse_refs`, dans la description), vues (`View`), regroupement (`group`, `GroupBy`) et `feature_merge_plan` (ordre de merge selon les dépendances entre PR). C'est là que se trouve l'essentiel des tests.
- **`notify.rs`** : `diff` compare deux snapshots pour produire des notifications macOS (`BUNDLE_ID` doit rester identique à celui de `scripts/bundle-macos.sh`, un test le vérifie).
- **`checkout.rs`** : retrouve les clones locaux (scan récursif de `code_dirs`, indexés par remote GitHub) puis `git fetch` + `git switch` via `std::process::Command`. Règles de sécurité à conserver : clone sale refusé, branche locale divergente jamais écrasée, PR de fork dans `pr-N`.
- **`update.rs`** : vérifie la dernière release GitHub (une requête par jour, avec le jeton GitHub), ignore les préversions.
- **`ui/`** : un composant Dioxus par fichier. `Dashboard` orchestre ; les dialogues (`action_dialog`, `feature_dialog`, `checkout_dialog`, `settings_dialog`) et le panneau `pr_drawer` s'appuient sur `Api` et les signaux passés en props. Le style est un unique `assets/style.css` (thème sombre), embarqué via `include_str!`.
- **Config** : `~/.config/stitch/config.toml` (modèle : `config.example.toml`), écrit par les Réglages.

## Release

Tag `vX.Y.Z` poussé → `.github/workflows/release.yml` (runner `macos-15`) vérifie que le tag égale `version` dans `Cargo.toml`, lance `cargo test --locked`, construit le `.dmg` et le publie. Un tag avec suffixe (`-beta.1`) est une préversion. Penser à `cargo build` après avoir bumpé la version pour mettre à jour `Cargo.lock`.

## À savoir

- `Claude outputs/` est un dossier suivi par git mais obsolète (copie ancienne de `release.yml`, encore sur `macos-14`) : la source de vérité est `.github/workflows/release.yml`.
- `docs/screenshots/` se régénère avec `./scripts/screenshots.sh` (mode démo).
