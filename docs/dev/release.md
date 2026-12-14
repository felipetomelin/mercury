# Release pipeline (binaries, Homebrew, npm)

Implements ADR 0004 (`docs/adr/0004-distribuicao-por-binarios.md` in the main
checkout). Nothing here publishes: the workflow only creates a **draft** release.

## Flow

1. Bump `version` in `Cargo.toml`, merge, then push tag `vX.Y.Z` (manual).
2. `.github/workflows/release.yml`:
   - `plan`: tag must equal `Cargo.toml` version; selects the matrix.
   - `build` (one job per matrix entry, native runner): Zig 0.16.0 + repo Rust
     (`rust-toolchain.toml`), `cargo build --release --locked`, checks
     `--version` contains the tag version, packages.
   - `release`: npm packages (`npm pack` only), `SHA256SUMS`,
     `latest.json` from the real hashes, rendered Homebrew formula,
     `actions/attest-build-provenance`, `gh release create --draft`.
3. Manual, after a clean-runner rehearsal: review the draft, publish it,
   copy `mercury.rb` into the tap `felipetomelin/homebrew-mercury`
   (`Formula/mercury.rb`), `npm publish` each package in `npm-out` order
   (platform packages first, `mercury` last; tarballs are in the draft).

## Assets per release

| Asset | Used by |
|---|---|
| `mercury-<ver>-<key>.tar.gz` (mercury, LICENSE, NOTICE, THIRD-PARTY-NOTICES/) | Homebrew |
| `mercury-<key>` raw binary | `mercury update` |
| `ftomelin-mercury[-<os>-<arch>]-<ver>.tgz` | npm |
| `SHA256SUMS`, `latest.json`, `mercury.rb` | verification / updater / tap |

`<key>` = `linux-x86_64`, `linux-aarch64`, `macos-x86_64`, `macos-aarch64`
(the keys `src/update.rs` looks up). The updater downloads the raw binary and
the sha256 from `latest.json`.

Windows is not a published target for now: Zig 0.16.0 does not compile the
vendored simdutf for `x86_64-windows-msvc` (see
`docs/dev/cross-platform-status.md`). The Windows code in the app,
`distribution/install.ps1` and `scripts/package_windows_conpty.py` are kept for
when it returns. To reopen, see ADR 0004.

## Parameters (single points)

- **Update feed base**: `src/update.rs` `release_feed_base!()` →
  `https://github.com/felipetomelin/mercury/releases/latest/download`
  (`latest.json`, `preview.json`). `src/remote/attach.rs` reuses those constants;
  `distribution/install.ps1` has the same URL literal (PowerShell cannot share
  the Rust constant; keep both in sync).
  - **Optional future alias**: `mercury.ftomelin.dev` (Cloudflare redirect to the
    GitHub URL) is documented only. No DNS record exists and none was created.
    Using it later means changing only that one literal (and the ps1 copy) and
    keeping the redirect pointed at GitHub.
  - **Security note**: the updater takes the SHA-256 from the same manifest it
    takes the binary URL from. Whoever controls the manifest host can serve a
    malicious binary together with a matching hash; the checksum only protects
    against corruption. That is why a third-party domain in the feed (the
    upstream `mercury.dev`, which the maintainer does not own) must never be
    used: its owner could ship arbitrary code to every installed Mercury. A
    redirect alias is acceptable only on a domain the maintainer controls, and
    GitHub remains the trust root. Mitigation still open: verify the artifact
    attestation (`gh attestation verify`) in the updater.
- **Build matrix**: `scripts/release/targets.json`; override per repo with the
  Actions variable `MERCURY_RELEASE_MATRIX` (JSON with an `include` array).
- **Linux libc**: default is **glibc** (built on `ubuntu-22.04`, runs on
  glibc ≥ 2.35). The build script already knows the `*-linux-musl` Zig targets,
  so a musl row is a matrix change (`rust_target` `*-unknown-linux-musl`), but
  it needs a musl Rust target + verification of the PTY/Ghostty build; not done.
  The npm platform packages are tagged `libc: glibc` for Linux.

## Local verification

```sh
python3 -m unittest scripts/release/test_release.py   # checksums, manifest, formula, tarball
(cd npm && npm test)                                   # resolver + generator + wrapper
scripts/release/smoke.sh [path/to/mercury]             # tarball, SHA256SUMS, latest.json, formula, npm pack+install
.cache/bin/actionlint .github/workflows/release.yml    # if installed locally
```

## Updater and package managers

`src/update.rs` treats Homebrew Cellar, mise, Nix store and now npm
(`node_modules/@ftomelin/mercury-<platform>/bin/mercury[.exe]`) as managed:
`mercury update` refuses and prints the manager command; background checks and
the preview channel are skipped/rejected for those installs. The Homebrew
formula-API check and the stable/preview fetchers in `update.rs` are still
disabled stubs from the fork; enabling `fetch_update_manifest` against the new
feed is a separate change.

## Not verified / open

- The workflow has **never run** on GitHub: only `actionlint` 1.7.12 and YAML
  parse. Runner labels (`macos-15-intel`, `ubuntu-22.04-arm`) and the Zig/Rust toolchain steps on
  Linux-arm are unexercised. There is no Windows row in the release matrix.
- Only macOS arm64 was smoke-tested locally, with the debug binary unless a
  release build was passed. No Linux/Intel binary was built.
- macOS voice build (`macos_capture.m`) is not in this base; if the voice
  branch adds it, rerun the macOS jobs. The voice model is **not** packaged.
- No signing/notarization (macOS Gatekeeper will warn on downloaded binaries;
  Homebrew installs avoid quarantine, npm too, raw `mercury update` downloads
  may not). Windows is out of the release (see above).
- `brew audit` not run: the formula isn't in a local tap (not created, by
  instruction). Only `ruby -c` on the rendered file. `brew test` untested;
  `mercury --version` output format assumed to contain the version.
- `npm publish` and `npm install` from the registry untested; the smoke installs
  tarballs offline. Scope `@ftomelin` ownership on npm not checked.
- Attestation verification (`gh attestation verify`) not exercised; the
  `attest-build-provenance` action is pinned to the `v2` tag commit.
  Public repo is required for free attestations.
- `CHANGELOG.md` is optional input for release notes; with none, the tag
  message is used (an annotated tag is expected), falling back to "Mercury X".
- The agent-detection catalog used to be fetched from
  `https://mercury.dev/agent-detection/index.toml` (a domain the maintainer
  does not own). It is now a release asset of the same feed
  (`.../releases/latest/download/agent-detection-index.toml`, URL built from
  `release_feed_base!`). `manifest.py catalog` writes flat
  `agent-detection-*.toml` assets, each index entry carrying its `sha256`, and
  `latest.json` pins the index hash under `agent_detection.sha256`. The client
  verifies index and per-agent hashes before use; on network error, missing
  pin or hash mismatch it keeps the bundled/previously committed manifests.
  `MERCURY_AGENT_DETECTION_MANIFEST_CATALOG_URL` still overrides (unpinned, for
  tests and local mirrors). The pin comes from the same host as the catalog,
  so like the binary hash it guards corruption, not a compromised GitHub
  account. Never published from here: the workflow only adds the assets to the
  DRAFT release.

## Visible change: interface language defaults to English

The TUI and CLI now follow `[ui] language = "en" | "pt-BR"`. Config files
written before this setting existed have no `[ui] language`, so those users see
English after upgrading; the previous Portuguese texts are kept word for word
under `language = "pt-BR"`. Mention it in the release notes and point to
`mercury config language`, the language tab in the settings overlay, or
`docs/dev/i18n.md`. Machine consumed output (JSON keys, error codes, API error
messages) does not change with the language.
