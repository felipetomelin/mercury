# Independent integrated security/correctness review

Date: 2026-12-11. Reviewed source HEAD:
`29e421ec520f484772fd18bed4ec149acc919a8c`; comparison base: `97c0fe4`.
Reviewer actually executed: **gpt-6.1-sol / openai-codex**, independent reviewer
context, not Opus. Checkout was clean at entry. No push or release performed.

## Verdict

**PRONTO para aceitar a integração local dentro do escopo declarado.** No
blocking security or correctness defect was identified in the reviewed changes.
No production source changes or speculative features were added.

This is a **static-only Rust review**, supplemented by a fresh execution of the
17 Node tests (17 passed, 0 failed) and `git diff --check` (exit 0). The reviewer
did **not** rebuild Rust, rerun the workspace, Clippy or the browser smoke.
Previously produced logs were inspected directly, not accepted solely from worker
summaries. Those logs are supporting execution evidence, not independently
reproduced proof or cryptographic attribution to this HEAD.

## Findings / resolved / pending

No actionable new finding with severity/file/line was established; resolved in
this review: none. The following are the concrete checks and relevant locations,
not assertions that every possible vulnerability has been excluded:

| Area | Source locations | Independent inspection |
|---|---|---|
| Authenticated IDE | `src/ide/mod.rs:299-362`, `src/ide/http.rs:111-120,143-149,217-239` | Host and supplied Origin checked before login/auth; query credential accepted only for index entry, exchanged for HttpOnly/SameSite=Strict cookie and clean redirect. Static lib.js is protected too. Cookie-only POST requires exact custom CSRF value; security/framing header duplicates rejected; no CORS approval. Bearer does not bypass Host/Origin. |
| Body budgets | `src/ide/mod.rs:345-350,392-410`, `src/app/api/attachments.rs:39-79` | RPC transport bounded at 24 MiB, ordinary RPC rejected above 256 KiB before backend call; only attachment.stage receives the larger RPC allowance. Encoded and decoded image limits remain 16 MiB. Large ordinary JSON can be parsed within the bounded transport allowance before rejection; this is not a 256 KiB pre-allocation guarantee. |
| Staging | `src/server/clipboard_image.rs:101-160,180-217` | Message ID grammar, sanitized basename, unique create-new writes and 20-per-message server limit retained. App is the single writer. Magic bytes identify supported image types; this does not validate complete image structure. |
| XSS / explicit actions | `src/ide/static/app.js:25-35,170-184,276-299,334-358,371-379` | Untrusted display text becomes text nodes, not HTML. Upload/paste stages or edits a draft, not agent.prompt. Copy writes clipboard only. Prompt submission is explicit button or modified Enter; plain Enter does not send. Failed submission retains draft and warns before manual retry. Voice remains disabled. |
| Shared seen state | `src/app/api/attention.rs:28-70`, `src/attention.rs:87-120`, `src/server/client_shell.rs:28-43` | Displayed sequence bounded against current completion, monotonic maximum acknowledgement, stale display cannot mark a newer completion. Server-owned store also filters TUI completion projection. TUI focus uses the shared store. Tests inspected include stale acknowledgement, restart and projection regressions. |
| Queue | `src/app/api/queue.rs:75-110`, `src/app/message_queue.rs:138-208` | Immutable pane/terminal pair checked before submission; Idle + interactive_ready + no launch_pending; Done is excluded. FIFO reservation, one in-flight item per queue, fresh state sequence before another attempt, nonblocking confirmation, failed/timeout never retried. Reuses agent.prompt foreground-process validation. Text cleared on terminal states; service is not serialized. |
| Launch presets | `src/app/agents.rs:161-193`, `src/config/agent_profiles.rs:14-56`, `src/cli/agent.rs:359-370` | Profile expansion requires exact marker/name pair and matching kind. Typed allowlisted options only, unknown permission fields rejected, unsupported instructions rejected, no free-argument mixing. Existing shell argv encoding is reused. Raw agent arguments are an existing separate API capability, not a profile permission guarantee. |

### Previously resolved integration issues inspected

The source and regression tests contain the integration fixes documented in
`ide-queue-integration-validation.md`: protected lib.js, cookie CSRF contract,
attachment-only larger RPC budget, and sequence-bound stale-display
acknowledgement. They were already in the reviewed SHA, not fixes made here.

## Evidence checked

All logs below were opened under `/Users/ftomelin/.hermes/cache/scratch/`:

- `mercury-workspace.log`: parsed all **44** result summaries programmatically:
  **4,436 passed / 0 failed / 17 ignored**. The log does not itself record the
  reviewed SHA or environment, so those cannot be independently proved from it.
- `mercury-node.log`: 17 passed, 0 failed; fresh reviewer run also 17/0.
- `mercury-clippy.log`: finished dev profile for integration checkout.
- `mercury-build.log`: finished dev profile for integration checkout.
- `mercury-fmt.log`: exists but empty; empty log alone does not prove exit status.
- `mercury-browser.log`: success assertions for cookie/CSRF, PNG byte readback,
  16 MiB transport boundary, oversize/count refusal, responsive views,
  clipboard, explicit-send refusal, seen readback and reconnect. Source smoke
  assertions were inspected. Boundary padding is not an image-decoder test.

Evidence SHA-256 (computed during this review):

```
mercury-workspace.log 0dee4f71ad55f7d00a7dcc2b36ef35c75b723f8866f038d7206fd8a803d21ec6
mercury-browser.log   04bd864406a6ce1b03663e054632423318b7dbfcb3dc66141f45b8d0099e7983
mercury-clippy.log    a4fe0db47e925bc30f38e71fd9d0edab577ed0d140a3e618f1bcb39fcdfdab79
```

## Cleanup verification and limits

The actual smoke HOME from the log,
`/Users/ftomelin/.hermes/cache/scratch/isolated-Pl4WNu`, is absent. Its nested
Chrome profile, staging and HOME/XDG data are consequently absent too. The
scratch root has no `isolated-*`, `mui-*.sock*` or `muic-*.sock*` leftovers.
A live `pgrep -fl 'mercury|isolated-Pl4WNu|browser-smoke|remote-debugging'`
returned no matches (exit 1). No process was killed by this reviewer. Unrelated
scratch fixtures were not deleted. Integration `target/` was already absent;
no builds were run and no target was generated here.

Pending acceptance boundaries, **not concealed as PASS**: voice in IDE disabled;
queue/profile has server/CLI functionality but no queue UI; no atomic
conversation identity guarantee; real microphone and real provider behavior not
exercised. External scanners and quantitative coverage waived, not executed.
Release remains unpublished; this verdict is not distribution or production
approval. No real user profile/configuration was modified by this review.
