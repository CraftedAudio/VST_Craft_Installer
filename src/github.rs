//! Minimal GitHub REST client: latest release, and asset downloads with SHA-256 checks.
//!
//! Assets are always downloaded through the API asset URL with `Accept: application/octet-stream`,
//! which works for public repos without a token and for private repos with one. (The
//! `browser_download_url` in the manifest only works without a token once the repo is public.)

use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::config::{APP_NAME, VERSION};

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    pub name: String,
    /// API URL of the asset (download with `Accept: application/octet-stream`).
    pub url: String,
    #[serde(default)]
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
    /// `sha256:<hex>` on newer releases; may be missing.
    #[serde(default)]
    pub digest: Option<String>,
}

impl Asset {
    pub fn sha256(&self) -> Option<&str> {
        self.digest.as_deref()?.strip_prefix("sha256:")
    }
}

impl Release {
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

#[derive(Clone)]
pub struct Client {
    agent: ureq::Agent,
    token: Option<String>,
}

impl Client {
    pub fn new(token: Option<String>) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .user_agent(format!("{}/{VERSION}", APP_NAME.replace(' ', "-")))
            .build()
            .into();
        Client { agent, token }
    }

    pub fn has_token(&self) -> bool {
        self.token.is_some()
    }

    fn get(&self, url: &str, accept: &str) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        let mut req = self
            .agent
            .get(url)
            .header("Accept", accept)
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(token) = &self.token {
            req = req.header("Authorization", &format!("Bearer {token}"));
        }
        req
    }

    /// The latest published (non-draft, non-prerelease) release of `owner/name`.
    pub fn latest_release(&self, repo: &str) -> Result<Release> {
        let url = format!("https://api.github.com/repos/{repo}/releases/latest");
        let mut resp = match self.get(&url, "application/vnd.github+json").call() {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(404)) => bail!(
                "No published release found for {repo}. If the repo is still private, \
                 set VST_CRAFT_TOKEN to a token with read access and restart."
            ),
            Err(ureq::Error::StatusCode(code @ (401 | 403))) => bail!(
                "GitHub refused the request for {repo} (HTTP {code}). The token may be wrong \
                 or expired, or the hourly API limit for unauthenticated use was reached."
            ),
            Err(e) => return Err(e).with_context(|| format!("Could not reach GitHub for {repo}")),
        };
        resp.body_mut()
            .read_json::<Release>()
            .with_context(|| format!("Unexpected release data from {repo}"))
    }

    /// Downloads a small asset (such as `manifest.json`) into memory.
    pub fn asset_text(&self, asset: &Asset) -> Result<String> {
        let mut resp = self
            .get(&asset.url, "application/octet-stream")
            .call()
            .with_context(|| format!("Could not download {}", asset.name))?;
        resp.body_mut()
            .with_config()
            .limit(16 * 1024 * 1024)
            .read_to_string()
            .with_context(|| format!("Could not read {}", asset.name))
    }

    /// Streams an asset to `dest`, hashing as it goes. Fails (and deletes `dest`) if the size or
    /// SHA-256 don't match, or if `cancel` is set. `progress` gets (bytes so far, total bytes).
    pub fn download(
        &self,
        asset: &Asset,
        dest: &Path,
        expected_sha256: &str,
        expected_size: Option<u64>,
        cancel: &Arc<AtomicBool>,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<()> {
        let result = self.download_inner(
            asset,
            dest,
            expected_sha256,
            expected_size,
            cancel,
            progress,
        );
        if result.is_err() {
            let _ = std::fs::remove_file(dest);
        }
        result
    }

    fn download_inner(
        &self,
        asset: &Asset,
        dest: &Path,
        expected_sha256: &str,
        expected_size: Option<u64>,
        cancel: &Arc<AtomicBool>,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<()> {
        let resp = self
            .get(&asset.url, "application/octet-stream")
            .config()
            // Large suites take a while; only the connect and first byte are timed.
            .timeout_global(None)
            .build()
            .call()
            .with_context(|| format!("Could not download {}", asset.name))?;
        let total = expected_size.unwrap_or(asset.size);
        let mut reader = resp.into_body().into_with_config().limit(u64::MAX).reader();
        let mut out = BufWriter::new(
            File::create(dest).with_context(|| format!("Could not create {}", dest.display()))?,
        );
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut done = 0u64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                bail!("Cancelled");
            }
            let n = reader
                .read(&mut buf)
                .with_context(|| format!("Download of {} was interrupted", asset.name))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n])
                .with_context(|| format!("Could not write {}", dest.display()))?;
            done += n as u64;
            progress(done, total);
        }
        out.flush()?;
        drop(out);

        if let Some(size) = expected_size
            && done != size
        {
            bail!(
                "{} is {done} bytes, expected {size}. Try again.",
                asset.name
            );
        }
        let actual = hex(&hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected_sha256.trim()) {
            bail!(
                "SHA-256 check failed for {}: expected {}, got {actual}. \
                 Nothing was installed.",
                asset.name,
                expected_sha256.trim()
            );
        }
        Ok(())
    }
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}
