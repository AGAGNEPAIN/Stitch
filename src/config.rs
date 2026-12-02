use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Configuration lue dans `~/.config/stitch/config.toml` (tout est optionnel).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    /// Jeton GitHub. Sinon : $GITHUB_TOKEN, $GH_TOKEN, puis `gh auth token`.
    pub token: Option<String>,
    /// Limite la recherche à ces organisations (`org:xxx`). Vide = partout.
    pub orgs: Vec<String>,
    /// Préfixes de tickets reconnus (ex. ["LW"]). Vide = toute clé `ABC-123` en majuscules.
    pub ticket_prefixes: Vec<String>,
    /// URL de base des tickets, la clé est ajoutée à la fin (ex. "https://xxx.atlassian.net/browse/").
    pub ticket_url: Option<String>,
    /// Intervalle de synchro complète, en secondes (minimum 10). Le poll des notifications peut l'anticiper.
    pub full_refresh_secs: u64,
    /// Repos masqués par défaut (nom court, ex. "libs-design-system").
    pub hidden_repos: Vec<String>,
    /// Dossiers où sont tes clones (recherche récursive), pour le checkout des branches de PR. Ex. ["~/Projects"].
    pub code_dirs: Vec<String>,
    /// Notifications macOS (review demandée, CI en échec, PR approuvée…).
    pub notifications: bool,
    /// Prévient quand une nouvelle version est publiée sur GitHub (une requête par jour, avec le jeton GitHub).
    pub check_updates: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            token: None,
            orgs: Vec::new(),
            ticket_prefixes: Vec::new(),
            ticket_url: None,
            full_refresh_secs: 30,
            hidden_repos: Vec::new(),
            code_dirs: Vec::new(),
            notifications: true,
            check_updates: true,
        }
    }
}

impl Config {
    pub fn path() -> Option<PathBuf> {
        dirs::home_dir().map(|h| h.join(".config/stitch/config.toml"))
    }

    /// Reprend la config de l'ancien nom de l'app (`~/.config/pr-viewer/`) si la nouvelle n'existe pas encore.
    fn migrate_legacy(path: &std::path::Path) {
        let Some(old) = dirs::home_dir().map(|h| h.join(".config/pr-viewer/config.toml")) else {
            return;
        };
        if path.exists() || !old.exists() {
            return;
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::copy(&old, path);
    }

    /// Charge la config ; un fichier absent donne la config par défaut.
    pub fn load() -> Result<Self, String> {
        let Some(path) = Self::path() else {
            return Ok(Self::default());
        };
        Self::migrate_legacy(&path);
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text)
                .map_err(|e| format!("Config invalide ({}) : {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("Lecture de {} impossible : {e}", path.display())),
        }
    }

    /// Écrit la config (fichier temporaire puis renommage, pour ne jamais laisser un fichier à moitié écrit).
    pub fn save(&self) -> Result<(), String> {
        let path = Self::path().ok_or("Dossier personnel introuvable")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("Création de {} impossible : {e}", dir.display()))?;
        }
        let body = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        let text = format!("# Réglages de Stitch — modifiables depuis l’app (bouton Réglages).\n\n{body}");
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("Écriture de {} impossible : {e}", tmp.display()))?;
        std::fs::rename(&tmp, &path).map_err(|e| format!("Écriture de {} impossible : {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_toml() {
        let cfg = Config {
            orgs: vec!["acme".into()],
            ticket_prefixes: vec!["LABS".into()],
            ticket_url: Some("https://acme.atlassian.net/browse/".into()),
            full_refresh_secs: 45,
            hidden_repos: vec!["docs".into()],
            code_dirs: vec!["~/Projects".into(), "~/Work".into()],
            notifications: false,
            check_updates: false,
            token: None,
        };
        let text = toml::to_string_pretty(&cfg).unwrap();
        assert!(!text.contains("token"));
        assert_eq!(toml::from_str::<Config>(&text).unwrap(), cfg);
    }
}
