# Independent review — IDE message queue (final head)

**Reviewed SHA:** `655b83e317e3c1af6c0b5d1a2ebe5f3b8695cc1e` (branch `integration/next`, clean tree). Range `13d94fb..655b83e`.
**Executed by:** Claude Sonnet 5.5 (`claude-sonnet-5-5`), after the Codex route hit a 429 before acting. Reviewer is independent of the implementation worker.
**Verdict: READY** for local integration. No blocking finding; no production or test code changed by this review.

## Method
Static read of the full diff (Rust, JS, HTML, CSS, harness, docs); recomputation of evidence hashes/totals; re-execution of the JS suite and `git diff --check`. Rust, clippy, build, Python and the Chrome smoke were **not re-run** (static-only; relied on retained logs below).

## Evidence cross-check
- `results.json`/`cleanup.json`: `sha` = `sha_after` = 655b83e, `status_after` empty, all seven gates exit 0. Log SHA-256 values on disk match those recorded in results.json (fmt, clippy, workspace, node, python, build, browser).
- `workspace.log` re-summed independently: 44 `test result:` lines, all `ok`, **4438 passed / 0 failed / 17 ignored**. Node log 19 pass; Python 39 OK; browser log ends in the PASS line including queue flow and "no automatic agent.prompt".
- Code-vs-HEAD: `git diff 64bd459 655b83e --stat` touches only `docs/dev/next-validation.md`; the tested source (64bd459) is byte-identical to HEAD for all code, tests and harness. The final-head run itself was done on 655b83e.
- Re-run here: `node --test src/ide/static/test/lib.test.mjs` → 19 pass, 0 fail; `git diff --check` → exit 0. `target/` absent.

## Checklist
| Item | Result |
|---|---|
| HTTP allowlist only the 5 `queue.*` methods | OK. Exact-match list; test asserts `queue.retry`, `queue.enqueues`, `queue` → 403 and exactly 5 backend calls |
| Auth / CSRF / 256 KiB | OK. Per method: no auth 401, cookie without `X-Mercury-IDE` 403, with header 200, MAX_BODY_BYTES text → 413. Limits untouched |
| `expected_terminal_id` pins destination | OK. Checked server-side after target resolution, before queue write; mismatch → `queue_target_changed`, nothing queued (test). Optional field, CLI compatible, schema regenerated. IDE always sends it and requires the response to confirm pane+terminal before clearing the draft |
| Stale `queue.list` cannot override newer state | OK. Monotonic `queueReadSequence` discards older successes and errors; real-browser test holds an old response and releases it last |
| Enfileirar separate from Enviar | OK. Distinct button/handler; enqueue refuses attachments/paths; send path unchanged |
| Pause/cancel only queued | OK. Cancel button only when `state==='queued'` (`queueItemState`, tested for 5 states + unknown); server remains authority |
| No automatic retry | OK. No retry endpoint or loop; failures tell the user to inspect the queue; smoke asserts no agent.prompt after refusal |
| No prompts in localStorage | OK. Draft persistence removed, legacy `mercury-draft:*` purged at startup; only theme persisted; smoke asserts none |
| Failure preserves draft | OK. Draft cleared only after confirmed success; busy textarea disabled so no edit lost |
| XSS | OK. Items built with `createElement`/`createTextNode`/`setAttribute`; no `innerHTML`/`insertAdjacentHTML` anywhere in app.js; `item.text` only via text node |

## Harness correction (64bd459)
Assertions retained: the 256 KiB `agent.prompt` → 413 check is unchanged, and the >24 MiB case still `assert.equal(status, 413)`. It now streams the body over a raw socket and reads the real status line (so fetch cannot discard an early 413 as EPIPE). Does not retry, swallow network errors (error/timeout/missing status reject), or fabricate a status. CDP commands now time out at 30 s and reject on close — this makes stalls fail loudly. Chrome flags `--disable-gpu --password-store=basic --use-mock-keychain` are environment isolation, not assertion changes. Minor: the status is read from the first line only, so a 413 followed by a broken body would still pass; acceptable for this assertion.

## Findings
Resolved/none blocking. Non-blocking, pending (not fixed; no real bug found):
1. No browser test injects an HTML payload (`<img onerror>`) into queue text; safety rests on DOM-text construction (verified statically).
2. After a failed `queue.*` action the panel stays disabled (`queueError`) until the next poll clears it; and a 401 there sets `ui='token'` without a full `render()`. Cosmetic/UX.
3. `expected_terminal_id` is a terminal-identity precondition only, not conversation identity (already documented).

## Limits
Rust, clippy, build, Python and browser smoke were not re-executed by this review. No real provider/microphone, push or publish. A "sent" item means PTY submission, not agent acceptance. External scanners and coverage remain waived.
