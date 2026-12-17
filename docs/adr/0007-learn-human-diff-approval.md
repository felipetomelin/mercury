# ADR 0007 — Learn: proposals before human diff approval (D03)

Date: 2026-12-17
Status: decision accepted; proposal/review implemented; trusted approval transport pending
Source: explicit user approval of D03 in the security-audit conversation.

## Decision

Generated Instructions and Skill changes are proposals, not authorization to
write. An exact configured target authorizes proposal generation, not automatic
application. A human must review and approve the exact diff before target writes.
This supersedes only that aspect of the 2026-11-05 Learn decision; its historical
record remains intact. Managed memory remains enabled, automatically written as
proposed knowledge, and reversible. Route/Cron policy is unchanged.

The writer, not just the reviewer or scheduler, enforces the boundary. It saves
hash-verified before/after snapshots with durable `proposed` ledger status.
Proposals are excluded from interrupted-write recovery, undo and application
metrics. No transition from `proposed` to `applied` is exposed. Curator changes to
Skill obey the same boundary. Existing applied records retain normal undo.

## Local review slice

`mercury learn list` / TUI list identify `proposed` items. Existing API/TUI diffs
remain redacted summaries, NOT human content approval. On the same local data
home, `mercury learn review ID` reads the private ledger and both hash-verified
snapshots, displaying the complete replacement diff with escaped characters,
target/path and both hashes. Escaping makes controls, bidi and missing final
newlines explicit; this is a review representation, not a patch to execute.
It never writes target files, confirms approval or sends a socket command.
It may initialize/migrate the private ledger through the existing Storage opener;
it does not claim a strictly read-only database connection.

## Required cross-module contract before application (E01 dependency)

A shared socket RPC or a CLI `--yes`/stdin/TTY confirmation is NOT proof of human
origin: agents can invoke the CLI or control a PTY. Do not add `learn.approve`
to the current general API, or trust a `human=true` field, PID, environment value
or an agent-supplied digest as authorization.

The next slice must implement an authenticated human-client channel shared by
server transport, client-shell input routing and Learn writer:

1. Server creates a single-use, expiring review challenge scoped to authenticated
   human client identity, server generation, proposal UUID, exact canonical target,
   before/after hashes and policy revision. It reads snapshots itself; it does not
   accept content or path from the approval request.
2. The human UI renders the complete safe diff on that channel and records a
   fresh explicit native input action. Agent APIs, `pane.send_text`, injected
   key events, remote/general socket clients and provider output must not obtain
   or redeem that capability. A TTY check or secret in agent-readable storage
   is insufficient. Transport isolation/authentication is an E01 prerequisite;
   no such trusted source is established in the current architecture.
3. Writer atomically consumes the bound capability, revalidates enabled state,
   allowlist/kind/path, policy revision, pending status, snapshot hashes and live
   file identity/hash, then uses existing private backup/intent/replace/undo.
   Stale content, policy reload, disconnect/restart, expiry or replay fails closed.
4. Reject and cancel are explicit no-target-write states. They require bounded
   retention and audit metadata; they must never be interpreted as approval.
5. Tests must cover forged/shared-socket approval, agent-origin key injection,
   replay, changed proposal/target/policy, restart and interrupted application.

Until that contract is reviewed and implemented, Mercury can generate and display
proposals but cannot apply them. This is a deliberate fail-closed dependency, not
a completed end-to-end approval feature. Manual editing outside Learn remains a
human operation, not a claimed Learn approval/undo flow.

## Limits

This does not defend against arbitrary code already executing as the OS user,
which can edit the target directly. No native Linux/Windows or human visual smoke
is implied by macOS automated tests. Existing filesystem race limits are unchanged.
Model evidence is still an untrusted string, not independently authenticated user
consent. Pending proposal retention is not a new unbounded approval queue policy;
existing ledger/snapshot retention remains a separate operational concern.
