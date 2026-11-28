use serde::Deserialize;
use std::path::PathBuf;

/// Configuration lue dans `~/.config/pr-viewer/config.toml` (tout est optionnel).
#[derive(Debug, Clone, PartialEq, Deserialize)]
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
        }
    }
}

impl Config {
    pub fn path() -> Option<PathBuf> {
        dirs::home_dir().map(|h| h.join(".config/pr-viewer/config.toml"))
    }

    /// Charge la config ; un fichier absent donne la config par défaut.
    pub fn load() -> Result<Self, String> {
        let Some(path) = Self::path() else {
            return Ok(Self::default());
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text)
                .map_err(|e| format!("Config invalide ({}) : {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("Lecture de {} impossible : {e}", path.display())),
        }
    }
}
