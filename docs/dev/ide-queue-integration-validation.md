# IDE/queue integration validation — 2026-12-11

Scope: local commits and merges only; no push, release, personal configuration
activation, provider invocation or microphone access.

## Integrated deliveries

Base: `97c0fe4`. Workers were inspected and committed in their own worktrees:

- `75ebc39`: IDE authentication and server-owned shared attention.
- `2944e46`: responsive IDE UI and browser/pure-function tests.
- `9916d2c`: ephemeral agent queue API/CLI and typed launch profiles.

Sequential integration merges preserve the additive API/app/CLI changes. The
app.js conflict was reconciled with the complete UI plus the approved cookie
contract, rather than retaining the obsolete minimal page. API schema was
regenerated using `MERCURY_UPDATE_API_SCHEMA=1` and passed the final workspace
schema-currency test.

## Integration corrections

- The UI now uses `X-Mercury-IDE: 1` and the HttpOnly session cookie established
  through `/?t=` → 302 `/`. Removed fragment/Bearer fallback from browser code.
  Cookie-only POST rejects missing/wrong CSRF values; duplicate CSRF headers
  are rejected. Existing explicit Bearer authentication remains supported.
- lib.js and favicon follow the same authentication requirements as the page.
- attachment.stage is allowlisted. HTTP parsing is capped at 24 MiB; only that
  RPC accepts the larger request budget. Other RPCs retain the 256 KiB limit.
  Image decoding/staging retains its own 16 MiB and 20-per-message limits.
- IDE session/detail opening acknowledges the displayed completion_seq.
  Added the optional sequence to the API and use it in CLI --mark-seen too:
  a stale display must not clear a newly completed turn. Server state remains
  memory-only and is shared with TUI/CLI. Regression test covers this race.
- queue methods remain excluded from the HTTP allowlist because the UI has no
  queue controls. Typed profiles retain launch-only semantics and reject
  permission-policy fields, unsupported instructions and unsafe argument values.

## Executed gates

Final source tree, with HERMES_HOME unset in Rust build/test children, private
pinned toolchain, isolated integration target and offline/locked Cargo:

| Gate | Actual result |
|---|---|
| node --test src/ide/static/test/lib.test.mjs | exit 0; 17 passed, 0 failed |
| cargo fmt --all --check | exit 0 |
| cargo clippy --offline --workspace --all-targets --locked -- -D warnings | exit 0 |
| cargo test --offline --workspace --locked --quiet -- --test-threads=1 | exit 0; 4,436 passed, 0 failed, 17 ignored across 44 result summaries |
| cargo build --offline --locked | exit 0 |
| browser-smoke.mjs, real headless Chrome and real Mercury server/IDE | exit 0 |
| git diff --check | exit 0 |
| git fsck --no-reflogs | exit 0; dangling objects only, no corruption reported |

Totals were parsed programmatically from every Rust `test result:` line, not
inferred from a shell pipe. Baseline suite totals were not remeasured in this
integration worktree. Two additional Rust regression tests were added during
integration (large HTTP attachment budget and stale completion acknowledgement).

Absolute logs retained in `/Users/ftomelin/.hermes/cache/scratch/`:
`mercury-schema.log`, `mercury-node.log`, `mercury-ide.log`, `mercury-fmt.log`,
`mercury-clippy.log`, `mercury-workspace.log`, `mercury-build.log`,
`mercury-browser.log`. The focused IDE log predates the final CLI/CSRF tightening;
the full final workspace suite includes those changes.

## Real smoke evidence

- Unauthenticated pages/assets 401; valid entry 302 to clean `/` and
  HttpOnly/SameSite=Strict cookie; missing CSRF 403; authenticated snapshot 200.
- Real PNG staged through browser UI; server-produced attachment file bytes
  read back and compared. A 16 MiB image payload traversed HTTP/socket/staging
  and was read back byte-for-byte. The padded boundary payload tests transport
  and staging limits, not a full image decoder.
- 16 MiB + 1 rejected with attachment_too_large; >24 MiB HTTP envelope rejected
  with 413; ordinary RPC >256 KiB rejected with 413; 21st server-side attachment
  rejected with too_many_attachments. UI selection of 21 retains only 20 and
  explains overflow; oversize selection blocks sending.
- Server-owned attention verified through IDE opening session/detail and CLI
  readback. A stale acknowledgement leaves a newer completion visible.
- At widths 1440 and 390: zero horizontal overflow in list/chat/detail, no
  visible button below 44 px. Initial runtime exceptions and HTTP failures empty.
- Clipboard copy/restoration, Enter newline without auto-send, explicit
  button/Ctrl+Enter refusal by blocked synthetic agent with draft retention,
  invalid entry and offline/retry passed.
- HOME/XDG, agent homes, Chrome profile and staging isolated. Smoke child
  processes were terminated and checked absent; fixture directories/sockets
  removed. Gate logs are intentionally retained.

## Explicit limits / remaining acceptance

Voice in IDE is deliberately disabled, not complete. No microphone or real
Claude/Codex/provider was exercised: agent states came from labeled synthetic pi
hooks. Queue/profile functionality is server/CLI only, not a UI feature. No
conversation-identity guarantee is added. External scanners/quantitative
coverage remain waived, not passing. Parent performs the independent final-head
review; this report is execution evidence, not that independent verdict.
