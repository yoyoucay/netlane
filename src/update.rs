//! Looks for a newer release on GitHub and installs it when the player says so.

use std::{
    fs,
    io::Read,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use serde::Deserialize;
use ureq::Agent;

use crate::{
    error::{Error, Result},
    sys,
};

const LATEST: &str = "https://api.github.com/repos/yoyoucay/netlane/releases/latest";
const DOWNLOADS: &str = "https://github.com/yoyoucay/netlane/releases/download/";
const SETUP: &str = "netlane-setup-x64.exe";
const LARGEST_SETUP: u64 = 100_000_000;
const LARGEST_ANSWER: u64 = 1_000_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    pub version: String,
    url: String,
    pub size: u64,
    /// As lowercase hexadecimal digits.
    sha256: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
    digest: Option<String>,
}

/// Where to look and what a download has to start with. A release build knows only GitHub.
fn source() -> (String, String) {
    if cfg!(debug_assertions)
        && let Ok(base) = std::env::var("NETLANE_UPDATE_URL")
    {
        return (format!("{base}/latest"), base);
    }
    (LATEST.into(), DOWNLOADS.into())
}

fn agent(timeout: Duration) -> Agent {
    Agent::config_builder()
        .https_only(!cfg!(debug_assertions))
        .user_agent("netlane")
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(timeout))
        .build()
        .into()
}

fn failed(error: impl ToString) -> Error {
    Error::Update(error.to_string())
}

/// The newest release, or `None` if this program is as new.
pub fn check() -> Result<Option<Update>> {
    let (latest, downloads) = source();
    let answer = agent(Duration::from_secs(20)).get(&latest).call();
    let text = match answer {
        // GitHub answers the same for no release and for a private repository.
        Err(ureq::Error::StatusCode(404)) => return Err(Error::NoRelease),
        Err(error) => return Err(failed(error)),
        Ok(mut answer) => answer
            .body_mut()
            .with_config()
            .limit(LARGEST_ANSWER)
            .read_to_string()
            .map_err(failed)?,
    };
    newer(&text, &downloads, env!("CARGO_PKG_VERSION"))
}

fn newer(release: &str, downloads: &str, current: &str) -> Result<Option<Update>> {
    let release: Release = serde_json::from_str(release).map_err(failed)?;
    let version = release.tag_name.trim_start_matches('v');
    match (numbers(version), numbers(current)) {
        (Some(newest), Some(current)) if newest > current => {}
        (Some(_), Some(_)) => return Ok(None),
        _ => return Err(failed(format!("unknown version '{version}'"))),
    }
    let setup = release
        .assets
        .into_iter()
        .find(|asset| asset.name == SETUP)
        .ok_or_else(|| failed(format!("version {version} has no {SETUP}")))?;
    let sha256 = setup
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .ok_or_else(|| failed(format!("version {version} has no checksum")))?
        .to_lowercase();
    if !setup.browser_download_url.starts_with(downloads) || setup.size > LARGEST_SETUP {
        return Err(failed(format!("version {version} is not from netlane")));
    }
    Ok(Some(Update {
        version: version.into(),
        url: setup.browser_download_url,
        size: setup.size,
        sha256,
    }))
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = version
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

impl Update {
    /// Downloads the setup and starts it. The setup closes netlane, replaces it and opens it
    /// again. `received` counts the bytes.
    pub fn install(&self, received: &AtomicU64) -> Result<()> {
        let setup = self.download(received)?;
        sys::command(&setup.to_string_lossy())
            .args(["/S", "/OPEN"])
            .spawn()
            .map(drop)
            .map_err(Error::file("start", setup))
    }

    fn download(&self, received: &AtomicU64) -> Result<PathBuf> {
        let mut answer = agent(Duration::from_secs(600))
            .get(&self.url)
            .call()
            .map_err(failed)?;
        let mut reader = answer
            .body_mut()
            .with_config()
            .limit(LARGEST_SETUP)
            .reader();
        let mut bytes = Vec::with_capacity(self.size as usize);
        let mut part = [0u8; 65_536];
        loop {
            match reader.read(&mut part).map_err(failed)? {
                0 => break,
                count => {
                    bytes.extend_from_slice(&part[..count]);
                    received.store(bytes.len() as u64, Ordering::Relaxed);
                }
            }
        }
        if sha256(&bytes) != self.sha256 {
            return Err(Error::UpdateDamaged);
        }
        let folder = std::env::temp_dir().join("netlane-update");
        fs::create_dir_all(&folder).map_err(Error::file("create", &folder))?;
        let setup = folder.join(SETUP);
        fs::write(&setup, bytes).map_err(Error::file("write", &setup))?;
        Ok(setup)
    }
}

fn sha256(bytes: &[u8]) -> String {
    use ring::digest::{SHA256, digest};
    digest(&SHA256, bytes)
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn release(tag: &str, url: &str, digest: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","assets":[{{"name":"{SETUP}","size":5,"browser_download_url":"{url}","digest":{digest}}}]}}"#
        )
    }

    #[test]
    fn only_a_higher_version_is_an_update() {
        let url = format!("{DOWNLOADS}v0.10.0/{SETUP}");
        let of = |tag: &str| newer(&release(tag, &url, r#""sha256:AB""#), DOWNLOADS, "0.9.1");
        let update = of("v0.10.0").unwrap().unwrap();
        assert_eq!(
            (update.version.as_str(), update.sha256.as_str()),
            ("0.10.0", "ab")
        );
        assert_eq!(of("v0.9.1").unwrap(), None);
        assert_eq!(of("0.8.9").unwrap(), None);
        assert!(of("nightly").is_err());
    }

    #[test]
    fn a_setup_from_elsewhere_or_without_checksum_is_refused() {
        let from =
            |url: &str, digest: &str| newer(&release("v9.0.0", url, digest), DOWNLOADS, "0.9.1");
        assert!(from("https://example.com/x.exe", r#""sha256:ab""#).is_err());
        assert!(from(&format!("{DOWNLOADS}v9.0.0/{SETUP}"), "null").is_err());
        assert!(newer(r#"{"tag_name":"v9.0.0","assets":[]}"#, DOWNLOADS, "0.9.1").is_err());
    }

    #[test]
    fn checksum_is_that_of_the_standard() {
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
