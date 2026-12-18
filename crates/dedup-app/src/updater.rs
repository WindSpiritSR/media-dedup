use futures_util::StreamExt;
use semver::Version;
use serde::Deserialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::constants::{
    APP_VERSION, CN_GITHUB_MIRROR, DEFAULT_GITHUB_MIRROR, GITHUB_REPO_NAME, GITHUB_REPO_OWNER,
};
use crate::state::MirrorPreset;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub tag_name: String,
    pub html_url: String,
    pub body: String,
    pub installer_asset: Option<ReleaseAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(UpdateInfo),
    Downloading {
        version: String,
        downloaded: u64,
        total: Option<u64>,
    },
    LaunchingInstaller(String),
    Error(String),
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

fn parse_version(raw: &str) -> Option<Version> {
    let trimmed = raw.trim();
    let normalized = trimmed.strip_prefix('v').unwrap_or(trimmed);
    Version::parse(normalized).ok()
}

fn rewrite_github_url(url: &str, mirror: MirrorPreset) -> String {
    match mirror {
        MirrorPreset::Official => url.to_string(),
        MirrorPreset::CnMirror => {
            if let Some(rest) = url.strip_prefix(DEFAULT_GITHUB_MIRROR) {
                format!("{CN_GITHUB_MIRROR}{rest}")
            } else {
                url.to_string()
            }
        }
    }
}

pub async fn check_for_updates(mirror: MirrorPreset) -> Result<Option<UpdateInfo>, String> {
    let api_url = format!(
        "https://api.github.com/repos/{GITHUB_REPO_OWNER}/{GITHUB_REPO_NAME}/releases/latest"
    );

    let client = reqwest::Client::builder()
        .user_agent(format!("MediaDedup/{APP_VERSION}"))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

    let resp = client
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Network request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub API returned status {}", resp.status()));
    }

    let body = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed to read release metadata: {e}"))?;
    let release: GitHubRelease = serde_json::from_slice(&body)
        .map_err(|e| format!("Failed to parse release metadata: {e}"))?;

    let current_ver = parse_version(APP_VERSION)
        .ok_or_else(|| format!("Invalid local version: {APP_VERSION}"))?;
    let remote_ver = parse_version(&release.tag_name)
        .ok_or_else(|| format!("Invalid remote tag: {}", release.tag_name))?;

    if remote_ver <= current_ver {
        return Ok(None);
    }

    let installer_asset = release
        .assets
        .into_iter()
        .find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with("-setup.exe") || lower.ends_with(".exe")
        })
        .map(|a| ReleaseAsset {
            name: a.name,
            download_url: rewrite_github_url(&a.browser_download_url, mirror),
            size: a.size,
        });

    Ok(Some(UpdateInfo {
        version: remote_ver.to_string(),
        tag_name: release.tag_name,
        html_url: release.html_url,
        body: release.body.unwrap_or_default(),
        installer_asset,
    }))
}

pub async fn download_installer(
    url: &str,
    filename: &str,
    on_progress: impl Fn(u64, Option<u64>),
) -> Result<PathBuf, String> {
    let update_dir = std::env::temp_dir().join("MediaDedup-Updates");
    fs::create_dir_all(&update_dir).map_err(|e| format!("Failed to create temp dir: {e}"))?;

    let dest = update_dir.join(filename);
    let tmp = update_dir.join(format!("{filename}.tmp"));

    let client = reqwest::Client::builder()
        .user_agent(format!("MediaDedup/{APP_VERSION}"))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to download installer: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Download failed with HTTP {}", resp.status()));
    }

    let total = resp.content_length();
    let mut downloaded: u64 = 0;
    let mut file =
        fs::File::create(&tmp).map_err(|e| format!("Failed to create temp file: {e}"))?;

    let mut stream = resp.bytes_stream();
    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| format!("Download stream error: {e}"))?;
        file.write_all(&chunk)
            .map_err(|e| format!("Failed to write installer: {e}"))?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        on_progress(downloaded, total);
    }
    file.flush()
        .map_err(|e| format!("Failed to flush installer file: {e}"))?;
    drop(file);

    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::rename(&tmp, &dest).map_err(|e| format!("Failed to finalize installer file: {e}"))?;

    Ok(dest)
}

pub fn launch_installer(installer_path: &Path, app_root: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let dir_arg = format!("/DIR={}", app_root.display());
        Command::new(installer_path)
            .args([
                "/SILENT",
                "/CLOSEAPPLICATIONS",
                "/RESTARTAPPLICATIONS",
                &dir_arg,
            ])
            .spawn()
            .map_err(|e| format!("Failed to launch installer: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (installer_path, app_root);
        Err("Auto-install is currently only supported on Windows".to_string())
    }
}
