//! Interface Dioxus : un composant par fichier, nommé d'après lui (`PrRow` → `pr_row.rs`).
//!
//! - `dashboard` : écran principal ; assemble les autres composants et orchestre les actions.
//! - `group_card`, `pr_row`, `pr_drawer`, `ci` : liste des PR et détail.
//! - `action_menu`, `action_dialog`, `feature_dialog`, `settings_dialog` : menus et dialogues.
//! - `toast`, `icons`, `update_banner` : éléments partagés.

mod action_dialog;
mod action_menu;
mod checkout_dialog;
mod ci;
mod commit_list;
mod dashboard;
mod feature_dialog;
mod group_card;
mod icons;
mod pr_drawer;
mod pr_row;
mod settings_dialog;
mod toast;
mod update_banner;

pub use dashboard::Dashboard;
