# SYNTHETIC TEST KEY — NEVER TRUST IN PRODUCTION

The committed Ed25519 PKCS#8 private fixture uses the public deterministic seed
`00 01 ... 1f`. It exists ONLY for cross-language tests. It is not a secret,
was not randomly generated, and must NEVER be configured in a production
TRUSTED_KEYS table or GitHub secret. The Rust fixture key is cfg(test)-only.
