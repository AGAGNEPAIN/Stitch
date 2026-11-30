<div align="center">

<img src="assets/icon.png" alt="PR viewer" width="96" height="96" />

# PR viewer

**Toutes tes pull requests, rangées par ticket, dans ta barre de menus.**

Arrête de jongler entre vingt onglets GitHub : vois d'un coup d'œil ce qui t'attend, ce qui bloque et ce qui est prêt à merger.

![macOS](https://img.shields.io/badge/macOS-11%2B-000000?logo=apple&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-2024-dea584?logo=rust&logoColor=white)
![Dioxus](https://img.shields.io/badge/Dioxus-0.7-6b5bff)
![Données démo](https://img.shields.io/badge/mode%20d%C3%A9mo-sans%20GitHub-2ea043)

<img src="docs/screenshots/dashboard.png" alt="Dashboard PR viewer" width="860" />

</div>

---

## Pourquoi PR viewer ?

Une feature = souvent plusieurs PR sur plusieurs repos. GitHub te les montre en vrac ; **PR viewer les regroupe par ticket** (`LW-1482`, lu dans le titre ou le nom de branche) et te dit quoi faire ensuite.

- 🎯 **« À traiter » d'abord** : reviews qu'on te demande, tes PR bloquées, tes PR prêtes à merger.
- 🧩 **Regroupement par feature**, par repo, ou en liste simple, avec filtre texte et filtre par repo.
- ⚡ **Toujours à jour** : rechargement complet toutes les 30 s, anticipé par le suivi des notifications GitHub. Les requêtes conditionnelles (`304`) ne consomment pas ton quota.
- 🔗 **PR liées par leur description** : une PR front qui cite sa PR back (`org/api#2318` ou l'URL) rejoint la même feature, même sans clé de ticket.
- 📄 **Description et CI en un clic** : un clic sur une PR ouvre un panneau avec sa description (rendue comme sur GitHub) et le détail des checks, échecs en tête, avec lien vers les logs. Il se met à jour à chaque synchro.
- 🖱️ **Agis sans quitter l'app** : merger, approuver, auto-merge, repasser en brouillon, mettre à jour la branche, fermer.
- 🚀 **Merge d'une feature d'un coup** : toutes ses PR, une par une, dans l'ordre des dépendances (la back avant la front qui la cite).
- 🚦 **Badges** « Conflits », « En retard » et « Auto-merge » sur chaque PR : ce qui bloque saute aux yeux.
- 📣 **Notifications macOS** : review demandée, CI en échec, PR approuvée ou prête à merger, changements demandés, conflits. Un clic ouvre la PR.
- ⚙️ **Réglages dans l'app** : organisations, préfixes de tickets, intervalle de synchro, notifications… appliqués à chaud.
- 🔔 **Barre de menus** : le nombre de PR à traiter s'affiche à côté de l'icône. Fermer la fenêtre la masque, l'app reste là.
- 🆕 **Mises à jour** : un bandeau t'avertit quand une nouvelle version est publiée (désactivable dans les Réglages).
- 🌙 **Thème sombre** soigné, natif, léger (Rust, pas d'Electron).

## En images

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/a-traiter.png" alt="Vue À traiter" /><br /><sub><b>À traiter</b> — ce qui demande vraiment ton attention</sub></td>
    <td width="50%"><img src="docs/screenshots/par-feature.png" alt="Regroupement par feature" /><br /><sub><b>Par feature</b> — toutes les PR d’un ticket réunies, badges compris</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/actions.png" alt="Menu d'actions" /><br /><sub><b>Actions</b> — merger, approuver, auto-merge… en un clic</sub></td>
    <td width="50%"><img src="docs/screenshots/merge-feature.png" alt="Merger une feature" /><br /><sub><b>Merger la feature</b> — toutes ses PR, dans l’ordre des dépendances</sub></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><img src="docs/screenshots/reglages.png" alt="Réglages" width="50%" /><br /><sub><b>Réglages</b> — tout se règle dans l’app, appliqué à chaud</sub></td>
  </tr>
</table>

## Télécharger

Récupère le `.dmg` de la [dernière release](https://github.com/AGAGNEPAIN/pr-viewer/releases/latest) (Mac Apple Silicon), glisse **PR viewer** dans Applications, puis connecte-toi avec `gh auth login` (ou renseigne un jeton dans les Réglages).

> L'app n'est pas notarisée par Apple : au premier lancement, fais un clic droit sur l'app › **Ouvrir**, puis confirme.

## Compiler depuis les sources (3 commandes)

```sh
gh auth login                                              # le jeton est repris de `gh auth token`
git clone https://github.com/AGAGNEPAIN/pr-viewer.git && cd pr-viewer
./scripts/bundle-macos.sh                                  # compile, installe « PR viewer.app » et la lance
```

Et c'est tout : l'icône apparaît dans la barre de menus. Pour la lancer au démarrage : *Réglages Système › Général › Ouverture › ajouter « PR viewer »*.

<details>
<summary><b>Pas encore de Rust ?</b></summary>

```sh
xcode-select --install                                     # outils de compilation Apple
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # ou : brew install rustup && rustup-init
```

</details>

## Essayer sans compte GitHub

```sh
PR_VIEWER_DEMO=1 cargo run      # données fictives, aucune requête GitHub
```

## Configuration

Tout se règle dans l'app : bouton **⚙ Réglages** en haut à droite. Les changements s'appliquent tout de suite et sont enregistrés dans `~/.config/pr-viewer/config.toml`, qu'on peut aussi éditer à la main (modèle : [`config.example.toml`](config.example.toml)). Les repos décochés dans la barre latérale y sont mémorisés.

| Option | Effet |
|---|---|
| `orgs = ["mon-org"]` | limite la recherche à ces organisations |
| `ticket_prefixes = ["LW"]` | détection fiable des tickets, insensible à la casse (`feat/lw-1482-paiement` → `LW-1482`) |
| `ticket_url = "https://…/browse/"` | ajoute un lien « Ticket ↗ » sur chaque feature |
| `full_refresh_secs = 30` | intervalle de synchro (minimum 10) |
| `hidden_repos = ["…"]` | repos décochés au démarrage |
| `code_dirs = ["~/Projects"]` | dossiers de tes clones (recherche récursive), pour le checkout des branches |
| `notifications = true` | notifications macOS |
| `check_updates = true` | prévient quand une nouvelle version est publiée (une requête publique par jour) |
| `token = "ghp_…"` | jeton GitHub (par défaut `$GITHUB_TOKEN`, `$GH_TOKEN`, puis `gh auth token`) |

## Les actions, en détail

Menu **⋯** sur chaque PR : merger (méthode autorisée par le repo, suppression de branche), auto-merge quand c'est prêt, approuver avec commentaire, prête pour review / repasser en brouillon, mettre à jour la branche, fermer, copier la branche ou `gh pr checkout`. Le bouton **Merger** apparaît directement sur tes PR approuvées et vertes. Les actions irréversibles demandent confirmation.

**Merger la feature** (en-tête du groupe) : proposé quand toutes les PR de la feature sont prêtes — ni brouillon, ni conflit, CI verte, aucune review attendue de ta part. Sinon le bouton est grisé et son info-bulle dit pourquoi. Le merge s'arrête à la première erreur.

**Checkout en local** : menu **⋯ › Checkout en local** sur une PR, ou bouton **Checkout** dans l'en-tête d'une feature (une branche par repo ; si une feature a plusieurs PR dans le même repo, tu choisis laquelle). Indique tes dossiers de code dans les Réglages : PR viewer retrouve chaque clone d'après son remote GitHub, récupère la branche (`git fetch`) puis bascule dessus. Un clone avec des modifications non commitées est refusé, et une branche locale qui a divergé n'est jamais écrasée. Les PR venant d'un fork arrivent dans une branche `pr-N`.

**Notifications** : au premier envoi, macOS peut demander l'autorisation ; sinon, active PR viewer dans *Réglages Système › Notifications*. Au-delà de 4 changements d'un coup (au réveil du Mac par exemple), un seul résumé.

## Développement

```sh
cargo run          # données réelles
cargo test         # tests du regroupement et de l'extraction de ticket
```

| Fichier | Rôle |
|---|---|
| `src/main.rs` | fenêtre, icône de barre de menus, boucle de synchro |
| `src/github.rs` | jeton, requête GraphQL (3 recherches en un appel), détails d'une PR à la demande (description, checks), poll des notifications, données de démo |
| `src/github/actions.rs` | mutations GitHub (merge, close, approve, auto-merge…) |
| `src/update.rs` | vérification de la dernière release GitHub (+ tests) |
| `src/notify.rs` | détection des changements entre synchros, notifications macOS |
| `src/model.rs` | modèle de PR, statuts, extraction de ticket et des liens, vues, regroupement, plan de merge (+ tests) |
| `src/ui/` | un composant Dioxus par fichier, nommé d'après lui (`dashboard`, `group_card`, `pr_row`, `pr_drawer`, `action_menu`, dialogues, `toast`…) |
| `assets/style.css` | thème sombre |
| `scripts/` | `bundle-macos.sh` (app), `make-dmg.sh` (.dmg), `screenshots.sh` (captures) |
| `.github/workflows/release.yml` | publie le .dmg sur GitHub à chaque tag `v*` |

### Publier une version

1. Mets à jour `version` dans `Cargo.toml` (puis `cargo build` pour `Cargo.lock`), commit, merge sur `main`.
2. `git tag v0.2.0 && git push origin v0.2.0`

Le workflow [`release.yml`](.github/workflows/release.yml) vérifie que le tag correspond à `Cargo.toml`, lance les tests, construit le `.dmg` et le publie sur la page Releases. Un tag avec suffixe (`v0.2.0-beta.1`) est publié comme préversion : l'app ne la propose pas en mise à jour.

### Régénérer les captures

```sh
./scripts/screenshots.sh        # lance l'app en mode démo et te guide, capture par capture
```

Les images sont écrites dans `docs/screenshots/`.
