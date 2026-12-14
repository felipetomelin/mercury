# Release dry run (local, nothing published)

Branch `test/release-dryrun`, base `integration/next` 533afc7. Host: macOS arm64.
Nothing was tagged, pushed, published or tapped. No credentials were used.
Scratch dirs and `target/` were deleted at the end.

## External resources (read only checks)

| Resource | Result | Evidence |
|---|---|---|
| GitHub repo `felipetomelin/mercury` | Exists, public, not a fork, Apache-2.0, default branch `main`, owner is user `felipetomelin` | `api.github.com/repos/felipetomelin/mercury` |
| Releases and tags in that repo | None yet (`[]`), so `releases/latest/download/...` returns 404 until the first release | `/releases`, `/tags` |
| Tap `felipetomelin/homebrew-mercury` | Does not exist (404) | `api.github.com/repos/felipetomelin/homebrew-mercury` |
| npm `mercury` | Taken by another maintainer (14.2.0), as ADR 0004 says | `npm view mercury` |
| npm `@felipetomelin/mercury` and the 4 `-darwin-arm64/-darwin-x64/-linux-arm64/-linux-x64` platform packages | All free (E404). `-win32-x64` is no longer planned | `npm view <name>` |
| npm org/scope `@felipetomelin` | Not confirmed. Registry returns 404 for the org and the website blocks anonymous requests (403). Free names do not prove the scope exists or is owned | curl |
| Homebrew core `mercury` | Taken (Mercury language, 22.01.9), so the tap-qualified name is required | `brew info mercury` |
| Domain | Code points only to GitHub Releases. `mercury.dev` appears only in comments, docs and negative asserts in tests. `mercury.ftomelin.dev` is documented as a future optional alias, no DNS created | `grep -rIn mercury.dev` |

Fix made: ADR 0004 still said the `mercury.dev` ownership was open and that the
catalog was "currently" pointed at it. It now records the decision (GitHub
Releases feed, no third party domain).

## Steps

| Step | Result | Evidence |
|---|---|---|
| `cargo build --release -p mercury` (offline, locked, private toolchain) | OK, 3m18s, 35,001,792 byte binary, sha256 4e64ed0f... | build log, `BUILD_EXIT=0` |
| `python3 -m unittest scripts/release/test_release.py` | 9 tests OK | stdout |
| `npm test` in `npm/` | 7 pass, 0 fail | stdout |
| `scripts/release/smoke.sh target/release/mercury` | `SMOKE OK (macos-aarch64, 0.9.3)`: tarball layout and notices, SHA256SUMS verify, tamper detected, latest.json from real hashes, formula `ruby -c`, npm pack and offline install runs the binary | stdout |
| Package with `package.py`, `manifest.py catalog/sums/manifest` into a temp dir | Tarball sha256 7a4d0e0f..., raw binary, 23 agent-detection assets, SHA256SUMS, latest.json (binary hash equals SHA256SUMS entry, URLs under github.com/felipetomelin/mercury) | temp dir listing |
| Extract tarball into a temp HOME, `mercury --version` | `mercury 0.9.3` | stdout |
| `mercury config check` with temp HOME and XDG dirs | `config: ok`, exit 0 | stdout |
| `scripts/install-local.sh --no-build --prefix <tmp>` then `--uninstall` | Installed, ran `mercury 0.9.3`, uninstall preserved config | stdout |
| Wrong checksum | `shasum -c` reports FAILED, exit 1 on a corrupted tarball | stdout |
| Path traversal | bsdtar refuses a `../escaped.txt` member, nothing written outside. The release tarball has no `..` or absolute members (0 matches) | stdout |
| `npm pack` of main and darwin-arm64 packages | OK. Main: bin, lib, README, LICENSE, NOTICE. Platform: binary, notices, `os`/`cpu` fields. Neither has `scripts` | tar listing |
| npm `bin/postinstall` | Not applicable: there is no postinstall by design (test asserts `scripts.postinstall` is undefined, binary comes from the optional platform package, no network). The temp prefix install is covered by the smoke step | `npm/test/resolve.test.js` |
| Rendered formula with all four hashes, `brew style` (inside a tap-shaped path `Formula/mercury.rb`) | No offenses | stdout |
| `brew style` on a loose file | Fails only on Sorbet/frozen-string cops because of the template header and loose path; not meaningful for formulae in a tap | stdout |
| `brew audit --strict --formula ./mercury.rb` | NOT RUN: Homebrew 7.0.20 disabled audit by path; it needs a tap, and creating a tap would change the user's Homebrew | stdout |
| `brew install --formula` | NOT RUN (would install into the user's prefix) | none |
| actionlint 1.7.12 on `release.yml` (binary from `mercury-dist/.cache/bin`) | No findings, YAML parses | stdout |
| Updater source | `STABLE_UPDATE_MANIFEST_URL`, `PREVIEW_UPDATE_MANIFEST_URL` and the catalog URL are all built from one GitHub Releases literal. Test `update_feed_is_github_releases_and_not_a_third_party_domain` passes. `mercury update` today prints `update checks are disabled: Mercury has no hosted update manifest yet` (fetchers are stubs) | `src/update.rs`, run |
| Manifest without checksum | Stable: already rejected (`stable_update_requires_asset_checksum`). Preview: BUG, accepted with `sha256: None`. Download: BUG, checksum was verified only if present. Both fixed below | tests |
| Cargo tests `update::`, `checksum`, `manifest_update` | 89 and 21 pass after the fix | stdout |

## Bugs fixed (RED then GREEN)

1. Preview manifest assets without `sha256` produced a release with no checksum.
   Test `preview_update_requires_asset_checksum` failed (returned `Some` with
   `sha256: None`), now passes. `release_info_from_preview_manifest` rejects it.
2. `download_update` skipped verification when `release.sha256` was `None`.
   Test `download_refuses_release_without_checksum` failed, now passes: the
   function refuses before any network or disk access. The Windows updater path (kept in the code, not published) already
   required a checksum.

Both are inactive in the current build (fetchers are disabled) and matter once
the feed is enabled.

## Not done or not covered

- Only macOS arm64 was built. Linux and macOS Intel were not. Windows is not part of the release (ADR 0004).
- The workflow has not run on GitHub (runner labels).
- Homebrew `audit` and `brew install`/`brew test` of the formula.
- npm scope ownership, `npm publish`, install from the registry.
- Enabling `fetch_update_manifest` against GitHub (separate change), so the
  end to end self update was not exercised.
- Attestation verification, signing and notarization.

## Actions that depend on the user

1. Create the public repo `felipetomelin/homebrew-mercury` with `Formula/mercury.rb`
   (copied from the `mercury.rb` asset of the published draft release).
2. Create the npm organization `felipetomelin` (or confirm the user scope owns
   `@felipetomelin`), enable 2FA, and decide how to publish (token with
   publish rights for the 5 packages, or trusted publishing).
3. After step 1, run `brew audit --strict --formula felipetomelin/mercury/mercury`
   and `brew test` against the real tap, on macOS arm64 and Intel.
4. Repo settings: Actions enabled, allow `contents: write`, `id-token` and
   `attestations`; optional variable `MERCURY_RELEASE_MATRIX`.
5. Apple Developer ID certificate, then sign (`codesign --options runtime`),
   notarize (`notarytool`) and staple the macOS binaries; store the certificate
   and API key as repository secrets and add the steps to the workflow.
6. Only if Windows returns: code signing certificate (Authenticode) and a
   secret for it.
7. Run the workflow on a throwaway tag in a fork or with a draft only and
   inspect the draft before publishing (ADR 0004 requires a clean runner rehearsal).
8. Optional: Cloudflare redirect `mercury.ftomelin.dev` to the GitHub feed.
9. Decide when to enable the updater fetchers (and gate on attestation).
