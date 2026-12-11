# Next integration validation — 2026-12-11

## Scope and environment

Local integration only, branch `integration/next`, exclusive checkout
`/Users/ftomelin/Documents/Repos/mercury-integration`. No push, tags, publishing,
real provider, microphone or personal configuration activation.

Runtime: macOS 27.0 arm64; rustc/cargo 1.96.1, Zig 0.16.0,
Node v26.4.0, Python 3.14.3. Rust toolchain cache:
`/Users/ftomelin/Documents/Repos/mercury/.cache/voice-toolchain`;
RUSTUP_HOME=`<cache>/rustup`, CARGO_HOME=`<cache>/cargo`,
ZIG=`<cache>/zig-aarch64-macos-0.16.0/zig`, separate PATH export.
CARGO_TARGET_DIR=`<checkout>/target`, test/dev debug=0, incremental=0,
HERMES_HOME unset in every Rust child. Smoke uses isolated HOME/XDG, agent
homes, browser profile and staging, with Learn/Knowledge/integration preparation
disabled. No real agent CLI is present on its PATH.

## Baseline — measured before changing source

Exact clean HEAD: `13d94fb72e59417e1d273c1b9814a36dbc758ca0`.
Started 2026-12-11T16:44:10-03:00. Commands ran serially, without shell pipes;
raw return codes and environment recorded in
`/Users/ftomelin/.hermes/cache/scratch/mercury-next-baseline/results.json`.

| Gate | Exit | Result |
|---|---:|---|
| cargo fmt --all --check | 0 | PASS |
| cargo clippy --offline --workspace --all-targets --locked -- -D warnings | 0 | PASS |
| cargo test --offline --workspace --locked --quiet -- --test-threads=1 | 0 | 4436 passed, 0 failed, 17 ignored, 44 result summaries |
| node --test src/ide/static/test/lib.test.mjs | 0 | 17 passed, 0 failed |
| python3 -m unittest scripts.test_install_local scripts.release.test_release | 0 | 39 passed |
| cargo build --offline --locked | 0 | PASS |
| node src/ide/static/test/browser-smoke.mjs | 0 | Real Chrome/server smoke PASS |

Absolute baseline logs: directory above, files `fmt.log`, `clippy.log`,
`workspace.log`, `node.log`, `python.log`, `build.log`, `browser.log`.
Rust totals were summed programmatically from all `test result:` lines.
The existing smoke passed cookie/CSRF, image staging and byte readback,
size/count limits, shared seen state, clipboard, explicit send refusal/draft
retention, reconnect, zero overflow at 1440/390 and visible buttons >=44px.
Chrome/CDP was slow during the first run but completed successfully; no gate
was replaced with an inferred result.

## Queue interface and contract review

Read ADR 0005/0006, `integrated-security-review.md`,
`ide-queue-integration-validation.md`, actual schema, queue handler,
`resolve_agent_target`, dispatcher and HTTP boundary before implementation.
Only `queue.enqueue/list/pause/resume/cancel` were added to the explicit HTTP
allowlist. Host/Origin, cookie/CSRF and ordinary 256 KiB RPC limits are unchanged;
there is no queue retry endpoint, raw key path or new provider invocation.

The separate **Enfileirar** button accepts typed text, not staged attachments
or path controls. **Enviar** and Ctrl/Cmd+Enter retain immediate-send semantics.
The **Fila** details tab lists state and immutable pane/terminal destinations,
pause/resume and queued-only cancellation, retaining server-owned ephemeral
queues. Text is rendered as DOM text, never HTML. Draft/queue text is not written
to localStorage; legacy persisted draft keys are removed at startup. Theme is
still the only persisted preference. Failed/uncertain enqueue retains the draft
and asks the operator to inspect the queue before a manual retry.

The existing API resolved a pane only at enqueue time. Added backward-compatible
optional `expected_terminal_id`, checked in the same server App turn before
writing the queue, so a replaced displayed terminal fails closed with
`queue_target_changed`. IDE always sends it; old CLI callers remain compatible.
Schema artifact regenerated through its own currency test. This is a terminal
identity precondition, not an atomic conversation-identity guarantee.

No launch UI existed (the empty-session view directs the user to open an agent
in the terminal), so no nonfunctional profile selector was invented. Existing
server/CLI presets remain unchanged. Voice stays explicitly unavailable in IDE.

## TDD / implementation checks

Retained evidence under the baseline log directory (not counted as baseline gates):
- `queue-http-red.log`: new HTTP test failed 403 vs expected 200 before allowlist;
  `queue-http-green.log`: PASS after exposing exactly the five required methods.
- `queue-target-red.log`: stale displayed terminal was accepted before the
  precondition; `queue-target-green.log`: three queue/profile API tests PASS after
  the fix (an intermediate Rust test conversion error was corrected).
- `queue-js-red.log`: missing queue request helper; `queue-js-green.log`: 18 PASS.
- `schema-red.log` / `schema-green.log`: currency test failed, then passed after
  supported schema regeneration.
- `queue-ui-red.log`: real browser failed on missing Enfileirar before UI code.
  Subsequent browser runs exposed an enqueue-test synchronization issue, native
  replaceChildren array coercion in the new panel and missing keyboard traversal
  of the third tab. Those were corrected rather than weakening assertions.

- `queue-race-red2.log`: delayed pre-pause real list response overwrote the new
  paused UI; read sequencing now discards older successes and errors.
  `queue-race-green.log`: the same real browser scenario passed after the fix.
  `queue-race-red.log` was an earlier transport ECONNRESET during an oversized
  request, not a queue regression or passing smoke.
- `queue-states-red.log` / `queue-states-green.log`: missing state projection,
  then 19 JS tests passed, including all five states and queued-only cancellation.

## Final gates

First committed-source run on `4924e9073b205f99584e8f423ebc72e6afb0cd60`:
fmt/clippy exited 0; workspace exited 101 because the pre-existing HTTP negative
fixture still listed queue.enqueue/list as forbidden. That obsolete fixture
was changed to near-prefix/nonexistent `queue.enqueues`/`queue`, preserving all
other denied-method assertions and adding no permissive prefix match. The full
IDE-focused suite then passed. Raw failed run is retained in
`/Users/ftomelin/.hermes/cache/scratch/mercury-next-final/`; it is not PASS.

## Successful final source gates

Exact clean source HEAD: `64bd4595be448162f19a6a76a5ad5365b3a00c35`.
All gates ran serially and completed with real exit 0. The runner verified that
HEAD remained identical and `git status --porcelain` stayed empty at the end
(2026-12-11T17:43:09-03:00). Full command arrays, environment, per-gate exit codes
and SHA-256 are retained in
`/Users/ftomelin/.hermes/cache/scratch/mercury-next-verified/results.json`.

| Gate | Exit | Result |
|---|---:|---|
| cargo fmt --all --check | 0 | PASS |
| cargo clippy --offline --workspace --all-targets --locked -- -D warnings | 0 | PASS |
| cargo test --offline --workspace --locked --quiet -- --test-threads=1 | 0 | 4438 passed, 0 failed, 17 ignored, 44 summaries |
| node --test src/ide/static/test/lib.test.mjs | 0 | 19 passed, 0 failed |
| python3 -m unittest scripts.test_install_local scripts.release.test_release | 0 | 39 passed |
| cargo build --offline --locked | 0 | PASS |
| node src/ide/static/test/browser-smoke.mjs | 0 | Full real Chrome/server smoke PASS |
| git diff --check | 0 | PASS |

Delta from baseline: **+2 Rust** (HTTP queue boundary and stale displayed terminal)
and **+2 JS** (pinned queue request and five-state/queued-only cancellation).
No baseline tests were skipped or relaxed. The obsolete deny fixture was updated
to test nonexistent methods after those exact required methods became allowed.

Absolute logs in the verified directory: `fmt.log`, `clippy.log`, `workspace.log`,
`node.log`, `python.log`, `build.log`, `browser.log`. Key SHA-256:

```text
workspace.log 8748b9959a3645a543abf82aa2707908a7160c9365a1dcd87376e59a7567e1e9
browser.log   1ad335410d2420ed250183b2a2c13104840c8df864e6a43a41cde026690605bf
```

The new real-browser flow verifies explicit enqueue/list against HTTP/socket,
matching pane/terminal readback and stale-terminal refusal, draft clear only on
confirmed success, pause/resume, cancellation and refusal to cancel again,
keyboard traversal to Fila, no persisted draft, no automatic prompt/retry after
refusal, all visible controls >=44px and zero overflow at 1440/390. A real older
queue.list response is held across pause and released last: it cannot overwrite
the newer paused state. Runtime exceptions/HTTP failures are asserted empty before
the deliberately induced auth/offline cases. Sending/confirmation/failure semantics
are exercised by Rust synthetic-runtime tests, not a real provider in the browser.

## Interrupted smoke attempts and harness correction

The corrected product HEAD `fc9efddcf70c5ceb3aaf98d7959ecfe386bbcb67` passed all
non-browser gates twice (`mercury-next-final2` and `mercury-next-final3`), but those
browser runs stalled before the first renderer assertions. Their **-15** exits
were caused by this worker explicitly SIGTERMing the exclusive smoke Node,
Mercury server/IDE and Chrome PIDs after the stall. They were not an automatic
timeout, a shared-process kill, a test failure counted as PASS, or a complete run.
The older runner itself returned 0 despite the child -15; the runner now forwards
nonzero child exit codes (Unix -15 appears as shell 241). Logs were preserved.

Added bounded CDP calls exposed the exact pending command: `Page.navigate`, with
real exit 1 in `mercury-next-final3/browser-diagnostic.log`. Chrome browser-level
CDP remained responsive while renderer evaluation did not. Renderer sampling
showed a wait, not JavaScript busy-loop evidence. A shorter scratch path did not
resolve it, so no path-length root cause is claimed. Headless Chrome with
`--disable-gpu --password-store=basic --use-mock-keychain` completed the entire
smoke, both through an experimental wrapper and then without any wrapper after
those test-only flags were put into the harness. The successful full serial run
above used the normal Chrome executable. Which individual OS subsystem caused
the stall has not been isolated; the documented test environment no longer
depends on host GPU/keychain. Product code was not changed for this issue.

A separate retry failed with EPIPE during an oversized HTTP upload. The server
may send its real 413 immediately then close after a bounded drain while Node
fetch is still writing; fetch can discard the early response as EPIPE/ECONNRESET.
The harness now streams that oversized envelope with backpressure and reads the
actual HTTP status concurrently; **the 413 assertion remains unchanged**. It does
not retry an agent action, ignore a network failure or fabricate a response.
CDP calls now fail after 30 s and pending calls reject on close, guaranteeing an
observable failed smoke rather than an indefinite command wait.

## Final report commit and cleanup

This report is a documentation-only follow-up to the tested source HEAD above;
no product changes follow that SHA. Any additional final-HEAD verification is
recorded separately in
`/Users/ftomelin/.hermes/cache/scratch/mercury-next-final-head/results.json`, whose
`sha`, `sha_after`, `status_after`, logs and real child exit codes must be checked
rather than inferred from this document or a wrapper exit alone. Logs are retained;
only worker-owned fixtures, sockets, diagnostic wrappers and integration target
are removed after validation. Independent final-head review is still the parent’s
responsibility, not a verdict supplied by this implementation report.

## Acceptance limits

No real Claude/Codex/provider, microphone, transcription, distribution or
publication was exercised. Synthetic pi state hooks are explicitly test fixtures.
A sent queue item means PTY submission, not agent acceptance or turn completion.
External scanners and quantitative coverage remain waived, not PASS.
Independent final-head review belongs to the parent and is still required.
