//! Opt-in install of third-party agent skills (ADR 0003).
//!
//! Nothing here runs automatically. `plan` only describes, `install` needs an
//! explicit confirmation and every file is verified against a sha256 pinned in
//! the catalog before the first write. Content comes from a `Fetch` source:
//! by default raw.githubusercontent.com at the catalog's pinned *commit*
//! (https only, never a branch, redirects only within the same host, size and
//! count limits, timeout), or a local directory (`--source DIR`). A local
//! source is NOT checked against the commit: only the per-file sha256 pins the
//! content. A manifest in the state dir records exactly what was written so
//! `remove` deletes only that.

use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use mercury_learn::policy::THIRD_PARTY_MARKER;

const MAX_FILES: usize = 64;
const MAX_FILE_BYTES: usize = 256 * 1024;
const MAX_TOTAL_BYTES: usize = 1024 * 1024;
const FETCH_TIMEOUT_SECS: u64 = 20;
const RAW_HOST: &str = "raw.githubusercontent.com";
const MAX_REDIRECTS: usize = 3;

use super::env::{claude_dir, codex_dir, home_dir};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SkillAgent {
    Claude,
    Codex,
}

impl SkillAgent {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}

pub(crate) struct SkillDef {
    pub name: String,
    /// Directory relative to `<source>/skills/` in the upstream repository.
    pub src: String,
    /// (path relative to the skill dir, sha256 hex)
    pub files: Vec<(String, String)>,
}

pub(crate) struct Pack {
    pub id: String,
    pub skills: Vec<SkillDef>,
    /// Paths the skills may create inside the user's repository when used.
    pub repo_writes: Vec<String>,
}

pub(crate) struct Catalog {
    pub origin: String,
    pub tag: String,
    pub commit: String,
    pub license: String,
    pub packs: Vec<Pack>,
}

fn skill(name: &str, src: &str, files: &[(&str, &str)]) -> SkillDef {
    SkillDef {
        name: name.into(),
        src: src.into(),
        files: files
            .iter()
            .map(|(path, sha)| ((*path).into(), (*sha).into()))
            .collect(),
    }
}

fn grilling() -> SkillDef {
    skill(
        "grilling",
        "productivity/grilling",
        &[
            (
                "SKILL.md",
                "a146842ed93ca43d833550fa9adf02e58cb63c83fea9d4b4522995b82242d4e2",
            ),
            (
                "agents/openai.yaml",
                "1411d7df7d99b7e621a1ff8283c8133cc2464be63d064e52d8ce169c6800ee9b",
            ),
        ],
    )
}

/// mattpocock/skills (MIT) pinned at tag v1.3.2.
pub(crate) fn pinned_catalog() -> Catalog {
    Catalog {
        origin: "https://github.com/mattpocock/skills".into(),
        tag: "v1.3.2".into(),
        commit: "d1478fcb140db0b93c0c8df17bcfd311844749d0".into(),
        license: "MIT".into(),
        packs: vec![
            Pack {
                id: "grilling".into(),
                skills: vec![grilling()],
                repo_writes: vec![],
            },
            Pack {
                id: "grill-with-docs".into(),
                skills: vec![
                    grilling(),
                    skill(
                        "domain-modeling",
                        "engineering/domain-modeling",
                        &[
                            (
                                "ADR-FORMAT.md",
                                "944c92aa790e8fbdc9199640b170979abb8a34ba8d0fe18c2a01a63bce140ca0",
                            ),
                            (
                                "GLOSSARY-FORMAT.md",
                                "21dcc40cdec8e151a829b98ab1517c1867bc444e3665134a98c6983411996801",
                            ),
                            (
                                "SKILL.md",
                                "7b925d7b1e341a2eeae33ad68a8a8c0ab889a38ddd22a7598e4c240e5a7556a3",
                            ),
                            (
                                "agents/openai.yaml",
                                "f6bf2aa996c6e6f53fdd0708e18a0d16a56aed8322cca59fedbe3c0d2c75f06b",
                            ),
                        ],
                    ),
                    skill(
                        "grill-with-docs",
                        "engineering/grill-with-docs",
                        &[
                            (
                                "SKILL.md",
                                "7de372c13488f1ee96cc11cd8907b56b6809cc93eef776eeddd37de6b6cbe3fe",
                            ),
                            (
                                "agents/openai.yaml",
                                "94cd0ab161fb468a836349f5ed482ba58ce8e709a05c57ce533d739dbd35cca9",
                            ),
                        ],
                    ),
                ],
                repo_writes: vec!["GLOSSARY.md".into(), "docs/adr/".into()],
            },
        ],
    }
}

/// Where a pack lands and what must be checked before touching it.
pub(crate) struct SkillEnv {
    pub agent: SkillAgent,
    pub skills_dir: PathBuf,
    pub state_dir: PathBuf,
    /// Set when the agent's official plugin install of the same catalog exists.
    pub official_plugin: Option<String>,
}

impl SkillEnv {
    pub(crate) fn resolve(agent: SkillAgent) -> io::Result<Self> {
        let (skills_dir, official_plugin) = match agent {
            SkillAgent::Claude => {
                let dir = claude_dir()?;
                let installed = dir.join("plugins").join("installed_plugins.json");
                let official = fs::read_to_string(installed)
                    .ok()
                    .filter(|text| text.contains("mattpocock-skills"))
                    .map(|_| "mattpocock-skills (claude plugin)".to_string());
                (dir.join("skills"), official)
            }
            SkillAgent::Codex => {
                // Codex user skills live in $HOME/.agents/skills, not CODEX_HOME.
                let official = fs::read_to_string(codex_dir()?.join("config.toml"))
                    .ok()
                    .filter(|text| text.contains("mattpocock"))
                    .map(|_| "mattpocock/skills (codex plugin marketplace)".to_string());
                (home_dir()?.join(".agents").join("skills"), official)
            }
        };
        Ok(Self {
            agent,
            skills_dir,
            state_dir: crate::config::state_dir().join("third-party-skills"),
            official_plugin,
        })
    }

    fn manifest_path(&self, pack: &str) -> PathBuf {
        self.state_dir
            .join(format!("{}-{pack}.json", self.agent.label()))
    }
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    pack: String,
    origin: String,
    tag: String,
    commit: String,
    skills: Vec<ManifestSkill>,
}

#[derive(Serialize, Deserialize)]
struct ManifestSkill {
    name: String,
    files: Vec<(String, String)>,
}

type LoadedSkill<'a> = (&'a SkillDef, Vec<(&'a str, Vec<u8>)>);

fn find_pack<'a>(catalog: &'a Catalog, id: &str) -> io::Result<&'a Pack> {
    catalog
        .packs
        .iter()
        .find(|pack| pack.id == id)
        .ok_or_else(|| {
            let known = catalog
                .packs
                .iter()
                .map(|pack| pack.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            invalid(format!("unknown pack '{id}' (available: {known})"))
        })
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn safe_segment(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && !value.contains(['/', '\\'])
        && !value.starts_with('.')
}

fn safe_relative(path: &str) -> bool {
    !path.is_empty() && path.split('/').all(safe_segment)
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Source of upstream files, addressed by repo-relative path
/// (`skills/<src>/<file>`). Implementations must not return more than
/// `max_bytes` bytes (error instead).
pub(crate) trait Fetch {
    fn get(&self, path: &str, max_bytes: usize) -> io::Result<Vec<u8>>;
}

/// A checkout laid out like the upstream repo. Not checked against the commit.
pub(crate) struct LocalDir(pub PathBuf);

impl Fetch for LocalDir {
    fn get(&self, path: &str, max_bytes: usize) -> io::Result<Vec<u8>> {
        let full = self.0.join(path);
        let meta = fs::symlink_metadata(&full)
            .map_err(|err| io::Error::new(err.kind(), format!("{}: {err}", full.display())))?;
        if !meta.is_file() {
            return Err(invalid(format!("{} is not a regular file", full.display())));
        }
        read_limited(fs::File::open(&full)?, max_bytes, path)
    }
}

fn read_limited(reader: impl Read, max_bytes: usize, what: &str) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(max_bytes as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > max_bytes {
        return Err(invalid(format!(
            "{what} exceeds the {max_bytes} byte limit"
        )));
    }
    Ok(bytes)
}

/// Remote source pinned to one commit on raw.githubusercontent.com.
pub(crate) struct HttpFetch {
    client: reqwest::blocking::Client,
    base: String,
}

fn redirect_allowed(first: &reqwest::Url, next: &reqwest::Url, hops: usize) -> bool {
    hops < MAX_REDIRECTS
        && next.scheme() == "https"
        && next.host_str() == first.host_str()
        && next.port_or_known_default() == first.port_or_known_default()
}

impl HttpFetch {
    /// Base URL is built from the catalog's github.com origin and the commit
    /// (never a branch or tag name, which can move).
    pub(crate) fn for_catalog(catalog: &Catalog) -> io::Result<Self> {
        let repo = catalog
            .origin
            .strip_prefix("https://github.com/")
            .map(|rest| rest.trim_end_matches('/'))
            .filter(|rest| rest.split('/').count() == 2 && rest.split('/').all(safe_segment))
            .ok_or_else(|| invalid(format!("unsupported origin '{}'", catalog.origin)))?;
        if catalog.commit.len() != 40 || !catalog.commit.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid("catalog commit is not a full sha1".into()));
        }
        Self::with_base(format!("https://{RAW_HOST}/{repo}/{}/", catalog.commit))
    }

    fn with_base(base: String) -> io::Result<Self> {
        let policy = reqwest::redirect::Policy::custom(|attempt| {
            let allowed = attempt.previous().first().is_some_and(|first| {
                redirect_allowed(first, attempt.url(), attempt.previous().len())
            });
            if allowed {
                attempt.follow()
            } else {
                attempt.error("redirect to another host, scheme or too many hops refused")
            }
        });
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(FETCH_TIMEOUT_SECS))
            .redirect(policy)
            .user_agent(concat!("mercury/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(io::Error::other)?;
        Ok(Self { client, base })
    }
}

impl Fetch for HttpFetch {
    fn get(&self, path: &str, max_bytes: usize) -> io::Result<Vec<u8>> {
        if !path.split('/').all(safe_segment) {
            return Err(invalid(format!("unsafe path '{path}'")));
        }
        let url = format!("{}{path}", self.base);
        let response = self
            .client
            .get(&url)
            .send()
            .map_err(|err| io::Error::other(format!("fetch {url}: {err}")))?;
        let status = response.status();
        if !status.is_success() {
            return Err(io::Error::other(format!("fetch {url}: HTTP {status}")));
        }
        if response
            .content_length()
            .is_some_and(|len| len > max_bytes as u64)
        {
            return Err(invalid(format!("{url} exceeds the {max_bytes} byte limit")));
        }
        read_limited(response, max_bytes, &url)
    }
}

pub(crate) fn plan(catalog: &Catalog, env: &SkillEnv, pack_id: &str) -> io::Result<String> {
    let pack = find_pack(catalog, pack_id)?;
    let mut out = format!(
        "pack: {}\norigin: {} (license {})\npinned: tag {} commit {}\nagent: {}\n",
        pack.id,
        catalog.origin,
        catalog.license,
        catalog.tag,
        catalog.commit,
        env.agent.label()
    );
    out.push_str("writes outside the repo (user scope):\n");
    for def in &pack.skills {
        let dest = env.skills_dir.join(&def.name);
        out.push_str(&format!("  {}\n", dest.display()));
        for (file, sha) in &def.files {
            out.push_str(&format!("    {file} sha256:{}\n", &sha[..12]));
        }
        out.push_str(&format!(
            "    {THIRD_PARTY_MARKER} (read-only marker for Learn)\n"
        ));
    }
    out.push_str(&format!(
        "state manifest: {}\n",
        env.manifest_path(&pack.id).display()
    ));
    if pack.repo_writes.is_empty() {
        out.push_str("repository writes when used: none\n");
    } else {
        out.push_str(&format!(
            "repository writes when used by the agent: {}\n",
            pack.repo_writes.join(", ")
        ));
    }
    if let Some(official) = &env.official_plugin {
        out.push_str(&format!(
            "blocked: official install detected ({official}); remove it first to avoid duplicates\n"
        ));
    }
    Ok(out)
}

/// Install a pack from `source`. Every file is fetched and verified against
/// its pinned sha256 before the first write; write failures roll back.
pub(crate) fn install(
    catalog: &Catalog,
    env: &SkillEnv,
    pack_id: &str,
    source: &dyn Fetch,
    confirmed: bool,
) -> io::Result<Vec<String>> {
    if !confirmed {
        return Err(invalid(
            "install needs explicit confirmation: review `plan`, then pass --yes".into(),
        ));
    }
    let pack = find_pack(catalog, pack_id)?;
    if let Some(official) = &env.official_plugin {
        return Err(invalid(format!(
            "official install detected ({official}); refusing to install a duplicate"
        )));
    }
    if env.manifest_path(&pack.id).exists() {
        return Err(invalid(format!("pack '{}' is already installed", pack.id)));
    }

    // Fetch and verify all bytes first; nothing is written until all match.
    let total_files: usize = pack.skills.iter().map(|def| def.files.len()).sum();
    if total_files > MAX_FILES {
        return Err(invalid(format!(
            "pack has {total_files} files, limit is {MAX_FILES}"
        )));
    }
    let mut total_bytes = 0usize;
    let mut loaded: Vec<LoadedSkill> = Vec::new();
    for def in &pack.skills {
        if !safe_segment(&def.name) || !safe_relative(&def.src) {
            return Err(invalid(format!("unsafe skill '{}'", def.name)));
        }
        let mut files = Vec::new();
        for (rel, sha) in &def.files {
            if !safe_relative(rel) {
                return Err(invalid(format!("unsafe file path '{rel}'")));
            }
            let path = format!("skills/{}/{rel}", def.src);
            let bytes = source.get(&path, MAX_FILE_BYTES.min(MAX_TOTAL_BYTES - total_bytes))?;
            total_bytes += bytes.len();
            let actual = sha256_hex(&bytes);
            if &actual != sha {
                return Err(invalid(format!(
                    "sha256 mismatch for {path}: expected {sha}, got {actual}"
                )));
            }
            files.push((rel.as_str(), bytes));
        }
        loaded.push((def, files));
    }

    // Never overwrite an existing skill with the same name (any kind of entry).
    for def in &pack.skills {
        let dest = env.skills_dir.join(&def.name);
        if fs::symlink_metadata(&dest).is_ok() {
            return Err(invalid(format!(
                "skill '{}' already exists at {}; not overwriting",
                def.name,
                dest.display()
            )));
        }
    }

    let marker = format!(
        "{{\"pack\":\"{}\",\"origin\":\"{}\",\"tag\":\"{}\",\"commit\":\"{}\"}}\n",
        pack.id, catalog.origin, catalog.tag, catalog.commit
    );
    let marker_sha = sha256_hex(marker.as_bytes());

    let mut created: Vec<PathBuf> = Vec::new();
    let result = (|| -> io::Result<Manifest> {
        fs::create_dir_all(&env.skills_dir)?;
        let mut manifest = Manifest {
            pack: pack.id.clone(),
            origin: catalog.origin.clone(),
            tag: catalog.tag.clone(),
            commit: catalog.commit.clone(),
            skills: Vec::new(),
        };
        for (def, files) in &loaded {
            let dest = env.skills_dir.join(&def.name);
            fs::create_dir(&dest)?; // fails if it appeared meanwhile
            created.push(dest.clone());
            let mut recorded = Vec::new();
            for (rel, bytes) in files {
                let target = dest.join(rel);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&target, bytes)?;
                recorded.push(((*rel).to_string(), sha256_hex(bytes)));
            }
            fs::write(dest.join(THIRD_PARTY_MARKER), &marker)?;
            recorded.push((THIRD_PARTY_MARKER.to_string(), marker_sha.clone()));
            manifest.skills.push(ManifestSkill {
                name: def.name.clone(),
                files: recorded,
            });
        }
        fs::create_dir_all(&env.state_dir)?;
        let json = serde_json::to_vec_pretty(&manifest).map_err(io::Error::other)?;
        fs::write(env.manifest_path(&pack.id), json)?;
        Ok(manifest)
    })();

    match result {
        Ok(manifest) => Ok(manifest
            .skills
            .iter()
            .map(|skill| format!("installed {}", env.skills_dir.join(&skill.name).display()))
            .collect()),
        Err(err) => {
            for dir in created.iter().rev() {
                let _ = fs::remove_dir_all(dir); // only dirs this call created
            }
            Err(err)
        }
    }
}

/// Remove only the files recorded in the manifest. A file edited after
/// install is kept (and reported); the pack manifest is dropped regardless.
pub(crate) fn remove(env: &SkillEnv, pack_id: &str) -> io::Result<Vec<String>> {
    let path = env.manifest_path(pack_id);
    let manifest: Manifest = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other)?,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(invalid(format!(
                "pack '{pack_id}' was not installed by mercury"
            )));
        }
        Err(err) => return Err(err),
    };
    let mut messages = Vec::new();
    for skill in &manifest.skills {
        if !safe_segment(&skill.name) {
            return Err(invalid(format!(
                "manifest has unsafe skill name '{}'",
                skill.name
            )));
        }
        let dir = env.skills_dir.join(&skill.name);
        for (rel, sha) in &skill.files {
            if !safe_relative(rel) && rel != THIRD_PARTY_MARKER {
                return Err(invalid(format!("manifest has unsafe path '{rel}'")));
            }
            let file = dir.join(rel);
            match fs::symlink_metadata(&file) {
                Ok(meta) if meta.is_file() => {
                    if &sha256_hex(&fs::read(&file)?) == sha {
                        fs::remove_file(&file)?;
                    } else {
                        messages.push(format!("kept modified file {}", file.display()));
                    }
                }
                Ok(_) => messages.push(format!("kept non-file {}", file.display())),
                Err(_) => {}
            }
        }
        // Prune now-empty subdirectories, deepest first, then the skill dir.
        let mut subdirs: Vec<&str> = skill
            .files
            .iter()
            .filter_map(|(rel, _)| rel.rsplit_once('/').map(|(parent, _)| parent))
            .collect();
        subdirs.sort_by_key(|dir| std::cmp::Reverse(dir.len()));
        for sub in subdirs {
            let _ = fs::remove_dir(dir.join(sub));
        }
        if fs::remove_dir(&dir).is_ok() {
            messages.push(format!("removed {}", dir.display()));
        } else {
            messages.push(format!("kept {} (not empty)", dir.display()));
        }
    }
    fs::remove_file(path)?;
    Ok(messages)
}

pub(crate) fn list(catalog: &Catalog, env: &SkillEnv) -> Vec<String> {
    let mut lines = vec![format!(
        "{} {} (commit {}, {})",
        catalog.origin,
        catalog.tag,
        &catalog.commit[..12],
        catalog.license
    )];
    for pack in &catalog.packs {
        let names = pack
            .skills
            .iter()
            .map(|skill| skill.name.as_str())
            .collect::<Vec<_>>()
            .join(" + ");
        let state = if env.manifest_path(&pack.id).exists() {
            "installed"
        } else {
            "not installed"
        };
        lines.push(format!(
            "{} [{}]: {names} ({state}) -> {}",
            pack.id,
            env.agent.label(),
            env.skills_dir.display()
        ));
    }
    if let Some(official) = &env.official_plugin {
        lines.push(format!("official install detected: {official}"));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct Fx {
        root: PathBuf,
        catalog: Catalog,
        env: SkillEnv,
    }

    impl Fx {
        /// Local fixture checkout; no network, nothing under the real HOME.
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "mercury-third-party-skills-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let source = root.join("source");
            let mut defs = Vec::new();
            for (name, src) in [("alpha", "cat/alpha"), ("beta", "other/beta")] {
                let dir = source.join("skills").join(src);
                fs::create_dir_all(dir.join("agents")).unwrap();
                let body = format!("---\nname: {name}\n---\nbody\n");
                fs::write(dir.join("SKILL.md"), &body).unwrap();
                fs::write(dir.join("agents/openai.yaml"), "x: 1\n").unwrap();
                defs.push(SkillDef {
                    name: name.into(),
                    src: src.into(),
                    files: vec![
                        ("SKILL.md".into(), sha256_hex(body.as_bytes())),
                        ("agents/openai.yaml".into(), sha256_hex(b"x: 1\n")),
                    ],
                });
            }
            let catalog = Catalog {
                origin: "https://example.invalid/skills".into(),
                tag: "v9".into(),
                commit: "0123456789abcdef0123456789abcdef01234567".into(),
                license: "MIT".into(),
                packs: vec![Pack {
                    id: "duo".into(),
                    skills: defs,
                    repo_writes: vec!["GLOSSARY.md".into(), "docs/adr/".into()],
                }],
            };
            let env = SkillEnv {
                agent: SkillAgent::Claude,
                skills_dir: root.join("home/.claude/skills"),
                state_dir: root.join("state"),
                official_plugin: None,
            };
            Self { root, catalog, env }
        }

        fn source(&self) -> PathBuf {
            self.root.join("source")
        }

        fn local(&self) -> LocalDir {
            LocalDir(self.source())
        }

        /// In-memory copy of the fixture checkout, keyed by repo path.
        fn fake(&self) -> Fake {
            let mut files = std::collections::HashMap::new();
            for def in &self.catalog.packs[0].skills {
                for (rel, _) in &def.files {
                    let path = format!("skills/{}/{rel}", def.src);
                    files.insert(path.clone(), fs::read(self.source().join(&path)).unwrap());
                }
            }
            Fake {
                files,
                calls: Default::default(),
            }
        }
    }

    struct Fake {
        files: std::collections::HashMap<String, Vec<u8>>,
        calls: std::cell::RefCell<Vec<String>>,
    }

    impl Fetch for Fake {
        fn get(&self, path: &str, max_bytes: usize) -> io::Result<Vec<u8>> {
            self.calls.borrow_mut().push(path.to_string());
            let bytes = self
                .files
                .get(path)
                .ok_or_else(|| io::Error::other(format!("fake: no {path}")))?;
            if bytes.len() > max_bytes {
                return Err(invalid(format!(
                    "{path} exceeds the {max_bytes} byte limit"
                )));
            }
            Ok(bytes.clone())
        }
    }

    impl Drop for Fx {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn plan_shows_origin_pin_destination_files_and_repo_writes_without_writing() {
        let fx = Fx::new();
        let text = plan(&fx.catalog, &fx.env, "duo").unwrap();
        for needle in [
            "https://example.invalid/skills",
            "tag v9",
            "0123456789abcdef0123456789abcdef01234567",
            "home/.claude/skills/alpha",
            "home/.claude/skills/beta",
            "agents/openai.yaml",
            "GLOSSARY.md, docs/adr/",
            THIRD_PARTY_MARKER,
        ] {
            assert!(text.contains(needle), "missing {needle} in:\n{text}");
        }
        assert!(!fx.env.skills_dir.exists());
        assert!(!fx.env.state_dir.exists());
    }

    #[test]
    fn pinned_catalog_has_atomic_grill_pack_with_dependencies() {
        let catalog = pinned_catalog();
        let names: Vec<_> = find_pack(&catalog, "grill-with-docs")
            .unwrap()
            .skills
            .iter()
            .map(|skill| skill.name.as_str())
            .collect();
        assert_eq!(names, ["grilling", "domain-modeling", "grill-with-docs"]);
        assert!(find_pack(&catalog, "grill-without-docs").is_err());
        assert!(catalog.commit.len() == 40 && catalog.tag.starts_with('v'));
        for pack in &catalog.packs {
            for def in &pack.skills {
                assert!(safe_segment(&def.name));
                for (rel, sha) in &def.files {
                    assert!(safe_relative(rel));
                    assert_eq!(sha.len(), 64);
                }
            }
        }
    }

    #[test]
    fn install_without_confirmation_writes_nothing() {
        let fx = Fx::new();
        let err = install(&fx.catalog, &fx.env, "duo", &fx.local(), false).unwrap_err();
        assert!(err.to_string().contains("--yes"));
        assert!(!fx.env.skills_dir.exists());
        assert!(!fx.env.state_dir.exists());
    }

    #[test]
    fn install_writes_all_files_marker_and_manifest_atomically() {
        let fx = Fx::new();
        install(&fx.catalog, &fx.env, "duo", &fx.local(), true).unwrap();
        for name in ["alpha", "beta"] {
            let dir = fx.env.skills_dir.join(name);
            assert!(dir.join("SKILL.md").is_file());
            assert!(dir.join("agents/openai.yaml").is_file());
            assert!(dir.join(THIRD_PARTY_MARKER).is_file());
        }
        assert!(fx.env.manifest_path("duo").is_file());
        assert!(list(&fx.catalog, &fx.env)[1].contains("(installed)"));
    }

    #[test]
    fn hash_mismatch_aborts_before_any_write() {
        let fx = Fx::new();
        fs::write(fx.source().join("skills/other/beta/SKILL.md"), "tampered").unwrap();
        let err = install(&fx.catalog, &fx.env, "duo", &fx.local(), true).unwrap_err();
        assert!(err.to_string().contains("sha256 mismatch"));
        assert!(!fx.env.skills_dir.exists(), "no partial pack");
        assert!(!fx.env.state_dir.exists());
    }

    #[test]
    fn fetch_source_installs_everything_when_all_hashes_match() {
        let fx = Fx::new();
        let fake = fx.fake();
        install(&fx.catalog, &fx.env, "duo", &fake, true).unwrap();
        assert_eq!(fake.calls.borrow().len(), 4);
        assert!(fx.env.skills_dir.join("beta/agents/openai.yaml").is_file());
        assert!(fx.env.manifest_path("duo").is_file());
    }

    #[test]
    fn fetch_hash_mismatch_in_last_file_writes_nothing() {
        let fx = Fx::new();
        let mut fake = fx.fake();
        fake.files.insert(
            "skills/other/beta/agents/openai.yaml".into(),
            b"evil".to_vec(),
        );
        let err = install(&fx.catalog, &fx.env, "duo", &fake, true).unwrap_err();
        assert!(err.to_string().contains("sha256 mismatch"), "{err}");
        assert_eq!(fake.calls.borrow().len(), 4, "all fetched before deciding");
        assert!(!fx.env.skills_dir.exists());
        assert!(!fx.env.state_dir.exists());
    }

    #[test]
    fn fetch_oversized_file_is_refused_without_writing() {
        let fx = Fx::new();
        let mut fake = fx.fake();
        fake.files.insert(
            "skills/cat/alpha/SKILL.md".into(),
            vec![b'a'; MAX_FILE_BYTES + 1],
        );
        let err = install(&fx.catalog, &fx.env, "duo", &fake, true).unwrap_err();
        assert!(err.to_string().contains("byte limit"), "{err}");
        assert!(!fx.env.skills_dir.exists());
    }

    #[test]
    fn fetch_partial_failure_leaves_no_files() {
        let fx = Fx::new();
        let mut fake = fx.fake();
        fake.files.remove("skills/other/beta/SKILL.md");
        let err = install(&fx.catalog, &fx.env, "duo", &fake, true).unwrap_err();
        assert!(err.to_string().contains("fake: no"), "{err}");
        assert!(!fx.env.skills_dir.exists());
        assert!(!fx.env.state_dir.exists());
    }

    #[test]
    fn too_many_files_are_refused_before_fetching() {
        let mut fx = Fx::new();
        let fake = fx.fake();
        fx.catalog.packs[0].skills[0].files = (0..MAX_FILES + 1)
            .map(|i| (format!("f{i}.md"), "0".repeat(64)))
            .collect();
        let err = install(&fx.catalog, &fx.env, "duo", &fake, true).unwrap_err();
        assert!(err.to_string().contains("limit is"), "{err}");
        assert!(fake.calls.borrow().is_empty());
    }

    #[test]
    fn total_size_limit_is_enforced_across_files() {
        let mut fx = Fx::new();
        let big = vec![b'z'; MAX_FILE_BYTES];
        let mut fake = fx.fake();
        let mut files = Vec::new();
        for i in 0..5 {
            let rel = format!("big{i}.md");
            fake.files
                .insert(format!("skills/cat/alpha/{rel}"), big.clone());
            files.push((rel, sha256_hex(&big)));
        }
        fx.catalog.packs[0].skills[0].files = files;
        let err = install(&fx.catalog, &fx.env, "duo", &fake, true).unwrap_err();
        assert!(err.to_string().contains("byte limit"), "{err}");
        assert!(!fx.env.skills_dir.exists());
    }

    #[test]
    fn write_failure_rolls_back_created_skill_dirs() {
        let fx = Fx::new();
        // The manifest is written last; a file where the state dir should be
        // makes that step fail after both skills were written.
        fs::create_dir_all(fx.env.state_dir.parent().unwrap()).unwrap();
        fs::write(&fx.env.state_dir, "not a dir").unwrap();
        let fake = fx.fake();
        assert!(install(&fx.catalog, &fx.env, "duo", &fake, true).is_err());
        assert_eq!(fs::read_dir(&fx.env.skills_dir).unwrap().count(), 0);
    }

    #[test]
    fn http_base_is_pinned_to_commit_on_raw_host_over_https() {
        let catalog = pinned_catalog();
        let fetch = HttpFetch::for_catalog(&catalog).unwrap();
        assert_eq!(
            fetch.base,
            format!(
                "https://raw.githubusercontent.com/mattpocock/skills/{}/",
                catalog.commit
            )
        );
        assert!(!fetch.base.contains(&catalog.tag));
        let mut other = pinned_catalog();
        other.origin = "http://github.com/mattpocock/skills".into();
        assert!(HttpFetch::for_catalog(&other).is_err());
        other.origin = "https://evil.example/mattpocock/skills".into();
        assert!(HttpFetch::for_catalog(&other).is_err());
        other = pinned_catalog();
        other.commit = "main".into();
        assert!(HttpFetch::for_catalog(&other).is_err());
        assert!(fetch.get("skills/../x", 10).is_err());
    }

    #[test]
    fn redirect_policy_refuses_other_hosts_schemes_and_long_chains() {
        let u = |s: &str| reqwest::Url::parse(s).unwrap();
        let first = u("https://raw.githubusercontent.com/a/b/c/f");
        assert!(redirect_allowed(
            &first,
            &u("https://raw.githubusercontent.com/x"),
            1
        ));
        assert!(!redirect_allowed(&first, &u("https://evil.example/x"), 1));
        assert!(!redirect_allowed(&first, &u("https://github.com/x"), 1));
        assert!(!redirect_allowed(
            &first,
            &u("http://raw.githubusercontent.com/x"),
            1
        ));
        assert!(!redirect_allowed(
            &first,
            &u("https://raw.githubusercontent.com:8443/x"),
            1
        ));
        assert!(!redirect_allowed(
            &first,
            &u("https://raw.githubusercontent.com/x"),
            MAX_REDIRECTS
        ));
    }

    /// Loopback server (no external network) to exercise the real client.
    fn serve_once(response: String) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            use std::io::Write;
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(response.as_bytes());
            }
        });
        format!("http://{addr}/")
    }

    #[test]
    fn http_client_refuses_redirect_to_another_host() {
        let base = serve_once(
            "HTTP/1.1 302 Found\r\nLocation: https://evil.example/x\r\nContent-Length: 0\r\n\r\n"
                .into(),
        );
        let fetch = HttpFetch::with_base(base).unwrap();
        let err = fetch.get("skills/a/SKILL.md", 100).unwrap_err();
        assert!(err.to_string().contains("redirect"), "{err}");
    }

    #[test]
    fn http_client_enforces_size_limit_and_status() {
        let base = serve_once(
            "HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\n".to_string() + &"x".repeat(50),
        );
        let err = HttpFetch::with_base(base)
            .unwrap()
            .get("skills/a/SKILL.md", 10)
            .unwrap_err();
        assert!(err.to_string().contains("byte limit"), "{err}");
        let base = serve_once("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".into());
        let err = HttpFetch::with_base(base)
            .unwrap()
            .get("skills/a/SKILL.md", 10)
            .unwrap_err();
        assert!(err.to_string().contains("404"), "{err}");
    }

    /// Manual smoke against GitHub: `MERCURY_TEST_NETWORK=1 cargo test ... -- --ignored`.
    /// Writes only under a temporary directory.
    #[test]
    #[ignore = "real network; set MERCURY_TEST_NETWORK=1 and pass --ignored"]
    fn smoke_real_github_pinned_commit_matches_catalog_hashes() {
        if std::env::var_os("MERCURY_TEST_NETWORK").is_none_or(|v| v != "1") {
            panic!("set MERCURY_TEST_NETWORK=1 to run this smoke test");
        }
        let catalog = pinned_catalog();
        let root =
            std::env::temp_dir().join(format!("mercury-skills-smoke-{}", std::process::id()));
        let env = SkillEnv {
            agent: SkillAgent::Claude,
            skills_dir: root.join("claude/skills"),
            state_dir: root.join("state"),
            official_plugin: None,
        };
        let fetch = HttpFetch::for_catalog(&catalog).unwrap();
        let result = install(&catalog, &env, "grill-with-docs", &fetch, true);
        let ok = result.is_ok() && env.skills_dir.join("domain-modeling/SKILL.md").is_file();
        let _ = fs::remove_dir_all(&root);
        result.unwrap();
        assert!(ok);
    }

    #[test]
    fn existing_skill_with_same_name_is_never_overwritten_and_pack_stays_atomic() {
        let fx = Fx::new();
        let mine = fx.env.skills_dir.join("beta");
        fs::create_dir_all(&mine).unwrap();
        fs::write(mine.join("SKILL.md"), "mine").unwrap();
        let err = install(&fx.catalog, &fx.env, "duo", &fx.local(), true).unwrap_err();
        assert!(err.to_string().contains("not overwriting"));
        assert_eq!(fs::read_to_string(mine.join("SKILL.md")).unwrap(), "mine");
        assert!(
            !fx.env.skills_dir.join("alpha").exists(),
            "alpha not installed"
        );
        assert!(!fx.env.state_dir.exists());
    }

    #[cfg(unix)]
    #[test]
    fn existing_symlink_with_same_name_is_not_followed_or_replaced() {
        let fx = Fx::new();
        let elsewhere = fx.root.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::create_dir_all(&fx.env.skills_dir).unwrap();
        std::os::unix::fs::symlink(&elsewhere, fx.env.skills_dir.join("alpha")).unwrap();
        assert!(install(&fx.catalog, &fx.env, "duo", &fx.local(), true).is_err());
        assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    }

    #[test]
    fn official_plugin_install_blocks_duplicate() {
        let mut fx = Fx::new();
        fx.env.official_plugin = Some("mattpocock-skills (claude plugin)".into());
        let err = install(&fx.catalog, &fx.env, "duo", &fx.local(), true).unwrap_err();
        assert!(err.to_string().contains("official install detected"));
        assert!(!fx.env.skills_dir.exists());
        assert!(plan(&fx.catalog, &fx.env, "duo")
            .unwrap()
            .contains("blocked: official install detected"));
    }

    #[test]
    fn second_install_of_same_pack_is_refused() {
        let fx = Fx::new();
        install(&fx.catalog, &fx.env, "duo", &fx.local(), true).unwrap();
        let err = install(&fx.catalog, &fx.env, "duo", &fx.local(), true).unwrap_err();
        assert!(err.to_string().contains("already installed"));
    }

    #[test]
    fn remove_deletes_only_what_was_installed() {
        let fx = Fx::new();
        install(&fx.catalog, &fx.env, "duo", &fx.local(), true).unwrap();
        let unrelated = fx.env.skills_dir.join("user-own");
        fs::create_dir_all(&unrelated).unwrap();
        fs::write(unrelated.join("SKILL.md"), "keep").unwrap();
        fs::write(fx.env.skills_dir.join("alpha/notes.md"), "user note").unwrap();
        fs::write(fx.env.skills_dir.join("beta/SKILL.md"), "edited").unwrap();

        let messages = remove(&fx.env, "duo").unwrap().join("\n");

        assert!(unrelated.join("SKILL.md").is_file());
        assert!(
            fx.env.skills_dir.join("alpha/notes.md").is_file(),
            "{messages}"
        );
        assert!(!fx.env.skills_dir.join("alpha/SKILL.md").exists());
        assert_eq!(
            fs::read_to_string(fx.env.skills_dir.join("beta/SKILL.md")).unwrap(),
            "edited"
        );
        assert!(messages.contains("kept modified file"));
        assert!(!fx.env.manifest_path("duo").exists());
    }

    #[test]
    fn remove_cleans_fully_when_untouched() {
        let fx = Fx::new();
        install(&fx.catalog, &fx.env, "duo", &fx.local(), true).unwrap();
        remove(&fx.env, "duo").unwrap();
        assert_eq!(fs::read_dir(&fx.env.skills_dir).unwrap().count(), 0);
    }

    #[test]
    fn remove_refuses_packs_not_installed_by_mercury() {
        let fx = Fx::new();
        let foreign = fx.env.skills_dir.join("alpha");
        fs::create_dir_all(&foreign).unwrap();
        fs::write(foreign.join("SKILL.md"), "foreign").unwrap();
        assert!(remove(&fx.env, "duo").is_err());
        assert!(foreign.join("SKILL.md").is_file());
    }

    #[test]
    fn resolve_uses_isolated_home_and_config_dirs() {
        let _lock = super::super::env::integration_env_lock();
        let base = std::env::temp_dir().join(format!(
            "mercury-third-party-resolve-{}",
            std::process::id()
        ));
        let (home, claude, codex, state) = (
            base.join("home"),
            base.join("claude"),
            base.join("codex"),
            base.join("state"),
        );
        fs::create_dir_all(claude.join("plugins")).unwrap();
        fs::write(
            claude.join("plugins/installed_plugins.json"),
            r#"{"plugins":{"mattpocock-skills@claude-plugins-official":[]}}"#,
        )
        .unwrap();
        let saved: Vec<_> = ["HOME", "CLAUDE_CONFIG_DIR", "CODEX_HOME", "XDG_STATE_HOME"]
            .iter()
            .map(|key| (*key, std::env::var_os(key)))
            .collect();
        std::env::set_var("HOME", &home);
        std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
        std::env::set_var("CODEX_HOME", &codex);
        std::env::set_var("XDG_STATE_HOME", &state);

        let claude_env = SkillEnv::resolve(SkillAgent::Claude).unwrap();
        let codex_env = SkillEnv::resolve(SkillAgent::Codex).unwrap();

        for (key, value) in saved {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
        let _ = fs::remove_dir_all(&base);

        assert_eq!(claude_env.skills_dir, claude.join("skills"));
        assert!(claude_env.official_plugin.is_some());
        assert_eq!(codex_env.skills_dir, home.join(".agents/skills"));
        assert!(codex_env.official_plugin.is_none());
        assert!(claude_env.state_dir.starts_with(&state));
    }
}
