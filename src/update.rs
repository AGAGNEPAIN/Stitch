//! Vérifie s'il existe une release plus récente que la version en cours.
//!
//! Une seule requête vers `releases/latest`, avec le jeton GitHub de l'app s'il y en a un (le repo
//! est privé : sans jeton, l'API répond 404). Les préversions et brouillons n'y apparaissent pas. L'app ne télécharge rien : elle propose d'ouvrir la page de la release.

use anyhow::{Context, Result};
use reqwest::{StatusCode, header};
use serde::Deserialize;
use std::time::Duration;

/// Version de l'app en cours d'exécution.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Page de téléchargement (constante : on n'ouvre jamais une URL venue de la réponse de l'API).
pub const RELEASES_URL: &str = "https://github.com/AGAGNEPAIN/Stitch/releases/latest";
const LATEST_API: &str = "https://api.github.com/repos/AGAGNEPAIN/Stitch/releases/latest";

/// Une version plus récente que la courante.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    /// Numéro sans le « v » (ex. « 0.2.0 »).
    pub version: String,
}

#[derive(Deserialize)]
struct Latest {
    tag_name: String,
}

/// `Some` si la dernière release publiée est plus récente que `CURRENT`.
/// Aucune release publiée (404) n'est pas une erreur. Sans `token`, la requête est anonyme.
pub async fn check(token: Option<&str>) -> Result<Option<Release>> {
    let mut req = reqwest::Client::builder()
        .user_agent("stitch")
        .timeout(Duration::from_secs(15))
        .build()?
        .get(LATEST_API)
        .header(header::ACCEPT, "application/vnd.github+json");
    if let Some(token) = token {
        req = req.bearer_auth(token);
    }
    let res = req
        .send()
        .await
        .context("GitHub injoignable")?;
    if res.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let latest: Latest = res.error_for_status()?.json().await?;
    Ok(is_newer(&latest.tag_name, CURRENT)
        .then(|| Release { version: latest.tag_name.trim_start_matches('v').to_string() }))
}

/// « v1.2.3 », « 1.2 » ou « 1.2.3-beta.1 » → (1, 2, 3). Les suffixes de préversion sont ignorés.
fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let mut next = || parts.next().map_or(Some(0), |p| p.parse::<u64>().ok());
    let triple = (next()?, next()?, next()?);
    parts.next().is_none().then_some(triple)
}

/// `candidate` est strictement plus récent que `current` (comparaison numérique, pas alphabétique).
fn is_newer(candidate: &str, current: &str) -> bool {
    matches!((parse(candidate), parse(current)), (Some(c), Some(cur)) if c > cur)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("v0.10.0", "0.9.0"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.1.0", "0.2.0"));
    }

    #[test]
    fn ignores_prerelease_suffix_and_garbage() {
        assert!(is_newer("v1.0.0-beta.1", "0.9.0"));
        assert!(!is_newer("latest", "0.1.0"));
        assert!(!is_newer("v1.2.3.4", "0.1.0"));
        assert!(!is_newer("", "0.1.0"));
    }

    #[test]
    fn current_version_is_valid() {
        assert!(parse(CURRENT).is_some());
    }
}
