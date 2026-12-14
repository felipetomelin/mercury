# Cross-platform status

Branch `test/cross-platform`, base `integration/next` 533afc7. Voice is out of
scope (on hold). Only entries marked "executed" were run; everything else is
static analysis or unverified.

## Matrix

| Platform | Compiles | Tests | Packages | Evidence |
|---|---|---|---|---|
| macOS arm64 (aarch64-apple-darwin) | executed | executed, focused only | not executed | local: fmt, `clippy --workspace --all-targets -D warnings`, `mercury-usage` tests (48), 40 focused `mercury` bin tests; the full suite was not run |
| macOS x86_64 | not executed | not executed | not executed | release.yml declares it, nothing ran |
| Linux x86_64 glibc | not executed | not executed | not executed | no installed target; see blocker below |
| Linux aarch64 glibc | not executed | not executed | not executed | same |
| Windows x86_64 msvc | not executed | not executed | not executed | same |
| Windows gnu | not executed | not executed | not executed | not a declared release target |

"Executed" for macOS means on this host through the private toolchain; no CI run
exists yet (the new `ci.yml` has never run on GitHub).

## Blocker for local cross checks

`cargo --offline --locked check --target {x86_64-unknown-linux-gnu,
x86_64-pc-windows-msvc, x86_64-pc-windows-gnu}` failed for all three:
the private toolchain only has `rust-std` for `aarch64-apple-darwin`, and the
offline registry lacks the target-specific crates (`async-broadcast`,
`cpufeatures`, zbus and windows crates are only vendored for the host graph).
Installing targets or downloading crates needs network, which was out of bounds.
The Windows SDK for Zig (`just setup-windows-cross`, needs `xwin`) is also absent.
So the Linux and Windows verdicts below come from reading the code, not from a compiler.

## Release targets vs. CI

`scripts/release/targets.json` builds five targets on native runners
(macos-14, macos-15-intel, ubuntu-22.04, ubuntu-22.04-arm, windows-2022).
New `.github/workflows/ci.yml` covers ubuntu-latest (x86_64), macos-latest
(arm64) and windows-latest (x86_64 msvc). Gaps: macOS Intel and Linux aarch64
are release-only, so a break there is first seen at tag time.
`memory.yml` and `session-restore.yml` still run only ubuntu and macos.

## Static audit

- Dependencies are gated by target: `zbus`/`futures-util` for Linux, `widestring`,
  `wmi`, `windows-sys` for Windows. `libc` is an unconditional dependency of
  `ghostty-vt`, `mercury-knowledge`, `mercury-learn` and `mercury`; every `libc::`
  call outside platform modules sits under `cfg(unix)` (checked by reading each).
- Platform layer exists for all three: `src/platform/{linux,macos,windows,fallback}.rs`,
  PTY `src/pty/backend/unix.rs` plus a Windows path via the vendored
  `portable-pty` (ConPTY bundle, `scripts/package_windows_conpty.ps1`).
- `ghostty-vt/build.rs` maps the five release targets to Zig targets and panics
  on any other (for example `*-pc-windows-gnu`, `*-linux-musl` is mapped, gnu
  Windows is not). The Windows build needs `LIBGHOSTTY_VT_WINDOWS_LIBC` only when
  cross compiling; on a native windows runner this is expected to work as in the
  pre-fork upstream CI, but this branch never ran it.
- Many integration tests are unix only (`tests/*.rs` carry `#![cfg(unix)]`;
  `host_shutdown` is Linux only; `auto_detect`, `cli`, `machine_api` skip macOS).
  The Windows CI job therefore runs unit tests and the non-unix-gated subset only.
  Windows runtime behavior (ConPTY, named pipes) has no integration coverage in CI.
- `mercury-learn` curator and automatic Learn writes are `cfg(unix)`; on Windows
  `enable_learn` returns an error. This is a feature gap, not a bug.
- Several tests still spawn `/bin/echo`, `/usr/bin/true`, `/bin/sh` or hard-code
  `/var/tmp`; they are all in `cfg(unix)` scope or run only where the files exist,
  so they are not Windows failures. On Linux they exist at those paths.
  `/usr/bin/true` is `/bin/true` on some distributions without the usr merge
  (not on ubuntu runners). Unverified on Linux.

## Bugs found and fixed (TDD)

All were Windows-only, found by reading `cfg`-free code that assumes `HOME` or a
POSIX absolute path. Red/green was run on macOS for the logic that is host
independent.

1. `src/app/usage_accounts.rs`: `cached_observation` read only `HOME`, so the
   Claude usage cache was never found on Windows. Extracted `claude_state_path`
   with `USERPROFILE` fallback. RED: new test failed (`left: None`, expected
   `profile/.claude.json`). GREEN: passes.
2. `src/app/creation.rs`: new-terminal cwd (`Follow` and `Home`) used `HOME`
   only and fell to `/`. Added `home_from_env` with `USERPROFILE` fallback and a
   test (`home_falls_back_to_userprofile_when_home_is_missing_or_empty`).
   No separate RED run; the test calls the new function, so it could not
   compile before the change.
3. Tests that used the literal `/tmp/...` as an "absolute" path, which is relative
   on Windows and would be rejected by the code under test:
   `src/app/api/learn.rs`, `src/app/learn.rs`, `src/app/usage.rs`,
   `crates/mercury-usage/src/history_scan.rs`. They now build paths from
   `std::env::temp_dir()`. These are expected-red on Windows before the change,
   but that was not observed (no Windows host). On macOS they still pass.

Not changed, reported only:

- `crates/mercury-usage/src/locate.rs` test uses `/Users/me/...` and
  `/home/me/...` as strings fed to a slug function; host independent, fine.
- `src/app/cron.rs`, `src/app/api/cron.rs`, `src/client/shell/tests/crons_view.rs`
  use `/bin/echo` in cron fixtures; `src/app/api/cron.rs` and `src/app/cron.rs`
  tests are `cfg(all(test, unix))`; `crons_view.rs` and `mercury-learn`
  `policy.rs` (`cron_patch_can_only_change_allowlisted_job_fields`) are not gated
  and may fail on Windows if `Job::new` or the policy validate the program path.
  Not proven, left for the first Windows CI run.
- `src/app/usage_accounts.rs::executable` also searches `/opt/homebrew/bin` and
  `/usr/local/bin`; harmless on Linux, irrelevant on Windows (no `.exe` suffix
  handling was added).

## CI workflow

`.github/workflows/ci.yml`: triggers `pull_request` and `push` on `main`;
`permissions: contents: read`; no secrets; matrix ubuntu-latest, macos-latest,
windows-latest with `fail-fast: false`. Steps: checkout (no persisted
credentials), repo toolchain via `rust-toolchain.toml`, Zig 0.16.0 download with
SHA-256 verification (hashes from ziglang.org `index.json`; the macOS hash also
matches the local archive) and exact `zig version` check, `Swatinem/rust-cache`
plus a Zig cache, `cargo fmt --all --check`, `cargo clippy --workspace
--all-targets --locked -D warnings`, `cargo test --workspace --locked`.
Action pins reuse the SHAs already in `release.yml` and the previous CI.
Two SHAs (`Swatinem/rust-cache`, `actions/cache`) were taken from the pre-fork
`ci.yml` in git history; they were not re-resolved against GitHub.

Validation: parsed as YAML. `actionlint` is not installed on this host and no
safe local copy exists, so it was not run. Run
`.cache/bin/actionlint .github/workflows/ci.yml` once available.

Risks the first run will answer: runtime of the Zig build on windows-latest
(timeout 60 min); whether the unix-only test gating is complete for Linux-only
code paths; `clippy` on the Linux and Windows `cfg` branches, never compiled here.

## Decisions for the owner (not made here)

1. Native Windows for client and server. Today Windows has a PTY backend and
   release packaging, but Learn writes are disabled and nearly all integration
   tests are unix only.
   - A. Support Windows as first class: add Windows integration tests (named
     pipe server, ConPTY pane), port the unix-only tests. Highest cost.
   - B. Support Windows as client only (attach to a remote Linux or macOS
     server over SSH). Needs one smoke test; smaller cost.
   - C. Drop the Windows release row until it can be tested, keep the CI job as
     compile and unit check.
   Recommendation: C now, then B. The release row ships a binary no integration
   test has ever started.
2. Linux libc: glibc (current) or musl. Recommendation: keep glibc until the
   Linux CI job is green, then try musl as a separate matrix row.
3. Whether macOS Intel and Linux aarch64 get CI rows (cost: runner minutes).
   Recommendation: add them only as a weekly scheduled run.
4. Whether to extend `memory.yml` and `session-restore.yml` to Windows. They
   currently skip it; `ci.yml` now overlaps with them on tests.


## Windows no CI (medido no GitHub Actions)

Primeira execucao real em windows-latest, com Zig 0.16.0 verificado por checksum:

- `mercury-learn` compila apos escopar `dead_code` fora de Unix.
- `ghostty-vt` **nao compila**: o Zig 0.16.0 falha ao compilar o `simdutf`
  vendido para `x86_64-windows-msvc` (5 erros de indice fora do array em
  `simdutf.cpp`, dentro do codigo de terceiros em `vendor/libghostty-vt`).
  Nao e um defeito do Mercury nem do workflow.

Consequencia: o terminal embutido nao tem build para Windows hoje. O job fica
informativo (`continue-on-error`) ate a decisao de produto sobre o Windows
nativo. Opcoes: atualizar o libghostty-vt vendido, tentar o alvo `windows-gnu`,
ou retirar a linha Windows do release (recomendado por ora).

### Decisao: Windows fora do release

A opcao C foi aceita: `x86_64-pc-windows-msvc` saiu de
`scripts/release/targets.json`, de `distribution/latest.json`, do pacote npm
(`@felipetomelin/mercury-win32-x64`) e do `release.yml`. O codigo Windows do
app, `distribution/install.ps1` e `scripts/package_windows_conpty.py` ficam.
O job Windows do `ci.yml` continua informativo. Condicao para reabrir: libghostty-vt
vendido atualizado e compilando no Windows, ou alvo `windows-gnu` funcionando.
Ver ADR 0004.
