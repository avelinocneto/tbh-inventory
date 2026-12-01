//! Verificação de atualização pelo GitHub Releases.
//!
//! Consulta a última release pública do repositório e compara com a versão do
//! app. Não envia nenhum dado do usuário: é um GET anônimo na API pública do GitHub.

use serde::{Deserialize, Serialize};

const LATEST_URL: &str = "https://api.github.com/repos/avelinocneto/tbh-inventory/releases/latest";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub release_url: String,
    /// Link direto do instalador (setup.exe), se houver
    pub installer_url: Option<String>,
    pub notes: String,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

/// Converte "v1.2.3" em (1, 2, 3) para comparar versões.
pub fn parse_version(v: &str) -> (u64, u64, u64) {
    let mut it = v.trim().trim_start_matches(['v', 'V']).split(|c: char| c == '.' || c == '-').map(|p| p.parse::<u64>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

pub async fn check(current: &str) -> Result<UpdateInfo, String> {
    let client = reqwest::Client::builder()
        .user_agent("tbh-inventory-desktop")
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(LATEST_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Sem conexão com o GitHub: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub respondeu HTTP {}", resp.status()));
    }
    let rel: Release = resp.json().await.map_err(|e| e.to_string())?;
    let installer_url = rel
        .assets
        .iter()
        .find(|a| a.name.ends_with("-setup.exe"))
        .map(|a| a.browser_download_url.clone());
    Ok(UpdateInfo {
        current: current.to_string(),
        available: parse_version(&rel.tag_name) > parse_version(current),
        latest: rel.tag_name,
        release_url: rel.html_url,
        installer_url,
        notes: rel.body.unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::parse_version;

    #[test]
    fn compares_versions() {
        assert!(parse_version("v0.1.10") > parse_version("0.1.9"));
        assert!(parse_version("v1.0.0") > parse_version("v0.9.9"));
        assert_eq!(parse_version("v0.1.1"), (0, 1, 1));
    }
}
