//! Detached Ed25519 proof for exact catalog bytes; no network-supplied trust roots.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};

// Deliberately unconfigured: only an owner-reviewed public key may enable remote updates.
#[cfg(not(test))]
const TRUSTED_KEYS: &[(u64, &[u8])] = &[];
#[cfg(test)]
const TRUSTED_KEYS: &[(u64, &[u8])] = &[(1, &TEST_PUBLIC)];
#[cfg(test)]
const TEST_PUBLIC: [u8; 32] = [
    0x03, 0xa1, 0x07, 0xbf, 0xf3, 0xce, 0x10, 0xbe, 0x1d, 0x70, 0xdd, 0x18, 0xe7, 0x4b, 0xc0, 0x99,
    0x67, 0xe4, 0xd6, 0x30, 0x9b, 0xa5, 0x0d, 0x5f, 0x1d, 0xdc, 0x86, 0x64, 0x12, 0x55, 0x31, 0xb8,
];
const MIN_EPOCH: u64 = 1;
const MAX_LIFETIME: u64 = 31 * 86400;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Signature {
    schema_version: u32,
    epoch: u64,
    version: u64,
    issued: u64,
    expires: u64,
    signature: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Proof {
    catalog: String,
    detached: Signature,
}

impl Proof {
    fn canonical(&self) -> Vec<u8> {
        let s = &self.detached;
        let mut bytes = format!(
            "mercury-agent-catalog-v1\n{}\n{}\n{}\n{}\n",
            s.epoch, s.version, s.issued, s.expires
        )
        .into_bytes();
        bytes.extend_from_slice(self.catalog.as_bytes());
        bytes
    }

    fn verify(&self, keys: &[(u64, &[u8])], now: u64, allow_expired: bool) -> Result<(), String> {
        let s = &self.detached;
        if self.catalog.len() > MAX_FETCH_BYTES
            || s.schema_version != 1
            || s.epoch < MIN_EPOCH
            || s.version == 0
            || s.expires <= s.issued
            || s.expires - s.issued > MAX_LIFETIME
            || s.issued > now
            || (!allow_expired && s.expires <= now)
        {
            return Err("invalid, future or expired catalog metadata".into());
        }
        let public = keys
            .iter()
            .find(|(epoch, _)| *epoch == s.epoch)
            .map(|(_, key)| *key)
            .ok_or("unknown catalog signing epoch")?;
        let signature = STANDARD
            .decode(&s.signature)
            .map_err(|_| "invalid signature encoding")?;
        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, public)
            .verify(&self.canonical(), &signature)
            .map_err(|_| "invalid catalog signature".to_string())
    }
}

fn proof_path() -> PathBuf {
    state_root().join("catalog-proof.json")
}

fn load_proof() -> Result<Proof, String> {
    let mut bytes = Vec::new();
    fs::File::open(proof_path())
        .map_err(|err| err.to_string())?
        .take((MAX_FETCH_BYTES * 2 + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|err| err.to_string())?;
    if bytes.len() > MAX_FETCH_BYTES * 2 {
        return Err("cached catalog proof too large".into());
    }
    serde_json::from_slice(&bytes).map_err(|err| format!("invalid cached catalog proof: {err}"))
}

fn content_with_proof(agent: Agent, proof: &Proof) -> Result<String, String> {
    let entry = parse_catalog(&proof.catalog)?
        .into_iter()
        .find(|entry| entry.agent == agent)
        .ok_or("agent absent from authenticated catalog")?;
    let expected = entry
        .sha256
        .ok_or("authenticated catalog entry has no sha256")?;
    let content = fs::read_to_string(remote_manifest_path(agent)).map_err(|err| err.to_string())?;
    verify_sha256("cached manifest", &content, &expected)?;
    Ok(content)
}

pub(crate) fn authenticated_content(agent: Agent) -> Result<String, String> {
    authenticated_manifest(agent).map(|(content, _)| content)
}

pub(crate) fn authenticated_manifest(agent: Agent) -> Result<(String, u64), String> {
    let proof = load_proof()?;
    proof.verify(TRUSTED_KEYS, now_unix(), false)?;
    Ok((content_with_proof(agent, &proof)?, proof.detached.expires))
}

pub(super) fn check(
    url: &str,
    fetch: &dyn Fn(&str) -> Result<String, String>,
) -> Result<ManifestUpdateOutput, String> {
    check_with_keys(url, fetch, TRUSTED_KEYS, now_unix())
}

fn check_with_keys(
    url: &str,
    fetch: &dyn Fn(&str) -> Result<String, String>,
    keys: &[(u64, &[u8])],
    now: u64,
) -> Result<ManifestUpdateOutput, String> {
    require_https(url)?;
    if keys.is_empty() {
        return Err("remote catalog signing is not configured; using bundled manifests".into());
    }
    let catalog = fetch(url)?;
    let detached: Signature = serde_json::from_str(&fetch(&format!("{url}.sig"))?)
        .map_err(|err| format!("invalid catalog signature envelope: {err}"))?;
    let proof = Proof { catalog, detached };
    proof.verify(keys, now, false)?;
    let previous = load_proof()
        .ok()
        .filter(|old| old.verify(keys, now, true).is_ok());
    if let Some(old) = &previous {
        let next = (proof.detached.epoch, proof.detached.version);
        let prior = (old.detached.epoch, old.detached.version);
        if next < prior || (next == prior && proof.canonical() != old.canonical()) {
            return Err("catalog rollback or changed content without version bump".into());
        }
    }
    // Stage and validate every payload before changing cache bytes or its proof.
    let mut staged = BTreeMap::new();
    let base = base_url(url)?;
    for entry in parse_catalog(&proof.catalog)? {
        let expected = entry
            .sha256
            .as_deref()
            .ok_or("authenticated catalog entry has no sha256")?;
        let target = join_url(&base, &entry.path)?;
        require_https(&target)?;
        let content = fetch(&target)?;
        if content.len() > MAX_FETCH_BYTES {
            return Err("manifest too large".into());
        }
        verify_sha256("manifest", &content, expected)?;
        let parsed =
            super::super::manifest::parse_remote_manifest_for_agent(entry.agent, &content)?;
        if parsed.version > manifest_version_ceiling(now) {
            return Err("manifest version is in the future".into());
        }
        if let Some(old_content) = previous
            .as_ref()
            .and_then(|old| content_with_proof(entry.agent, old).ok())
        {
            let old =
                super::super::manifest::parse_remote_manifest_for_agent(entry.agent, &old_content)?;
            if parsed.version < old.version
                || (parsed.version == old.version && content != old_content)
            {
                return Err("manifest rollback or changed content without version bump".into());
            }
        }
        staged.insert(target, content);
    }
    // The legacy cache is not a trust root. Remove unauthenticated files before
    // version comparisons, but only after the candidate catalog is authenticated.
    for entry in parse_catalog(&proof.catalog)? {
        if entry.sha256.is_none() {
            return Err("authenticated catalog entry has no sha256".into());
        }
        if previous
            .as_ref()
            .and_then(|old| content_with_proof(entry.agent, old).ok())
            .is_none()
        {
            match fs::remove_file(remote_manifest_path(entry.agent)) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(format!("cannot discard unauthenticated cache: {err}")),
            }
        }
    }
    // Keep hashes mandatory on every manifest, including mirrors. The unsigned
    // latest.json hash is no longer the authenticity boundary.
    let hash = crate::checksum::bytes_sha256(proof.catalog.as_bytes());
    let mut output = check_and_update_from_url(url, Some(&hash), &|target| {
        require_https(target)?;
        if target == url {
            Ok(proof.catalog.clone())
        } else {
            staged
                .get(target)
                .cloned()
                .ok_or_else(|| "payload not staged".into())
        }
    })?;
    if output.checked.iter().any(|agent| {
        output
            .status
            .agent_status(*agent)
            .is_some_and(|status| status.last_result == "failed")
    }) {
        return Err("failed to commit authenticated catalog payloads".into());
    }
    atomic_write(
        &proof_path(),
        &serde_json::to_vec(&proof).map_err(|err| err.to_string())?,
    )?;
    // A signed removal must also invalidate an already-loaded remote manifest.
    if let Some(previous) = previous {
        for entry in parse_catalog(&previous.catalog)? {
            if !output.checked.contains(&entry.agent) {
                output.checked.push(entry.agent);
                output.status.agents.insert(
                    agent_label(entry.agent).into(),
                    AgentRemoteStatus {
                        cached_version: None,
                        attempted_version: None,
                        last_checked_unix: Some(now),
                        last_result: "current".into(),
                        last_error: None,
                    },
                );
            }
        }
    }
    if let Err(err) = save_status(&output.status) {
        tracing::warn!("failed to save authenticated catalog status: {err}");
        output.status.last_result = Some(format!("failed_to_save_status: {err}"));
    }
    Ok(output)
}

#[cfg(test)]
pub(crate) fn write_test_proof(agent: Agent, content: &str) {
    write_test_proof_issued(agent, content, now_unix());
}

#[cfg(test)]
pub(crate) fn write_test_proof_issued(agent: Agent, content: &str, issued: u64) {
    let catalog = format!(
        "schema_version = 1\n[[agents]]\nid = {:?}\npath = \"fixture.toml\"\nsha256 = {:?}\n",
        agent_label(agent),
        crate::checksum::bytes_sha256(content.as_bytes())
    );
    let proof = tests::signed(catalog, 1, issued);
    atomic_write(&proof_path(), &serde_json::to_vec(&proof).unwrap()).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::Ed25519KeyPair;

    // SYNTHETIC ONLY: deterministic seed 00..1f, never a production credential.
    fn key() -> Ed25519KeyPair {
        Ed25519KeyPair::from_seed_unchecked(&(0u8..32).collect::<Vec<_>>()).unwrap()
    }
    pub(super) fn signed(catalog: String, version: u64, now: u64) -> Proof {
        let mut p = Proof {
            catalog,
            detached: Signature {
                schema_version: 1,
                epoch: 1,
                version,
                issued: now,
                expires: now + 3600,
                signature: String::new(),
            },
        };
        p.detached.signature = STANDARD.encode(key().sign(&p.canonical()).as_ref());
        p
    }

    #[test]
    fn signature_rejects_modified_bytes_metadata_keys_and_encoding() {
        let p = signed("schema_version = 1\n".into(), 1, 100);
        let mut altered = p.clone();
        altered.catalog.push('\n');
        assert!(altered.verify(TRUSTED_KEYS, 101, false).is_err());
        for field in ["epoch", "version", "issued", "expires", "schema_version"] {
            let mut value = serde_json::to_value(&p).unwrap();
            value["detached"][field] = serde_json::json!(2);
            let altered: Proof = serde_json::from_value(value).unwrap();
            assert!(altered.verify(TRUSTED_KEYS, 101, false).is_err(), "{field}");
        }
        assert!(p.verify(&[], 101, false).is_err());
        assert!(p.verify(&[(1, &[7; 32])], 101, false).is_err());
        let mut bad = p.clone();
        bad.detached.signature = "not base64!".into();
        assert!(bad.verify(TRUSTED_KEYS, 101, false).is_err());
        let mut bad = p.clone();
        bad.detached.signature = STANDARD.encode([0; 63]);
        assert!(bad.verify(TRUSTED_KEYS, 101, false).is_err());
        assert!(p.verify(TRUSTED_KEYS, 99, false).is_err());
        assert!(p.verify(TRUSTED_KEYS, 3700, false).is_err());
        assert!(p.verify(TRUSTED_KEYS, 3700, true).is_ok()); // expiry never clears rollback floor
        let mut bad = p;
        bad.detached.expires = 100 + MAX_LIFETIME + 1;
        assert!(bad.verify(TRUSTED_KEYS, 101, false).is_err());
    }

    #[test]
    fn unconfigured_key_does_not_even_fetch() {
        assert!(check_with_keys(
            "https://example.invalid/index.toml",
            &|_| panic!("network must remain unused"),
            &[],
            100
        )
        .unwrap_err()
        .contains("not configured"));
    }

    fn fixture(version: u64, manifest_version: &str, now: u64) -> (Proof, String) {
        let content =
            super::super::tests::remote_manifest(manifest_version, "signed-fixture-ready");
        let catalog = format!("schema_version = 1\n[[agents]]\nid = \"codex\"\npath = \"codex.toml\"\nsha256 = {:?}\n", crate::checksum::bytes_sha256(content.as_bytes()));
        (signed(catalog, version, now), content)
    }
    fn publish(p: &Proof, content: &str, now: u64) -> Result<ManifestUpdateOutput, String> {
        check_with_keys(
            "https://example.invalid/index.toml",
            &|url| match url {
                "https://example.invalid/index.toml" => Ok(p.catalog.clone()),
                "https://example.invalid/index.toml.sig" => {
                    Ok(serde_json::to_string(&p.detached).unwrap())
                }
                "https://example.invalid/codex.toml" => Ok(content.to_string()),
                _ => panic!("unexpected fetch: {url}"),
            },
            TRUSTED_KEYS,
            now,
        )
    }

    #[test]
    fn signed_update_loads_on_restart_reloads_current_and_rejects_tampered_cache() {
        super::super::tests::with_state_dir("signed-roundtrip", || {
            let now = now_unix();
            let (p, content) = fixture(2, "2026.12.17.1", now);
            // Legacy, unsigned future cache cannot pin the valid release.
            commit_remote_manifest(
                Agent::Codex,
                &super::super::tests::remote_manifest("9999.1.1.1", "poisoned"),
            )
            .unwrap();
            let output = publish(&p, &content, now).unwrap();
            assert_eq!(output.updated.len(), 1);
            assert_eq!(agents_needing_cache_reload(&output), vec![Agent::Codex]);
            super::super::super::manifest::reload_manifests();
            assert!(matches!(
                super::super::super::manifest::explain(Agent::Codex, "signed-fixture-ready").source,
                Some(super::super::super::manifest::ManifestSource::Remote { .. })
            ));
            assert_eq!(authenticated_content(Agent::Codex).unwrap(), content);
            let current = publish(&p, &content, now).unwrap();
            assert!(current.updated.is_empty());
            assert!(agents_needing_cache_reload(&current).is_empty());
            fs::write(remote_manifest_path(Agent::Codex), format!("{content}\n")).unwrap();
            assert!(authenticated_content(Agent::Codex).is_err());
            super::super::super::manifest::reload_manifests();
            assert!(matches!(
                super::super::super::manifest::explain(Agent::Codex, "signed-fixture-ready").source,
                Some(super::super::super::manifest::ManifestSource::Bundled)
            ));
        });
    }

    #[test]
    fn signed_rollbacks_and_payload_tampering_leave_committed_cache_unchanged() {
        super::super::tests::with_state_dir("signed-rollback", || {
            let now = now_unix();
            let (p, content) = fixture(2, "2026.12.17.2", now);
            publish(&p, &content, now).unwrap();
            let before = fs::read(proof_path()).unwrap();
            let (older, old_content) = fixture(1, "2026.12.17.1", now);
            assert!(publish(&older, &old_content, now)
                .unwrap_err()
                .contains("rollback"));
            let (changed, changed_content) = fixture(2, "2026.12.17.3", now);
            assert!(publish(&changed, &changed_content, now)
                .unwrap_err()
                .contains("version bump"));
            let (downgrade, downgrade_content) = fixture(3, "2026.12.17.1", now);
            assert!(publish(&downgrade, &downgrade_content, now)
                .unwrap_err()
                .contains("manifest rollback"));
            let (next, _) = fixture(3, "2026.12.17.3", now);
            assert!(publish(&next, "tampered", now)
                .unwrap_err()
                .contains("sha256"));
            let (future, future_content) = fixture(3, "9999.1.1.1", now);
            assert!(publish(&future, &future_content, now)
                .unwrap_err()
                .contains("future"));
            assert!(publish(&p, &content, now + 3600)
                .unwrap_err()
                .contains("expired"));
            assert_eq!(fs::read(proof_path()).unwrap(), before);
            assert_eq!(authenticated_content(Agent::Codex).unwrap(), content);
            let (mut bad, _) = fixture(3, "2026.12.17.3", now);
            bad.detached.signature = STANDARD.encode([0; 64]);
            assert!(publish(&bad, &content, now)
                .unwrap_err()
                .contains("signature"));
            fs::write(proof_path(), serde_json::to_vec(&bad).unwrap()).unwrap();
            assert!(authenticated_content(Agent::Codex).is_err());
        });
    }

    #[test]
    fn expired_authenticated_proof_keeps_rollback_floor_without_authorizing_load() {
        super::super::tests::with_state_dir("expired-floor", || {
            let now = now_unix();
            let (expired, content) = fixture(5, "2026.12.17.2", now - 7200);
            commit_remote_manifest(Agent::Codex, &content).unwrap();
            atomic_write(&proof_path(), &serde_json::to_vec(&expired).unwrap()).unwrap();
            assert!(authenticated_content(Agent::Codex).is_err());
            let (older, older_content) = fixture(4, "2026.12.17.3", now);
            assert!(publish(&older, &older_content, now)
                .unwrap_err()
                .contains("rollback"));
            let (next, next_content) = fixture(6, "2026.12.17.3", now);
            publish(&next, &next_content, now).unwrap();
            assert_eq!(authenticated_content(Agent::Codex).unwrap(), next_content);
        });
    }

    #[test]
    fn each_epoch_is_bound_to_its_embedded_public_key() {
        use ring::signature::KeyPair;
        let second = Ed25519KeyPair::from_seed_unchecked(&[42; 32]).unwrap();
        let keys: &[(u64, &[u8])] = &[(1, &TEST_PUBLIC), (2, second.public_key().as_ref())];
        let mut proof = signed("schema_version = 1\n".into(), 1, 100);
        proof.detached.epoch = 2;
        // A valid old-epoch key cannot authorize a new epoch, even if both are trusted.
        proof.detached.signature = STANDARD.encode(key().sign(&proof.canonical()).as_ref());
        assert!(proof.verify(keys, 101, false).is_err());
        proof.detached.signature = STANDARD.encode(second.sign(&proof.canonical()).as_ref());
        proof.verify(keys, 101, false).unwrap();
        proof.detached.epoch = 1;
        assert!(proof.verify(keys, 101, false).is_err());
    }

    #[test]
    fn signed_catalog_removal_reloads_the_previous_remote_back_to_bundled() {
        super::super::tests::with_state_dir("signed-removal", || {
            let now = now_unix();
            let (p, content) = fixture(1, "2026.12.17.1", now);
            publish(&p, &content, now).unwrap();
            super::super::super::manifest::reload_manifests();
            let empty = signed("schema_version = 1\n".into(), 2, now);
            let output = publish(&empty, "unused", now).unwrap();
            let activated = agents_needing_cache_reload(&output);
            assert_eq!(activated, vec![Agent::Codex]);
            super::super::super::manifest::reload_manifests_for_agents(&activated);
            assert!(matches!(
                super::super::super::manifest::explain(Agent::Codex, "signed-fixture-ready").source,
                Some(super::super::super::manifest::ManifestSource::Bundled)
            ));
            assert!(cached_remote_version(Agent::Codex).is_none());
        });
    }

    #[test]
    fn python_openssl_publisher_fixture_verifies_in_ring() {
        let catalog = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/catalog-signing/index.toml"
        ));
        let detached: Signature = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/catalog-signing/index.toml.sig"
        )))
        .unwrap();
        let proof = Proof {
            catalog: catalog.into(),
            detached,
        };
        proof.verify(TRUSTED_KEYS, 101, false).unwrap();
        assert_eq!(
            proof.detached.signature,
            signed(catalog.into(), 7, 100).detached.signature
        );
    }

    #[test]
    fn valid_signature_authenticates_exact_catalog_bytes() {
        let p = signed("schema_version = 1\n".into(), 1, 100);
        p.verify(TRUSTED_KEYS, 101, false).unwrap();
    }
}
