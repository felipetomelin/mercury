use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    fmt, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Stdio,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::{agent_label, parse_agent_label, Agent};

pub(crate) const MANIFEST_ENGINE_VERSION: u32 = 3;
const DEFAULT_CATALOG_URL: &str = crate::update::AGENT_DETECTION_CATALOG_URL;
const CATALOG_URL_ENV: &str = "MERCURY_AGENT_DETECTION_MANIFEST_CATALOG_URL";
const MAX_FETCH_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone)]
pub(crate) struct ManifestVersion(String);

impl ManifestVersion {
    pub(crate) fn parse(value: &str) -> Result<Self, String> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err("version must not be empty".to_string());
        }
        for segment in trimmed.split('.') {
            if segment.is_empty() {
                return Err(format!("version {trimmed:?} contains an empty segment"));
            }
            if !segment.chars().all(|ch| ch.is_ascii_digit()) {
                return Err(format!("version {trimmed:?} must be dotted numeric"));
            }
            segment
                .parse::<u64>()
                .map_err(|_| format!("version {trimmed:?} contains an oversized segment"))?;
        }
        Ok(Self(trimmed.to_string()))
    }
}

impl fmt::Display for ManifestVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for ManifestVersion {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).map_err(serde::de::Error::custom)
    }
}

impl Serialize for ManifestVersion {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.0)
    }
}

impl Ord for ManifestVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        let mut left = self.0.split('.');
        let mut right = other.0.split('.');

        loop {
            match (left.next(), right.next()) {
                (Some(left), Some(right)) => {
                    let left = left.parse::<u64>().unwrap_or(0);
                    let right = right.parse::<u64>().unwrap_or(0);
                    match left.cmp(&right) {
                        Ordering::Equal => {}
                        ordering => return ordering,
                    }
                }
                (Some(left), None) => {
                    let left = left.parse::<u64>().unwrap_or(0);
                    if left == 0 {
                        continue;
                    }
                    return Ordering::Greater;
                }
                (None, Some(right)) => {
                    let right = right.parse::<u64>().unwrap_or(0);
                    if right == 0 {
                        continue;
                    }
                    return Ordering::Less;
                }
                (None, None) => return Ordering::Equal,
            }
        }
    }
}

impl PartialOrd for ManifestVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for ManifestVersion {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for ManifestVersion {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ManifestUpdateCommit {
    pub(crate) agent: Agent,
    pub(crate) version: ManifestVersion,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) struct ManifestUpdateStatus {
    pub(crate) last_check_unix: Option<u64>,
    pub(crate) last_result: Option<String>,
    #[serde(default)]
    pub(crate) agents: BTreeMap<String, AgentRemoteStatus>,
}

impl ManifestUpdateStatus {
    pub(crate) fn agent_status(&self, agent: Agent) -> Option<AgentRemoteStatus> {
        self.agents.get(agent_label(agent)).cloned()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AgentRemoteStatus {
    pub(crate) cached_version: Option<String>,
    pub(crate) attempted_version: Option<String>,
    pub(crate) last_checked_unix: Option<u64>,
    pub(crate) last_result: String,
    pub(crate) last_error: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestCatalog {
    schema_version: u32,
    #[serde(default)]
    agents: Vec<ManifestCatalogAgent>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestCatalogAgent {
    id: String,
    path: String,
    #[serde(default)]
    sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CatalogAgent {
    agent: Agent,
    path: String,
    sha256: Option<String>,
}

#[derive(Deserialize)]
struct FeedWithCatalog {
    agent_detection: Option<FeedCatalogPin>,
}

#[derive(Deserialize)]
struct FeedCatalogPin {
    sha256: String,
}

fn verify_sha256(what: &str, content: &str, expected: &str) -> Result<(), String> {
    let expected = expected.trim().to_ascii_lowercase();
    let actual = crate::checksum::bytes_sha256(content.as_bytes());
    if actual != expected {
        return Err(format!(
            "{what} sha256 mismatch: expected {expected}, got {actual}"
        ));
    }
    Ok(())
}

pub(crate) fn auto_update(events: tokio::sync::mpsc::Sender<crate::events::AppEvent>) {
    let result = check_and_update();
    let status = match result {
        Ok(output) => {
            let activated = agents_needing_cache_reload(&output);
            if !activated.is_empty() {
                super::manifest::reload_manifests_for_agents(&activated);
            }
            let _ = events.blocking_send(crate::events::AppEvent::AgentDetectionManifestsUpdated {
                updated: output.updated,
                activated,
                status: output.status,
            });
            return;
        }
        Err(err) => {
            tracing::warn!("agent detection manifest update failed: {err}");
            let mut status = load_status();
            status.last_check_unix = Some(now_unix());
            status.last_result = Some(format!("failed: {err}"));
            let _ = save_status(&status);
            status
        }
    };
    let _ = events.blocking_send(crate::events::AppEvent::AgentDetectionManifestsUpdated {
        updated: Vec::new(),
        activated: Vec::new(),
        status,
    });
}

fn agents_needing_cache_reload(output: &ManifestUpdateOutput) -> Vec<Agent> {
    let loaded = super::manifest::manifest_summaries();
    let mut activated = output
        .updated
        .iter()
        .map(|commit| commit.agent)
        .collect::<Vec<_>>();

    for agent in &output.checked {
        let agent = *agent;
        let Some(status) = output.status.agent_status(agent) else {
            continue;
        };
        if status.last_result != "current" && status.last_result != "updated" {
            continue;
        }
        let loaded_version = loaded
            .iter()
            .find(|summary| summary.agent == agent)
            .and_then(|summary| summary.cached_remote_version.as_deref());
        let disk_version = cached_remote_version(agent).map(|version| version.to_string());
        if loaded_version != disk_version.as_deref() && !activated.contains(&agent) {
            activated.push(agent);
        }
    }

    activated
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ManifestUpdateOutput {
    pub(crate) checked: Vec<Agent>,
    pub(crate) updated: Vec<ManifestUpdateCommit>,
    pub(crate) status: ManifestUpdateStatus,
}

pub(crate) fn check_and_update() -> Result<ManifestUpdateOutput, String> {
    // An explicit override (tests, local mirrors) is used as-is, unpinned.
    // The default source is the GitHub Releases feed, verified against the
    // SHA-256 pinned in latest.json. Any failure is an Err: the caller keeps
    // the bundled and previously committed manifests.
    if std::env::var(CATALOG_URL_ENV)
        .ok()
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
    {
        return check_and_update_from_url(&catalog_url(), None, &fetch_text);
    }
    check_release_catalog(&fetch_text)
}

fn check_release_catalog(
    fetch: &dyn Fn(&str) -> Result<String, String>,
) -> Result<ManifestUpdateOutput, String> {
    let feed = fetch(crate::update::STABLE_UPDATE_MANIFEST_URL)?;
    let feed: FeedWithCatalog =
        serde_json::from_str(&feed).map_err(|err| format!("invalid update feed: {err}"))?;
    let pin = feed
        .agent_detection
        .ok_or_else(|| "update feed does not pin an agent-detection catalog".to_string())?;
    check_and_update_from_url(DEFAULT_CATALOG_URL, Some(&pin.sha256), fetch)
}

fn check_and_update_from_url(
    url: &str,
    pinned_sha256: Option<&str>,
    fetch: &dyn Fn(&str) -> Result<String, String>,
) -> Result<ManifestUpdateOutput, String> {
    let index = fetch(url)?;
    if let Some(expected) = pinned_sha256 {
        verify_sha256("catalog", &index, expected)?;
    }
    let catalog = parse_catalog(&index)?;
    let base_url = base_url(url)?;
    let mut status = load_status();
    let check_time = now_unix();
    status.last_check_unix = Some(check_time);
    status.last_result = Some("checked".to_string());

    let checked = catalog.iter().map(|entry| entry.agent).collect::<Vec<_>>();
    let mut updated = Vec::new();
    for entry in catalog {
        let agent_id = agent_label(entry.agent).to_string();
        let manifest_url = join_url(&base_url, &entry.path)?;
        match fetch(&manifest_url)
            .map_err(|err| format!("fetch failed: {err}"))
            .and_then(|content| {
                match entry.sha256.as_deref() {
                    Some(expected) => {
                        verify_sha256(&format!("manifest {agent_id}"), &content, expected)?
                    }
                    None if pinned_sha256.is_some() => {
                        return Err(format!("catalog entry {agent_id} has no sha256"))
                    }
                    None => {}
                }
                if pinned_sha256.is_some() {
                    enforce_version_ceiling(entry.agent, &content, check_time)?;
                }
                process_agent_manifest(entry.agent, &content, check_time)
            }) {
            Ok(Some(commit)) => {
                status.agents.insert(
                    agent_id,
                    AgentRemoteStatus {
                        cached_version: Some(commit.version.to_string()),
                        attempted_version: Some(commit.version.to_string()),
                        last_checked_unix: Some(check_time),
                        last_result: "updated".to_string(),
                        last_error: None,
                    },
                );
                updated.push(commit);
            }
            Ok(None) => {
                let cached_version = cached_remote_version(entry.agent);
                status.agents.insert(
                    agent_id,
                    AgentRemoteStatus {
                        cached_version: cached_version.map(|version| version.to_string()),
                        attempted_version: None,
                        last_checked_unix: Some(check_time),
                        last_result: "current".to_string(),
                        last_error: None,
                    },
                );
            }
            Err(err) => {
                tracing::warn!(
                    agent = agent_label(entry.agent),
                    error = %err,
                    "agent detection manifest update failed for agent"
                );
                let cached_version = cached_remote_version(entry.agent);
                status.agents.insert(
                    agent_id,
                    AgentRemoteStatus {
                        cached_version: cached_version.map(|version| version.to_string()),
                        attempted_version: None,
                        last_checked_unix: Some(check_time),
                        last_result: "failed".to_string(),
                        last_error: Some(err),
                    },
                );
            }
        }
    }

    if let Err(err) = save_status(&status) {
        tracing::warn!("failed to save agent detection manifest update status: {err}");
        status.last_result = Some(format!("failed_to_save_status: {err}"));
    }
    Ok(ManifestUpdateOutput {
        checked,
        updated,
        status,
    })
}

/// Manifest versions are dated (`YYYY.MM.DD.N`). A version dated more than
/// this many days after the local clock is not a release: it only serves to
/// win every later comparison and pin a poisoned cache.
const MAX_VERSION_FUTURE_DAYS: u64 = 2;

fn manifest_version_ceiling(now_unix: u64) -> ManifestVersion {
    // Civil date from days since the epoch (Howard Hinnant's algorithm).
    let days = (now_unix / 86_400 + MAX_VERSION_FUTURE_DAYS) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    ManifestVersion(format!("{year}.{month}.{day}.{}", u32::MAX))
}

/// Rejects a manifest dated implausibly far ahead and discards a cached one
/// that already is, so a poisoned future version cannot outrank every real
/// release forever. Applied to the pinned release catalog only.
fn enforce_version_ceiling(agent: Agent, content: &str, now: u64) -> Result<(), String> {
    let ceiling = manifest_version_ceiling(now);
    let parsed = super::manifest::parse_remote_manifest_for_agent(agent, content)?;
    if parsed.version > ceiling {
        return Err(format!(
            "remote version {} is in the future (limit {ceiling})",
            parsed.version
        ));
    }
    if cached_remote_version(agent).is_some_and(|cached| cached > ceiling) {
        tracing::warn!(
            agent = agent_label(agent),
            "discarding cached manifest with a version in the future"
        );
        fs::remove_file(remote_manifest_path(agent)).map_err(|err| err.to_string())?;
    }
    Ok(())
}

fn process_agent_manifest(
    agent: Agent,
    content: &str,
    _check_time: u64,
) -> Result<Option<ManifestUpdateCommit>, String> {
    let parsed = super::manifest::parse_remote_manifest_for_agent(agent, content)?;
    if let Some(current) = cached_remote_version(agent) {
        match parsed.version.cmp(&current) {
            Ordering::Less => {
                return Err(format!(
                    "remote version {} is older than cached {current}",
                    parsed.version
                ))
            }
            Ordering::Equal => {
                let committed = fs::read_to_string(remote_manifest_path(agent)).unwrap_or_default();
                if committed != content {
                    return Err(format!(
                        "remote version {} changed content without a version bump",
                        parsed.version
                    ));
                }
                return Ok(None);
            }
            Ordering::Greater => {}
        }
    }

    commit_remote_manifest(agent, content)?;
    Ok(Some(ManifestUpdateCommit {
        agent,
        version: parsed.version,
    }))
}

fn parse_catalog(content: &str) -> Result<Vec<CatalogAgent>, String> {
    let catalog: ManifestCatalog =
        toml::from_str(content).map_err(|err| format!("failed to parse catalog TOML: {err}"))?;
    if catalog.schema_version != 1 {
        return Err(format!(
            "unsupported catalog schema_version {}",
            catalog.schema_version
        ));
    }

    let mut seen = BTreeSet::new();
    let mut agents = Vec::new();
    for entry in catalog.agents {
        let Some(agent) = parse_agent_label(&entry.id) else {
            tracing::warn!(agent = entry.id, "skipping unknown remote manifest agent");
            continue;
        };
        if entry.path.trim().is_empty() {
            return Err(format!("catalog entry {} has an empty path", entry.id));
        }
        if entry.path.contains("://")
            || entry.path.starts_with('/')
            || entry.path.split('/').any(|part| part == "..")
        {
            return Err(format!(
                "catalog entry {} has an unsafe path {}",
                entry.id, entry.path
            ));
        }
        if !seen.insert(agent_label(agent).to_string()) {
            return Err(format!("catalog contains duplicate agent {}", entry.id));
        }
        agents.push(CatalogAgent {
            agent,
            path: entry.path,
            sha256: entry.sha256,
        });
    }
    Ok(agents)
}

pub(crate) fn load_status() -> ManifestUpdateStatus {
    let path = status_path();
    let Ok(content) = fs::read_to_string(&path) else {
        return ManifestUpdateStatus::default();
    };
    toml::from_str(&content).unwrap_or_else(|err| {
        tracing::warn!(
            path = %path.display(),
            "failed to parse agent detection manifest status: {err}"
        );
        ManifestUpdateStatus::default()
    })
}

fn save_status(status: &ManifestUpdateStatus) -> Result<(), String> {
    let path = status_path();
    let parent = path
        .parent()
        .ok_or_else(|| format!("status path {} has no parent", path.display()))?;
    fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    let content = toml::to_string_pretty(status).map_err(|err| err.to_string())?;
    atomic_write(&path, content.as_bytes())
}

pub(crate) fn status_path() -> PathBuf {
    state_root().join("status.toml")
}

pub(crate) fn remote_manifest_path(agent: Agent) -> PathBuf {
    state_root()
        .join("remote")
        .join(format!("{}.toml", agent_label(agent)))
}

pub(crate) fn cached_remote_version(agent: Agent) -> Option<ManifestVersion> {
    let content = fs::read_to_string(remote_manifest_path(agent)).ok()?;
    super::manifest::parse_remote_manifest_for_agent(agent, &content)
        .ok()
        .map(|parsed| parsed.version)
}

fn commit_remote_manifest(agent: Agent, content: &str) -> Result<(), String> {
    let path = remote_manifest_path(agent);
    let parent = path
        .parent()
        .ok_or_else(|| format!("remote manifest path {} has no parent", path.display()))?;
    fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    atomic_write(&path, content.as_bytes())
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("path {} has no parent", path.display()))?;
    fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    let tmp_path = parent.join(format!(
        ".{}.{}.{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("manifest"),
        std::process::id(),
        now_nanos()
    ));
    {
        let mut file = fs::File::create(&tmp_path).map_err(|err| err.to_string())?;
        if let Err(err) = file.write_all(bytes).and_then(|_| file.sync_all()) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.to_string());
        }
    }
    fs::rename(&tmp_path, path).map_err(|err| {
        let _ = fs::remove_file(&tmp_path);
        err.to_string()
    })?;
    if let Err(err) = sync_parent_dir(parent) {
        tracing::warn!(
            path = %path.display(),
            error = %err,
            "agent detection manifest committed but parent directory sync failed"
        );
    }
    Ok(())
}

fn sync_parent_dir(parent: &Path) -> Result<(), String> {
    let dir = match fs::File::open(parent) {
        Ok(dir) => dir,
        Err(err) if directory_sync_unsupported(&err) => return Ok(()),
        Err(err) => return Err(format!("failed to open parent directory for sync: {err}")),
    };
    match dir.sync_all() {
        Ok(()) => Ok(()),
        Err(err) if directory_sync_unsupported(&err) => Ok(()),
        Err(err) => Err(format!("failed to sync parent directory: {err}")),
    }
}

fn directory_sync_unsupported(err: &std::io::Error) -> bool {
    // PermissionDenied: Windows cannot open directories via `File::open`
    // (os error 5), so directory sync is effectively unsupported there.
    matches!(
        err.kind(),
        std::io::ErrorKind::Unsupported
            | std::io::ErrorKind::InvalidInput
            | std::io::ErrorKind::PermissionDenied
    )
}

fn state_root() -> PathBuf {
    crate::config::state_dir().join("agent-detection")
}

fn catalog_url() -> String {
    std::env::var(CATALOG_URL_ENV)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_CATALOG_URL.to_string())
}

fn fetch_text(url: &str) -> Result<String, String> {
    let max_fetch_bytes = MAX_FETCH_BYTES.to_string();
    let mut child = crate::noninteractive_process::curl_command()
        .args([
            "-sfL",
            "--retry",
            "2",
            "--connect-timeout",
            "5",
            "--max-time",
            "15",
            "--max-filesize",
            &max_fetch_bytes,
            url,
        ])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|err| format!("curl failed: {err}"))?;

    let mut bytes = Vec::new();
    let Some(stdout) = child.stdout.as_mut() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("curl stdout was not captured".to_string());
    };
    stdout
        .take((MAX_FETCH_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|err| {
            let _ = child.kill();
            let _ = child.wait();
            format!("failed to read curl response: {err}")
        })?;
    if bytes.len() > MAX_FETCH_BYTES {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!(
            "response from {url} exceeded {MAX_FETCH_BYTES} bytes"
        ));
    }

    let status = child
        .wait()
        .map_err(|err| format!("curl wait failed: {err}"))?;
    if !status.success() {
        return Err(format!("failed to fetch {url}"));
    }
    String::from_utf8(bytes).map_err(|err| format!("response was not UTF-8: {err}"))
}

fn base_url(url: &str) -> Result<String, String> {
    let Some((base, _)) = url.rsplit_once('/') else {
        return Err(format!("catalog URL {url} has no base path"));
    };
    Ok(base.to_string())
}

fn join_url(base: &str, path: &str) -> Result<String, String> {
    if path.contains("://") || path.starts_with('/') || path.split('/').any(|part| part == "..") {
        return Err(format!("unsafe manifest path {path}"));
    }
    Ok(format!("{}/{}", base.trim_end_matches('/'), path))
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn now_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn remote_manifest(version: &str, contains: &str) -> String {
        remote_manifest_for("codex", version, contains)
    }

    fn remote_manifest_for(agent: &str, version: &str, contains: &str) -> String {
        format!(
            r#"
id = "{agent}"
version = "{version}"
min_engine_version = 1
updated_at = "2026-06-10T12:00:00Z"

[[rules]]
id = "idle"
state = "idle"
contains = ["{contains}"]
"#
        )
    }

    fn with_state_dir<T>(name: &str, f: impl FnOnce() -> T) -> T {
        let _guard = crate::config::test_config_env_lock().lock().unwrap();
        let old_config = std::env::var_os("XDG_CONFIG_HOME");
        let old_state = std::env::var_os("XDG_STATE_HOME");
        let dir = std::env::temp_dir().join(format!(
            "mercury-manifest-update-{name}-{}",
            std::process::id()
        ));
        let config_dir = dir.join("config");
        let state_dir = dir.join("state");
        let _ = fs::remove_dir_all(&dir);
        std::env::set_var("XDG_CONFIG_HOME", &config_dir);
        std::env::set_var("XDG_STATE_HOME", &state_dir);
        crate::detect::manifest::reload_manifests();
        let result = f();
        match old_config {
            Some(value) => std::env::set_var("XDG_CONFIG_HOME", value),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
        match old_state {
            Some(value) => std::env::set_var("XDG_STATE_HOME", value),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
        crate::detect::manifest::reload_manifests();
        let _ = fs::remove_dir_all(&dir);
        result
    }

    #[test]
    fn manifest_version_compares_dotted_numeric_segments() {
        assert!(
            ManifestVersion::parse("2026.6.10.1").unwrap()
                > ManifestVersion::parse("2026.6.9.9").unwrap()
        );
        assert!(ManifestVersion::parse("1.2.0").unwrap() == ManifestVersion::parse("1.2").unwrap());
        assert!(ManifestVersion::parse("1.2.1").unwrap() > ManifestVersion::parse("1.2").unwrap());
    }

    #[test]
    fn manifest_version_rejects_non_numeric_segments() {
        assert!(ManifestVersion::parse("").is_err());
        assert!(ManifestVersion::parse("2026.06.alpha").is_err());
        assert!(ManifestVersion::parse("2026..06").is_err());
        assert!(ManifestVersion::parse("2026.999999999999999999999999999999").is_err());
    }

    #[test]
    fn process_agent_manifest_commits_newer_manifest_atomically() {
        with_state_dir("commit-newer", || {
            let content = remote_manifest("9999.01.01.1", "ready");
            let commit = process_agent_manifest(Agent::Codex, &content, 1)
                .unwrap()
                .unwrap();

            assert_eq!(commit.agent, Agent::Codex);
            assert_eq!(
                commit.version,
                ManifestVersion::parse("9999.01.01.1").unwrap()
            );
            assert_eq!(
                fs::read_to_string(remote_manifest_path(Agent::Codex)).unwrap(),
                content
            );
        });
    }

    #[test]
    fn auto_update_reloads_manifest_cache_after_remote_commit() {
        with_state_dir("auto-update-reloads-cache", || {
            let old_catalog_url = std::env::var_os(CATALOG_URL_ENV);
            let web_dir = std::env::temp_dir().join(format!(
                "mercury-manifest-update-web-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&web_dir);
            fs::create_dir_all(&web_dir).unwrap();
            fs::write(
                web_dir.join("index.toml"),
                r#"
schema_version = 1

[[agents]]
id = "codex"
path = "codex.toml"
"#,
            )
            .unwrap();
            fs::write(
                web_dir.join("codex.toml"),
                remote_manifest("9999.01.01.1", "auto-update-ready"),
            )
            .unwrap();
            std::env::set_var(
                CATALOG_URL_ENV,
                format!(
                    "file:///{}",
                    web_dir
                        .join("index.toml")
                        .to_string_lossy()
                        .replace('\\', "/")
                        .trim_start_matches('/')
                ),
            );

            let (tx, mut rx) = tokio::sync::mpsc::channel(1);
            auto_update(tx);

            let event = rx.try_recv().expect("manifest update event");
            let crate::events::AppEvent::AgentDetectionManifestsUpdated { updated, .. } = event
            else {
                panic!("unexpected event");
            };
            assert_eq!(updated.len(), 1);
            assert_eq!(updated[0].agent, Agent::Codex);

            let explain = crate::detect::manifest::explain(Agent::Codex, "auto-update-ready");
            assert_eq!(explain.state, crate::detect::AgentState::Idle);
            assert!(matches!(
                explain.source,
                Some(crate::detect::manifest::ManifestSource::Remote { .. })
            ));
            assert_eq!(
                explain.matched_rule.as_ref().map(|rule| rule.id.as_str()),
                Some("idle")
            );

            match old_catalog_url {
                Some(value) => std::env::set_var(CATALOG_URL_ENV, value),
                None => std::env::remove_var(CATALOG_URL_ENV),
            }
            let _ = fs::remove_dir_all(&web_dir);
        });
    }

    #[test]
    fn auto_update_reloads_manifest_cache_when_remote_is_already_current() {
        with_state_dir("auto-update-reloads-current-cache", || {
            let initial = remote_manifest("9999.01.01.1", "initial-ready");
            process_agent_manifest(Agent::Codex, &initial, 1).unwrap();
            crate::detect::manifest::reload_manifests();

            let old_catalog_url = std::env::var_os(CATALOG_URL_ENV);
            let web_dir = std::env::temp_dir().join(format!(
                "mercury-manifest-update-current-web-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&web_dir);
            fs::create_dir_all(&web_dir).unwrap();
            fs::write(
                web_dir.join("index.toml"),
                r#"
schema_version = 1

[[agents]]
id = "codex"
path = "codex.toml"
"#,
            )
            .unwrap();
            let current = remote_manifest("9999.01.01.2", "current-ready");
            fs::write(web_dir.join("codex.toml"), &current).unwrap();
            fs::write(remote_manifest_path(Agent::Codex), current).unwrap();
            std::env::set_var(
                CATALOG_URL_ENV,
                format!(
                    "file:///{}",
                    web_dir
                        .join("index.toml")
                        .to_string_lossy()
                        .replace('\\', "/")
                        .trim_start_matches('/')
                ),
            );

            let (tx, mut rx) = tokio::sync::mpsc::channel(1);
            auto_update(tx);

            let event = rx.try_recv().expect("manifest update event");
            let crate::events::AppEvent::AgentDetectionManifestsUpdated { updated, .. } = event
            else {
                panic!("unexpected event");
            };
            assert!(updated.is_empty());

            let explain = crate::detect::manifest::explain(Agent::Codex, "current-ready");
            assert_eq!(explain.state, crate::detect::AgentState::Idle);
            assert_eq!(explain.manifest_version.as_deref(), Some("9999.01.01.2"));
            assert_eq!(
                explain.matched_rule.as_ref().map(|rule| rule.id.as_str()),
                Some("idle")
            );

            match old_catalog_url {
                Some(value) => std::env::set_var(CATALOG_URL_ENV, value),
                None => std::env::remove_var(CATALOG_URL_ENV),
            }
            let _ = fs::remove_dir_all(&web_dir);
        });
    }

    #[test]
    fn auto_update_does_not_reload_agents_whose_check_failed() {
        with_state_dir("auto-update-skips-failed-agent", || {
            let initial_codex = remote_manifest("9999.01.01.1", "codex-initial-ready");
            process_agent_manifest(Agent::Codex, &initial_codex, 1).unwrap();
            let initial_cursor =
                remote_manifest_for("cursor", "9999.01.01.1", "cursor-initial-ready");
            process_agent_manifest(Agent::Cursor, &initial_cursor, 1).unwrap();
            crate::detect::manifest::reload_manifests();

            let old_catalog_url = std::env::var_os(CATALOG_URL_ENV);
            let web_dir = std::env::temp_dir().join(format!(
                "mercury-manifest-update-partial-web-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&web_dir);
            fs::create_dir_all(&web_dir).unwrap();
            fs::write(
                web_dir.join("index.toml"),
                r#"
schema_version = 1

[[agents]]
id = "codex"
path = "codex.toml"

[[agents]]
id = "cursor"
path = "missing-cursor.toml"
"#,
            )
            .unwrap();
            let current_codex = remote_manifest("9999.01.01.2", "codex-current-ready");
            fs::write(web_dir.join("codex.toml"), &current_codex).unwrap();
            fs::write(remote_manifest_path(Agent::Codex), current_codex).unwrap();
            fs::write(
                remote_manifest_path(Agent::Cursor),
                remote_manifest_for("cursor", "9999.01.01.2", "cursor-current-ready"),
            )
            .unwrap();
            std::env::set_var(
                CATALOG_URL_ENV,
                format!(
                    "file:///{}",
                    web_dir
                        .join("index.toml")
                        .to_string_lossy()
                        .replace('\\', "/")
                        .trim_start_matches('/')
                ),
            );

            let (tx, mut rx) = tokio::sync::mpsc::channel(1);
            auto_update(tx);

            let event = rx.try_recv().expect("manifest update event");
            let crate::events::AppEvent::AgentDetectionManifestsUpdated {
                updated, activated, ..
            } = event
            else {
                panic!("unexpected event");
            };
            assert!(updated.is_empty());
            assert_eq!(activated, vec![Agent::Codex]);

            let codex = crate::detect::manifest::explain(Agent::Codex, "codex-current-ready");
            assert_eq!(codex.manifest_version.as_deref(), Some("9999.01.01.2"));
            assert_eq!(
                codex.matched_rule.as_ref().map(|rule| rule.id.as_str()),
                Some("idle")
            );
            let cursor = crate::detect::manifest::explain(Agent::Cursor, "cursor-initial-ready");
            assert_eq!(cursor.manifest_version.as_deref(), Some("9999.01.01.1"));
            assert_eq!(
                cursor.matched_rule.as_ref().map(|rule| rule.id.as_str()),
                Some("idle")
            );

            match old_catalog_url {
                Some(value) => std::env::set_var(CATALOG_URL_ENV, value),
                None => std::env::remove_var(CATALOG_URL_ENV),
            }
            let _ = fs::remove_dir_all(&web_dir);
        });
    }

    #[test]
    fn cache_reload_ignores_retained_status_for_unchecked_agent() {
        with_state_dir("cache-reload-ignores-retained-status", || {
            let initial = remote_manifest("9999.01.01.1", "initial-ready");
            process_agent_manifest(Agent::Codex, &initial, 1).unwrap();
            crate::detect::manifest::reload_manifests();
            fs::write(
                remote_manifest_path(Agent::Codex),
                remote_manifest("9999.01.01.2", "current-ready"),
            )
            .unwrap();

            let mut status = ManifestUpdateStatus::default();
            status.agents.insert(
                "codex".to_string(),
                AgentRemoteStatus {
                    cached_version: Some("9999.01.01.1".to_string()),
                    attempted_version: None,
                    last_checked_unix: Some(1),
                    last_result: "current".to_string(),
                    last_error: None,
                },
            );
            let output = ManifestUpdateOutput {
                checked: vec![Agent::Cursor],
                updated: Vec::new(),
                status,
            };

            assert!(agents_needing_cache_reload(&output).is_empty());
        });
    }

    #[test]
    fn process_agent_manifest_rejects_downgrade_and_keeps_cached_manifest() {
        with_state_dir("reject-downgrade", || {
            let current = remote_manifest("9999.01.01.1", "current");
            process_agent_manifest(Agent::Codex, &current, 1).unwrap();

            let older = remote_manifest("9999.01.01.0", "older");
            assert!(process_agent_manifest(Agent::Codex, &older, 2).is_err());
            assert_eq!(
                fs::read_to_string(remote_manifest_path(Agent::Codex)).unwrap(),
                current
            );
        });
    }

    #[test]
    fn process_agent_manifest_rejects_equal_version_content_change() {
        with_state_dir("reject-equal-change", || {
            let current = remote_manifest("9999.01.01.1", "current");
            process_agent_manifest(Agent::Codex, &current, 1).unwrap();

            let changed = remote_manifest("9999.01.01.1", "changed");
            assert!(process_agent_manifest(Agent::Codex, &changed, 2).is_err());
            assert_eq!(
                fs::read_to_string(remote_manifest_path(Agent::Codex)).unwrap(),
                current
            );
        });
    }

    #[test]
    fn process_agent_manifest_skips_same_version_same_content() {
        with_state_dir("skip-same", || {
            let current = remote_manifest("9999.01.01.1", "current");
            process_agent_manifest(Agent::Codex, &current, 1).unwrap();

            let result = process_agent_manifest(Agent::Codex, &current, 2).unwrap();
            assert!(result.is_none());
        });
    }

    #[test]
    fn catalog_parses_known_agents_and_rejects_duplicates() {
        let catalog = parse_catalog(
            r#"
schema_version = 1

[[agents]]
id = "codex"
path = "codex.toml"
"#,
        )
        .unwrap();
        assert_eq!(catalog[0].agent, Agent::Codex);
        assert_eq!(catalog[0].path, "codex.toml");

        assert!(parse_catalog(
            r#"
schema_version = 1

[[agents]]
id = "codex"
path = "codex.toml"

[[agents]]
id = "codex"
path = "codex-2.toml"
"#
        )
        .is_err());
    }

    #[test]
    fn catalog_rejects_unsafe_paths() {
        assert!(parse_catalog(
            r#"
schema_version = 1

[[agents]]
id = "codex"
path = "../codex.toml"
"#
        )
        .is_err());
    }
    fn sha(content: &str) -> String {
        crate::checksum::bytes_sha256(content.as_bytes())
    }

    fn fixture_feed(
        index_pin: &str,
        agent_pin: &str,
        agent_body: &str,
    ) -> impl Fn(&str) -> Result<String, String> {
        let feed = format!(r#"{{"agent_detection":{{"sha256":"{index_pin}"}}}}"#);
        let index = format!(
            "schema_version = 1\n\n[[agents]]\nid = \"codex\"\npath = \"agent-detection-codex.toml\"\nsha256 = \"{agent_pin}\"\n"
        );
        let agent_body = agent_body.to_string();
        move |url: &str| match url {
            u if u == crate::update::STABLE_UPDATE_MANIFEST_URL => Ok(feed.clone()),
            u if u == DEFAULT_CATALOG_URL => Ok(index.clone()),
            u if u.ends_with("/agent-detection-codex.toml") => Ok(agent_body.clone()),
            other => Err(format!("unexpected fixture url {other}")),
        }
    }

    fn fixture_index(agent_pin: &str) -> String {
        format!(
            "schema_version = 1\n\n[[agents]]\nid = \"codex\"\npath = \"agent-detection-codex.toml\"\nsha256 = \"{agent_pin}\"\n"
        )
    }

    #[test]
    fn default_catalog_url_is_github_release_feed_not_mercury_dev() {
        assert!(!DEFAULT_CATALOG_URL.contains("mercury.dev"));
        assert!(DEFAULT_CATALOG_URL
            .starts_with("https://github.com/felipetomelin/mercury/releases/latest/download/"));
        assert!(DEFAULT_CATALOG_URL.ends_with("/agent-detection-index.toml"));
        assert_eq!(
            base_url(DEFAULT_CATALOG_URL).unwrap(),
            "https://github.com/felipetomelin/mercury/releases/latest/download"
        );
    }

    #[test]
    fn pinned_catalog_commits_manifest_with_matching_hashes() {
        with_state_dir("pinned-ok", || {
            let body = remote_manifest("2026.1", "pinned-ok");
            let index = fixture_index(&sha(&body));
            let fetch = fixture_feed(&sha(&index), &sha(&body), &body);
            let output = check_release_catalog(&fetch).unwrap();
            assert_eq!(output.updated.len(), 1);
            assert_eq!(output.updated[0].agent, Agent::Codex);
        });
    }

    #[test]
    fn pinned_catalog_rejects_divergent_index_hash() {
        with_state_dir("pinned-bad-index", || {
            let body = remote_manifest("2026.1", "x");
            let fetch = fixture_feed(&"0".repeat(64), &sha(&body), &body);
            let err = check_release_catalog(&fetch).unwrap_err();
            assert!(err.contains("catalog sha256 mismatch"), "{err}");
            assert!(!remote_manifest_path(Agent::Codex).exists());
        });
    }

    #[test]
    fn pinned_catalog_rejects_divergent_agent_manifest_hash() {
        with_state_dir("pinned-bad-agent", || {
            let body = remote_manifest("2026.1", "x");
            let index = fixture_index(&sha(&body));
            let tampered = remote_manifest("2026.1", "evil");
            let fetch = fixture_feed(&sha(&index), &sha(&body), &tampered);
            let output = check_release_catalog(&fetch).unwrap();
            assert!(output.updated.is_empty());
            let status = output.status.agent_status(Agent::Codex).unwrap();
            assert_eq!(status.last_result, "failed");
            assert!(status.last_error.unwrap().contains("sha256 mismatch"));
            assert!(!remote_manifest_path(Agent::Codex).exists());
        });
    }

    #[test]
    fn pinned_catalog_rejects_agent_entry_without_hash() {
        with_state_dir("pinned-no-agent-hash", || {
            let body = remote_manifest("2026.1", "x");
            let index = "schema_version = 1\n\n[[agents]]\nid = \"codex\"\npath = \"agent-detection-codex.toml\"\n".to_string();
            let feed = format!(r#"{{"agent_detection":{{"sha256":"{}"}}}}"#, sha(&index));
            let fetch = move |url: &str| match url {
                u if u == crate::update::STABLE_UPDATE_MANIFEST_URL => Ok(feed.clone()),
                u if u == DEFAULT_CATALOG_URL => Ok(index.clone()),
                _ => Ok(body.clone()),
            };
            let output = check_release_catalog(&fetch).unwrap();
            assert!(output.updated.is_empty());
            assert_eq!(
                output
                    .status
                    .agent_status(Agent::Codex)
                    .unwrap()
                    .last_result,
                "failed"
            );
        });
    }

    #[test]
    fn pinned_catalog_rejects_far_future_manifest_version() {
        with_state_dir("pinned-future-version", || {
            let body = remote_manifest("9999.01.01.1", "poison");
            let index = fixture_index(&sha(&body));
            let fetch = fixture_feed(&sha(&index), &sha(&body), &body);
            let output = check_release_catalog(&fetch).unwrap();
            assert!(output.updated.is_empty());
            let status = output.status.agent_status(Agent::Codex).unwrap();
            assert_eq!(status.last_result, "failed");
            assert!(status.last_error.unwrap().contains("in the future"));
            assert!(!remote_manifest_path(Agent::Codex).exists());
        });
    }

    #[test]
    fn pinned_catalog_replaces_cache_poisoned_with_future_version() {
        with_state_dir("pinned-poisoned-cache", || {
            commit_remote_manifest(Agent::Codex, &remote_manifest("9999.01.01.1", "poison"))
                .unwrap();
            let body = remote_manifest("2026.1", "legit");
            let index = fixture_index(&sha(&body));
            let fetch = fixture_feed(&sha(&index), &sha(&body), &body);
            let output = check_release_catalog(&fetch).unwrap();
            assert_eq!(output.updated.len(), 1);
            assert_eq!(
                fs::read_to_string(remote_manifest_path(Agent::Codex)).unwrap(),
                body
            );
        });
    }

    #[test]
    fn unpinned_catalog_still_verifies_entry_hash_when_present() {
        with_state_dir("unpinned-entry-hash", || {
            let body = remote_manifest("2026.1", "x");
            let index = fixture_index(&"0".repeat(64));
            let fetch = move |url: &str| {
                if url.ends_with("index.toml") {
                    Ok(index.clone())
                } else {
                    Ok(body.clone())
                }
            };
            let output =
                check_and_update_from_url("https://mirror.example/index.toml", None, &fetch)
                    .unwrap();
            assert!(output.updated.is_empty());
            let status = output.status.agent_status(Agent::Codex).unwrap();
            assert!(status.last_error.unwrap().contains("sha256 mismatch"));
            assert!(!remote_manifest_path(Agent::Codex).exists());
        });
    }

    #[test]
    fn manifest_version_ceiling_is_two_days_ahead_of_clock() {
        // 2026-12-17T00:00:00Z
        let now = 1_797_465_600;
        let ceiling = manifest_version_ceiling(now);
        assert!(ManifestVersion::parse("2026.12.19.7").unwrap() <= ceiling);
        assert!(ManifestVersion::parse("2026.12.20.1").unwrap() > ceiling);
        assert!(ManifestVersion::parse("2026.1").unwrap() <= ceiling);
    }

    #[test]
    fn offline_catalog_fails_without_touching_bundled_manifests() {
        with_state_dir("offline", || {
            let offline = |_: &str| Err("network unreachable".to_string());
            let err = check_release_catalog(&offline).unwrap_err();
            assert!(err.contains("network unreachable"));
            assert!(!remote_manifest_path(Agent::Codex).exists());
            assert!(crate::detect::manifest::manifest_summaries()
                .iter()
                .any(|summary| summary.agent == Agent::Codex
                    && summary.cached_remote_version.is_none()));
        });
    }

    #[test]
    fn feed_without_catalog_pin_is_rejected() {
        with_state_dir("no-pin", || {
            let fetch = |_: &str| Ok(r#"{"version":"1.0.0"}"#.to_string());
            let err = check_release_catalog(&fetch).unwrap_err();
            assert!(err.contains("does not pin"), "{err}");
        });
    }
}
