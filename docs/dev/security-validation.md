# Security and i18n integration validation

## Scope and provenance

Local integration only, from `9f5e0c4` on `integration/security-final`. No push,
remote merge, release publication, production signing key or personal activation.
Eight `--no-ff` merges, in the authorized order:

| Branch | Authorized input |
|---|---|
| `fix/i18n-voice-test` | `dfde0c9` (includes English README/i18n) |
| `audit/sec-data` | `0cdb3fb` |
| `fix/sec-ipc-limits` | `823fa21` (includes origin/tab IDE auth `323d23c`) |
| `fix/sec-vault-learn-cron` | `08ebb5c` |
| `fix/sec-logs-usage-osc` | `8a298b9` |
| `fix/sec-catalog-vendor` | `18b9417` (includes Zig integrity `d3a1dbb`) |
| `fix/sec-exec-surface` | `c97e4d0` |
| `fix/sec-human-approval` | `9411b99` (design only) |

All input heads remain ancestors. ADRs are unique: 0007 IDE origin/tab auth,
0008 Learn proposal/diff review, 0009 human-only sensitive-operation approval.
Specific Learn references in constitution, guide, CLI and translated TUI point
to 0008; the older IDE decision still points to 0007. No decision was deleted.

## Integration corrections and actual failures

- Resolved IDE JS/test conflicts by keeping explicit Bearer/sessionStorage,
  fragment scrubbing, no query navigation, translated gate messages and both
  auth and language browser assertions. Kept the full security test replacement,
  not the old cookie-auth expectations. Added the new static i18n module to the
  public shell allowlist; protected API routes still require Bearer.
- Resolved Learn rendering conflicts using translated pending-proposal hints,
  title and status. Instructions/Skill proposals remain unapplied; review has
  no approval or undo action. No approval RPC/CLI was introduced.
- Reviewed additive Cron changes: private prompt-file read, process-group/deadline
  changes, output redaction, untrusted pane-delivery framing and failure-notification
  policy all survive. Absolute-XDG validation, missing-HOME refusal and language
  config survive together; blocked-pane input checks survive with IPC limits.
- First workspace attempt at `1165cd9`: exit 101, main binary 3830 passed,
  220 failed, 15 ignored. The first signed-cache expiry assertion failed and
  poisoned the config lock; IDE i18n returned 401; later integration fixtures
  erased HOME and caused a separate missing-HOME/poison cascade. This was not
  declared a passing baseline. The one-second expiry fixture window was widened
  to five seconds (six-second wait); production expiry rules were not changed.
  Exact timing of that original expiry failure is not proven.
- Initial Node run: 39 passed/3 failed, exit 1. Auth VM extraction assumed a fixed
  two-line import block; i18n added an import. It now extracts by the bootstrap
  boundary and still executes the real auth/API source, not a mock implementation.
- Added a test-only environment-guard regression: RED exit 101, `fixture leaked
  HOME`; GREEN after restoring caller HOME/XDG/APPDATA on guard drop. No shared
  temporary fallback was restored in production. Focused integration fixes:
  3 Rust and 3 auth Node tests passed, independent exit 0.
- Second workspace at `bc3c65c`: main 4051 passed/15 ignored, but the existing
  real-server zero-size direct-terminal handshake failed (19 passed/1 failed
  in that integration file). Direct terminals now apply their existing minimum
  clamping before the new upper-limit check. Client-shell empty surfaces remain
  rejected; oversized direct terminals remain rejected. Focused real-server and
  geometry regression commands each exited 0.
- A post-merge **range** diff check (base to HEAD, not merely a clean working
  tree) found a trailing blank context line in the newly tracked vendor patch,
  exit 2. Removed only that final context line and adjusted the hunk counts;
  vendored Zig source is unchanged. Reverse-apply validation and all 9 vendor
  contract tests passed (exit 0). The final range diff is also checked; a clean
  working tree alone is not evidence that the imported diff is whitespace-clean.

## Evidence retained from ignored worker reports

This is a sanitized durable summary, not a copy of private paths/content or
credentials. Worker evidence is prior scoped evidence, not the combined gate.
Relevant source reports: `ci-final.md`, `fix-auth.md`, `fix-storage.md`,
`fix-owner-review.md`, `storage-independent-review.md`, `ipc-limits.md`,
`vault-learn-cron.md`, `learn-approval.md`, `logs-final.md`, `catalog-vendor.md`,
`catalog-signing.md`, and `human-approval.md` in the respective worktrees' ignored
`.audit` directories. The execution-surface worktree had no `.audit` report at
integration time; its commits and source/test changes were inspected directly.
Caches (`.cache`, toolchains, targets, scratch homes) are explicitly **not** part
of evidence preservation or the deliverable.

- i18n/voice: historical Linux synthetic-merge failure was a Portuguese assertion
  with English default; fixture explicitly selects Portuguese. macOS does not
  exercise the unavailable-platform Linux voice branch. Windows historic simdutf
  failure is not claimed fixed.
- Storage: private JSON/log staging, no fixed temp symlink overwrite, macOS ACL,
  hardlink/symlink and append regressions were exercised in worker harnesses.
  Owner verification was added for Windows, but two-SID native acceptance is
  still pending; the independent review did not approve multiplatform delivery.
- Auth/limits: origin/tab Bearer auth; HTTP deadlines/SSE keepalive, admission,
  bounded pong lane, geometry, attachment quotas and SSH-output caps. Worker
  evidence did not include >256 real sockets, a real multi-UID attachment test,
  or end-to-end idle SSE over the real IPC backend. Frame caps are not a tighter
  global in-flight byte budget; keepalive release can take up to 15 seconds.
- Vault/Learn/Cron: descriptor-anchored reads/publication; pending proposals at
  common writer and curator; local hash-checked escaped diff; prompt-file type,
  no-follow and size checks; pane output framed as untrusted data. Historical
  Knowledge rustdoc E0463 cause remains unproven, not a proven environment issue.
- Logs/processes: recognized-secret screening precedes Cron persistence/delivery;
  log content/argv redaction, bounded JSONL reads and subprocess deadlines;
  OSC52 defaults off; failures cannot be silenced by output marker. Worker final
  scope had 304 tests passing, not an entire workspace gate.
- Supply chain: pinned Zig checksums before extraction/execution, vendor FIFO
  regression, HTTPS and Ed25519 catalog/cache verification with expiry/rollback
  floor, and synthetic publisher/workflow tests. Production trusted-key list is
  intentionally empty: bundled fallback and no remote fetch, not provisioned
  production signing. No real key or secret was generated or installed.
- Execution surface: blocked-state pane input checks, prompt-control stripping,
  PNG decode bounds, escaped plugin preview, safer hook replacement and Git
  positional handling, fail-closed missing HOME. This does not implement E01.

## Combined gates

Measured code HEAD: `0943fea9185f22fe6bff7c98052718d20cd2713d`, clean tracked
worktree for every final command. Subsequent report commit is documentation only.

| Gate (all on combined code HEAD) | Observed result |
|---|---|
| `cargo fmt --all --check` | exit 0 |
| `cargo test --workspace --locked --offline --quiet -- --test-threads=1` | exit 0; **4546 passed, 0 failed, 17 ignored**, no filters |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | exit 0 |
| `cargo build --workspace --locked --offline` | exit 0, dev/debug profile |
| `node --test src/ide/static/test/{auth,i18n,lib}.test.mjs` | exit 0; **42 passed**, none skipped |
| ESM syntax: `node --input-type=module --check` for app/lib/i18n | exit 0 |
| Python maintenance recipe + UI hot-path contracts | exit 0; **80 passed** |
| `OPENSSL=... ZIG_TEST_ARCHIVE=... python3 -m unittest discover -s scripts/release -p 'test_*.py'` | exit 0; **17 passed**, none skipped |
| `python3 -m unittest scripts.test_install_local` | exit 0; **30 passed** in disposable fixtures |
| Exact release YAML signing step, offline synthetic publisher/OpenSSL harness | exit 0; **4 branches**: absent key 0, missing epoch 1, valid synthetic 0, invalid key 1, all expected |
| Rebuilt Mercury + isolated Chrome `browser-smoke.mjs` | exit 0 |
| `bash scripts/release/smoke.sh <shared-target/debug/mercury>` | exit 0; macos-aarch64 **SMOKE OK** |
| `git diff --check` | exit 0 |

Rust totals are parsed from 45 top-level result summaries (including zero-test
platform/doc targets), excluding the nested one-test launcher child already
counted by its parent fixture. Main binary: 4051 passed/15 ignored. Do not add
focused reruns to the workspace total. Historical failed attempts are retained,
not included in passing totals. The first release-test run skipped its optional
real Zig archive check; a cached pinned archive was then discovered and the
entire 17-test release suite was rerun without skips or downloads.

Browser evidence includes fragment scrubbing; Bearer on RPC/attention/fetch-SSE;
reload and independent-tab login; a second loopback port receiving no credential;
English/Portuguese live changes and saved-language precedence; 1440/390 widths
with zero overflow and visible targets >=44px; attachments/bytes/size rejection;
queue precondition, old-response race and retries; inert hostile markup; real
clipboard copy/restoration; shared attention acknowledgement; offline/retry.
Initial runtime errors and HTTP failure collections were empty; induced negative
cases were separate. Chrome used a disposable profile, disabled GPU/basic password
store/mock keychain, never the personal browser.

Release smoke packaged the **debug** binary for the local host, verified notices,
real SHA256SUMS and tamper refusal, generated restricted-host latest.json, checked
Ruby syntax for the rendered formula, and installed/resolved the npm tarballs
**offline** to the identical local binary (`mercury 0.10.0`). It did not build an
optimized release binary or publish assets. The signing harness used only the
explicitly public synthetic fixture key, never production credentials.
All Cargo commands source the prescribed isolated `env.sh`: pinned local toolchain,
shared target, disposable HOME/XDG/agent homes, no HERMES_HOME or
MERCURY_CONFIG_PATH override, offline/locked, serial tests. Each command logs SHA,
dirty state and its own exit; no pipeline exit is substituted for Cargo's exit.

## Unresolved boundaries / not claimed

**E01 remains open: ADR 0009 is design, not implemented human authentication.**
**Learn approval/application remains intentionally blocked** until trusted
human-input provenance exists. General socket tokens, PTY/CLI/stdin, `--yes`,
focus or synthetic input are not approval. Pending review is not application.

- macOS host only. No Linux/Windows native run or cross-compilation; Windows owner,
  DACL/rotation, two-SID fixture, toolchain/SIMD build and launcher remain gates.
- No native microphone, real Claude/Codex model, Teams, human visual/color review,
  multi-UID attack simulation, power-loss durability proof or production activation.
- Vault name enumeration/undo still have path-based residuals. Descriptor anchoring
  does not sandbox same-UID mutable ancestors. Prompt files reject final symlinks,
  not all user-selected ancestor symlinks.
- Untrusted-output framing is mitigation, not a permission boundary or terminal
  identity pin. Secret screening is heuristic, not DLP. OSC52 opt-in is global,
  including background panes. Usage limits are per line/poll/file, not a complete
  aggregate historical-memory budget. Textual successful SILENT protocol remains.
- Unix process groups do not contain descendants that create a new session;
  no cgroup/Windows Job Object guarantee. Hook replacement and Windows storage
  do not establish Unix-dirfd-equivalent ancestor-race protection everywhere.
- Catalog rollback floor can be lost by deleting all state/reinstallation;
  clock and production key custody remain assumptions.
- Bun is not installed: Bun-only integration-asset suites are not executed or
  replaced by made-up results. The repository's Python asset contracts and the
  requested Node IDE suites are separate checks.
- SonarQube/Veracode/Wiz and quantitative coverage remain waived/not executed,
  never PASS. Independent review, PR and remote integration belong to the parent.
