//! Looks for a newer version among the releases on GitHub.

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/h1dr0nn/tiny-parley/releases/latest";

/// The end of the file name for this system, as the release workflow names it.
const FILE: &str = if cfg!(target_os = "android") {
    "-android-arm64.apk"
} else if cfg!(windows) {
    "-windows-x64-setup.exe"
} else {
    "-macos-arm64.dmg"
};

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub page: String,
    /// The first things its notes name.
    pub news: Vec<String>,
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Deserialize)]
struct Latest {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

/// The newest published release, if it is newer than `current`.
pub fn newer(current: &str) -> Result<Option<Release>> {
    let http: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(crate::tls())
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut r = http
        .get(LATEST)
        .header("accept", "application/vnd.github+json")
        .header("user-agent", "tiny-parley")
        .call()
        .context("GitHub cannot be reached")?;
    match r.status().as_u16() {
        200 => pick(&r.body_mut().read_to_string()?, current, FILE),
        // nothing was published yet
        404 => Ok(None),
        // so many questions an hour are allowed for one address, and an office shares one
        403 | 429 => bail!("GitHub is busy"),
        s => bail!("GitHub answered {s}"),
    }
}

fn pick(json: &str, current: &str, file: &str) -> Result<Option<Release>> {
    let r: Latest = serde_json::from_str(json).context("GitHub gave an unexpected answer")?;
    let version = r.tag_name.trim_start_matches('v');
    if number(version).context("the release has no version")? <= number(current).context("no version")? {
        return Ok(None);
    }
    // a release without a file for this system is not an update for it
    let Some(a) = r.assets.into_iter().find(|a| a.name.ends_with(file)) else { return Ok(None) };
    if a.name.contains(['/', '\\']) {
        bail!("the release has a file with a wrong name");
    }
    let sha256 = a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).context("the release has no checksum")?;
    Ok(Some(Release { version: version.into(), page: r.html_url, news: news(r.body.as_deref().unwrap_or_default()), url: a.browser_download_url, size: a.size, sha256: sha256.into(), name: a.name }))
}

/// The first points of the notes, as plain text. What follows them is about downloading.
fn news(notes: &str) -> Vec<String> {
    let points = notes.lines().take_while(|l| !l.starts_with("## Download"));
    points.filter_map(|l| l.strip_prefix("- ")).take(4).map(|l| l.replace("**", "").replace('`', "").trim().to_string()).collect()
}

fn number(v: &str) -> Option<[u32; 3]> {
    let mut n = v.split('.').map(|x| x.parse().ok());
    let v = [n.next()??, n.next()??, n.next()??];
    n.next().is_none().then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn news_is_what_the_notes_name_first() {
        let notes = "## 0.5.0\r\n\r\n- **One** `x`\r\n- Two\r\n\r\n## 0.4.9\r\n\r\n- Three\r\n\r\n## Downloads\r\n\r\n- No\r\n";
        assert_eq!(news(notes), ["One x", "Two", "Three"]);
        assert_eq!(news(&"- a\n".repeat(9)).len(), 4);
        assert!(news("").is_empty());
    }

    #[test]
    fn finds_only_newer_releases_with_a_file_and_a_checksum() {
        let json = |tag: &str, digest: &str| {
            format!(r#"{{"tag_name":"{tag}","html_url":"https://p","assets":[{{"name":"SHA256SUMS.txt","browser_download_url":"https://s","size":1,"digest":null}},{{"name":"TinyParley-1-macos-arm64.dmg","browser_download_url":"https://d","size":5,"digest":{digest}}}]}}"#)
        };
        let ask = |tag: &str, now: &str| pick(&json(tag, r#""sha256:ab""#), now, "-macos-arm64.dmg").unwrap();
        let r = ask("v0.10.0", "0.9.3").unwrap();
        assert_eq!((r.version.as_str(), r.url.as_str(), r.size, r.sha256.as_str()), ("0.10.0", "https://d", 5, "ab"));
        assert_eq!(ask("v0.9.3", "0.9.3"), None);
        assert_eq!(ask("v0.9.2", "0.9.3"), None);
        assert_eq!(pick(&json("v2.0.0", "null"), "1.0.0", ".exe").unwrap(), None);
        assert!(pick(&json("v2.0.0", "null"), "1.0.0", ".dmg").is_err());
        assert!(pick(&json("nightly", "null"), "1.0.0", ".dmg").is_err());
    }
}
