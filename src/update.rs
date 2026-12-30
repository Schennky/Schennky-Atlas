//! Update check against the project's GitHub releases, and one-click install of the setup
//! program attached to the latest release.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_PAGE: &str = "https://github.com/Schennky/Schennky-Atlas/releases";
const LATEST_API: &str = "https://api.github.com/repos/Schennky/Schennky-Atlas/releases/latest";
const USER_AGENT: &str = concat!("SchennkyAtlas/", env!("CARGO_PKG_VERSION"));
/// Setup assets are named `SchennkyAtlas-Setup-<version>.exe` by the release workflow.
const SETUP_PREFIX: &str = "schennkyatlas-setup-";

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    /// `sha256:<hex>`, computed by GitHub when the asset is uploaded.
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub page: String,
    pub notes: String,
    pub installer: Option<Installer>,
}

#[derive(Clone, Debug)]
pub struct Installer {
    pub name: String,
    url: String,
    pub size: u64,
    sha256: Option<String>,
}

/// `v1.2.3`, `1.2` or `1.2.3-beta` → `[1, 2, 3]`; pre-release and build suffixes are ignored.
pub fn parse_version(text: &str) -> Option<[u64; 3]> {
    let core = text.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    let parts: Vec<u64> = core.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    match parts[..] {
        [major, minor] => Some([major, minor, 0]),
        [major, minor, patch] => Some([major, minor, patch]),
        _ => None,
    }
}

fn installer(assets: Vec<ApiAsset>) -> Option<Installer> {
    assets.into_iter().find_map(|a| {
        let lower = a.name.to_ascii_lowercase();
        let safe_name = !a.name.contains(['/', '\\']) && !a.name.contains("..");
        let wanted = lower.starts_with(SETUP_PREFIX) && lower.ends_with(".exe");
        let from_repo = a.browser_download_url.starts_with("https://github.com/Schennky/Schennky-Atlas/releases/download/");
        (safe_name && wanted && from_repo).then(|| Installer {
            sha256: a
                .digest
                .as_deref()
                .and_then(|d| d.strip_prefix("sha256:"))
                .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(str::to_ascii_lowercase),
            name: a.name,
            url: a.browser_download_url,
            size: a.size,
        })
    })
}

/// The release, if it is published, stable and newer than `current`.
fn newer(api: ApiRelease, current: &str) -> Option<Release> {
    if api.draft || api.prerelease || parse_version(&api.tag_name)? <= parse_version(current)? {
        return None;
    }
    let version = api.tag_name.trim_start_matches(['v', 'V']).to_string();
    let page = if api.html_url.starts_with("https://github.com/") { api.html_url } else { RELEASES_PAGE.into() };
    Some(Release { version, page, notes: api.body.unwrap_or_default().trim().to_string(), installer: installer(api.assets) })
}

fn agent(global: Option<Duration>) -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_per_read(Some(Duration::from_secs(20)))
        .timeout_global(global)
        .build()
        .into()
}

/// `Ok(None)` when no newer release is published.
pub fn check() -> Result<Option<Release>, String> {
    let response = agent(Some(Duration::from_secs(20)))
        .get(LATEST_API)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call();
    let mut response = match response {
        Ok(response) => response,
        // No release published yet.
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(ureq::Error::StatusCode(403 | 429)) => {
            return Err("GitHub limite temporairement les vérifications. Réessaie dans une heure.".into())
        }
        Err(err) => return Err(format!("Impossible de contacter GitHub : {err}")),
    };
    let text = response.body_mut().read_to_string().map_err(|err| format!("Réponse de GitHub illisible : {err}"))?;
    let api: ApiRelease = serde_json::from_str(&text).map_err(|err| format!("Réponse de GitHub illisible : {err}"))?;
    Ok(newer(api, CURRENT))
}

/// Downloads the setup program to a temporary folder and checks its size and SHA-256 digest.
pub fn download(installer: &Installer, progress: &Arc<Mutex<String>>) -> Result<PathBuf, String> {
    let expected = installer.sha256.as_deref().ok_or(
        "Cette release ne publie pas d’empreinte SHA-256 pour l’installeur : télécharge-le depuis la page GitHub.",
    )?;
    let dir = std::env::temp_dir().join("SchennkyAtlas-update");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|err| format!("{} : {err}", dir.display()))?;
    let path = dir.join(&installer.name);
    let partial = path.with_extension("part");
    let mut response = agent(None)
        .get(&installer.url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|err| format!("Téléchargement impossible : {err}"))?;
    let mut reader = response.body_mut().as_reader();
    let mut file = std::fs::File::create(&partial).map_err(|err| format!("{} : {err}", partial.display()))?;
    let (mut hasher, mut received, mut buf) = (Sha256::new(), 0u64, vec![0u8; 64 * 1024]);
    loop {
        let n = reader.read(&mut buf).map_err(|err| format!("Téléchargement interrompu : {err}"))?;
        if n == 0 {
            break;
        }
        received += n as u64;
        if received > installer.size {
            return Err("Le fichier téléchargé est plus gros qu’annoncé ; mise à jour annulée.".into());
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|err| format!("{} : {err}", partial.display()))?;
        if let Ok(mut p) = progress.lock() {
            *p = format!("Téléchargement… {} %", received * 100 / installer.size.max(1));
        }
    }
    file.sync_all().map_err(|err| format!("{} : {err}", partial.display()))?;
    drop(file);
    if received != installer.size {
        return Err("Téléchargement incomplet ; mise à jour annulée.".into());
    }
    if format!("{:x}", hasher.finalize()) != expected {
        let _ = std::fs::remove_file(&partial);
        return Err("L’empreinte SHA-256 de l’installeur ne correspond pas ; mise à jour annulée.".into());
    }
    std::fs::rename(&partial, &path).map_err(|err| format!("{} : {err}", path.display()))?;
    Ok(path)
}

/// Starts the setup program in silent mode; it asks for administrator rights, closes this app if
/// still running, and restarts it once installed (`/UPDATE`, see installer\atlas.iss).
pub fn launch(installer: &Path) -> Result<(), String> {
    std::process::Command::new(installer)
        .args(["/SILENT", "/SP-", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS", "/UPDATE"])
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Impossible de lancer l’installeur : {err}"))
}

/// Opens a GitHub page of the project in the default browser.
pub fn open_page(url: &str) -> Result<(), String> {
    if !url.starts_with("https://github.com/Schennky/Schennky-Atlas") {
        return Err("Adresse inattendue.".into());
    }
    std::process::Command::new("explorer.exe").arg(url).spawn().map(|_| ()).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIGEST: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789ABCDEF";

    fn api(tag: &str, assets: Vec<ApiAsset>) -> ApiRelease {
        ApiRelease {
            tag_name: tag.into(),
            html_url: format!("https://github.com/Schennky/Schennky-Atlas/releases/tag/{tag}"),
            body: Some("Notes".into()),
            draft: false,
            prerelease: false,
            assets,
        }
    }

    fn asset(name: &str, url: &str) -> ApiAsset {
        ApiAsset { name: name.into(), browser_download_url: url.into(), size: 42, digest: Some(DIGEST.into()) }
    }

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(parse_version("v1.10.0"), Some([1, 10, 0]));
        assert_eq!(parse_version("2.1"), Some([2, 1, 0]));
        assert_eq!(parse_version("1.2.3-beta.1"), Some([1, 2, 3]));
        assert_eq!(parse_version("latest"), None);
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
    }

    #[test]
    fn only_newer_stable_releases_are_offered() {
        assert!(newer(api("v0.1.0", vec![]), "0.1.0").is_none());
        assert!(newer(api("v0.0.9", vec![]), "0.1.0").is_none());
        let mut pre = api("v0.2.0", vec![]);
        pre.prerelease = true;
        assert!(newer(pre, "0.1.0").is_none());
        let release = newer(api("v0.2.0", vec![]), "0.1.0").unwrap();
        assert_eq!((release.version.as_str(), release.installer.is_none()), ("0.2.0", true));
    }

    #[test]
    fn picks_the_setup_asset_of_this_repository() {
        let base = "https://github.com/Schennky/Schennky-Atlas/releases/download/v0.2.0/";
        let assets = vec![
            asset("SchennkyAtlas-Setup-0.2.0.zip", &format!("{base}SchennkyAtlas-Setup-0.2.0.zip")),
            asset("SchennkyAtlas-Setup-0.2.0.exe", "https://example.com/SchennkyAtlas-Setup-0.2.0.exe"),
            asset("SchennkyAtlas-Setup-0.2.0.exe", &format!("{base}SchennkyAtlas-Setup-0.2.0.exe")),
        ];
        let installer = newer(api("v0.2.0", assets), "0.1.0").unwrap().installer.unwrap();
        assert_eq!(installer.url, format!("{base}SchennkyAtlas-Setup-0.2.0.exe"));
        assert_eq!(installer.sha256.as_deref(), Some(&DIGEST[7..].to_ascii_lowercase()[..]));
    }

    #[test]
    #[ignore = "interroge l’API GitHub"]
    fn live_check() {
        println!("{:?}", check());
    }
}
