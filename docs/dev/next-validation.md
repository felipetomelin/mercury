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

Pending corrected committed source HEAD and full serial rerun. This section must not
be interpreted as a passing final gate until populated from actual execution.

## Acceptance limits

No real Claude/Codex/provider, microphone, transcription, distribution or
publication was exercised. Synthetic pi state hooks are explicitly test fixtures.
A sent queue item means PTY submission, not agent acceptance or turn completion.
External scanners and quantitative coverage remain waived, not PASS.
Independent final-head review belongs to the parent and is still required.
